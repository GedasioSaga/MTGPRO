//! Compilador de texto de oráculo para o IR de `mtg-core`.
//!
//! A regra que governa tudo: **ou a carta vira IR fiel, ou ela não é jogável.**
//! Não existe compilação parcial — importar metade de "Wrath of God" seria pior
//! que não importar, porque o bot jogaria a carta errada e o log de partida
//! mentiria. Por isso `compile_card` devolve `playable: false` com o motivo
//! textual assim que um parágrafo do texto não couber no IR.
//!
//! O motivo é o produto secundário mais útil daqui: agregado, ele diz qual
//! construção de texto compraria mais cartas jogáveis por hora de trabalho.
//!
//! # Mapa dos módulos
//!
//! Um módulo por família de capacidade, para que dois autores de reconhecedor
//! nunca precisem editar o mesmo arquivo:
//!
//! | Família | Arquivo | Tabela em [`registry`] |
//! |---|---|---|
//! | parágrafo de permanente | [`ability`] | `ABILITY_RULES` |
//! | habilidade ativada e de mana | [`activated`] | (entra em `ABILITY_RULES`) |
//! | gatilho | [`trigger`] | `TRIGGER_RULES` |
//! | estática | [`static_ability`] | `STATIC_RULES` |
//! | substituição | [`replacement`] | `REPLACEMENT_RULES` |
//! | custo | [`cost`] | `COST_RULES` |
//! | palavra-chave | [`keyword`] | `KEYWORD_RULES` |
//! | frase de efeito | [`effect`] | `SENTENCE_RULES` |
//! | efeito com sujeito jogador | [`effect_player`] | `PLAYER_RULES` |
//! | efeito com objeto | [`effect_object`] | `OBJECT_RULES` |
//! | busca na biblioteca | [`search`] | `PLAYER_RULES` |
//! | marcador | [`counters`] | `OBJECT_RULES` |
//! | alvo, seletor e filtro | [`selector`] | `QUALIFIER_RULES` |
//! | quantidade | [`amount`] | (funções puras, sem tabela) |
//! | normalização do texto | [`text`] | — |
//! | coletor de alvos | [`targets`] | — |
//! | carta de mais de uma face | [`faces`] | (uma linha por layout) |
//!
//! Reconhecedor novo = uma função no arquivo da família + **uma linha** na
//! tabela de [`registry`]. A ordem da tabela é a ordem de tentativa, e ela é
//! parte do comportamento: quem reconhece primeiro decide qual motivo a carta
//! reporta quando nada compila, e o relatório de cobertura agrega por motivo.
mod ability;
mod activated;
mod adventure;
mod amount;
mod cost;
mod counters;
mod effect;
mod effect_object;
mod effect_player;
mod faces;
pub mod forge;
mod keyword;
mod registry;
mod replacement;
mod search;
mod selector;
mod static_ability;
mod targets;
mod text;
mod token_body;
mod transform;
mod trigger;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fidelidade;

use mtg_core::card::{Ability, CardDef, FaceSet, ManaAbility, ManaProduction};
use mtg_core::ids::CardDefId;
use mtg_core::ir::{Condition, Cost, Effect, TargetSpec};
use mtg_core::mana::{Color, ManaCost, ManaSymbol};
use mtg_core::types::TypeLine;

use crate::parse::{
    color_letters, parse_color_set, parse_mana_cost, parse_printed_number, parse_rarity,
    parse_type_line, Parsed, Unsupported,
};
use crate::scryfall::ScryfallCard;
use mtg_oracle::layouts::{self, LayoutVerdict};

use ability::parse_permanent_paragraph;
use effect::parse_effect_block;
pub use forge::Fontes;
use forge::MolduraScryfall;
use keyword::parse_keyword_line;
use targets::Targets;
use text::{paragraphs, sem_efeito_residual};

/// De onde veio o comportamento de uma carta jogável.
///
/// A ordem de consulta é fixa e é a regra do projeto: compilador, segunda
/// passada, e só então o Forge. Quem já compila nunca é consultado de novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FonteComportamento {
    Compilador,
    CompiladorSegunda,
    Forge,
}

impl FonteComportamento {
    /// Valor gravado em `cards.behavior_source`.
    pub fn rotulo(self) -> &'static str {
        match self {
            FonteComportamento::Compilador => "compilador",
            FonteComportamento::CompiladorSegunda => "compilador-2a",
            FonteComportamento::Forge => "forge",
        }
    }
}

/// Resultado da compilação de uma carta.
#[derive(Debug, Clone)]
pub struct Compiled {
    pub def: CardDef,
    /// `true` só quando todo o texto virou IR.
    pub playable: bool,
    /// O que impediu a carta de ser jogável. `None` quando `playable`.
    pub reason: Option<String>,
    /// Texto de oráculo normalizado que travou a compilação, quando o
    /// bloqueio foi textual. É o insumo do relatório de cobertura: agregado,
    /// diz qual construção compraria mais cartas jogáveis por hora de
    /// trabalho. `None` quando o bloqueio foi estrutural (layout, duas faces).
    pub pattern: Option<String>,
    /// Cores da identidade, em ordem WUBRG, para índice no banco.
    pub color_identity: String,
    pub colors: String,
    /// `true` quando o comportamento veio da segunda passada
    /// (`mtg_oracle::compile`) e não do compilador deste crate. Existe para
    /// que o relatório possa dizer quantas cartas cada compilador comprou, e
    /// para que a amostra de fidelidade saiba exatamente o que auditar.
    pub second_pass: bool,
    /// Quem deu o comportamento. Só significa algo quando `playable`.
    pub source: FonteComportamento,
    /// Por que o tradutor do Forge recusou, quando ele foi consultado e a
    /// carta continuou não jogável (`peça: motivo`).
    pub forge_recusa: Option<String>,
    /// Quando o comportamento veio do Forge: por que o COMPILADOR não
    /// compilou (motivo e trecho). O relatório de cobertura mede só o
    /// compilador, e sem isto a carta sumiria dele.
    pub compiler_reason: Option<String>,
    pub compiler_pattern: Option<String>,
    /// Faces alternativas, quando a carta física tem mais de uma. `def` é
    /// sempre a face 0; estas são as 1..n, na ordem impressa. `None` para
    /// carta de uma face — e também para carta reprovada, porque meia carta de
    /// duas faces é o mesmo erro silencioso que meia habilidade.
    pub faces: Option<FaceSet>,
    /// Custo impresso como veio do Scryfall, quando o léxico não conseguiu
    /// lê-lo. `def.mana_cost` fica vazio nesse caso, e o catálogo grava este
    /// texto no lugar dele. `None` quando o custo foi lido.
    pub custo_cru: Option<String>,
}

/// Escolhe a face que o compilador lê e diz se o layout tem representação fiel
/// no IR.
///
/// O problema de layout volta na frente de qualquer outro porque ele torna
/// irrelevante o que o texto diga: um `split` continuaria fora do jogo mesmo
/// com as duas metades compilando. `None` significa "siga com esta face".
fn layout_gate(card: &ScryfallCard) -> (Option<usize>, Option<Unsupported>) {
    let layout = card.layout.as_deref().unwrap_or("normal");
    let plan = layouts::plan_for(layout, card.face_count());
    let problem = match plan.verdict {
        LayoutVerdict::Blocked(why) => Some(Unsupported::new(why)),
        LayoutVerdict::Unknown => Some(Unsupported::new(format!("layout desconhecido '{layout}'"))),
        // Carta de uma face: não há outra face de que depender.
        LayoutVerdict::Compile if card.face_count() < 2 => None,
        // Mais de uma face, e só a frontal é lançável. Ela vale por si apenas
        // quando não fala da outra — nem por texto, nem por regra de tipo.
        LayoutVerdict::Compile => {
            let text = card.face_oracle_text(plan.face);
            let type_line = card.face_type_line(plan.face).unwrap_or("");
            layouts::references_other_face(text)
                .or_else(|| layouts::type_depends_on_other_face(type_line))
                .map(|mark| {
                    Unsupported::new(format!(
                        "layout '{layout}': a face frontal depende da outra ('{mark}')"
                    ))
                })
        }
    };
    (plan.face, problem)
}

pub fn compile_card(card: &ScryfallCard, id: u32) -> Compiled {
    compile_card_with(card, id, &Fontes::nenhuma())
}

/// Como [`compile_card`], podendo consultar outras fontes de comportamento
/// (o Forge) quando as duas passadas do compilador falham.
pub fn compile_card_with(card: &ScryfallCard, id: u32, fontes: &Fontes) -> Compiled {
    // Carta cujas faces todas viram `CardDef` não cabe numa definição só: quem
    // monta o conjunto é [`faces`], compilando cada face por este mesmo
    // caminho e devolvendo a carta física já com o `FaceSet` pronto.
    if layouts::compiles_every_face(card.layout.as_deref().unwrap_or("normal")) {
        if let Some(out) = faces::compile_every_face(card, id) {
            return out;
        }
    }
    // O nome da CARTA é a identidade no catálogo e a chave única da tabela, e
    // continua sendo o da raiz: "Delver of Secrets // Insectile Aberration".
    // O nome da FACE tem outro papel — é como o texto de oráculo fala de si, e
    // é ele que vira `~` na normalização. Trocar um pelo outro deixaria a
    // autorreferência sem casar em toda carta de duas faces.
    let name = card.name.clone().unwrap_or_default();
    let (face, layout_problem) = layout_gate(card);
    compile_face(card, id, face, name, layout_problem, fontes)
}

/// Compila UMA face como se fosse uma carta de uma face só.
///
/// O `name` entra de fora porque só quem chama sabe o que a definição
/// representa: a carta física ("Fire // Ice"), que é a chave do catálogo, ou
/// uma metade ("Fire"), que é o objeto que vai para a pilha.
fn compile_face(
    card: &ScryfallCard,
    id: u32,
    face: Option<usize>,
    name: String,
    layout_problem: Option<Unsupported>,
    fontes: &Fontes,
) -> Compiled {
    let mut problems: Vec<Unsupported> = Vec::new();

    let compiles_from_face = layout_problem.is_none();
    if let Some(what) = layout_problem {
        problems.push(what);
    }
    let face_name = card.face_name(face).to_string();

    let type_line = match card.face_type_line(face).map(parse_type_line) {
        Some(Ok(t)) => t,
        Some(Err(what)) => {
            problems.push(what);
            TypeLine::default()
        }
        None => {
            problems.push(Unsupported::new("sem linha de tipo"));
            TypeLine::default()
        }
    };

    // Custo que o léxico não lê fica FREE na IR (a carta sai não jogável pelo
    // problema registrado), mas o texto cru segue para o catálogo: gravar ""
    // e valor 0 mentia na busca e na tela sem deixar rastro.
    let mut custo_cru: Option<String> = None;
    let mana_cost = match card.face_mana_cost(face).map(parse_mana_cost) {
        Some(Ok(c)) => c,
        Some(Err(what)) => {
            custo_cru = card.face_mana_cost(face).map(str::to_string);
            problems.push(what);
            ManaCost::FREE
        }
        None => ManaCost::FREE,
    };

    let loyalty = printed(card.face_loyalty(face), &mut problems);

    // O texto que o compilador LÊ é sempre o da face escolhida. O texto que o
    // catálogo GUARDA é o da carta inteira quando o layout foi barrado: aí não
    // há IR nenhuma com que ser coerente, e mostrar meia carta na tela seria
    // esconder do jogador metade do que ele tem na mão.
    let read_text = card.face_oracle_text(face).to_string();
    let oracle_text = if compiles_from_face { read_text.clone() } else { all_faces_text(card) };
    let mut abilities = Vec::new();
    let mut spell_effect = None;
    let mut spell_targets = Vec::new();
    let mut second_pass = false;
    let mut source = FonteComportamento::Compilador;
    let mut forge_recusa: Option<String> = None;
    let mut compiler_block: Option<Unsupported> = None;

    // O lado da linha de P/T impresso em dígito é o único que o texto pode
    // tomar emprestado: "~'s power is equal to the number of Islands you
    // control" numa carta `*/3` só fecha porque o 3 está impresso.
    let printed_pt = amount::PrintedPt::read(card.face_power(face), card.face_toughness(face));

    match compile_text(&read_text, &face_name, &type_line, printed_pt) {
        Ok(out) => {
            abilities = out.abilities;
            spell_effect = out.spell_effect;
            spell_targets = out.spell_targets;
        }
        // Segunda passada: `mtg-oracle` é o outro compilador do repositório e
        // reconhece famílias de texto que este aqui não tem. Ele só entra
        // quando NADA MAIS reprovou a carta — layout, linha de tipo, custo e
        // P/T já foram julgados acima e continuam valendo. Assim a segunda
        // passada só pode transformar `Unsupported` em jogável, nunca o
        // contrário: nenhuma carta que já compilava muda de IR por causa dela.
        Err(what) => match oracle_second_pass(
            card,
            face,
            &face_name,
            &type_line,
            problems.is_empty(),
        ) {
            Some(out) => {
                abilities = out.abilities;
                spell_effect = out.spell_effect;
                spell_targets = out.spell_targets;
                second_pass = true;
                source = FonteComportamento::CompiladorSegunda;
            }
            // Terceira fonte: o Forge, com a MESMA condição de segurança. O
            // motivo que a carta reporta continua sendo o do compilador — é
            // ele que guia o trabalho no compilador; o do Forge vai à parte.
            None => match forge_pass(
                fontes,
                &MolduraScryfall {
                    nome_carta: card.name.as_deref().unwrap_or_default(),
                    nome_face: &face_name,
                    faces: card.face_count(),
                    custo: &mana_cost,
                    tipo: &type_line,
                    poder: card.face_power(face).and_then(|v| parse_printed_number(v).ok()),
                    resistencia: card.face_toughness(face).and_then(|v| parse_printed_number(v).ok()),
                    lealdade: loyalty,
                    cores: card.face_colors(face).map(|c| parse_color_set(c)).unwrap_or_default(),
                    oraculo: card.face_oracle_text(face),
                },
                problems.is_empty(),
            ) {
                Some(Ok(out)) => {
                    abilities = out.abilities;
                    spell_effect = out.spell_effect;
                    spell_targets = out.spell_targets;
                    source = FonteComportamento::Forge;
                    compiler_block = Some(what);
                }
                Some(Err(recusa)) => {
                    forge_recusa = Some(recusa.resumo());
                    problems.push(what);
                }
                None => problems.push(what),
            },
        },
    }

    // P/T só pode ser julgado DEPOIS do texto: quem dá valor ao `*` é a
    // habilidade característica (CR 208.2), e ela mora no texto. O julgamento
    // junto do resto da moldura reprovaria toda carta de `*` antes de ler a
    // linha que a define.
    let defined_by_text = abilities.iter().any(amount::defines_characteristic_pt);
    let power = printed_pt_side(card.face_power(face), defined_by_text, &mut problems);
    let toughness = printed_pt_side(card.face_toughness(face), defined_by_text, &mut problems);

    let colors = card.face_colors(face).map(|c| parse_color_set(c)).unwrap_or_default();
    let identity = card.color_identity.as_ref().map(|c| parse_color_set(c)).unwrap_or_default();
    // O indicador de cor só é necessário quando a cor impressa não sai do
    // custo — carta incolor de custo colorido não existe, mas Devoid sim.
    let color_override = if colors != mana_cost.colors() { Some(colors) } else { None };

    let def = CardDef {
        id: CardDefId(id),
        name,
        mana_cost,
        type_line,
        color_override,
        power,
        toughness,
        loyalty,
        abilities,
        spell_effect,
        spell_targets,
        oracle_text,
        flavor_text: None,
        rarity: parse_rarity(card.rarity.as_deref()),
        set_code: card.set.clone().unwrap_or_default(),
        collector_number: card.collector_number.clone().unwrap_or_default(),
        artist: card.face_artist(face).map(|s| s.to_string()),
        art_key: card.face_image(face, "normal").map(|s| s.to_string()),
    };

    let playable = problems.is_empty();
    // Motivo e padrão saem do MESMO problema — o primeiro. Se o que bloqueia
    // primeiro é estrutural (duas faces), o padrão textual não conta: mesmo
    // compilando o texto, a carta continuaria fora.
    let first = problems.into_iter().next();
    let (reason, pattern) = match first {
        Some(u) => (Some(u.reason), u.snippet),
        None => (None, None),
    };
    let (compiler_reason, compiler_pattern) = match compiler_block {
        Some(u) if playable => (Some(u.reason), u.snippet),
        _ => (None, None),
    };
    Compiled {
        def,
        playable,
        reason,
        pattern,
        color_identity: color_letters(identity),
        colors: color_letters(colors),
        second_pass: playable && second_pass,
        source,
        forge_recusa: if playable { None } else { forge_recusa },
        compiler_reason,
        compiler_pattern,
        faces: None,
        custo_cru,
    }
}

/// Consulta o Forge. `None` quando ele não é consultado: sem índice, ou carta
/// já barrada por outro problema (a mesma condição `clean` da segunda passada).
fn forge_pass(
    fontes: &Fontes,
    moldura: &MolduraScryfall,
    clean: bool,
) -> Option<Result<forge::SaidaForge, mtg_forge_ir::Recusa>> {
    let indice = fontes.forge?;
    if !clean {
        return None;
    }
    Some(forge::terceira_passada(indice, moldura, forge::Modo::Sync(fontes.barreiras)))
}

/// Segunda passada de compilação de texto, delegada a `mtg_oracle::compile`.
///
/// Os dois compiladores nasceram separados e cobrem famílias de texto
/// diferentes; medido sobre o bulk inteiro, o de `mtg-oracle` aceita cartas que
/// este não aceita. Em vez de duplicar o vocabulário, a carta que este
/// compilador reprovou **por texto** é reoferecida àquele.
///
/// `clean` é a condição de segurança: só há delegação quando nenhum outro
/// problema foi registrado. Carta barrada por layout, por linha de tipo, por
/// custo ou por P/T variável continua barrada, mesmo que o texto da face
/// compile — senão "Fire // Ice" entraria no jogo como metade de si mesma.
///
/// O `CardDef` devolvido por `mtg-oracle` é usado **apenas** pelos três campos
/// de comportamento. Nome, cores, arte e identidade continuam vindo daqui, que
/// é quem enxerga a carta multiface inteira.
fn oracle_second_pass(
    card: &ScryfallCard,
    face: Option<usize>,
    face_name: &str,
    importer_type_line: &TypeLine,
    clean: bool,
) -> Option<CompiledText> {
    if !clean {
        return None;
    }
    let oracle_card = mtg_oracle::OracleCard {
        name: face_name.to_string(),
        mana_cost: card.face_mana_cost(face).unwrap_or_default().to_string(),
        type_line: card.face_type_line(face).unwrap_or_default().to_string(),
        oracle_text: card.face_oracle_text(face).to_string(),
        power: card.face_power(face).map(str::to_string),
        toughness: card.face_toughness(face).map(str::to_string),
        loyalty: card.face_loyalty(face).map(str::to_string),
        rarity: card.rarity.clone().unwrap_or_default(),
        set_code: card.set.clone().unwrap_or_default(),
        collector_number: card.collector_number.clone().unwrap_or_default(),
        artist: card.face_artist(face).map(str::to_string),
        flavor_text: None,
        art_key: None,
        layout: card.layout.clone().unwrap_or_default(),
    };
    let def = mtg_oracle::compile(&oracle_card).card()?.clone();
    // Os dois compiladores leem a linha de tipo por conta propria, e e ela que
    // decide se o texto vira efeito de magica ou habilidade de permanente.
    // Discordando, o comportamento importado ficaria pendurado no tipo errado
    // — feitico virando criatura muda. Divergiu, nao entra.
    if def.type_line != *importer_type_line {
        return None;
    }
    Some(CompiledText {
        abilities: def.abilities,
        spell_effect: def.spell_effect,
        spell_targets: def.spell_targets,
    })
}

/// Texto de oráculo da carta INTEIRA, para o catálogo de uma carta cujo layout
/// foi barrado.
///
/// Sem isto "Fire // Ice" aparecia na tela só como "Fire deals 2 damage divided
/// as you choose": o jogador via metade da carta sem ter como saber que faltava
/// a outra. Cada face entra com nome e custo, na ordem em que o Scryfall
/// entrega, separadas pelo mesmo `//` impresso na carta.
///
/// Carta de uma face cai no texto da raiz — não há nada a juntar.
fn all_faces_text(card: &ScryfallCard) -> String {
    if card.face_count() < 2 {
        return card.face_oracle_text(None).to_string();
    }
    let mut out = String::new();
    for i in 0..card.face_count() {
        if i > 0 {
            out.push_str("\n//\n");
        }
        let head = match card.face_mana_cost(Some(i)).filter(|c| !c.is_empty()) {
            Some(cost) => format!("{} {cost}", card.face_name(Some(i))),
            None => card.face_name(Some(i)).to_string(),
        };
        out.push_str(head.trim());
        if let Some(t) = card.face_type_line(Some(i)).filter(|t| !t.is_empty()) {
            out.push('\n');
            out.push_str(t);
        }
        let body = card.face_oracle_text(Some(i));
        if !body.is_empty() {
            out.push('\n');
            out.push_str(body);
        }
    }
    out
}

/// Um lado da linha de P/T.
///
/// O `*` vira zero, e não outro número, porque a camada 7a sobrescreve os dois
/// lados antes de qualquer leitura: o valor guardado aqui nunca é consultado.
/// Sem a habilidade que o define, o `*` continua reprovando — uma criatura 0/0
/// entraria no campo e morreria na primeira checagem de estado, que é
/// exatamente o tipo de erro que compila e joga errado.
fn printed_pt_side(
    text: Option<&str>,
    defined_by_text: bool,
    problems: &mut Vec<Unsupported>,
) -> Option<i32> {
    match text {
        Some(t) if defined_by_text && amount::is_variable_pt(t) => Some(0),
        _ => printed(text, problems),
    }
}

fn printed(text: Option<&str>, problems: &mut Vec<Unsupported>) -> Option<i32> {
    match text {
        None => None,
        Some(t) => match parse_printed_number(t) {
            Ok(n) => Some(n),
            Err(what) => {
                problems.push(what);
                None
            }
        },
    }
}

// ---------------------------------------------------------------------------
// Compilação do texto inteiro
// ---------------------------------------------------------------------------

struct CompiledText {
    abilities: Vec<Ability>,
    spell_effect: Option<Effect>,
    spell_targets: Vec<TargetSpec>,
}

fn compile_text(
    text: &str,
    name: &str,
    type_line: &TypeLine,
    printed_pt: amount::PrintedPt,
) -> Parsed<CompiledText> {
    let is_spell = type_line.types.iter().all(|t| t.is_spell_only()) && !type_line.types.is_empty();
    let mut abilities = intrinsic_abilities(type_line);
    let mut spell_effects: Vec<Effect> = Vec::new();
    let mut spell_targets = Targets::default();

    let pars = merge_mode_bullets(paragraphs(text, name));
    let mut i = 0usize;
    while i < pars.len() {
        let par = &pars[i];
        let lower = par.to_lowercase();
        i += 1;
        // Texto cujo efeito já está em outro campo do `CardDef`. Reconhecido de
        // propósito e sem gerar habilidade: produzir uma seria duplicar a regra
        // em dois lugares e deixar os dois livres para divergir.
        if sem_efeito_residual(&lower) {
            continue;
        }
        if let Some(kws) = parse_keyword_line(&lower) {
            abilities.extend(kws.into_iter().map(Ability::Keyword));
            continue;
        }
        // Custo adicional e P/T característico não são efeito de nenhum dos
        // dois lados: o primeiro é parcela do custo de lançamento (CR 601.2f) e
        // o segundo é característica (CR 208.2). Os dois aparecem tanto em
        // mágica quanto em permanente, e por isso vêm antes do desvio por tipo.
        if let Some(extra) = cost::additional_cast_cost(&lower, par)? {
            abilities.push(extra);
            continue;
        }
        if let Some(cda) = amount::characteristic_pt(&lower, par, printed_pt)? {
            abilities.push(cda);
            continue;
        }
        if is_spell {
            spell_effects.push(parse_effect_block(&lower, &mut spell_targets)?);
        } else {
            abilities.extend(parse_permanent_paragraph(&lower, par)?);
        }
    }

    // Um `ModalTargeted` por habilidade é o limite do acordo entre `cast`,
    // `stack` e `resolve`: o item de pilha guarda UMA lista de alvos, e o
    // segundo modal disputaria com o primeiro as mesmas posições da cauda.
    if spell_effects.iter().filter(|e| e.modal_targeted().is_some()).count() > 1 {
        return Err(Unsupported::new("dois modais com alvo na mesma mágica"));
    }
    if abilities.iter().any(ability_has_modal_targeted) {
        return Err(Unsupported::new("modal com alvo por modo em habilidade"));
    }

    let spell_effect = match spell_effects.len() {
        0 => None,
        1 => spell_effects.pop(),
        _ => Some(Effect::Sequence(spell_effects)),
    };
    if is_spell && spell_effect.is_none() {
        return Err(Unsupported::new("mágica sem efeito reconhecido"));
    }
    Ok(CompiledText { abilities, spell_effect, spell_targets: spell_targets.specs })
}

/// Cola as linhas de bala no parágrafo do cabeçalho, preservando o `•`.
///
/// O oráculo escreve o modal em várias linhas, mas ele é **uma** frase de
/// efeito, e o cabeçalho nem sempre é o parágrafo inteiro: em "quando ~ entra
/// no campo, escolha um —" o modal é o corpo de um gatilho. Juntar antes de
/// reconhecer deixa o gatilho e a habilidade ativada receberem o bloco modal
/// inteiro pelo caminho normal, sem que nenhuma família precise saber que a
/// carta tinha quebras de linha.
fn merge_mode_bullets(pars: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(pars.len());
    for par in pars {
        let is_bullet = par.starts_with(effect::MODE_BULLET);
        match out.last_mut() {
            Some(previous) if is_bullet => {
                previous.push(' ');
                previous.push_str(&par);
            }
            _ => out.push(par),
        }
    }
    out
}

/// `ModalTargeted` só resolve certo em `spell_effect`.
///
/// `Action::ActivateAbility` não carrega modo, então a habilidade chegaria à
/// resolução com a lista de modos vazia e leria os alvos escolhidos para um
/// modo dentro de outro. Enquanto o modo não for campo da ação, modal com alvo
/// em habilidade fica de fora — errar o alvo em silêncio é pior que a carta
/// faltar.
fn ability_has_modal_targeted(ability: &Ability) -> bool {
    match ability {
        Ability::Activated(a) => a.effect.modal_targeted().is_some(),
        Ability::Triggered(a) => a.effect.modal_targeted().is_some(),
        Ability::Replacement(a) => a.replacement.modal_targeted().is_some(),
        _ => false,
    }
}

/// Habilidade que não está escrita na carta porque as regras a dão de graça:
/// terreno básico produz o mana do seu subtipo (CR 305.6).
pub(crate) fn intrinsic_abilities(type_line: &TypeLine) -> Vec<Ability> {
    // CR 305.6 amarra a habilidade ao SUBTIPO, não ao supertipo Basic: Dryad
    // Arbor e os duais originais também viram mana sem ter texto impresso.
    if !type_line.is_land() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for subtype in &type_line.subtypes {
        let symbol = match subtype.as_str() {
            "Plains" => ManaSymbol::Colored(Color::White),
            "Island" => ManaSymbol::Colored(Color::Blue),
            "Swamp" => ManaSymbol::Colored(Color::Black),
            "Mountain" => ManaSymbol::Colored(Color::Red),
            "Forest" => ManaSymbol::Colored(Color::Green),
            "Wastes" => ManaSymbol::Colorless,
            _ => continue,
        };
        out.push(Ability::Mana(ManaAbility {
            cost: Cost::Tap,
            production: ManaProduction::Fixed(vec![symbol]),
            restriction: Condition::Always,
            rider: None,
            uses_per_turn: None,
            text: format!("{{T}}: Add mana of {subtype}"),
        }));
    }
    out
}

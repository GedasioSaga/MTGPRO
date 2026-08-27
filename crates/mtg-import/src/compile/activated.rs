//! Família **habilidade ativada**, incluindo a de mana.
//!
//! As duas nascem da mesma forma textual — "custo: efeito" — e por isso moram
//! juntas. O que as separa é o efeito: "add ..." é habilidade de mana, que não
//! usa a pilha, e tudo o mais é ativada comum. Em `ABILITY_RULES` a de mana vem
//! antes, senão "{T}: Add {G}" viraria ativada comum e o motor exigiria
//! prioridade para produzir mana.
//!
//! # A cauda de restrição é parte da habilidade (21/08/2026)
//!
//! O oráculo escreve o teto de ativações e a janela na MESMA linha, depois do
//! efeito: "Activate only once each turn", "Activate only during your turn".
//! Até esta data só `". activate only as a sorcery"` era lido e qualquer outra
//! cauda derrubava o parágrafo inteiro — 104 ocorrências de "only once each
//! turn", 40 de "only during your turn" e 8 de "no more than N each turn"
//! ficavam de fora, medidas no catálogo de 33.518 cartas.
//!
//! Nada disso é IR nova: `ActivatedAbility::uses_per_turn` e
//! `ActivatedAbility::restriction` já existiam e `engine/cast.rs`
//! (`activation_legal`) já lê os dois — o teto contra `ObjectState::ability_uses`
//! e a condição por `query::eval_condition`. Era encanamento desligado.
//!
//! Cauda que este módulo **não** sabe traduzir derruba o parágrafo, e é o
//! comportamento certo: habilidade sem a restrição joga errado e passa em toda
//! cobertura, como `compile/ability.rs` já documenta.
//!
//! ## Dependência aberta do motor: `ability_uses` não zera por turno
//!
//! `uses_per_turn` é lido em `engine/cast.rs::activation_legal` contra
//! `ObjectState::ability_uses`, e esse mapa só é limpo em
//! `ObjectState::reset_for_zone_change` (CR 400.7). Não há reset no fim do
//! turno — conferido em 21/08/2026 nas três únicas leituras do campo no crate.
//!
//! Consequência: enquanto o motor não zerar o mapa na limpeza, "once each turn"
//! se comporta como "uma vez enquanto estiver no campo". É restrição a MAIS,
//! nunca a menos, então nenhuma carta joga algo ilegal — mas 44 habilidades
//! ficam mais fracas do que a carta impressa. O conserto é do lado do motor e
//! está reportado; nada aqui muda quando ele chegar.

use mtg_core::card::{Ability, ActivatedAbility, ManaAbility, ManaProduction};
use mtg_core::ir::{ColorPool, Condition, Effect, TimingRestriction};

use crate::parse::{parse_mana_cost, parse_word_number, Parsed, Unsupported};

use super::amount::parse_amount;
use super::cost::parse_cost;
use super::effect::parse_effect_block;
use super::targets::Targets;

pub(super) fn parse_mana_ability(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((cost_part, effect_part)) = split_activation(lower) else {
        return Ok(Vec::new());
    };
    let Some((body, riders)) = split_riders(effect_part) else {
        return Ok(Vec::new());
    };
    // Janela de feitiço não cabe em habilidade de mana: ela não usa a pilha e
    // não há passo de prioridade para checar a janela contra. O teto por turno
    // cabe — `ManaAbility::uses_per_turn` é conferido em `collect_sources`
    // contra o mesmo `ObjectState::ability_uses` da habilidade ativada.
    if riders.timing.is_some() {
        return Ok(Vec::new());
    }
    let Some((clausula_de_mana, carona)) = split_carona(body) else {
        return Ok(Vec::new());
    };
    let Some(rest) = clausula_de_mana.strip_prefix("add ") else {
        return Ok(Vec::new());
    };
    let cost = match parse_cost(cost_part) {
        Ok(c) => c,
        Err(_) => return Ok(Vec::new()),
    };
    let production = match parse_mana_production(rest) {
        Some(p) => p,
        None => return Ok(Vec::new()),
    };
    let rider = match carona {
        None => None,
        Some(texto) => match compila_carona(texto) {
            Some(efeito) => Some(efeito),
            // Recusar aqui e não devolver `Err` é o que preserva Deathrite
            // Shaman: com alvo na carona a habilidade NÃO é de mana (CR
            // 605.1a), e quem sabe disso é `parse_activated`, logo adiante na
            // lista de regras. Carona que não compila cai lá também, e lá vira
            // a reprova explícita — a carta nunca entra pela metade.
            None => return Ok(Vec::new()),
        },
    };
    Ok(vec![Ability::Mana(ManaAbility {
        cost,
        production,
        restriction: riders.restriction(),
        rider,
        uses_per_turn: riders.uses_per_turn,
        text: original.to_string(),
    })])
}

/// Separa a cláusula que produz mana da cláusula-carona (CR 605.1a).
///
/// A carona é sempre o que vem **depois** da primeira frase: o oráculo escreve
/// "Add {C}{C}. This land deals 2 damage to you", nunca o contrário. Frase de
/// mana em segundo lugar ("Exile target land card from a graveyard. Add one
/// mana of any color") é habilidade ativada de verdade, e sai daqui recusada
/// para que `parse_activated` a pegue.
fn split_carona(body: &str) -> Option<(&str, Option<&str>)> {
    let Some(fim) = body.find(". ") else {
        return Some((body, None));
    };
    let carona = body[fim + 2..].trim().trim_end_matches('.').trim();
    if carona.is_empty() {
        return None;
    }
    Some((body[..fim].trim(), Some(carona)))
}

/// A carona vira `Effect` pelo mesmo caminho de qualquer outro efeito.
///
/// `None` quando ela não compila **ou** quando pede alvo. Alvo é o caso
/// decisivo: CR 605.1a exclui de "habilidade de mana" toda habilidade que tem
/// alvo, então uma carona com alvo prova que a habilidade inteira é ativada
/// comum e precisa ir para o outro caminho, com pilha e prioridade.
fn compila_carona(texto: &str) -> Option<Effect> {
    let mut targets = Targets::default();
    let efeito = parse_effect_block(texto, &mut targets).ok()?;
    if !targets.specs.is_empty() {
        return None;
    }
    Some(efeito)
}

/// A identidade de cor do comandante (CR 903.5d) limita **todas** as cartas do
/// baralho, então mana fora dela não pagaria custo nenhum e a cauda é redundante
/// com a construção do deck: produzir cor livre dá o mesmo jogo.
///
/// A outra cauda comum — "que um terreno de um oponente poderia produzir" —
/// fica de fora de propósito: ela depende do tabuleiro alheio, e cor livre é
/// estritamente mais permissiva que a carta impressa.
const CAUDA_REDUNDANTE: &str = " in your commander's color identity";

fn parse_mana_production(rest: &str) -> Option<ManaProduction> {
    let rest = rest.trim();
    let rest = rest.strip_suffix(CAUDA_REDUNDANTE).unwrap_or(rest).trim();
    if rest == "one mana of any color" {
        return Some(ManaProduction::AnyColor(1));
    }
    // "N mana of any one color" é N de UMA cor só, escolhida na hora — que é
    // exatamente o que `ManaProduction::AnyColor(n)` produz em
    // `engine/cast.rs::produced_mana`. "two mana of any color" entra aqui pela
    // mesma porta porque o oráculo antigo escrevia assim o mesmo efeito.
    for sufixo in [" mana of any one color", " mana of any color"] {
        let Some(head) = rest.strip_suffix(sufixo) else { continue };
        let Some(n) = parse_word_number(head).and_then(|n| u8::try_from(n).ok()) else { continue };
        if n >= 2 {
            return Some(ManaProduction::AnyColor(n));
        }
    }
    if let Some(dynamic) = parse_producao_dinamica(rest) {
        return Some(dynamic);
    }
    if let Some(one_of) = parse_producao_alternativa(rest) {
        return Some(one_of);
    }
    let cost = parse_mana_cost(rest).ok()?;
    if cost.symbols.is_empty() {
        return None;
    }
    Some(ManaProduction::Fixed(cost.symbols))
}

/// "{B} for each Swamp you control", "{G} for each Elf on the battlefield".
///
/// `ManaProduction::Dynamic` já existia e `produced_mana` já resolve a
/// quantidade por `query::eval_value` — faltava alguém emiti-la. A contagem
/// passa por `amount::parse_amount` de propósito: é o mesmo caminho que
/// "draw a card for each ..." usa, e duas cópias divergiriam.
fn parse_producao_dinamica(rest: &str) -> Option<ManaProduction> {
    let (simbolo, conjunto) = rest.split_once(" for each ")?;
    let cost = parse_mana_cost(simbolo).ok()?;
    // `Dynamic` é um símbolo vezes uma quantidade: dois símbolos não cabem, e
    // devolver só o primeiro produziria menos mana do que a carta impressa.
    let [symbol] = cost.symbols[..] else { return None };
    let amount = parse_amount(&format!("the number of {conjunto}")).ok()?;
    Some(ManaProduction::Dynamic { symbol, amount })
}

/// "{B} or {R}", "{G}, {W}, or {U}" — uma cor entre as listadas.
///
/// A lista vem com vírgula E com "or", e a serial comma faz as duas aparecerem
/// juntas no último item. Normalizar antes de cortar é o que faz "{G}, {W}, or
/// {U}" render três opções em vez de duas; até 21/08/2026 só o " or " era
/// cortado e a lista de três caía inteira.
fn parse_producao_alternativa(rest: &str) -> Option<ManaProduction> {
    let normalizado = rest.replace(", or ", "|").replace(", ", "|").replace(" or ", "|");
    let partes: Vec<&str> = normalizado.split('|').collect();
    if partes.len() < 2 {
        return None;
    }
    let mut symbols = Vec::new();
    for part in partes {
        let cost = parse_mana_cost(part.trim()).ok()?;
        // `OneOf` escolhe UM símbolo. Opção de dois símbolos ({W}{W} das
        // filterlands) não cabe, e ficar com o primeiro daria metade do mana.
        if cost.symbols.len() != 1 {
            return None;
        }
        symbols.extend(cost.symbols);
    }
    Some(ManaProduction::OneOf(symbols))
}

/// Separa "custo: efeito" quando o texto realmente é uma ativação. O dois
/// pontos só conta quando vem antes da primeira frase.
fn split_activation(lower: &str) -> Option<(&str, &str)> {
    let colon = lower.find(": ")?;
    let sentence_end = lower.find(". ").unwrap_or(lower.len());
    if colon > sentence_end {
        return None;
    }
    Some((lower[..colon].trim(), lower[colon + 2..].trim()))
}

// ---------------------------------------------------------------------------
// Cauda de restrição
// ---------------------------------------------------------------------------

/// O que as frases "Activate only ..." dizem, já traduzido para os campos que
/// `ActivatedAbility` tem.
#[derive(Default)]
struct Riders {
    timing: Option<TimingRestriction>,
    conditions: Vec<Condition>,
    uses_per_turn: Option<u8>,
}

impl Riders {
    /// Restrições somadas viram `And`: `engine/query.rs` avalia a lista inteira
    /// e a habilidade só é legal quando todas valem. Carimbar só a primeira
    /// imprimiria outra carta.
    fn restriction(&self) -> Condition {
        match self.conditions.len() {
            0 => Condition::Always,
            1 => self.conditions[0].clone(),
            _ => Condition::And(self.conditions.clone()),
        }
    }
}

/// Corta a cauda de restrição do corpo do efeito.
///
/// `None` quer dizer "há cauda `Activate ...` e este módulo não sabe traduzi-la"
/// — o parágrafo inteiro cai. Devolver o corpo sem a cauda daria a habilidade
/// sem o teto de ativações, e nenhum teste de cobertura pegaria isso.
fn split_riders(effect_part: &str) -> Option<(&str, Riders)> {
    let Some(cut) = inicio_da_cauda(effect_part) else {
        return Some((effect_part, Riders::default()));
    };
    let body = effect_part[..cut].trim().trim_end_matches('.').trim();
    // Cauda sem corpo é o parágrafo solto "Activate only once each turn", que
    // não é habilidade nenhuma sozinha.
    if body.is_empty() {
        return None;
    }
    let mut riders = Riders::default();
    for sentence in effect_part[cut..].split(". ") {
        if !parse_rider(sentence.trim().trim_end_matches('.').trim(), &mut riders) {
            return None;
        }
    }
    Some((body, riders))
}

/// Índice da primeira frase da cauda. A cauda é sempre uma frase inteira, então
/// o corte é no ponto final — e só nele: "activate" no meio de uma frase
/// ("spend this mana only to activate abilities") não abre cauda.
fn inicio_da_cauda(text: &str) -> Option<usize> {
    if text.starts_with("activate ") {
        return Some(0);
    }
    text.find(". activate ").map(|i| i + 2)
}

/// Uma frase "Activate ...". `false` derruba o parágrafo.
fn parse_rider(sentence: &str, riders: &mut Riders) -> bool {
    let Some(rest) = sentence.strip_prefix("activate ") else {
        return false;
    };
    // "no more than twice each turn" e "only twice each turn" dizem o mesmo
    // teto; as duas formas aparecem no oráculo e só a redação muda.
    let Some(rest) = rest.strip_prefix("only ").or_else(|| rest.strip_prefix("no more than "))
    else {
        return false;
    };
    // A conjunção do oráculo é sempre " and only " ("only as a sorcery and only
    // once each turn"). Cortar por " and " solto quebraria a cláusula de
    // condição, que tem "and" dentro dela.
    rest.split(" and only ").all(|clause| aplica_clausula(clause.trim(), riders))
}

fn aplica_clausula(clause: &str, riders: &mut Riders) -> bool {
    if clause == "as a sorcery" {
        // Duas janelas na mesma habilidade seria texto contraditório; se
        // aparecer, é sinal de corte errado.
        if riders.timing.is_some() {
            return false;
        }
        riders.timing = Some(TimingRestriction::Sorcery);
        return true;
    }
    if clause == "during your turn" {
        riders.conditions.push(Condition::IsYourTurn);
        return true;
    }
    // "activate only if there are seven or more cards in your graveyard".
    //
    // Nada de novo: a mesma frase já é lida em `static_ability::parse_condition`
    // para "as long as ...", e `engine/cast.rs::activation_legal` já avalia
    // `ActivatedAbility::restriction` por `query::eval_condition`. Faltava só
    // ligar as duas pontas — condição que este parser não reconhece continua
    // derrubando o parágrafo, porque ativar sem ela é ativar o que a carta
    // proíbe.
    if let Some(rest) = clause.strip_prefix("if ") {
        let Some((condition, _)) = super::static_ability::parse_condition(rest) else {
            return false;
        };
        riders.conditions.push(condition);
        return true;
    }
    if let Some(n) = teto_por_turno(clause) {
        if riders.uses_per_turn.is_some() {
            return false;
        }
        riders.uses_per_turn = Some(n);
        return true;
    }
    false
}

/// "once each turn" -> 1, "twice each turn" -> 2, "three times each turn" -> 3.
///
/// "activate only once" (sem "each turn") fica de fora de propósito: é uma vez
/// por PARTIDA, e `uses_per_turn` conta por turno.
fn teto_por_turno(clause: &str) -> Option<u8> {
    let head = clause.strip_suffix(" each turn")?;
    let n = match head {
        "once" => 1,
        "twice" => 2,
        _ => parse_word_number(head.strip_suffix(" times")?)?,
    };
    u8::try_from(n).ok().filter(|n| *n > 0)
}

// ---------------------------------------------------------------------------
// Ativada comum
// ---------------------------------------------------------------------------

pub(super) fn parse_activated(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((cost_part, effect_part)) = split_activation(lower) else {
        return Ok(Vec::new());
    };
    let Some((body, riders)) = split_riders(effect_part) else {
        return Ok(Vec::new());
    };
    let cost = match parse_cost(cost_part) {
        Ok(c) => c,
        Err(_) => return Ok(Vec::new()),
    };
    let mut targets = Targets::default();
    let effect = parse_effect_block(body, &mut targets)?;
    // CR 605.1a — habilidade que pode produzir mana, não usa a pilha e não tem
    // alvo É habilidade de mana, cláusula-carona ou não. Compilá-la como
    // ativada comum muda a regra em partida: ela passaria a poder ser
    // respondida e, pior, `engine/cast.rs::collect_sources` não a enxerga, de
    // modo que o bot não sabe virar a carta para pagar mana.
    //
    // Desde 21/08/2026 `ManaAbility::rider` guarda a carona e
    // `activate_mana_ability` a executa, então o caminho normal destas cartas é
    // `parse_mana_ability`, acima na lista de regras. Chegar aqui significa que
    // a carona não compilou — e aí a reprova é a resposta certa: a carta sem a
    // carona jogaria de graça o que a impressa cobra.
    //
    // Exceção (24/08/2026): quando `effect` saiu como `AddManaRestricted` de
    // cardápio (`ColorPool::CouldProduce`/`ColorsOf` — ver
    // `effect_player::restricted_pool_mana`), não é carona que falhou é
    // `ManaProduction` que não tem onde guardar a restrição (Fellwar Stone,
    // Exotic Orchard, Mox Amber e afins; a variante que falta é item de peso
    // 22 do plano desta rodada, fora deste escopo). Reprovar aqui jogaria a
    // carta inteira fora; deixá-la virar ativada comum é regra pior — usa a
    // pilha, pode ser respondida, `engine/cast.rs::collect_sources` não a
    // soma como fonte para pagar custo — mas ainda produz o mana certo quando
    // o jogador ativa, o que é melhor que a carta não fazer nada.
    let e_cardapio_de_mana = matches!(
        &effect,
        Effect::AddManaRestricted { pool: ColorPool::CouldProduce(_) | ColorPool::ColorsOf(_), .. }
    );
    if targets.specs.is_empty() && produz_mana(body) && !e_cardapio_de_mana {
        return Err(Unsupported::new(
            "habilidade de mana com cláusula-carona (CR 605.1a)".to_string(),
        ));
    }
    Ok(vec![Ability::Activated(ActivatedAbility {
        cost,
        targets: targets.specs,
        effect,
        timing: riders.timing.unwrap_or(TimingRestriction::Instant),
        restriction: riders.restriction(),
        uses_per_turn: riders.uses_per_turn,
        loyalty_change: None,
        text: original.to_string(),
    })])
}

/// Alguma frase do corpo produz mana? Medido em 21/08/2026: no catálogo inteiro
/// há 6 frases que começam com "add " e não falam de mana, e nenhuma delas está
/// em habilidade ativada. O teste textual basta e não exige percorrer o `Effect`
/// variante por variante.
fn produz_mana(body: &str) -> bool {
    body.split(". ").any(|s| s.trim_start().starts_with("add "))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn mana(par: &str) -> Vec<Ability> {
        parse_mana_ability(&par.to_lowercase(), par).expect("não deveria reprovar")
    }

    fn ativada(par: &str) -> Vec<Ability> {
        parse_activated(&par.to_lowercase(), par).expect("não deveria reprovar")
    }

    fn so_ativada(par: &str) -> ActivatedAbility {
        match ativada(par).pop() {
            Some(Ability::Activated(a)) => a,
            other => panic!("esperava ativada, veio {other:?}"),
        }
    }

    #[test]
    fn teto_de_ativacao_por_turno_vira_uses_per_turn() {
        let a = so_ativada("{1}: ~ gets +1/+0 until end of turn. Activate only once each turn");
        assert_eq!(a.uses_per_turn, Some(1));
    }

    #[test]
    fn no_more_than_n_times_e_o_mesmo_teto() {
        let a = so_ativada(
            "{1}: ~ gets +1/+0 until end of turn. Activate no more than three times each turn",
        );
        assert_eq!(a.uses_per_turn, Some(3));
    }

    #[test]
    fn so_no_seu_turno_vira_condicao() {
        let a = so_ativada("{1}: ~ gets +1/+0 until end of turn. Activate only during your turn");
        assert_eq!(a.restriction, Condition::IsYourTurn);
    }

    #[test]
    fn janela_e_teto_na_mesma_cauda() {
        let a = so_ativada(
            "{1}: ~ gets +1/+0 until end of turn. Activate only as a sorcery and only once each turn",
        );
        assert_eq!(a.timing, TimingRestriction::Sorcery);
        assert_eq!(a.uses_per_turn, Some(1));
    }

    #[test]
    fn cauda_desconhecida_derruba_o_paragrafo() {
        // "activate only during your upkeep" não tem IR: o motor não sabe
        // restringir por passo. Aceitar o corpo sem a cauda daria uma carta que
        // ativa a qualquer momento.
        assert!(ativada("{1}: Draw a card. Activate only during your upkeep").is_empty());
    }

    #[test]
    fn lista_de_tres_cores_vira_one_of() {
        let Some(Ability::Mana(a)) = mana("{T}: Add {G}, {W}, or {U}").pop() else {
            panic!("esperava habilidade de mana");
        };
        let ManaProduction::OneOf(symbols) = a.production else {
            panic!("esperava OneOf, veio {:?}", a.production);
        };
        assert_eq!(symbols.len(), 3);
    }

    #[test]
    fn filterland_de_dois_simbolos_nao_vira_one_of() {
        // "{W}{W}" é uma opção de DOIS símbolos e `OneOf` escolhe um só.
        assert!(mana("{W/B}, {T}: Add {W}{W}, {W}{B}, or {B}{B}").is_empty());
    }

    #[test]
    fn tres_mana_de_uma_cor_vira_any_color() {
        let Some(Ability::Mana(a)) = mana("{T}: Add three mana of any one color").pop() else {
            panic!("esperava habilidade de mana");
        };
        assert_eq!(a.production, ManaProduction::AnyColor(3));
    }

    #[test]
    fn producao_por_contagem_vira_dynamic() {
        let Some(Ability::Mana(a)) = mana("{2}, {T}: Add {B} for each Swamp you control").pop()
        else {
            panic!("esperava habilidade de mana");
        };
        assert!(matches!(a.production, ManaProduction::Dynamic { .. }), "{:?}", a.production);
    }

    #[test]
    fn restricao_de_mana_so_no_seu_turno() {
        let Some(Ability::Mana(a)) = mana("{T}: Add {G}. Activate only during your turn").pop()
        else {
            panic!("esperava habilidade de mana");
        };
        assert_eq!(a.restriction, Condition::IsYourTurn);
    }

    /// Reescrito em 21/08/2026. A decisão antiga ("o teto por turno não cabe em
    /// habilidade de mana, a carta reprova") expirou junto com o IR: nesta data
    /// `ManaAbility` ganhou `uses_per_turn`, conferido em
    /// `engine/cast.rs::collect_sources` contra o mesmo `ability_uses` da
    /// habilidade ativada. O teto agora cabe, e a carta entra com ele.
    #[test]
    fn teto_por_turno_cabe_em_habilidade_de_mana() {
        let Some(Ability::Mana(a)) =
            mana("{1}: Add {B} or {R}. Activate no more than three times each turn").pop()
        else {
            panic!("esperava habilidade de mana");
        };
        assert_eq!(a.uses_per_turn, Some(3));
    }

    /// Reescrito em 21/08/2026 pelo mesmo motivo do teste acima: a carona deixou
    /// de ser motivo de reprova quando `ManaAbility::rider` passou a existir. O
    /// que o teste guarda continua sendo o de sempre — CR 605.1a, a habilidade
    /// NÃO pode virar ativada comum.
    #[test]
    fn mana_com_carona_continua_habilidade_de_mana() {
        // Ancient Tomb.
        let Some(Ability::Mana(a)) = mana("{T}: Add {C}{C}. ~ deals 2 damage to you").pop() else {
            panic!("esperava habilidade de mana");
        };
        assert!(a.rider.is_some(), "a carona precisa chegar ao IR");
    }

    #[test]
    fn carona_que_nao_compila_reprova_a_carta() {
        // Sem IR para a carona, aceitar o corpo daria uma fonte de mana que não
        // paga o preço impresso. `parse_mana_ability` recusa e
        // `parse_activated` transforma a recusa em reprova.
        let par = "{T}: Add {G}. Xilonagolias yourself into oblivion";
        assert!(mana(&par.to_lowercase()).is_empty());
        assert!(parse_activated(&par.to_lowercase(), par).is_err());
    }

    #[test]
    fn carona_de_dano_vira_dano_ao_controlador() {
        // Grand Coliseum / painland: a carona é dano ao próprio controlador, e
        // é ela que dá o preço da terra.
        let Some(Ability::Mana(a)) =
            mana("{T}: Add one mana of any color. ~ deals 1 damage to you").pop()
        else {
            panic!("esperava habilidade de mana");
        };
        assert!(
            matches!(a.rider, Some(Effect::DealDamageToPlayer { .. })),
            "veio {:?}",
            a.rider
        );
    }

    #[test]
    fn carona_com_alvo_nao_e_habilidade_de_mana() {
        // Deathrite Shaman ao contrário: mana primeiro, alvo depois. CR 605.1a
        // exclui quem tem alvo, então tem que sair pela porta da ativada comum.
        let par = "{T}: Add {B}. Target creature gets -1/-1 until end of turn";
        assert!(mana(&par.to_lowercase()).is_empty());
        let a = so_ativada(par);
        assert!(!a.targets.is_empty());
    }

    #[test]
    fn activate_only_if_vira_condicao() {
        // Barbarian Ring e o ciclo de Threshold: 13 cartas com esta frase.
        let a = so_ativada(
            "{1}: Draw a card. Activate only if there are seven or more cards in your graveyard",
        );
        assert_ne!(a.restriction, Condition::Always);
    }

    #[test]
    fn condicao_desconhecida_em_activate_only_if_derruba_o_paragrafo() {
        assert!(ativada("{1}: Draw a card. Activate only if the moon is full").is_empty());
    }

    #[test]
    fn mana_com_alvo_continua_ativada_comum() {
        // Deathrite Shaman: a habilidade TEM alvo, logo CR 605.1a não se aplica
        // e ela usa a pilha de verdade.
        let a = so_ativada("{T}: Exile target land card from a graveyard. Add one mana of any color");
        assert!(!a.targets.is_empty());
    }

    /// Fellwar Stone, carta real do catálogo (id 19066). Sem a exceção de
    /// 24/08/2026 este texto reprova em `parse_activated` com "habilidade de
    /// mana com cláusula-carona (CR 605.1a)" — `ColorPool` não tem onde entrar
    /// em `ManaProduction`. Com a exceção vira ativada comum com o `Effect`
    /// certo: pior regra (usa a pilha), mas produz o mana da carta.
    #[test]
    fn fellwar_stone_vira_ativada_com_cardapio_do_oponente() {
        let par = "{T}: Add one mana of any color that a land an opponent controls could produce";
        assert!(mana(&par.to_lowercase()).is_empty(), "não deveria virar habilidade de mana");
        let a = so_ativada(par);
        assert_eq!(
            a.effect,
            Effect::AddManaRestricted {
                count: mtg_core::ir::Value::Const(1),
                player: mtg_core::ir::PlayerRef::You,
                pool: ColorPool::CouldProduce(mtg_core::ir::Selector {
                    zone: mtg_core::ir::ZoneScope::Battlefield,
                    filter: mtg_core::ir::Filter::HasType(mtg_core::types::CardType::Land),
                    owner_scope: Some(mtg_core::ir::PlayerRef::Opponents),
                    max: None,
                }),
            }
        );
    }

    /// Mox Amber (id 15582): cardápio é `ColorsOf`, não `CouldProduce` — a cor
    /// vem da CARACTERÍSTICA do permanente, não do que ele produziria de mana.
    #[test]
    fn mox_amber_vira_ativada_com_cardapio_colorsof() {
        let par = "{T}: Add one mana of any color among legendary creatures and planeswalkers you control";
        let a = so_ativada(par);
        let Effect::AddManaRestricted { pool: ColorPool::ColorsOf(sel), .. } = a.effect else {
            panic!("esperava ColorsOf, veio {:?}", a.effect);
        };
        assert_eq!(sel.owner_scope, Some(mtg_core::ir::PlayerRef::You));
        assert_eq!(sel.zone, mtg_core::ir::ZoneScope::Battlefield);
    }

    /// Star Compass (id 23167): "a BASIC land you control" é recorte de
    /// SUPERTIPO, não só de dono — a rodada 9 já quebrou a cara nisso uma vez.
    #[test]
    fn star_compass_recorta_por_terreno_basico() {
        let par = "{T}: Add one mana of any color that a basic land you control could produce";
        let a = so_ativada(par);
        let Effect::AddManaRestricted { pool: ColorPool::CouldProduce(sel), .. } = a.effect else {
            panic!("esperava CouldProduce, veio {:?}", a.effect);
        };
        assert_eq!(
            sel.filter,
            mtg_core::ir::Filter::And(vec![
                mtg_core::ir::Filter::HasSupertype(mtg_core::types::Supertype::Basic),
                mtg_core::ir::Filter::HasType(mtg_core::types::CardType::Land),
            ])
        );
        assert_eq!(sel.owner_scope, Some(mtg_core::ir::PlayerRef::You));
    }

    /// The Grey Havens (id 20610): cardápio em CEMITÉRIO, não campo de
    /// batalha — a variante graveyard de `parse_pool_selector`.
    #[test]
    fn grey_havens_recorta_no_cemiterio() {
        let par = "{T}: Add one mana of any color among legendary creature cards in your graveyard";
        let a = so_ativada(par);
        let Effect::AddManaRestricted { pool: ColorPool::ColorsOf(sel), .. } = a.effect else {
            panic!("esperava ColorsOf, veio {:?}", a.effect);
        };
        assert_eq!(sel.zone, mtg_core::ir::ZoneScope::Graveyard);
        assert_eq!(sel.owner_scope, Some(mtg_core::ir::PlayerRef::You));
    }

    /// Benthic Explorers (id 36593): "that land could produce" é anáfora para
    /// o terreno ESPECÍFICO desvirado no custo, não um conjunto do tabuleiro.
    /// Continua sem compilar dos dois lados — mana ability (sem `ColorPool`) e
    /// ativada comum (`parse_pool_selector` recusa por falta de dono
    /// explícito, então a exceção de CR 605.1a nunca dispara e o custo com
    /// "untap" — que `parse_cost` também não entende — já derruba o
    /// parágrafo antes disso) — em vez de compilar como "qualquer terreno de
    /// qualquer lado da mesa", que daria cor a mais do que a carta produz.
    #[test]
    fn terreno_anaforico_continua_reprovando() {
        let par = "{T}, Untap a tapped land an opponent controls: Add one mana of any type that land could produce";
        assert!(mana(&par.to_lowercase()).is_empty());
        assert!(
            parse_activated(&par.to_lowercase(), par).unwrap_or_default().is_empty(),
            "forma anafórica não pode virar cardápio de tabuleiro"
        );
    }

    /// Squandered Resources (id 12458): custo de sacrifício DE VERDADE (ao
    /// contrário de Benthic Explorers, `parse_cost` entende "sacrifice a
    /// land"), então esta é quem prova a recusa dentro do próprio
    /// reconhecedor de cardápio — "the sacrificed land could produce" nem
    /// começa com "that ", e sem essa palavra `restricted_pool_mana` nunca
    /// chega a `parse_pool_selector`.
    #[test]
    fn terreno_sacrificado_tambem_nao_e_cardapio_de_tabuleiro() {
        let par = "Sacrifice a land: Add one mana of any type the sacrificed land could produce";
        assert!(mana(&par.to_lowercase()).is_empty());
        assert!(
            parse_activated(&par.to_lowercase(), par).unwrap_or_default().is_empty(),
            "'the sacrificed land' não é o mesmo sintagma de 'that ... could produce'"
        );
    }
}

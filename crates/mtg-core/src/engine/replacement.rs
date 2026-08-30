//! Efeitos de substituição (CR 614).
//!
//! Substituição não é gatilho. O gatilho observa um evento que **aconteceu** e
//! põe uma habilidade na pilha; a substituição observa um evento que *estaria*
//! prestes a acontecer, troca-o por outro, e o evento original nunca acontece
//! (CR 614.1). A diferença é observável dentro do jogo: um permanente que entra
//! virado nunca "virou", então nenhum gatilho de "sempre que virar" vê nada, e
//! um permanente que entra com marcadores nunca "recebeu" marcador algum.
//!
//! Por isso este módulo escreve `ObjectState` direto em vez de reusar os
//! ajudantes de `resolve` (`set_tapped`, `change_counters`): aqueles emitem
//! `GameEvent::Tapped` / `GameEvent::CountersAdded`, que é exatamente o evento
//! que CR 614 diz que não existe.
//!
//! ## Escopo
//!
//! O enum `ReplacementEvent` está **fechado**: todas as variantes chegam aqui
//! e nenhuma é descartada em silêncio (contagem desatualizada desde
//! `AsEntersChooseCreatureType`; hoje são nove, contando
//! `AsEntersChooseCounterOrHaste` — CR 702.153a, Riot). Quatro pontos de
//! entrada, um por evento observável, e nenhum deles é opcional:
//!
//!   - [`entering_battlefield`], chamada por `turn::move_object_inner`. Aquele
//!     é o único lugar do motor que escreve zona, então é o único lugar em que
//!     a entrada pode ser substituída sem deixar caminho de fora — resolução da
//!     pilha, jogar terreno, criação de ficha e retorno do cemitério passam
//!     todos por lá.
//!   - [`zone_change`], chamada pelo mesmo `turn::move_object_inner`, e pelo
//!     mesmo motivo. É onde `WouldDieReplace` reescreve o **destino** da
//!     mudança de zona antes de ela acontecer (CR 614.1c), e onde ela disputa o
//!     evento com CR 903.9 — ver a nota de ordem em [`choose_zone`].
//!   - [`damage_would_be_dealt`], chamada por `damage::deal`. Aquele é o único
//!     lugar do motor que marca dano, desde que combate e efeito foram
//!     unificados; ligar a substituição em qualquer outro ponto valeria só para
//!     metade do jogo.
//!   - [`would_draw`], chamada por `turn::draw_card`. Aquele é o único funil de
//!     compra do motor (passo de compra e `Effect::DrawCards` entram por lá).
//!
//! ## O que a variante descreve e o que `replacement` descreve
//!
//! Duas famílias, e a diferença decide se o evento original ainda acontece:
//!
//!   - `EntersTapped`, `EntersTappedUnless`, `EntersTappedUnlessPay`,
//!     `EntersWithCounters` e `WouldDieReplace` descrevem por completo *o que
//!     muda* no evento — virar, marcadores, destino. O evento modificado ainda
//!     acontece, e `replacement` é efeito **acompanhante**.
//!   - `DamageWouldBeDealt` e `IfWouldDraw` só dizem *qual* evento é afetado,
//!     nunca o que acontece com ele. Aí `replacement` é literalmente "em vez
//!     de": o evento original some e o efeito acontece no lugar dele
//!     (`Effect::Nothing` = nada acontece, que é "previna" e "não compre").
//!
//! ## Quem é candidato: depende do evento carregar `Selector`
//!
//! Os quatro eventos de entrada não carregam `Selector`, ao contrário
//! de `DamageWouldBeDealt(Selector)` e `WouldDieReplace(Selector)`. Sem seletor
//! o IR não tem como dizer *a quem* a substituição se aplica, e a única leitura
//! que não quebra o jogo é "a mim": varrer o campo e aplicar o `EntersTapped`
//! de qualquer permanente a todos os outros faria um único terreno-que-entra-
//! virado virar tudo o que entrasse depois dele. Então [`candidates`] olha só o
//! objeto que está entrando.
//!
//! Com seletor o problema não existe, e [`damage_candidates`],
//! [`death_candidates`] e [`draw_candidates`] varrem o campo inteiro como
//! `layers::collect_static_mods` faz: o IR diz de quem é o dano, a morte ou a
//! compra afetada, então "previna todo o dano que seria causado às criaturas
//! que você controla" é expressável e um efeito de terceiro funciona.
use std::collections::{BTreeMap, BTreeSet};

use super::damage::{Damage, DamageTarget};
use super::query::EvalCtx;
use super::{cast, commander, derived, query, resolve, turn, Game};
use crate::action::{Action, Request};
use crate::card::{Ability, ReplacementAbility, ReplacementEvent};
use crate::ids::{ObjectId, PlayerId};
use crate::ir::{Cost, Duration, Effect, Keyword, ObjRef};
use crate::state::Chosen;
use crate::types::CounterKind;
use crate::zone::{ZoneId, ZoneKind};

/// Teto de substituições aplicadas ao mesmo evento. CR 614.5 já garante
/// terminação (cada habilidade se aplica no máximo uma vez), então bater neste
/// teto significa bug no coletor, não carta exótica — e travar a partida é pior
/// que registrar e seguir.
const MAX_APPLICATIONS: u32 = 64;

/// Teto da cadeia de efeitos que uma substituição traz. Diferente de
/// `MAX_APPLICATIONS`, aqui não há regra que garanta terminação: CR 614.5 só
/// impede a **mesma** habilidade de se aplicar duas vezes ao **mesmo** evento,
/// e o efeito trazido gera um evento **novo** — a entrada que põe uma cópia de
/// si em jogo, o efeito que entra no lugar do dano e causa dano, a compra
/// substituída que compra. Sem teto isso é estouro da pilha nativa, e o motor
/// prefere parar a cadeia e registrar.
///
/// Um teto só para os quatro eventos: ver `Game::replacement_effect_depth`.
const MAX_REPLACEMENT_EFFECT_DEPTH: u32 = 8;

/// O evento "este permanente está entrando no campo de batalha", com o que as
/// substituições já mudaram nele.
///
/// CR 614.1c — o que a substituição modifica é o **evento**, não o permanente;
/// só depois de todas terem sido aplicadas é que o evento modificado acontece.
/// Modelar assim é o que permite reavaliar quais efeitos ainda se aplicam a
/// cada volta sem escrever estado pela metade no objeto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntersBattlefield {
    pub object: ObjectId,
    /// CR 614 — entra virado; o permanente nunca é "virado".
    pub tapped: bool,
    /// Marcadores com que entra, na ordem em que as substituições os puseram.
    pub counters: Vec<(CounterKind, i32)>,
    /// Efeitos que as substituições trouxeram além da modificação do evento,
    /// na ordem de aplicação. Ver [`run_entry_effects`].
    pub extra: Vec<ExtraEffect>,
    /// CR 614.12 — o que o controlador escolheu enquanto o permanente entrava.
    /// Fica no evento, e não escrito direto no objeto, pela mesma razão que
    /// `tapped` e `counters` ficam: o objeto é escrito uma vez só, por
    /// [`commit_entry`], depois que o laço de CR 616.1 terminou.
    pub chosen: Option<Chosen>,
}

/// Um `ReplacementAbility::replacement` diferente de `Effect::Nothing`, com o
/// contexto de quem o trouxe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraEffect {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub effect: Effect,
}

impl EntersBattlefield {
    /// `tapped` é a semente do evento, não uma substituição: "coloque-o no
    /// campo de batalha virado" é cláusula de quem move o objeto (CR 614.12 —
    /// o permanente nunca esteve desvirado), e por isso entra aqui em vez de
    /// disputar o laço de CR 616 com as habilidades da carta.
    fn new(object: ObjectId, tapped: bool) -> EntersBattlefield {
        EntersBattlefield {
            object,
            tapped,
            counters: Vec::new(),
            extra: Vec::new(),
            chosen: None,
        }
    }
    /// Nada foi substituído: a entrada é a entrada padrão.
    pub fn is_unmodified(&self) -> bool {
        !self.tapped
            && self.counters.is_empty()
            && self.extra.is_empty()
            && self.chosen.is_none()
    }
    /// Total de marcadores deste tipo com que o permanente entra.
    pub fn counters_of(&self, kind: &CounterKind) -> i32 {
        self.counters.iter().filter(|(k, _)| k == kind).map(|(_, n)| *n).sum()
    }
}

/// Uma habilidade de substituição candidata a se aplicar ao evento.
///
/// A identidade é `(fonte, índice da habilidade na carta)` — é ela que CR 614.5
/// usa para dizer "esta mesma habilidade não se aplica de novo". Duas
/// habilidades iguais impressas na mesma carta são habilidades **diferentes** e
/// cada uma se aplica uma vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applicable {
    pub source: ObjectId,
    pub index: u16,
}

/// Relê a habilidade eleita **na mesma lista de onde o índice veio**, junto do
/// controlador da fonte.
///
/// Consertado em 21/08/2026. `Applicable` carrega `(fonte, índice)`, e o índice
/// só significa alguma coisa em relação a uma lista: colher numa e resolver em
/// outra é indexar o vazio. Era o que acontecia — o coletor da entrada lia
/// `game.abilities_of` (que para a ficha é `token_spec.abilities`, CR 111.1) e
/// a aplicação relia `db.face(card, face).abilities`. Para a ficha sem carta
/// homônima a segunda lista nem existe, e o `let ... else { return }`
/// **descartava em silêncio** uma substituição já eleita; quando existia, uma
/// habilidade a mais na primeira lista deslocaria o índice para a errada.
///
/// A escolha foi fechar o funil em `abilities_of` em vez de passar a habilidade
/// por valor até o ponto de aplicação: `abilities_of` já é o funil declarado de
/// "o que este objeto sabe fazer" (ver `Game::abilities_of`), e todo coletor
/// deste módulo passou a usá-lo — então existe **uma** lista, e o índice sempre
/// vale. Passar a habilidade adiante consertaria o sintoma sem eliminar a
/// segunda lista, e deixaria o próximo coletor livre para reintroduzir o bug.
///
/// O clone é o preço de precisar de `&mut Game` para avaliar condição e valor
/// enquanto a habilidade é lida do próprio `Game`. É uma habilidade por
/// substituição aplicada, e `MAX_APPLICATIONS` limita a conta.
fn chosen_ability(game: &Game, chosen: Applicable) -> Option<(ReplacementAbility, PlayerId)> {
    let controller = game.state.object(chosen.source)?.controller;
    match game.abilities_of(chosen.source).get(chosen.index as usize) {
        Some(Ability::Replacement(ability)) => Some((ability.clone(), controller)),
        // CR 702.153a — Riot é palavra-chave, não `Ability::Replacement`
        // impressa; a tradução é a mesma porta que `derived::from_ability` abre
        // para Equipar/Ciclar e `derived::triggered_from_ability` para
        // Ward/Ímpeto/Exaltar/Aflição. Sem este braço, `candidates` (abaixo)
        // encontraria Riot mas a releitura aqui devolveria `None`, e a
        // substituição eleita não se aplicaria a nada — o mesmo apagão
        // silencioso que Ward tinha antes de 24/08/2026.
        Some(other) => derived::replacement_from_ability(other).map(|a| (a, controller)),
        None => None,
    }
}

// ---------------------------------------------------------------------------
// Entrada no campo de batalha
// ---------------------------------------------------------------------------

/// Aplica as substituições da entrada no campo e grava o resultado no objeto.
///
/// Chamada por `turn::move_object_inner` **depois** de `reset_for_zone_change`
/// (CR 400.7 desvira e limpa marcadores) e de o objeto entrar na lista da zona,
/// e **antes** de qualquer `GameEvent` ser emitido. A ordem é o núcleo da
/// regra: rodando antes do reset, o reset apagaria os marcadores; rodando
/// depois da emissão, um gatilho de entrada leria o permanente desvirado e sem
/// marcadores, estado que CR 614 diz nunca ter existido.
///
/// Devolve o evento já substituído: `move_object_inner` o guarda até o fim da
/// mudança de zona para rodar os efeitos acompanhantes ([`run_entry_effects`]).
pub fn entering_battlefield(
    game: &mut Game,
    object: ObjectId,
    tapped: bool,
) -> EntersBattlefield {
    let event = plan_entry(game, object, tapped);
    commit_entry(game, &event);
    event
}

/// Roda o laço de CR 616 sobre o evento de entrada, sem tocar no objeto.
fn plan_entry(game: &mut Game, object: ObjectId, tapped: bool) -> EntersBattlefield {
    let mut event = EntersBattlefield::new(object, tapped);
    let mut applied: BTreeSet<(ObjectId, u16)> = BTreeSet::new();
    let mut rounds = 0u32;

    // CR 616.1 — uma por vez: aplica a escolhida, reavalia o que ainda se
    // aplica ao evento **já modificado**, repete. É o laço que a regra descreve,
    // e é ele que dá sentido a CR 614.5: sem o registro de `applied` a mesma
    // habilidade voltaria à lista para sempre.
    loop {
        rounds += 1;
        if rounds > MAX_APPLICATIONS {
            game.state.push_log(
                format!("{object}: substituições de entrada não convergiram, resto ignorado"),
                None,
            );
            break;
        }
        let pool = candidates(game, &event, &applied);
        let Some(chosen) = choose(&pool) else { break };
        applied.insert((chosen.source, chosen.index));
        apply_one(game, &mut event, chosen);
    }
    event
}

/// Habilidades de substituição que ainda podem se aplicar a este evento.
///
/// CR 614.5 mora no filtro por `applied`: habilidade que já se aplicou sai da
/// lista, o que impede tanto o efeito dobrado quanto o laço infinito.
fn candidates(
    game: &Game,
    event: &EntersBattlefield,
    applied: &BTreeSet<(ObjectId, u16)>,
) -> Vec<Applicable> {
    // Auto-substituição: o único candidato a fonte é quem está entrando. Ver a
    // nota de módulo sobre por que o campo inteiro não é varrido.
    let source = event.object;
    replacement_events_of(game, source)
        .into_iter()
        .filter(|(_, ev)| applies_to_entry(ev))
        .map(|(index, _)| Applicable { source, index })
        .filter(|c| !applied.contains(&(c.source, c.index)))
        .collect()
}

/// Eventos de substituição do objeto: os impressos como `Ability::Replacement`
/// (lidos direto de `crate::card::replacement_abilities`) e os que nascem de
/// palavra-chave traduzida (Riot, CR 702.153a) por `derived::replacement_from_ability`
/// — a mesma porta que `triggers.rs` abriu para `Ability::Keyword` disparado e
/// `stack.rs` para ativado.
///
/// Sem este leque, `Ability::Keyword(Keyword::Riot)` nunca aparece aqui: o
/// iterador de `card.rs` só lê `Ability::Replacement` direto, e Riot ficaria
/// tão invisível para `replacement.rs` quanto Ward ficava para `triggers.rs`
/// antes de 24/08/2026.
fn replacement_events_of(game: &Game, source: ObjectId) -> Vec<(u16, ReplacementEvent)> {
    game.abilities_of(source)
        .iter()
        .enumerate()
        .filter_map(|(i, a)| match a {
            Ability::Replacement(r) => Some((i as u16, r.event.clone())),
            other => derived::replacement_from_ability(other).map(|r| (i as u16, r.event)),
        })
        .collect()
}

fn applies_to_entry(event: &ReplacementEvent) -> bool {
    matches!(
        event,
        ReplacementEvent::EntersTapped
            | ReplacementEvent::EntersTappedUnless(_)
            | ReplacementEvent::EntersTappedUnlessPay(_)
            | ReplacementEvent::EntersWithCounters(_, _)
            | ReplacementEvent::AsEntersChooseCreatureType
            | ReplacementEvent::AsEntersChooseCounterOrHaste
    )
}

/// CR 616.1 — quando mais de uma substituição se aplica ao mesmo evento, quem
/// escolhe a ordem é o jogador afetado; na entrada no campo, o controlador do
/// permanente que entra.
///
/// A escolha é feita por regra fixa em vez de pergunta ao agente, e isso é
/// deliberado. As substituições de entrada mexem em campos disjuntos do evento
/// (`tapped` e `counters`), então **nenhuma ordem muda o estado final** do
/// permanente; perguntar custaria uma decisão a mais por permanente que entra —
/// ramo a mais no bot, no replay e no fuzz — para escolher entre resultados
/// idênticos. A regra é a ordem de impressão na carta
/// (`(fonte, índice)` crescente), que não depende de semente, de ordem de
/// varredura nem de iteração de mapa: é determinista até sem semente, o que é
/// mais forte que o determinismo por semente que o crate exige.
///
/// Revisto em 21/08/2026, quando `EntersTappedUnlessPay` entrou. O parágrafo
/// acima dizia "nenhuma ordem muda o resultado", e uma substituição que
/// **pergunta** ao jogador tornou a frase forte demais: numa carta que tivesse
/// as duas, ser perguntado sobre pagar depois de já estar decidido que ela
/// entra virada é pergunta inútil, e a ordem decide se ela aparece. O estado
/// final do permanente continua idêntico — daí "estado final" no lugar de
/// "resultado" —, e nenhuma carta impressa hoje junta as duas, então a regra
/// fixa fica. Se aparecer a carta que junte, o conserto é ordenar por último as
/// que perguntam, não abrir a escolha ao agente.
///
/// A mesma regra serve para a substituição de dano, onde o jogador afetado é o
/// controlador do permanente danificado (ou o próprio jogador danificado). Ali a
/// ordem **pode** mudar o resultado — duas substituições disputando o mesmo dano
/// e a primeira consumindo o evento —, e quando aparecer a segunda carta que
/// dispute o mesmo dano a escolha vira `game.ask`. Esta função é o ponto único a
/// mudar; até lá a regra fixa mantém o determinismo sem custar uma decisão por
/// ponto de dano.
fn choose(pool: &[Applicable]) -> Option<Applicable> {
    pool.iter().min_by_key(|c| (c.source.0, c.index)).copied()
}

/// Aplica uma substituição ao evento. Só o evento muda aqui; o objeto é escrito
/// uma vez só, no fim, por `commit_entry`.
fn apply_one(game: &mut Game, event: &mut EntersBattlefield, chosen: Applicable) {
    let Some((ability, controller)) = chosen_ability(game, chosen) else { return };

    match &ability.event {
        ReplacementEvent::EntersTapped => event.tapped = true,
        ReplacementEvent::EntersTappedUnless(condition) => {
            // Só sabe virar, nunca desvirar. Quem já mandou o permanente entrar
            // virado — "coloque-o no campo de batalha virado" — não pode ser
            // desfeito por uma condição satisfeita: a *check land* que satisfaz
            // a condição apenas não se aplica, e o evento segue como estava.
            //
            // CR 614.12 — a leitura é do campo no instante da entrada, e o
            // permanente que entra já está na lista da zona. É por isso que
            // "outros terrenos" precisa do `Filter::IsOther` impresso no filtro.
            let ctx = EvalCtx::for_source(chosen.source, controller);
            if !query::eval_condition(game, condition, &ctx) {
                event.tapped = true;
            }
        }
        ReplacementEvent::EntersTappedUnlessPay(cost) => {
            // CR 614.12 — a oferta acontece enquanto o permanente entra, então
            // a vida sai ANTES de o terreno existir em jogo. Recusar (ou não
            // poder pagar) é o que vira o permanente; aceitar não "desvira"
            // nada, porque nada foi virado ainda.
            //
            // Só sabe virar, pela mesma razão do ramo acima: quem já mandou
            // este permanente entrar virado não é desfeito por um pagamento.
            // A shockland que entra virada por outro efeito ainda oferece o
            // pagamento — é habilidade dela, e CR 614 aplica cada uma uma vez —,
            // e o pagamento simplesmente não muda o resultado.
            if !offer_entry_cost(game, chosen.source, controller, cost) {
                event.tapped = true;
            }
        }
        ReplacementEvent::EntersWithCounters(kind, amount) => {
            // CR 614.12 — a quantidade é calculada com o campo como está no
            // instante da entrada, e o permanente já está na lista da zona
            // quando esta função roda: "para cada outra criatura que você
            // controla" conta o campo com ele dentro, que é o que a regra pede.
            let mut ctx = EvalCtx::for_source(chosen.source, controller);
            // CR 107.3b — `X` só tem valor quando ESTE permanente está entrando
            // porque a mágica que o criou foi lançada com X: `chosen.source` é
            // sempre o próprio objeto que entra (ver a nota de módulo sobre
            // auto-substituição), então o par só casa quando é o X **desta**
            // entrada, nunca o de uma entrada alheia que aconteça no meio do
            // caminho. `take()` consome: a mesma mágica nunca entra duas vezes,
            // e uma criatura reanimada ou copiada depois não tem X pendente
            // nenhum para herdar — o `EvalCtx::default()` acima já a deixa em 0,
            // que é exatamente o que a regra manda para quem entra sem ter sido
            // lançado.
            if game.pending_enter_x.is_some_and(|(obj, _)| obj == chosen.source) {
                if let Some((_, x)) = game.pending_enter_x.take() {
                    ctx.x = x;
                }
            }
            let n = query::eval_value(game, amount, &ctx);
            if n > 0 {
                event.counters.push((kind.clone(), n));
            }
        }
        ReplacementEvent::AsEntersChooseCreatureType => {
            // CR 614.12 — a escolha acontece ENQUANTO o permanente entra. Aqui
            // isso é literal: o objeto já está na lista da zona (é o que
            // `plan_entry` documenta), nenhum `GameEvent` saiu ainda, e nenhum
            // gatilho de entrada foi para a pilha. A primeira coisa que
            // qualquer efeito enxerga do permanente já é o tipo escolhido.
            //
            // Escolher duas vezes é impossível por CR 614.5: o registro de
            // `applied` de `plan_entry` tira esta habilidade da lista depois da
            // primeira aplicação.
            event.chosen = choose_creature_type(game, chosen.source, controller);
        }
        ReplacementEvent::AsEntersChooseCounterOrHaste => {
            // CR 702.153a / CR 614.12 — mesma hora de escolha de
            // `AsEntersChooseCreatureType`, acima.
            if choose_riot(game, chosen.source, controller) {
                // O marcador É campo do evento de entrada, igual a
                // `EntersWithCounters`: o permanente nunca existiu sem ele.
                event.counters.push((CounterKind::PlusOnePlusOne, 1));
            } else {
                // Ímpeto não tem campo no evento de entrada — CR 614 só
                // descreve "virar" e "marcadores" — então é efeito
                // ACOMPANHANTE, resolvido por `run_entry_effects` depois que o
                // permanente já está totalmente em jogo. `WhileSourcePresent`
                // dura o tempo certo (enquanto ele for ESTE permanente) sem
                // exigir campo novo em `ObjectState`.
                event.extra.push(ExtraEffect {
                    source: chosen.source,
                    controller,
                    effect: Effect::GrantKeywords {
                        target: ObjRef::SelfObject,
                        keywords: vec![Keyword::Haste],
                        duration: Duration::WhileSourcePresent,
                    },
                });
            }
        }
        // Filtrados por `applies_to_entry`; o ramo existe para o `match` ficar
        // exaustivo e o compilador cobrar quando um evento novo for ligado.
        // Os outros três eventos operam sobre eventos que não são o de entrada:
        // `apply_damage_replacement`, `apply_death_replacement` e
        // `apply_draw_replacement`.
        ReplacementEvent::DamageWouldBeDealt(_)
        | ReplacementEvent::WouldDieReplace(_)
        | ReplacementEvent::IfWouldDraw(_) => {}
    }

    // Nos dois eventos de entrada a modificação inteira mora na variante, e os
    // dois compiladores emitem `Effect::Nothing` aqui. Quando o campo vem
    // preenchido — o IR permite, e o DSL de Lua escreve tabela crua — o efeito é
    // *acompanhante*, não "em vez de": a entrada continua acontecendo, porque é
    // a variante de `ReplacementEvent` que a descreve por inteiro.
    //
    // Ele só é anotado aqui. Resolver um efeito arbitrário neste ponto
    // reentraria em `move_object` no meio da mudança de zona, com o objeto já na
    // lista da zona e os eventos ainda por emitir; a execução fica para
    // `run_entry_effects`, depois que a mudança de zona terminou.
    if !matches!(ability.replacement, Effect::Nothing) {
        event.extra.push(ExtraEffect {
            source: chosen.source,
            controller,
            effect: ability.replacement.clone(),
        });
    }
}

/// Teto de tipos oferecidos na escolha. Espelha `resolve::MAX_MODE_OPTIONS`,
/// que é o teto que `Game::legal_actions_for` aplica ao enumerar as respostas
/// de `Request::ChooseModes`: oferecer mais opções do que o motor sabe enumerar
/// daria uma lista em que as últimas nunca poderiam ser escolhidas, e o corte
/// silencioso aconteceria longe daqui.
const MAX_TYPE_OPTIONS: usize = 60;

/// Pergunta ao controlador qual tipo de criatura ele escolhe (CR 614.12).
///
/// ## De onde saem as opções
///
/// A regra permite qualquer tipo de criatura existente, e o Comprehensive Rules
/// lista mais de trezentos. Oferecer os trezentos seria uma decisão de trezentos
/// ramos por permanente que entra — no bot, no replay e no fuzz —, e a quase
/// totalidade deles escolheria um tipo que não está em nenhuma carta da partida.
///
/// Então o conjunto oferecido é o dos tipos de criatura **presentes na partida**:
/// varre todos os objetos de todas as zonas (biblioteca inclusa, que é onde mora
/// o baralho tribal inteiro no turno 3) e junta os subtipos de quem é criatura.
/// É o conjunto que a carta real pretende cobrir — ninguém põe Cavern of Souls
/// num baralho para nomear um tipo que não joga — e é finito e determinístico.
///
/// A ordenação é por número de cartas do tipo (decrescente) e depois alfabética.
/// Não é cosmética: com o teto de [`MAX_TYPE_OPTIONS`], é ela que garante que o
/// tipo em torno do qual o baralho foi montado esteja na lista, e o desempate
/// alfabético é o que torna a ordem estável sem depender de ordem de varredura.
///
/// `None` quando não há tipo nenhum na partida: a escolha não pode ser feita, o
/// campo fica vazio, e toda referência a "o tipo escolhido" deixa de casar (ver
/// `layers::bind_chosen_selector`). É a degradação segura — o contrário seria
/// inventar um tipo e dar bônus à criatura errada.
fn choose_creature_type(
    game: &mut Game,
    source: ObjectId,
    player: PlayerId,
) -> Option<Chosen> {
    let options = creature_types_in_game(game);
    if options.is_empty() {
        let name = game.card_name(source);
        game.state.push_log(
            format!("{name}: nenhum tipo de criatura na partida para escolher (CR 614.12)"),
            Some(player),
        );
        return None;
    }
    let name = game.card_name(source);
    let prompt = format!("{name}: escolha um tipo de criatura");
    let action = game.ask(Request::ChooseModes {
        player,
        prompt,
        options: options.clone(),
        choose: 1,
    });
    // Sem resposta utilizável fica o primeiro da lista — que é o tipo mais
    // numeroso da partida, e não um tipo qualquer. A escolha é obrigatória
    // (CR 614.12 não a torna opcional), então "não escolher" não é resultado
    // possível; o que dá para garantir é que o padrão seja o menos arbitrário.
    let index = match action {
        Action::ChooseModes { modes } => modes.first().copied().unwrap_or(0) as usize,
        _ => 0,
    };
    let picked = options.get(index).or_else(|| options.first())?.clone();
    game.state
        .push_log(format!("{name}: tipo escolhido — {picked} (CR 614.12)"), Some(player));
    Some(Chosen::CreatureType(picked))
}

/// Tipos de criatura presentes em qualquer zona da partida, do mais numeroso
/// para o menos, com desempate alfabético e teto de [`MAX_TYPE_OPTIONS`].
fn creature_types_in_game(game: &Game) -> Vec<String> {
    let mut count: BTreeMap<String, u32> = BTreeMap::new();
    for object in &game.state.objects {
        // Ficha carrega os próprios subtipos (CR 111.4); carta os lê da face
        // que está para cima. Os dois caminhos são os mesmos de
        // `layers::printed`, para os dois nunca discordarem sobre o que é tipo.
        let subtypes: &[String] = match object.token_spec.as_deref() {
            Some(spec) if spec.type_line.is_creature() => &spec.type_line.subtypes,
            Some(_) => continue,
            None => match game.db.face(object.card, object.face) {
                Some(def) if def.type_line.is_creature() => &def.type_line.subtypes,
                _ => continue,
            },
        };
        for s in subtypes {
            *count.entry(s.clone()).or_insert(0) += 1;
        }
    }
    let mut out: Vec<(String, u32)> = count.into_iter().collect();
    // `BTreeMap` já entregou em ordem alfabética; a ordenação estável por
    // contagem decrescente preserva esse desempate sem precisar repeti-lo.
    out.sort_by_key(|b| std::cmp::Reverse(b.1));
    out.into_iter().take(MAX_TYPE_OPTIONS).map(|(s, _)| s).collect()
}

/// Pergunta ao controlador a escolha de CR 702.153a (Riot): marcador +1/+1 ou
/// ímpeto. `true` = marcador. Mesmo molde de [`choose_creature_type`], com
/// duas opções fixas em vez de uma lista calculada.
fn choose_riot(game: &mut Game, source: ObjectId, player: PlayerId) -> bool {
    let name = game.card_name(source);
    let prompt = format!("{name}: escolha um marcador +1/+1 ou ímpeto (CR 702.153a — Riot)");
    let action = game.ask(Request::ChooseModes {
        player,
        prompt: prompt.clone(),
        options: vec!["marcador +1/+1".to_string(), "ímpeto".to_string()],
        choose: 1,
    });
    // Sem resposta utilizável fica a opção 0 (marcador) — mesma degradação de
    // `choose_creature_type`: a escolha é obrigatória, então "não escolher"
    // não é resultado possível, e o padrão é o primeiro item da lista.
    let counter = match action {
        Action::ChooseModes { modes } => modes.first().copied().unwrap_or(0) == 0,
        _ => true,
    };
    let escolha = if counter { "marcador +1/+1" } else { "ímpeto" };
    game.state
        .push_log(format!("{name}: Riot escolhe {escolha} (CR 702.153a)"), Some(player));
    counter
}

/// Oferece ao controlador o custo opcional de uma entrada (CR 614.12) e devolve
/// se ele foi **pago**. `false` cobre os três jeitos de não pagar: não poder,
/// recusar, e falhar no meio do pagamento.
///
/// ## Por que a fonte não acompanha o pagamento
///
/// `source: None` de propósito, e é a única leitura que não inventa carta.
/// Custos que dependem da fonte — `{T}`, `{Q}`, "remova um marcador de ~" —
/// perguntariam pelo permanente que ainda está *entrando*: ele já está na lista
/// da zona (é o que `plan_entry` documenta), então `Cost::Tap` passaria na
/// conferência e viraria o permanente **como pagamento**, produzindo
/// `GameEvent::Tapped` — exatamente o evento que CR 614 diz não existir numa
/// entrada. Com `None` esses custos reprovam em `can_pay_from` e a entrada cai
/// no ramo virado, que é a degradação segura.
///
/// Nenhuma carta impressa hoje pede fonte aqui: as 26 do catálogo pagam vida.
/// A porta existe porque o IR aceita `Cost` inteiro e o DSL de Lua escreve
/// tabela crua; quando aparecer a carta que peça `{T}` na entrada, o conserto é
/// aqui e o comentário diz o que reavaliar.
///
/// Duplica a espinha de `resolve::offer_cost` (conferir, perguntar, pagar) por
/// aquela ser privada de `resolve`, e tornar pública uma função de resolução
/// para uso na mudança de zona convidaria o caminho contrário — resolução
/// chamando substituição — que é o que a nota de módulo proíbe.
fn offer_entry_cost(
    game: &mut Game,
    source: ObjectId,
    player: PlayerId,
    cost: &Cost,
) -> bool {
    if !cast::can_pay_from(game, player, None, cost, 0) {
        return false;
    }
    let name = game.card_name(source);
    let prompt = match cost {
        Cost::PayLife(amount) => {
            let ctx = EvalCtx::for_source(source, player);
            let n = query::eval_value(game, amount, &ctx);
            format!("pagar {n} de vida para {name} entrar desvirado")
        }
        _ => format!("pagar o custo para {name} entrar desvirado"),
    };
    let accepted = match game.ask(Request::ConfirmOptional { player, prompt: prompt.clone() }) {
        Action::Confirm { yes } => yes,
        // Sem resposta válida o opcional não acontece. Aqui isso significa
        // entrar virado, que é o resultado de quem não faz nada.
        _ => false,
    };
    if !accepted {
        return false;
    }
    match cast::pay_cost_from(game, player, None, cost, 0, &[]) {
        Ok(()) => {
            game.state.push_log(format!("{prompt}: pago"), Some(player));
            true
        }
        Err(err) => {
            game.state
                .push_log(format!("{name}: pagamento de entrada falhou ({err})"), Some(player));
            false
        }
    }
}

/// Resolve os efeitos acompanhantes de uma entrada já concluída.
///
/// Chamada por `turn::move_object_inner` como **última** coisa da mudança de
/// zona: a esta altura o objeto está na zona, `GameEvent::EnteredBattlefield` já
/// foi emitido e `MatchEvent::CardMoved` também. Um efeito que mova o permanente
/// de novo — exilar a si mesmo, por exemplo — passa por uma mudança de zona
/// inteira e limpa, não por uma reentrância no meio da anterior.
///
/// Ordem contra gatilho: o efeito acompanhante faz parte do evento de entrada,
/// então acontece antes de qualquer gatilho de entrada *resolver* — gatilho
/// ainda vai para a pilha e espera prioridade (CR 603.3).
pub fn run_entry_effects(game: &mut Game, event: &EntersBattlefield) {
    run_extras(game, event.object, &event.extra, "entrada");
}

/// Roda os efeitos acompanhantes de uma substituição, sob a trava de recursão
/// comum a todos os eventos substituíveis (`MAX_REPLACEMENT_EFFECT_DEPTH`).
///
/// `label` entra só na mensagem de estouro: quem lê o log precisa saber qual
/// cadeia parou, e "entrada" e "mudança de zona" param por motivos diferentes.
fn run_extras(game: &mut Game, object: ObjectId, extras: &[ExtraEffect], label: &str) {
    if extras.is_empty() {
        return;
    }
    let ran = with_depth(game, |game| {
        for extra in extras {
            let mut ctx = EvalCtx::for_source(extra.source, extra.controller);
            resolve::resolve_effect(game, &extra.effect, &mut ctx);
        }
    });
    if !ran {
        let name = game.card_name(object);
        game.state.push_log(
            format!("{name}: cadeia de efeitos de {label} muito profunda, resto ignorado"),
            None,
        );
    }
}

/// Roda `f` um nível mais fundo na cadeia de substituição. Devolve `false` — e
/// **não** roda nada — quando a trava já está no teto.
fn with_depth(game: &mut Game, f: impl FnOnce(&mut Game)) -> bool {
    if game.replacement_effect_depth >= MAX_REPLACEMENT_EFFECT_DEPTH {
        return false;
    }
    game.replacement_effect_depth += 1;
    f(game);
    game.replacement_effect_depth -= 1;
    true
}

/// Escreve o evento substituído no objeto.
///
/// Nenhum `GameEvent` é emitido aqui, e é esse o ponto: CR 614 diz que o
/// permanente **entrou** virado e com marcadores, não que ele foi virado nem
/// que recebeu marcadores. `GameEvent::Tapped` faria disparar
/// `TriggerCondition::Taps` e `GameEvent::CountersAdded` faria disparar
/// `TriggerCondition::CounterAdded` (`triggers.rs:391` e `:399`), dois gatilhos
/// que a regra manda não disparar.
///
/// `MatchEvent` também não: a UI recebe a `GameView` junto com o lote de
/// eventos, e nela o permanente já aparece virado e com os marcadores. Um
/// `MatchEvent::Tapped` faria a UI animar um giro que não aconteceu.
fn commit_entry(game: &mut Game, event: &EntersBattlefield) {
    // `extra` não é escrita no objeto: ela é executada depois, por
    // `run_entry_effects`. Aqui entram virar, marcadores e a escolha de
    // CR 614.12 — as três coisas que o permanente já tem no primeiro instante
    // em que existe no campo.
    if !event.tapped && event.counters.is_empty() && event.chosen.is_none() {
        return;
    }
    let Some(state) = game.state.object_mut(event.object) else {
        return;
    };
    let controller = state.controller;
    if event.tapped {
        state.tapped = true;
    }
    for (kind, n) in &event.counters {
        state.add_counter(kind.clone(), *n);
    }
    if let Some(chosen) = &event.chosen {
        state.chosen = Some(chosen.clone());
    }

    let name = game.card_name(event.object);
    let mut what: Vec<String> = Vec::new();
    if event.tapped {
        what.push("virado".to_string());
    }
    for (kind, n) in &event.counters {
        what.push(format!("com {n} marcador(es) {kind:?}"));
    }
    // A escolha não entra em `what`: `choose_creature_type` já registrou o tipo
    // escolhido no log, e repetir aqui daria duas linhas para um evento só.
    if what.is_empty() {
        return;
    }
    game.state.push_log(
        format!("{name} entra {} (CR 614)", what.join(" e ")),
        Some(controller),
    );
}

// ---------------------------------------------------------------------------
// Dano que seria causado (CR 614 aplicado ao evento de dano)
// ---------------------------------------------------------------------------

/// Passa o evento "esta fonte causaria N de dano a este alvo" pelas
/// substituições que se aplicam a ele.
///
/// Devolve o dano que ainda vai acontecer, ou `None` quando alguma substituição
/// consumiu o evento — nesse caso o efeito que entrou no lugar do dano já rodou
/// aqui dentro e `damage::deal` não tem mais nada a aplicar.
///
/// ## Por que consome o evento inteiro
///
/// `EntersTapped` e `EntersWithCounters` descrevem por completo *o que* muda no
/// evento, e o campo `replacement` daquelas habilidades é acompanhante. Aqui é o
/// contrário: `DamageWouldBeDealt(Selector)` só diz *qual* dano é afetado, nunca
/// o que acontece com ele — quem diz isso é `replacement`. Então o efeito é
/// literalmente "em vez de": o dano não acontece e `replacement` acontece no
/// lugar (`Effect::Nothing` = nada acontece, que é o caso de "previna").
///
/// É por isso que aqui não há o laço de CR 616.1 que `plan_entry` tem. O laço
/// existe para reavaliar quais substituições ainda se aplicam ao evento *já
/// modificado*; um evento de dano que foi trocado por outra coisa não existe
/// mais, então não sobra nada a reavaliar e a primeira aplicação é a última.
/// Reduzir dano em vez de substituí-lo pede variante de IR com quantidade —
/// quando ela existir, é aqui que o laço volta.
pub fn damage_would_be_dealt(game: &mut Game, damage: &Damage) -> Option<Damage> {
    let pool = damage_candidates(game, damage);
    // Nenhuma substituição se aplica: o dano segue exatamente como veio. É o
    // caso de quase todo dano da partida, e `None` aqui significaria "o evento
    // foi substituído", que é o oposto.
    let Some(chosen) = choose(&pool) else {
        return Some(*damage);
    };
    apply_damage_replacement(game, damage, chosen)
}

/// Habilidades de substituição de dano que se aplicam a este evento.
///
/// Varredura do campo inteiro, no mesmo formato de `layers::collect_static_mods`
/// — ver a nota de módulo sobre por que aqui ela é legítima e na entrada não.
fn damage_candidates(game: &Game, damage: &Damage) -> Vec<Applicable> {
    // O IR descreve o dano afetado com `Selector`, e `Selector` seleciona
    // objetos. Dano a jogador está fora do alcance desta variante: cobri-lo pede
    // um `PlayerRef` ao lado do seletor, o que é mudança de IR (e dos dois
    // compiladores), não de motor. Enquanto isso não existir, "previna todo o
    // dano que seria causado a você" não compila para cá — e é melhor não
    // aplicar do que aplicar ao alvo errado.
    let DamageTarget::Object(target) = damage.target else {
        return Vec::new();
    };
    let mut out: Vec<Applicable> = Vec::new();
    // CR 614.1 — substituição de habilidade estática vale do campo de batalha.
    for src in turn::zone_objects(game, ZoneId::BATTLEFIELD) {
        let Some(state) = game.state.object(src) else { continue };
        // `abilities_of` e não `db.face`: é a lista em que `chosen_ability`
        // resolve o índice (21/08/2026), e é a única que enxerga o corpo
        // impresso na ficha (CR 111.1).
        let ctx = EvalCtx::for_source(src, state.controller);
        for (index, ability) in crate::card::replacement_abilities(&game.abilities_of(src)) {
            let ReplacementEvent::DamageWouldBeDealt(affected) = &ability.event else {
                continue;
            };
            if !query::matches_selector(game, target, affected, &ctx) {
                continue;
            }
            out.push(Applicable { source: src, index: index as u16 });
        }
    }
    out
}

/// Troca o evento de dano pelo que a habilidade escolhida manda acontecer.
fn apply_damage_replacement(
    game: &mut Game,
    damage: &Damage,
    chosen: Applicable,
) -> Option<Damage> {
    // Fonte que sumiu entre a varredura e agora não substitui nada; o dano
    // original segue de pé, que é o resultado seguro.
    let Some((ability, controller)) = chosen_ability(game, chosen) else {
        return Some(*damage);
    };
    let effect = ability.replacement;

    let source_name = game.card_name(chosen.source);
    let target_name = match damage.target {
        DamageTarget::Object(id) => game.card_name(id),
        DamageTarget::Player(p) => p.to_string(),
    };
    game.state.push_log(
        format!(
            "{} de dano a {target_name} substituído por {source_name} (CR 614)",
            damage.amount
        ),
        Some(controller),
    );

    if matches!(effect, Effect::Nothing) {
        // "Em vez do dano, nada": o evento some e nada toma o lugar dele.
        return None;
    }
    let ran = with_depth(game, |game| {
        let mut ctx = EvalCtx::for_source(chosen.source, controller);
        resolve::resolve_effect(game, &effect, &mut ctx);
    });
    if !ran {
        game.state.push_log(
            format!("{source_name}: cadeia de substituição de dano muito profunda, resto ignorado"),
            Some(controller),
        );
    }
    // O evento de dano foi consumido dos dois jeitos: com o efeito rodando ou
    // com a trava impedindo. O dano original não volta a existir em nenhum.
    None
}

// ---------------------------------------------------------------------------
// Mudança de zona (CR 614.1c) — "se fosse morrer, ... em vez disso"
// ---------------------------------------------------------------------------

/// O evento "este objeto está mudando de zona", com o destino já reescrito
/// pelas substituições que se aplicaram a ele.
///
/// CR 614.1c — o que a substituição modifica é o **evento**, não o objeto. Aqui
/// isso é literal: o campo que muda é `to`, e a mudança de zona que
/// `turn::move_object_inner` executa depois é a do evento já substituído. É por
/// isso que um permanente cuja morte foi substituída não emite
/// `GameEvent::Died` — ele não morreu, e nenhum gatilho de morte pode ver o
/// contrário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneChange {
    pub object: ObjectId,
    /// Zona de onde o objeto sai. Congelada antes de qualquer mutação porque
    /// CR 700.4 define "morrer" pela origem, não só pelo destino.
    pub from: ZoneId,
    /// Destino final, depois de todas as substituições.
    pub to: ZoneId,
    /// Efeitos acompanhantes trazidos pelas substituições. Ver
    /// [`run_zone_change_effects`].
    pub extra: Vec<ExtraEffect>,
}

impl ZoneChange {
    /// CR 700.4 — "morrer" é ir do campo de batalha para o cemitério, e só.
    /// Lê o evento **já substituído**: é esta função que decide se
    /// `GameEvent::Died` sai.
    pub fn is_death(&self) -> bool {
        self.from.kind == ZoneKind::Battlefield && self.to.kind == ZoneKind::Graveyard
    }
}

/// Uma substituição candidata a reescrever o destino desta mudança de zona.
///
/// As duas fontes têm formas diferentes de propósito: CR 614.1c vem de
/// habilidade impressa e tem `(fonte, índice)`; CR 903.9 é regra de formato,
/// não tem carta que a conceda, e por isso não cabe em [`Applicable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZoneCandidate {
    /// CR 614.1c — `ReplacementEvent::WouldDieReplace`.
    Death(Applicable),
    /// CR 903.9 — o comandante pode ir para a zona de comando.
    Commander,
}

/// Passa a mudança de zona pelas substituições que reescrevem o destino dela.
///
/// Chamada por `turn::move_object_inner` como **primeira** coisa da mudança de
/// zona, com o objeto ainda na zona de origem. A posição é a regra: os
/// seletores de `WouldDieReplace` descrevem permanentes no campo de batalha, e
/// o permanente que está morrendo só casa com "criatura que você controla"
/// enquanto ainda estiver lá. Rodar depois da remoção faria a auto-substituição
/// — que é o caso mais comum da carta real — nunca se aplicar.
pub fn zone_change(game: &mut Game, object: ObjectId, to: ZoneId) -> ZoneChange {
    // Objeto que não existe não muda de zona; `move_object_inner` registra e
    // desiste logo depois. Devolver o destino intocado é o resultado seguro.
    let Some(state) = game.state.object(object) else {
        return ZoneChange { object, from: to, to, extra: Vec::new() };
    };
    let mut event = ZoneChange { object, from: state.zone, to, extra: Vec::new() };
    let mut applied: BTreeSet<(ObjectId, u16)> = BTreeSet::new();
    let mut commander_considered = false;
    let mut rounds = 0u32;

    // CR 616.1 — uma por vez, reavaliando o que ainda se aplica ao evento **já
    // modificado**. Aqui o laço não é decorativo: uma substituição que troca o
    // cemitério pelo exílio tira do jogo as outras `WouldDieReplace` (o objeto
    // deixou de estar morrendo) e mantém CR 903.9 (o exílio também é destino
    // resgatável). É essa reavaliação que faz as duas regras conviverem.
    loop {
        rounds += 1;
        if rounds > MAX_APPLICATIONS {
            game.state.push_log(
                format!("{object}: substituições de mudança de zona não convergiram"),
                None,
            );
            break;
        }
        let pool = zone_candidates(game, &event, &applied, commander_considered);
        let Some(chosen) = choose_zone(&pool) else { break };
        match chosen {
            ZoneCandidate::Death(applicable) => {
                applied.insert((applicable.source, applicable.index));
                apply_death_replacement(game, &mut event, applicable);
            }
            ZoneCandidate::Commander => {
                // Marcado antes de perguntar: recusar é a substituição **não**
                // se aplicar, e reperguntar a cada volta do laço faria o dono
                // responder a mesma pergunta N vezes pelo mesmo evento.
                commander_considered = true;
                event.to = commander::redirect_zone_change(game, object, event.to);
            }
        }
    }
    event
}

/// Substituições que ainda podem reescrever o destino deste evento.
fn zone_candidates(
    game: &Game,
    event: &ZoneChange,
    applied: &BTreeSet<(ObjectId, u16)>,
    commander_considered: bool,
) -> Vec<ZoneCandidate> {
    let mut out: Vec<ZoneCandidate> = Vec::new();
    // A varredura do campo só faz sentido quando o evento é uma morte; fora
    // disso `WouldDieReplace` não tem o que substituir, e a mudança de zona é o
    // caminho mais quente do motor (mão inicial, compra, pilha).
    if event.is_death() {
        out.extend(
            death_candidates(game, event.object)
                .into_iter()
                .filter(|c| !applied.contains(&(c.source, c.index)))
                .map(ZoneCandidate::Death),
        );
    }
    if !commander_considered && commander::can_redirect_zone_change(game, event.object, event.to) {
        out.push(ZoneCandidate::Commander);
    }
    out
}

/// Habilidades `WouldDieReplace` cujo seletor casa com quem está morrendo.
///
/// Varredura do campo inteiro, no mesmo formato de [`damage_candidates`] — o IR
/// carrega `Selector`, então efeito de terceiro ("as criaturas dos seus
/// oponentes que morreriam são exiladas") é expressável e tem de funcionar.
fn death_candidates(game: &Game, dying: ObjectId) -> Vec<Applicable> {
    let mut out: Vec<Applicable> = Vec::new();
    // CR 614.1 — substituição de habilidade estática vale do campo de batalha.
    for src in turn::zone_objects(game, ZoneId::BATTLEFIELD) {
        let Some(state) = game.state.object(src) else { continue };
        // `abilities_of` e não `db.face`: é a lista em que `chosen_ability`
        // resolve o índice (21/08/2026), e é a única que enxerga o corpo
        // impresso na ficha (CR 111.1).
        let ctx = EvalCtx::for_source(src, state.controller);
        for (index, ability) in crate::card::replacement_abilities(&game.abilities_of(src)) {
            let ReplacementEvent::WouldDieReplace(affected) = &ability.event else {
                continue;
            };
            if !query::matches_selector(game, dying, affected, &ctx) {
                continue;
            }
            out.push(Applicable { source: src, index: index as u16 });
        }
    }
    out
}

/// CR 616.1 — quem escolhe a ordem entre substituições concorrentes é o jogador
/// afetado. Aqui a escolha é por regra fixa, pelo mesmo motivo de [`choose`], e
/// a regra é: **CR 614.1c antes de CR 903.9**.
///
/// O argumento não é de gosto. As duas ordens dão o mesmo resultado quando o
/// dono aceita o resgate, e diferem só quando ele recusa:
///
///   - **Habilidade primeiro** — o destino vira o exílio; CR 903.9 continua
///     aplicável (exílio é destino resgatável) e o dono ainda é perguntado.
///     Aceita: zona de comando. Recusa: exílio.
///   - **CR 903.9 primeiro** — se o dono aceita, o destino vira a zona de
///     comando, o permanente deixa de estar morrendo e a `WouldDieReplace` some
///     da lista sem nunca ter sido considerada. Se recusa, ela se aplica: exílio.
///
/// Ou seja: a ordem escolhida é a única em que **nenhuma substituição aplicável
/// desaparece sem ser considerada**, e é também a que torna o resultado
/// independente da ordem — a propriedade mais forte que dá para ter sem gastar
/// uma decisão de agente por morte de comandante.
///
/// Dentro de CR 614.1c a ordem é `(fonte, índice)` crescente: determinista sem
/// depender de semente nem de ordem de varredura.
fn choose_zone(pool: &[ZoneCandidate]) -> Option<ZoneCandidate> {
    let death = pool
        .iter()
        .filter_map(|c| match c {
            ZoneCandidate::Death(a) => Some(*a),
            ZoneCandidate::Commander => None,
        })
        .min_by_key(|a| (a.source.0, a.index));
    match death {
        Some(a) => Some(ZoneCandidate::Death(a)),
        None => pool.iter().copied().find(|c| matches!(c, ZoneCandidate::Commander)),
    }
}

/// Troca o cemitério pelo exílio (CR 614.1c) e anota o efeito acompanhante.
///
/// ## Por que o destino é sempre o exílio
///
/// `WouldDieReplace(Selector)` diz *de quem* é a morte substituída e nada mais;
/// quem diz para onde o permanente vai é a própria variante, e o IR a define
/// como "em vez de ir pro cemitério, vai para o exílio" (`card.rs`). É a forma
/// da esmagadora maioria das cartas reais dessa família, e é a única leitura
/// que não trava a partida: uma substituição que deixasse o permanente **no
/// campo** seria vista de novo pela SBA que o mandou morrer, e as duas girariam
/// para sempre. Destino configurável (topo da biblioteca, mão do dono) pede um
/// `ZoneId` ao lado do seletor — mudança de IR e dos dois compiladores, não de
/// motor.
fn apply_death_replacement(game: &mut Game, event: &mut ZoneChange, chosen: Applicable) {
    // Fonte que sumiu entre a varredura e agora não substitui nada; a morte
    // segue de pé, que é o resultado seguro.
    let Some((ability, controller)) = chosen_ability(game, chosen) else { return };

    event.to = ZoneId::EXILE;

    let dying = game.card_name(event.object);
    let source_name = game.card_name(chosen.source);
    game.state.push_log(
        format!("{dying} é exilado em vez de morrer, por {source_name} (CR 614.1c)"),
        Some(controller),
    );

    // Acompanhante, não "em vez de": a variante já descreveu por completo o que
    // muda no evento (o destino), então a mudança de zona continua acontecendo.
    // Ver a nota de módulo sobre as duas famílias de `ReplacementEvent`.
    if !matches!(ability.replacement, Effect::Nothing) {
        event.extra.push(ExtraEffect {
            source: chosen.source,
            controller,
            effect: ability.replacement.clone(),
        });
    }
}

/// Resolve os efeitos acompanhantes de uma mudança de zona já concluída.
///
/// Chamada por `turn::move_object_inner` no fim, pela mesma razão de
/// [`run_entry_effects`]: um efeito que mova o objeto de novo tem de encontrar
/// um objeto consistente, não um a meio caminho da mudança anterior.
pub fn run_zone_change_effects(game: &mut Game, event: &ZoneChange) {
    run_extras(game, event.object, &event.extra, "mudança de zona");
}

// ---------------------------------------------------------------------------
// Compra que aconteceria (CR 614.1b)
// ---------------------------------------------------------------------------

/// Passa o evento "este jogador compraria uma carta" pelas substituições que se
/// aplicam a ele.
///
/// Devolve `true` quando alguma consumiu o evento: a compra **não acontece** e
/// o efeito que entrou no lugar dela já rodou aqui dentro.
///
/// ## Ordem contra CR 704.5b — é aqui que se ganha ou se perde a partida
///
/// `turn::draw` chama esta função **antes** de olhar se a biblioteca tem carta.
/// Não é otimização: CR 614.1b diz que o evento de compra substituído nunca
/// acontece, e CR 704.5b derrota quem *tentou comprar* de biblioteca vazia. Sem
/// tentativa não há derrota. Um jogador com biblioteca vazia e uma substituição
/// de compra em campo não perde a partida no passo de compra — e inverter estas
/// duas linhas o mataria.
///
/// ## Por que consome o evento inteiro, sem o laço de CR 616.1
///
/// Mesma razão de [`damage_would_be_dealt`]: `IfWouldDraw(PlayerRef)` só diz
/// *de quem* é a compra afetada, nunca o que acontece com ela — quem diz isso é
/// `replacement`. O evento é trocado por outro, e um evento que deixou de
/// existir não tem o que reavaliar.
pub fn would_draw(game: &mut Game, player: PlayerId) -> bool {
    let pool = draw_candidates(game, player);
    // Nenhuma substituição se aplica: a compra segue como sempre. É o caso de
    // toda compra de quase toda partida.
    let Some(chosen) = choose(&pool) else {
        return false;
    };
    apply_draw_replacement(game, player, chosen);
    true
}

/// Habilidades `IfWouldDraw` cujo `PlayerRef` inclui quem compraria.
fn draw_candidates(game: &Game, player: PlayerId) -> Vec<Applicable> {
    let mut out: Vec<Applicable> = Vec::new();
    // CR 614.1 — substituição de habilidade estática vale do campo de batalha.
    for src in turn::zone_objects(game, ZoneId::BATTLEFIELD) {
        let Some(state) = game.state.object(src) else { continue };
        // `abilities_of` e não `db.face`: é a lista em que `chosen_ability`
        // resolve o índice (21/08/2026), e é a única que enxerga o corpo
        // impresso na ficha (CR 111.1).
        let ctx = EvalCtx::for_source(src, state.controller);
        for (index, ability) in crate::card::replacement_abilities(&game.abilities_of(src)) {
            let ReplacementEvent::IfWouldDraw(who) = &ability.event else {
                continue;
            };
            // `PlayerRef` é resolvido do ponto de vista da fonte: `You` é o
            // controlador do permanente, não quem está comprando. É o que faz
            // "se um oponente fosse comprar" descrever o oponente certo.
            if !query::resolve_players(game, who, &ctx).contains(&player) {
                continue;
            }
            out.push(Applicable { source: src, index: index as u16 });
        }
    }
    out
}

/// Troca o evento de compra pelo que a habilidade escolhida manda acontecer.
fn apply_draw_replacement(game: &mut Game, player: PlayerId, chosen: Applicable) {
    let Some((ability, controller)) = chosen_ability(game, chosen) else { return };
    let effect = ability.replacement;

    let source_name = game.card_name(chosen.source);
    game.state.push_log(
        format!("compra substituída por {source_name} (CR 614.1b)"),
        Some(player),
    );

    if matches!(effect, Effect::Nothing) {
        // "Em vez de comprar, nada": é como o IR escreve "você não pode comprar".
        return;
    }
    let ran = with_depth(game, |game| {
        let mut ctx = EvalCtx::for_source(chosen.source, controller);
        resolve::resolve_effect(game, &effect, &mut ctx);
    });
    if !ran {
        game.state.push_log(
            format!("{source_name}: cadeia de substituição de compra muito profunda, resto ignorado"),
            Some(player),
        );
    }
}

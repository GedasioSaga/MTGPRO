//! Funil único de dano (CR 119.3, 120.3, 510.2, 614, 615).
//!
//! Antes deste módulo o motor tinha **duas** pilhas de dano — uma em `combat`,
//! outra em `resolve` — e cada uma carregava a sua cópia da regra de proteção,
//! da prevenção, do toque mortal e do vínculo com a vida. Duas cópias de uma
//! regra é uma fronteira sem dono: quem liga uma substituição numa delas não
//! liga na outra, e a divergência não aparece em teste nenhum porque cada lado,
//! sozinho, continua certo. Aqui existe um caminho só, e `combat` e `resolve`
//! entram nele pela mesma porta.
//!
//! ## O que é igual e passou a morar aqui
//!
//! Proteção (CR 702.16c), prevenção total (CR 615, via
//! `Characteristics::prevent_all_damage`), marcação do dano (CR 120.3),
//! remoção de lealdade e de defesa (CR 306.7 / 310.6), toque mortal
//! (CR 702.2b), vínculo com a vida (CR 702.15) e substituição do evento de
//! dano (CR 614). Nada disso depende de o dano ser de combate ou não.
//!
//! ## O que continua diferente, e por quê
//!
//!   - **`DamageKind`** — combate e efeito produzem eventos de tipos
//!     diferentes, e gatilho de "dano de combate" (CR 510.2) precisa distinguir
//!     um do outro. É campo de [`Damage`], não ramo de código.
//!   - **Lote** — CR 510.2 manda o dano de combate acontecer todo ao mesmo
//!     tempo, então [`deal`] recebe uma fatia. Fora do combate o lote quase
//!     sempre tem um elemento; o caminho por dentro é o mesmo.
//!   - **Vínculo com a vida em bloco** — CR 702.15b conta o dano efetivamente
//!     causado, e o combate ganha a vida de todas as criaturas de uma vez, não
//!     uma por uma. Como o ganho é somado por controlador ao fim do lote, o
//!     lote de um elemento dá exatamente o resultado antigo do caminho de
//!     efeito, e o de N dá o do combate.
//!   - **CR 903.10a (dano de comandante)** — o crédito dos 21 é só para dano de
//!     combate. Continua condicionado, agora por `kind` em vez de por módulo:
//!     dano de combate causado por um caminho que não seja `combat` passa a
//!     contar, que é o que a regra diz.
//!
//! ## CR 614 versus CR 615 — não são a mesma coisa
//!
//! **Prevenção (CR 615)** é um escudo: o evento de dano continua existindo, o
//! escudo só faz o dano não ser causado. Nada acontece no lugar. No motor ela é
//! característica do alvo (`prevent_all_damage`, Proteção), lida de
//! `layers::characteristics` — ver [`prevention_reason`].
//!
//! **Substituição (CR 614)** troca o evento por outro: o dano original nunca
//! acontece e o que a habilidade descreve acontece no lugar dele. É o que
//! `ReplacementEvent::DamageWouldBeDealt` pede, e mora em
//! `replacement::damage_would_be_dealt` junto com a substituição de entrada —
//! um motor de substituição só, não dois.
//!
//! A ordem entre as duas é: substituição primeiro, prevenção depois. CR 616.1
//! põe as duas no mesmo laço de escolha do jogador afetado, mas enquanto a
//! prevenção do motor for característica do alvo e não habilidade com fonte, o
//! laço não tem como ordená-las; substituição antes é a ordem que preserva o
//! sentido, porque uma substituição que consome o evento faz a prevenção não
//! ter mais o que prevenir.
use std::collections::BTreeMap;

use super::query::{self, EvalCtx};
use super::{commander, layers, replacement, resolve, turn, Characteristics, Game};
use crate::event::{DamageKind, GameEvent};
use crate::ids::{ObjectId, PlayerId};
use crate::ir::{DamageKindScope, DamageMultiplier, Keyword};
use crate::mana::ColorSet;
use crate::types::{CardType, CounterKind};
use crate::view::MatchEvent;
use crate::zone::ZoneId;

/// Quem recebe o dano. CR 119.1 — só permanente e jogador recebem dano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageTarget {
    Object(ObjectId),
    Player(PlayerId),
}

/// Uma atribuição de dano: a fonte, o alvo e tudo que a regra manda ler da
/// fonte **antes** de o dano acontecer.
///
/// Cor, toque mortal e vínculo com a vida ficam congelados no momento da
/// montagem, e não relidos na hora de aplicar. É o que CR 510.2 exige do
/// combate — a criatura que morre no primeiro golpe ainda causou o dano dela
/// com as características que tinha — e o que CR 608.2h já sugeria para o
/// resto: a fonte pode ter deixado o campo entre a montagem e a aplicação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damage {
    pub source: ObjectId,
    /// Controlador da fonte. `None` quando não há fonte no jogo — sem ele não
    /// há a quem creditar vínculo com a vida nem a quem atribuir o log.
    pub controller: Option<PlayerId>,
    pub target: DamageTarget,
    pub amount: i32,
    pub kind: DamageKind,
    pub deathtouch: bool,
    pub lifelink: bool,
    /// CR 702.90b/c — Infecção. Redireciona o dano inteiro: a jogador vira
    /// veneno em vez de perda de vida, a criatura vira marcadores -1/-1 em vez
    /// de dano marcado. Lido de uma vez aqui, e não relido no momento de
    /// aplicar, pelo mesmo motivo de toque mortal/vínculo com a vida — a
    /// característica da fonte no instante em que o dano é MONTADO é a que
    /// vale (CR 608.2h).
    pub infect: bool,
    /// Cores da fonte, para CR 702.16c (Proteção).
    pub colors: ColorSet,
}

impl Damage {
    /// Monta a atribuição lendo da fonte o que a regra manda ler dela.
    ///
    /// A leitura é por `layers::characteristics`: uma criatura que ganhou
    /// Toque Mortal por efeito tem toque mortal de verdade, e uma que virou
    /// vermelha é vermelha para Proteção.
    pub fn from_source(
        game: &Game,
        source: Option<ObjectId>,
        target: DamageTarget,
        amount: i32,
        kind: DamageKind,
    ) -> Damage {
        let ch = source.and_then(|id| layers::characteristics(game, id));
        Damage {
            source: source.unwrap_or(ObjectId::NONE),
            controller: ch.as_ref().map(|c| c.controller),
            target,
            amount,
            kind,
            deathtouch: ch
                .as_ref()
                .is_some_and(|c| c.has_keyword(&Keyword::Deathtouch)),
            lifelink: ch
                .as_ref()
                .is_some_and(|c| c.has_keyword(&Keyword::Lifelink)),
            infect: ch.as_ref().is_some_and(|c| c.has_keyword(&Keyword::Infect)),
            colors: ch.as_ref().map(|c| c.colors).unwrap_or(ColorSet::COLORLESS),
        }
    }
}

// ---------------------------------------------------------------------------
// Funil
// ---------------------------------------------------------------------------

/// Ponto único por onde **todo** dano do motor passa: de combate e de efeito,
/// a objeto e a jogador.
///
/// O lote é o que CR 510.2 pede do combate — as atribuições inteiras são
/// montadas antes e aplicadas de uma vez, para que a criatura que morre no meio
/// ainda tenha causado o dano dela. Fora do combate quem chama monta o lote com
/// os alvos que o mesmo efeito atinge, que também são simultâneos (CR 608.2).
pub fn deal(game: &mut Game, batch: &[Damage]) {
    // CR 702.15b — vínculo com a vida conta só o dano efetivamente causado, e
    // o total do lote vira um ganho de vida só por controlador.
    let mut lifelink: BTreeMap<PlayerId, i32> = BTreeMap::new();

    for damage in batch {
        // CR 119.1a — dano de 0 ou menos simplesmente não é dano.
        if damage.amount <= 0 {
            continue;
        }
        // CR 614 — multiplicador ("ela causa o dobro daquele dano em vez
        // disso") é substituição como qualquer outra, e por isso mora antes da
        // marcação. Vem antes de `damage_would_be_dealt` porque aquele caminho
        // é o "em vez de" que **consome** o evento: aplicado primeiro, não
        // sobraria evento para multiplicar. A ordem entre as duas é escolha do
        // jogador afetado por CR 616.1, e esta é a que preserva o sentido —
        // ver a nota de módulo sobre CR 614 × CR 615.
        let multiplied = multiply(game, damage);
        // CR 614.1 — a substituição vem antes de tudo: se ela consumir o
        // evento, o dano original nunca aconteceu e não há o que aplicar.
        let Some(damage) = replacement::damage_would_be_dealt(game, &multiplied) else {
            continue;
        };
        let dealt = match damage.target {
            DamageTarget::Object(id) => to_object(game, &damage, id),
            DamageTarget::Player(p) => to_player(game, &damage, p),
        };
        if dealt && damage.lifelink {
            if let Some(controller) = damage.controller {
                *lifelink.entry(controller).or_insert(0) += damage.amount;
            }
        }
    }

    for (player, amount) in lifelink {
        resolve::gain_life(game, player, amount);
    }
}

// ---------------------------------------------------------------------------
// Multiplicador (CR 614)
// ---------------------------------------------------------------------------

/// Aplica todos os [`DamageMultiplier`] que valem para este evento e devolve o
/// dano já escalado.
///
/// **Produto, não soma.** CR 614.5 deixa cada habilidade se aplicar uma vez ao
/// mesmo evento, mas cada uma se aplica ao resultado da anterior: dois Furnace
/// of Rath fazem `×4`, não `×3`, e Furnace of Rath com Fiery Emancipation faz
/// `×6`. Somar os fatores (`1 + 1 + 2`) daria 4 nos dois casos e ninguém
/// notaria — é o erro clássico da família, e é por isso que ela nunca pode ser
/// modelada como bandeira booleana.
///
/// A ordem de aplicação é escolha do jogador afetado (CR 616.1) e aqui é fixa,
/// o que **não** muda o resultado: multiplicação é comutativa. Só faria
/// diferença se algum multiplicador dependesse do valor corrente do dano, e
/// nenhum da família depende.
fn multiply(game: &mut Game, damage: &Damage) -> Damage {
    let factor = total_factor(game, damage);
    if factor <= 1 {
        return *damage;
    }
    let mut out = *damage;
    out.amount = damage.amount.saturating_mul(factor);
    let source_name = game.card_name(damage.source);
    game.state.push_log(
        format!(
            "dano de {source_name} multiplicado por {factor}: {} vira {} (CR 614)",
            damage.amount, out.amount
        ),
        damage.controller,
    );
    out
}

/// Produto dos fatores de todos os multiplicadores no campo que se aplicam.
fn total_factor(game: &Game, damage: &Damage) -> i32 {
    let mut factor: i32 = 1;
    // CR 614.1 — habilidade estática de substituição vale do campo de batalha.
    for src in turn::zone_objects(game, ZoneId::BATTLEFIELD) {
        // Pré-filtro pelas habilidades **impressas**, que é uma leitura de
        // fatia sem alocação, antes de pagar `layers::characteristics` — que
        // reavalia condição e seletor de todo efeito estático da mesa. Sem
        // ele, `deal` custaria uma varredura de camadas por permanente a cada
        // ponto de dano de cada combate.
        //
        // O preço, medido e aceito: multiplicador **concedido** por outro
        // efeito não é visto. Nenhuma carta impressa concede um, e o caminho
        // inverso (perder a habilidade, via Humility) continua funcionando,
        // porque a confirmação abaixo é pelas camadas.
        let printed = game
            .abilities_of(src)
            .iter()
            .any(|a| matches!(a.as_keyword(), Some(Keyword::DamageMultiplier(_))));
        if !printed {
            continue;
        }
        let Some(ch) = layers::characteristics(game, src) else { continue };
        // `You` do IR é o controlador do multiplicador, não o de quem causa o
        // dano: é ele quem define de quem é "uma fonte que você controla".
        let ctx = EvalCtx::for_source(src, ch.controller);
        for kw in &ch.keywords {
            let Keyword::DamageMultiplier(m) = kw else { continue };
            if !applies(game, m, damage, &ctx) {
                continue;
            }
            // Fator malformado (0 ou 1) é neutro: ver o doc de
            // `ir::DamageMultiplier`.
            factor = factor.saturating_mul(i32::from(m.factor).max(1));
        }
    }
    factor
}

/// Este multiplicador fala deste evento de dano?
fn applies(game: &Game, m: &DamageMultiplier, damage: &Damage, ctx: &EvalCtx) -> bool {
    let kind_ok = match m.kind {
        DamageKindScope::All => true,
        DamageKindScope::Combat => damage.kind == DamageKind::Combat,
        DamageKindScope::Noncombat => damage.kind == DamageKind::Noncombat,
    };
    if !kind_ok {
        return false;
    }
    // Dano sem fonte no jogo não casa nem com `Filter::Any` (CR 400.7), e é o
    // que impede um `ObjectId::NONE` de ser multiplicado por engano.
    if !query::matches_filter(game, damage.source, &m.sources, ctx) {
        return false;
    }
    match damage.target {
        DamageTarget::Object(id) => m
            .affected_objects
            .as_ref()
            .is_some_and(|f| query::matches_filter(game, id, f, ctx)),
        DamageTarget::Player(p) => m
            .affected_players
            .as_ref()
            .is_some_and(|r| query::resolve_players(game, r, ctx).contains(&p)),
    }
}

// ---------------------------------------------------------------------------
// Prevenção (CR 615)
// ---------------------------------------------------------------------------

/// Por que este dano não vai ser causado, se for o caso.
///
/// As prevenções que o motor modela hoje são característica do alvo, não
/// habilidade com fonte: `StaticMod::PreventAllDamage` (e as duas variantes
/// de escopo, `PreventCombatDamage`/`PreventNoncombatDamage`) viram
/// `Characteristics::prevent_*` na camada 6, e Proteção é palavra-chave. Por
/// isso a leitura é de `layers::characteristics` e não da varredura de
/// `replacement` — ver a nota de módulo sobre CR 614 × CR 615.
///
/// Chamada de `to_object`/`to_player`, isto é, **depois** de `multiply` em
/// `deal`: CR 615.6 manda o jogador afetado decidir prevenção depois de o
/// evento já ter os modificadores de quantidade aplicados — "the next N
/// damage" conta N do dano JÁ dobrado por Furnace of Rath, não N do dano
/// impresso. `PreventAllDamage`/`PreventCombatDamage`/
/// `PreventNoncombatDamage` são o escudo TOTAL (CR 615, sabor "(a)" — vale
/// qualquer quantidade, então a ordem com `multiply` não muda o resultado
/// aqui: dano dobrado ou não, um escudo total ainda barra tudo). A ordem só
/// passa a importar de verdade no escudo de QUANTIDADE ("prevent the next N
/// damage", sabor "(b)" da família) — Furnace of Rath + escudo de 2 dá
/// `4 - 2 = 2` prevenindo depois de dobrar, e `(2 - 2) * 2 = 0` prevenindo
/// antes. Esse escudo ainda não existe no motor (precisa de estado que
/// decrementa por turno) — ver o mapa da rodada de PREVENÇÃO DE DANO. Este
/// comentário fixa a decisão JÁ para quando ele for construído: entra no
/// mesmo lugar que este `prevention_reason`, depois de `multiply`.
fn prevention_reason(damage: &Damage, target: &Characteristics) -> Option<&'static str> {
    if target.prevent_all_damage {
        return Some("prevenido");
    }
    if target.prevent_combat_damage && damage.kind == DamageKind::Combat {
        return Some("prevenido (dano de combate)");
    }
    if target.prevent_noncombat_damage && damage.kind == DamageKind::Noncombat {
        return Some("prevenido (dano fora de combate)");
    }
    // CR 702.16c — Proteção previne o dano de uma fonte da cor nomeada.
    let protected = target.keywords.iter().any(|kw| match kw {
        Keyword::Protection(color) => damage.colors.contains(*color),
        _ => false,
    });
    protected.then_some("prevenido por proteção")
}

// ---------------------------------------------------------------------------
// Aplicação
// ---------------------------------------------------------------------------

/// Devolve `true` se o dano foi de fato causado — é o que decide o vínculo com
/// a vida (CR 702.15b).
fn to_object(game: &mut Game, damage: &Damage, target: ObjectId) -> bool {
    // CR 120.3 — dano se marca em permanente. Objeto fora do campo não é um, e
    // o alvo pode ter saído entre a montagem do lote e a aplicação dele.
    if !game.state.object(target).is_some_and(|o| o.on_battlefield()) {
        return false;
    }
    let Some(ch) = layers::characteristics(game, target) else {
        return false;
    };
    if let Some(reason) = prevention_reason(damage, &ch) {
        let name = game.card_name(target);
        game.state
            .push_log(format!("dano em {name} {reason} (CR 615)"), damage.controller);
        return false;
    }

    // CR 702.90b — toque mortal não entra no cálculo de letal do dano de
    // Infecção: a SBA de toque mortal (704.5h) olha DANO MARCADO, e dano de
    // Infecção nunca marca dano nenhum (vira contador). É a mesma regra que
    // faz Toque Mortal + Infecção na mesma fonte não matar com qualquer
    // quantidade — só o efeito de Infecção conta, calculado abaixo.
    let mut lethal = damage.deathtouch && !damage.infect;
    if ch.is_creature() {
        if damage.infect {
            // CR 702.90b — dano de fonte com Infecção a uma criatura não é
            // marcado: vira aquela quantidade de marcadores -1/-1. A SBA de
            // anulação (704.5r, em `sba.rs`) e a leitura de resistência
            // (`layers::compute`) já sabem ler este marcador — não é preciso
            // ensinar nada novo a elas, só entregar o contador certo.
            let before_toughness = ch.toughness;
            resolve::change_counters(game, target, &CounterKind::MinusOneMinusOne, damage.amount);
            // Resistência 0 ou menos já morre por CR 704.5f, então só marcamos
            // letal aqui quando a criatura ainda tinha resistência positiva
            // antes deste dano — igual ao caminho de dano marcado abaixo.
            lethal = before_toughness > 0 && before_toughness <= damage.amount;
        } else if let Some(obj) = game.state.object_mut(target) {
            // CR 120.3 — o dano fica marcado até a limpeza; quem mata é a SBA
            // (CR 704.5g/h), nunca este código.
            obj.damage += damage.amount;
            if damage.deathtouch {
                // CR 702.2b — a marca é o que faz a SBA 704.5h destruir depois.
                obj.deathtouch_damage = true;
            }
            // Resistência 0 ou menos já morre por CR 704.5f: marcar o dano como
            // letal aí atribuiria a morte à causa errada.
            lethal = lethal || (ch.toughness > 0 && obj.damage >= ch.toughness);
        }
    }

    // CR 306.7 — dano a planeswalker remove marcadores de lealdade;
    // CR 310.6 — dano a batalha remove marcadores de defesa. Uma criatura que
    // também seja planeswalker recebe as duas coisas, por isso não é `else`.
    let counter = if ch.type_line.has_type(CardType::Planeswalker) {
        Some(CounterKind::Loyalty)
    } else if ch.type_line.has_type(CardType::Battle) {
        Some(CounterKind::Named("Defense".to_string()))
    } else {
        None
    };
    if let Some(kind) = counter {
        let before = game
            .state
            .object(target)
            .map(|o| o.counter(&kind))
            .unwrap_or(0);
        // CR 122.1c mora em `change_counters`: remover mais do que há em cima
        // do objeto só remove o que há.
        let removed = -resolve::change_counters(game, target, &kind, -damage.amount);
        lethal = lethal || (before > 0 && removed >= before);
    }

    let source_name = game.card_name(damage.source);
    let target_name = game.card_name(target);
    let log_line = if damage.infect {
        format!(
            "{source_name} põe {} marcador(es) -1/-1 em {target_name} (infecção){}",
            damage.amount,
            if lethal { " (letal)" } else { "" }
        )
    } else {
        format!(
            "{source_name} causa {} de dano a {target_name}{}",
            damage.amount,
            if lethal { " (letal)" } else { "" }
        )
    };
    game.state.push_log(log_line, damage.controller);
    game.state.emit(GameEvent::DamageDealt {
        source: damage.source,
        target,
        amount: damage.amount,
        kind: damage.kind,
        deathtouch: damage.deathtouch,
    });
    game.push_event(MatchEvent::DamageDealt {
        source: damage.source,
        target,
        amount: damage.amount,
        lethal,
    });
    true
}

fn to_player(game: &mut Game, damage: &Damage, player: PlayerId) -> bool {
    let Some(p) = game.state.players.get_mut(player.index()) else {
        return false;
    };
    let (infected, total) = if damage.infect {
        // CR 702.90c — dano de fonte com Infecção a um jogador não reduz vida
        // nenhuma: em vez disso o jogador recebe aquela quantidade de
        // marcadores de veneno. `damage_taken_this_turn` continua contando —
        // dano foi causado de verdade, só não como perda de vida.
        p.poison += damage.amount;
        p.damage_taken_this_turn += damage.amount;
        (true, p.poison)
    } else {
        // CR 119.3 — dano causado a um jogador é perda de vida.
        p.life -= damage.amount;
        p.life_lost_this_turn += damage.amount;
        p.damage_taken_this_turn += damage.amount;
        (false, p.life)
    };

    let source_name = game.card_name(damage.source);
    let player_name = player_label(game, player);
    if infected {
        game.state.push_log(
            format!(
                "{source_name} infecciona {player_name} com {} marcador(es) de veneno (total: {total})",
                damage.amount
            ),
            damage.controller,
        );
        game.state.emit(GameEvent::PoisonCountersAdded { player, amount: damage.amount });
        game.push_event(MatchEvent::PoisonChanged { player, delta: damage.amount, total });
    } else {
        game.state.push_log(
            format!(
                "{source_name} causa {} de dano a {player_name} (vida: {total})",
                damage.amount
            ),
            damage.controller,
        );
        game.state.emit(GameEvent::LifeLost {
            player,
            amount: damage.amount,
        });
        game.push_event(MatchEvent::LifeChanged {
            player,
            delta: -damage.amount,
            total,
        });
    }

    // Emitido nos dois caminhos: CR 702.90c desliga a PERDA DE VIDA, não o
    // evento de dano em si — é o que deixa Tóxico (que dispara em cima de
    // "dano de combate a jogador"), vínculo com a vida e a matriz de
    // comandante abaixo continuarem enxergando o golpe.
    game.state.emit(GameEvent::DamageDealtToPlayer {
        source: damage.source,
        player,
        amount: damage.amount,
        kind: damage.kind,
    });
    game.push_event(MatchEvent::DamageToPlayer {
        source: damage.source,
        player,
        amount: damage.amount,
    });

    // CR 903.10a — a matriz dos 21 conta só dano de **combate** de um
    // comandante. A condição é o tipo do dano, não o módulo que o causou: dano
    // de combate que venha de outro caminho conta igual, e dano de mágica de um
    // comandante continua não contando.
    if damage.kind == DamageKind::Combat {
        commander::note_combat_damage(&mut game.state, damage.source, player, damage.amount);
    }
    true
}

/// Nome do jogador para o log. Só leitura: nenhuma regra depende disto.
fn player_label(game: &Game, player: PlayerId) -> String {
    game.state
        .players
        .get(player.index())
        .map(|p| p.name.clone())
        .unwrap_or_else(|| player.to_string())
}

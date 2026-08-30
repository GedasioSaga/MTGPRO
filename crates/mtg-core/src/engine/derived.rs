//! Habilidades que a carta tem sem que ninguém as tenha escrito.
//!
//! Uma palavra-chave como Equipar ou Ciclar **é** uma habilidade ativada: a
//! regra manda o jogo tratá-la como se o texto completo estivesse impresso
//! (CR 702.6a, CR 702.29a). O compilador de oráculo guarda essas palavras em
//! `Ability::Keyword`, e até aqui o motor lia e ignorava — o equipamento
//! entrava no campo e ficava inerte, a carta com ciclar era só uma carta cara.
//!
//! Este módulo é a tradução, e é deliberadamente a ÚNICA porta de cada
//! espécie: `from_ability` devolve uma `ActivatedAbility` normal que percorre
//! o encanamento que já existe (`cast::activate_ability`, `stack::push_activated`,
//! `resolve::resolve_effect`); `triggered_from_ability` devolve uma
//! `TriggeredAbility` pela mesma porta de `triggers::collect`; e
//! `replacement_from_ability` devolve uma `ReplacementAbility` pela mesma
//! porta de `replacement::candidates`. O índice da tradução é sempre o índice
//! da própria palavra-chave na lista de habilidades da carta, então
//! `StackItemKind::{ActivatedAbility,TriggeredAbility}` e
//! `replacement::Applicable` continuam apontando para o lugar certo depois
//! que a fonte muda de zona.
//!
//! O que **não** mora aqui: Flashback, Cascade e Storm. Flashback não é
//! habilidade ativada, é permissão de lançar uma mágica de outra zona por
//! outro custo (CR 702.34a), e por isso vive em `cast` (enumeração/custo) e em
//! `stack` (destino). Cascade e Storm disparam "quando você lança esta
//! mágica" — a fonte é a própria mágica, na PILHA, não no campo de batalha —
//! e o procedimento de cada uma (exilar até achar carta mais barata; copiar N
//! vezes por uma contagem capturada no instante do lançamento) não cabe no
//! vocabulário de `Effect` de hoje. As duas são resolvidas direto em
//! `stack::push_spell`/`stack::resolve_triggered`, sem passar por este módulo
//! nem por `resolve::resolve_effect` — ver a nota lá.
use crate::card::{
    Ability, ActivatedAbility, ReplacementAbility, ReplacementEvent, TriggerCondition,
    TriggeredAbility,
};
use crate::ir::{
    Cmp, Condition, Cost, Duration, Effect, Filter, Keyword, ObjRef, PlayerRef, Selector,
    TargetKind, TargetSpec, TimingRestriction, Value, ZoneScope,
};
use crate::types::{CardType, CounterKind};
use crate::zone::ZoneKind;

/// Habilidade derivada de uma palavra-chave, com a zona de onde ela é ativada.
///
/// A zona anda junto porque é o que separa Equipar de Ciclar: as duas são
/// habilidades ativadas comuns, mas uma só existe no campo de batalha e a
/// outra só existe na mão, e `activation_legal` precisa saber qual cobrar.
pub struct Derived {
    pub ability: ActivatedAbility,
    pub zone: ZoneKind,
    /// Custo pago fora de `pay_cost_from` porque `matching_in_zone` não
    /// enxerga a própria fonte: ciclar descarta a carta que está sendo
    /// ativada, e não "uma carta" qualquer da mão (CR 702.29a).
    pub discards_self: bool,
}

/// Traduz uma palavra-chave em habilidade ativada. `None` para toda palavra
/// que não é habilidade ativada — que é a esmagadora maioria delas.
///
/// Pura de propósito: recebe a habilidade impressa e nada do estado do jogo.
/// É isso que permite chamá-la tanto na enumeração (fonte na mão/no campo)
/// quanto na resolução (fonte já no cemitério, lida de `item.card`).
pub fn from_ability(ab: &Ability) -> Option<Derived> {
    let Ability::Keyword(keyword) = ab else { return None };
    match keyword {
        Keyword::Equip(cost) => Some(equip(cost)),
        Keyword::Cycling(cost) => Some(cycling(cost)),
        _ => None,
    }
}

/// CR 702.6a/c/d — "Equipar [custo]: anexe este Equipamento à criatura alvo
/// que você controla. Ative somente como um feitiço."
fn equip(cost: &Cost) -> Derived {
    let target = TargetSpec::single(
        TargetKind::Object(Selector::creatures().yours()),
        "criatura que você controla",
    );
    Derived {
        ability: ActivatedAbility {
            cost: cost.clone(),
            targets: vec![target],
            // CR 301.5c — anexar a um novo hospedeiro solta o anterior; quem
            // faz isso é `resolve::attach`, e é por isso que o efeito não
            // precisa de um `Unattach` antes.
            effect: Effect::AttachTo {
                equipment: ObjRef::SelfObject,
                target: ObjRef::Target(0),
            },
            timing: TimingRestriction::Sorcery,
            restriction: Condition::Always,
            uses_per_turn: None,
            loyalty_change: None,
            text: "Equipar".to_string(),
        },
        zone: ZoneKind::Battlefield,
        discards_self: false,
    }
}

/// CR 702.29a — "Ciclar [custo]" significa "[custo], descarte esta carta:
/// compre um card". Só pode ser ativada da mão, e a qualquer momento.
fn cycling(cost: &Cost) -> Derived {
    Derived {
        ability: ActivatedAbility {
            cost: cost.clone(),
            targets: Vec::new(),
            effect: Effect::DrawCards {
                count: Value::Const(1),
                player: PlayerRef::You,
            },
            timing: TimingRestriction::Instant,
            restriction: Condition::Always,
            uses_per_turn: None,
            loyalty_change: None,
            text: "Ciclar".to_string(),
        },
        zone: ZoneKind::Hand,
        discards_self: true,
    }
}

/// Traduz uma palavra-chave em habilidade **disparada**. Mesmo contrato de
/// [`from_ability`]: pura, sem estado de jogo, e o índice da habilidade
/// derivada é o índice da própria palavra-chave em `abilities` — é isso que
/// deixa `StackItemKind::TriggeredAbility { source, index }` continuar
/// apontando para o lugar certo.
///
/// `None` para toda palavra-chave que não é habilidade disparada.
pub fn triggered_from_ability(ab: &Ability) -> Option<TriggeredAbility> {
    let Ability::Keyword(keyword) = ab else { return None };
    match keyword {
        Keyword::Ward(cost) => Some(ward(cost)),
        Keyword::Prowess => Some(prowess()),
        Keyword::Exalted => Some(exalted()),
        Keyword::Afflict(n) => Some(afflict(*n)),
        Keyword::Annihilator(n) => Some(annihilator(*n)),
        Keyword::Toxic(n) => Some(toxic(*n)),
        Keyword::Bushido(n) => Some(bushido(*n)),
        Keyword::Rampage(n) => Some(rampage(*n)),
        Keyword::Evolve => Some(evolve()),
        // A metade de MORRER de Modular (a de ENTRAR é `replacement_from_ability`,
        // logo abaixo) — as duas nascem da mesma palavra-chave, ver a nota em
        // `ir::Keyword::Modular`.
        Keyword::Modular(_) => Some(modular_dies()),
        _ => None,
    }
}

/// Molde comum das quatro traduções abaixo: gatilho obrigatório, sem alvo, que
/// não dispara do cemitério.
///
/// Existe porque `TriggeredAbility` tem oito campos e só três variam entre as
/// palavras-chave — repetir os cinco fixos em cada uma esconderia justamente a
/// linha que difere.
fn disparada(trigger: TriggerCondition, effect: Effect, text: &str) -> TriggeredAbility {
    TriggeredAbility {
        trigger,
        intervening_if: Condition::Always,
        targets: Vec::new(),
        effect,
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: text.to_string(),
    }
}

/// +1/+1 até o fim do turno. Compartilhado por ímpeto e exaltar, que só
/// discordam de QUEM cresce — daí o alvo ser parâmetro.
fn mais_um_ate_o_fim_do_turno(alvo: ObjRef) -> Effect {
    Effect::ModifyPT {
        target: alvo,
        power: Value::Const(1),
        toughness: Value::Const(1),
        duration: Duration::EndOfTurn,
    }
}

/// CR 702.108a — "Ímpeto" significa "sempre que você lançar uma mágica que não
/// seja de criatura, esta criatura recebe +1/+1 até o final do turno".
///
/// O seletor descreve a MÁGICA, não a criatura: `hits` em `triggers` casa o
/// objeto do evento `SpellCast`, que é o item na pilha. `owner_scope: You`
/// resolve para o controlador da criatura com ímpeto, e é ele que a regra
/// chama de "você" — mágica do oponente não conta.
///
/// `ZoneScope::Stack` é documentação: `triggers::hits` julga só filtro e dono,
/// e ignora a zona do seletor. Escrever `Battlefield` aqui funcionaria e
/// mentiria.
fn prowess() -> TriggeredAbility {
    let magica_nao_criatura = Selector {
        zone: ZoneScope::Stack,
        filter: Filter::Not(Box::new(Filter::HasType(CardType::Creature))),
        owner_scope: Some(PlayerRef::You),
        max: None,
    };
    disparada(
        TriggerCondition::SpellCast(magica_nao_criatura),
        mais_um_ate_o_fim_do_turno(ObjRef::SelfObject),
        "Prowess",
    )
}

/// CR 702.83a — "Exaltar" significa "sempre que uma criatura que você controla
/// atacar sozinha, aquela criatura recebe +1/+1 até o final do turno".
///
/// Quem cresce é a ATACANTE, não a fonte: exaltar mora em qualquer permanente
/// (Sovereigns of Lost Alara é um encantamento, não uma criatura), e a criatura
/// que ataca sozinha pode ser outra. Daí `ObjRef::TriggerObject`, que
/// `triggers::object_ctx` preencheu com o único atacante declarado.
fn exalted() -> TriggeredAbility {
    disparada(
        TriggerCondition::AttacksAlone(Selector::creatures().yours()),
        mais_um_ate_o_fim_do_turno(ObjRef::TriggerObject),
        "Exalted",
    )
}

/// CR 702.130a — "Aflição N" significa "sempre que esta criatura se tornar
/// bloqueada, o jogador defensor perde N pontos de vida".
///
/// O IR não tem `PlayerRef` para "o jogador do evento", e o defensor é nomeado
/// pelo caminho longo: `ControllerOf(TriggerSource)`, onde `TriggerSource` é o
/// primeiro bloqueador que `triggers` guardou no contexto de `BecomesBlocked`.
/// A identidade vale porque bloquear exige controlar o bloqueador (CR 509.1a),
/// então o controlador dele É o defensor — inclusive em mesa de quatro, onde
/// `PlayerRef::Opponents` cobraria dos três.
fn afflict(n: u8) -> TriggeredAbility {
    disparada(
        TriggerCondition::BecomesBlocked(Selector::battlefield(Filter::IsSelf)),
        Effect::LoseLife {
            amount: Value::Const(n as i32),
            player: PlayerRef::ControllerOf(Box::new(ObjRef::TriggerSource)),
        },
        &format!("Afflict {n}"),
    )
}

/// CR 702.108a — "Aniquilador N" significa "sempre que esta criatura ataca, o
/// jogador defensor sacrifica N permanentes".
///
/// Ao contrário de aflição, aqui o defensor SAI de `PlayerRef::TriggerPlayer`
/// direto, sem o caminho longo por `ControllerOf(TriggerSource)`: o evento de
/// ataque é o único que `engine/triggers.rs` preenche com o jogador do lado de
/// fora — `TriggerContext::trigger_player = Some(*p)` quando o defensor é um
/// jogador (`Defender::Player`). É esse o motivo de a variante existir
/// (documentado em `ir::PlayerRef::TriggerPlayer`): `Opponents` cobraria dos
/// TRÊS oponentes numa mesa de quatro, e `ControllerOf(TriggerObject)`
/// cobraria do próprio atacante.
///
/// Atacar um planeswalker ou uma batalha deixa `trigger_player` em `None` —
/// CR 508.1e não muda quem é "o jogador defensor" nesse caso (permanece o
/// controlador do planeswalker/batalha), mas o IR de hoje só nomeia esse
/// jogador quando o defensor É um jogador. `query.rs` resolve `None` para
/// lista vazia, então o sacrifício não dispara contra ninguém em vez de
/// dispará-lo contra o jogador errado — a mesma degradação seletiva que o
/// design de `TriggerPlayer` documenta, e não algo que caiba consertar aqui
/// sem tocar `triggers.rs`, fora do escopo desta rodada.
fn annihilator(n: u8) -> TriggeredAbility {
    disparada(
        TriggerCondition::Attacks(Selector::battlefield(Filter::IsSelf)),
        Effect::Sacrifice {
            player: PlayerRef::TriggerPlayer,
            count: Value::Const(n as i32),
            filter: Filter::Any,
        },
        &format!("Annihilator {n}"),
    )
}

/// CR 702.164a — "Tóxico N" significa "sempre que esta fonte causar dano de
/// combate a um jogador, aquele jogador recebe N marcadores de veneno".
///
/// Ao contrário de Infecção (que TROCA o caminho do dano inteiro dentro de
/// `engine::damage`), Tóxico é gatilho comum, e por isso soma: o jogador
/// perde vida pelo dano normalmente E, à parte, ganha os marcadores. É por
/// isso que `PlayerRef::TriggerPlayer` funciona igual ao de aniquilador
/// acima — `engine::triggers` já preenche `trigger_player` com o jogador
/// atingido para todo `DealsCombatDamageToPlayer` (é o mesmo evento que
/// `engine::damage::to_player` emite mesmo quando a fonte tem Infecção, para
/// que os dois nunca percam sincronia sobre "o golpe aconteceu").
fn toxic(n: u8) -> TriggeredAbility {
    disparada(
        TriggerCondition::DealsCombatDamageToPlayer(Selector::battlefield(Filter::IsSelf)),
        Effect::AddPoisonCounters {
            amount: Value::Const(i32::from(n)),
            player: PlayerRef::TriggerPlayer,
        },
        &format!("Toxic {n}"),
    )
}

/// CR 702.45a — "Bushido N" significa "sempre que esta criatura bloqueia ou se
/// torna bloqueada, ela recebe +N/+N até o final do turno".
///
/// As duas metades da frase ("bloqueia" e "se torna bloqueada") são um único
/// `TriggerCondition::Any`, e não duas `TriggeredAbility` separadas: uma
/// criatura nunca ataca e bloqueia no mesmo combate, então os dois ramos nunca
/// casam o MESMO evento `Blocked` ao mesmo tempo — uma só habilidade cobre a
/// regra inteira sem risco de aplicar o bônus duas vezes.
fn bushido(n: u8) -> TriggeredAbility {
    let esta_criatura = Selector::battlefield(Filter::IsSelf);
    disparada(
        TriggerCondition::Any(vec![
            TriggerCondition::Blocks(esta_criatura.clone()),
            TriggerCondition::BecomesBlocked(esta_criatura),
        ]),
        Effect::ModifyPT {
            target: ObjRef::SelfObject,
            power: Value::Const(n as i32),
            toughness: Value::Const(n as i32),
            duration: Duration::EndOfTurn,
        },
        &format!("Bushido {n}"),
    )
}

/// CR 702.23a — "Rampage N" significa "sempre que esta criatura se tornar
/// bloqueada, ela recebe +N/+N até o final do turno para cada criatura
/// bloqueando-a além da primeira".
///
/// A quantidade de bloqueadoras vem de `Value::TriggerAmount`, que
/// `engine::triggers::match_condition` grava com `blockers.len()` no instante
/// do evento `Blocked` — ver a nota lá. O bônus é `(bloqueadoras − 1) × N`;
/// bloqueada por uma só criatura o gatilho ainda dispara (CR 702.23a não exige
/// "mais de uma"), só que a conta dá zero, e por isso não há
/// `intervening_if` nenhum aqui — a regra já se resolve sozinha.
fn rampage(n: u8) -> TriggeredAbility {
    let extra_blockers = Value::Sub(Box::new(Value::TriggerAmount), Box::new(Value::Const(1)));
    let bonus = Value::Mul(Box::new(extra_blockers), Box::new(Value::Const(n as i32)));
    disparada(
        TriggerCondition::BecomesBlocked(Selector::battlefield(Filter::IsSelf)),
        Effect::ModifyPT {
            target: ObjRef::SelfObject,
            power: bonus.clone(),
            toughness: bonus,
            duration: Duration::EndOfTurn,
        },
        &format!("Rampage {n}"),
    )
}

/// CR 702.100a — "Evolve" significa "sempre que uma criatura que você controla
/// entrar, se aquela criatura tiver poder ou resistência maior que esta
/// criatura, coloque um marcador +1/+1 nesta criatura".
///
/// A comparação usa `ObjRef::TriggerObject` (quem entrou) contra
/// `ObjRef::SelfObject` (a fonte de evolve) com poder OU resistência —
/// `Condition::Or` das duas metades, exatamente como o texto. Não usa
/// `disparada` porque aquele molde fixa `intervening_if` em `Always`, e esta é
/// a primeira palavra-chave desta família que precisa de uma condição de
/// verdade.
fn evolve() -> TriggeredAbility {
    let poder_maior = Condition::Compare(
        Value::PowerOf(ObjRef::TriggerObject),
        Cmp::Gt,
        Value::PowerOf(ObjRef::SelfObject),
    );
    let resistencia_maior = Condition::Compare(
        Value::ToughnessOf(ObjRef::TriggerObject),
        Cmp::Gt,
        Value::ToughnessOf(ObjRef::SelfObject),
    );
    TriggeredAbility {
        trigger: TriggerCondition::EntersBattlefield(Selector::creatures().yours()),
        intervening_if: Condition::Or(vec![poder_maior, resistencia_maior]),
        targets: Vec::new(),
        effect: Effect::AddCounters {
            target: ObjRef::SelfObject,
            kind: CounterKind::PlusOnePlusOne,
            count: Value::Const(1),
        },
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "Evolve".to_string(),
    }
}

/// CR 702.43a — metade de MORRER de "Modular N": "quando esta criatura morre,
/// você pode colocar os marcadores +1/+1 dela em uma criatura-artefato alvo".
/// A metade de ENTRAR mora em [`modular_enters`], abaixo — as duas nascem da
/// mesma palavra-chave, ver a nota em `ir::Keyword::Modular`.
///
/// `Value::CountersOn(ObjRef::TriggerObject, PlusOnePlusOne)` lê o retrato de
/// última existência (CR 603.6d, `engine::query::last_known_for`): o marcador
/// já deixou de existir no objeto quando ele mudou de zona (CR 121.5), mas o
/// gatilho ainda vê quantos havia no instante da morte — a mesma leitura que
/// `compile::counters::put_its_counters_on` já usa para a forma escrita por
/// extenso desta habilidade.
///
/// Sem alvo legal (nenhuma criatura-artefato em jogo), `stack::prepare_trigger`
/// remove o gatilho da pilha sozinho (CR 603.3d) — nada extra precisa
/// acontecer aqui para esse caso.
fn modular_dies() -> TriggeredAbility {
    let criatura_artefato =
        Filter::And(vec![Filter::HasType(CardType::Artifact), Filter::HasType(CardType::Creature)]);
    let target = TargetSpec::single(
        TargetKind::Object(Selector::battlefield(criatura_artefato)),
        "criatura-artefato alvo",
    );
    TriggeredAbility {
        trigger: TriggerCondition::Dies(Selector::battlefield(Filter::IsSelf)),
        intervening_if: Condition::Always,
        targets: vec![target],
        effect: Effect::AddCounters {
            target: ObjRef::Target(0),
            kind: CounterKind::PlusOnePlusOne,
            count: Value::CountersOn(ObjRef::TriggerObject, CounterKind::PlusOnePlusOne),
        },
        optional: true,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "Modular".to_string(),
    }
}

/// CR 702.21b — "Ward [custo]" significa "sempre que este permanente se tornar
/// alvo de uma mágica ou habilidade que um oponente controla, anule-a a menos
/// que aquele jogador pague [custo]".
///
/// Ward **não** impede a escolha do alvo, e por isso não mora em
/// `query::can_be_targeted`: a mágica é lançada, o alvo é legal, e só depois o
/// gatilho entra na pilha ACIMA dela. Quem checa o alvo e quem cobra o ward são
/// pontos diferentes do motor de propósito.
///
/// O castigo é `Effect::CounterSpell { unless_pays }`, e não `UnlessPays`
/// envolvendo um `CounterSpell`: `resolve::counter_spell` já pergunta ao
/// controlador do item anulado (CR 118.5) e já passa fonte `None`, que é
/// exatamente o que ward pede. Montar o mesmo comportamento por fora daria dois
/// caminhos para a mesma regra.
fn ward(cost: &Cost) -> TriggeredAbility {
    disparada(
        TriggerCondition::BecomesTarget {
            targeted: Selector::battlefield(Filter::IsSelf),
            by: PlayerRef::Opponents,
            spells_only: false,
        },
        Effect::CounterSpell {
            target: ObjRef::TriggerObject,
            unless_pays: Some(cost.clone()),
        },
        "Ward",
    )
}

/// Traduz uma palavra-chave em habilidade de SUBSTITUIÇÃO. Mesmo contrato de
/// [`from_ability`] e [`triggered_from_ability`]: pura, sem estado de jogo, e
/// o índice da tradução é o índice da própria palavra-chave em `abilities` —
/// é o que deixa `replacement::Applicable { source, index }` continuar
/// apontando para o lugar certo.
///
/// `None` para toda palavra-chave que não é habilidade de substituição.
pub fn replacement_from_ability(ab: &Ability) -> Option<ReplacementAbility> {
    let Ability::Keyword(keyword) = ab else { return None };
    match keyword {
        Keyword::Riot => Some(riot()),
        // A metade de ENTRAR de Modular (a de MORRER é `triggered_from_ability`,
        // acima) — ver a nota em `ir::Keyword::Modular`.
        Keyword::Modular(n) => Some(modular_enters(*n)),
        _ => None,
    }
}

/// CR 702.153a — "Riot" significa "este permanente entra no campo de batalha
/// com sua escolha de um marcador +1/+1 ou ímpeto." A escolha em si (CR
/// 614.12) mora inteira em `ReplacementEvent::AsEntersChooseCounterOrHaste` —
/// ver a nota lá para os dois ramos.
fn riot() -> ReplacementAbility {
    ReplacementAbility {
        event: ReplacementEvent::AsEntersChooseCounterOrHaste,
        replacement: Effect::Nothing,
        text: "Riot".to_string(),
    }
}

/// CR 702.43a — metade de ENTRAR de "Modular N": "esta criatura entra no campo
/// de batalha com N marcadores +1/+1 nela". A metade de MORRER mora em
/// [`modular_dies`], acima.
///
/// Mesma forma de `riot`, logo acima: `replacement` fica em `Effect::Nothing`
/// porque `ReplacementEvent::EntersWithCounters` já carrega a quantidade no
/// próprio evento (`engine::replacement::apply_one` lê `amount` direto, nunca
/// o campo `replacement`) — não há efeito acompanhante nenhum para Modular,
/// ao contrário de Riot (que tem o ramo de ímpeto).
fn modular_enters(n: u8) -> ReplacementAbility {
    ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::Const(n as i32)),
        replacement: Effect::Nothing,
        text: format!("Modular {n}"),
    }
}

/// Custo de flashback desta carta, se ela tiver a palavra-chave (CR 702.34a).
///
/// Vive aqui, e não em `cast`, para que exista um lugar só onde uma
/// palavra-chave vira regra executável — quem procura "onde flashback é lido"
/// acha os três pontos de uso a partir desta função.
pub fn flashback_cost(abilities: &[Ability]) -> Option<Cost> {
    abilities.iter().find_map(|a| match a {
        Ability::Keyword(Keyword::Flashback(cost)) => Some((**cost).clone()),
        _ => None,
    })
}

/// A carta tem flashback? Pergunta separada do custo porque o destino da
/// mágica ao resolver (exílio, CR 702.34a) não precisa saber quanto custou.
pub fn has_flashback(abilities: &[Ability]) -> bool {
    abilities
        .iter()
        .any(|a| matches!(a, Ability::Keyword(Keyword::Flashback(_))))
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    //! Cada caso manda o motor rodar de verdade — enumera a ação, paga o
    //! custo, resolve da pilha — porque o defeito que estas palavras-chave
    //! tinham era exatamente "o tipo existe e nada acontece".
    use super::*;
    use crate::action::{Action, TargetChoice};
    use crate::card::CardDef;
    use crate::engine::stack::testkit::{card, game_with};
    use crate::engine::{cast, layers, stack, triggers, turn, Game};
    use crate::event::{Defender, GameEvent, Step};
    use crate::ids::{CardDefId, ObjectId, PlayerId};
    use crate::mana::{ManaCost, ManaSymbol};
    use crate::state::StackItemKind;
    use crate::types::CardType;
    use crate::zone::ZoneId;

    const P0: PlayerId = PlayerId::P0;
    const P1: PlayerId = PlayerId::P1;

    fn generico(n: u8) -> Cost {
        Cost::Mana(vec![ManaSymbol::Generic(n)])
    }

    /// Equipamento sintético. O subtipo é obrigatório: sem ele a SBA de
    /// CR 704.5q não reconhece o objeto como equipamento.
    fn equipamento(id: u32, custo: u8) -> CardDef {
        let mut def = card(id, "Lâmina de Teste", vec![CardType::Artifact]);
        def.type_line.subtypes = vec!["Equipment".to_string()];
        def.power = None;
        def.toughness = None;
        def.abilities = vec![Ability::Keyword(Keyword::Equip(Box::new(generico(custo))))];
        def
    }

    fn criatura(id: u32) -> CardDef {
        card(id, "Urso de Teste", vec![CardType::Creature])
    }

    fn ciclador(id: u32, custo: u8) -> CardDef {
        let mut def = card(id, "Vento de Teste", vec![CardType::Creature]);
        def.abilities = vec![Ability::Keyword(Keyword::Cycling(Box::new(generico(custo))))];
        def
    }

    /// Feitiço com flashback. Custo impresso proibitivo e flashback barato: é a
    /// diferença entre os dois que prova qual preço o motor cobrou.
    fn com_flashback(id: u32, impresso: u8, flashback: u8) -> CardDef {
        let mut def = card(id, "Chama de Teste", vec![CardType::Sorcery]);
        def.power = None;
        def.toughness = None;
        def.mana_cost = ManaCost {
            symbols: vec![ManaSymbol::Generic(impresso)],
        };
        def.spell_effect = Some(Effect::GainLife {
            amount: Value::Const(3),
            player: PlayerRef::You,
        });
        def.abilities = vec![Ability::Keyword(Keyword::Flashback(Box::new(generico(
            flashback,
        ))))];
        def
    }

    /// Mesa parada na fase principal do jogador ativo, com mana no pool: é a
    /// janela em que Equipar e o flashback de um feitiço são legais.
    fn cena(cards: Vec<CardDef>, mana: u16) -> Game {
        let mut game = game_with(cards);
        game.state.active_player = P0;
        game.state.priority_player = P0;
        game.state.step = Step::PrecombatMain;
        game.state.consecutive_passes = 0;
        encher_pool(&mut game, mana);
        game.state.event_queue.clear();
        game.state.pending_triggers.clear();
        game
    }

    fn encher_pool(game: &mut Game, mana: u16) {
        encher_pool_de(game, P0, mana);
    }

    fn encher_pool_de(game: &mut Game, player: PlayerId, mana: u16) {
        let pool = &mut game.state.player_mut(player).mana_pool;
        pool.colored = [mana; 5];
        pool.colorless = mana;
    }

    /// Mesa parada na fase principal de P1, com o pool dele cheio: é a janela em
    /// que o feitiço de remoção do OPONENTE é lançável, que é o cenário de ward.
    fn cena_do_oponente(cards: Vec<CardDef>, mana: u16) -> Game {
        let mut game = game_with(cards);
        game.state.active_player = P1;
        game.state.priority_player = P1;
        game.state.step = Step::PrecombatMain;
        game.state.consecutive_passes = 0;
        encher_pool_de(&mut game, P1, mana);
        game.state.event_queue.clear();
        game.state.pending_triggers.clear();
        game
    }

    /// Tira um objeto da biblioteca, troca a carta dele pela pedida e o põe na
    /// zona. Trocar o `CardDefId` é o caminho curto para ter objetos de cartas
    /// diferentes num deck montado com uma carta só.
    fn spawn(game: &mut Game, card_id: u32, zona: ZoneId) -> ObjectId {
        spawn_de(game, P0, card_id, zona)
    }

    /// Igual a `spawn`, mas tirando o objeto da biblioteca de `dono` — é o que
    /// permite montar uma mesa com um permanente de cada lado.
    fn spawn_de(game: &mut Game, dono: PlayerId, card_id: u32, zona: ZoneId) -> ObjectId {
        let id = turn::zone_objects(game, ZoneId::library(dono))
            .first()
            .copied()
            .expect("biblioteca de teste vazia");
        if let Some(o) = game.state.object_mut(id) {
            o.card = CardDefId(card_id);
        }
        turn::move_object(game, id, zona);
        if let Some(o) = game.state.object_mut(id) {
            o.summoning_sick = false;
            o.tapped = false;
        }
        game.state.event_queue.clear();
        game.state.pending_triggers.clear();
        id
    }

    fn indice_da_palavra_chave(game: &Game, obj: ObjectId) -> u16 {
        game.abilities_of(obj)
            .iter()
            .position(|a| matches!(a, Ability::Keyword(_)))
            .map(|i| i as u16)
            .unwrap_or_else(|| panic!("{obj} não tem palavra-chave"))
    }

    fn resolver_pilha(game: &mut Game) {
        let mut guarda = 0;
        while !game.state.stack.is_empty() {
            guarda += 1;
            assert!(guarda < 20, "pilha não esvaziou");
            stack::resolve_top(game);
        }
    }

    fn anexado_a(game: &Game, obj: ObjectId) -> Option<ObjectId> {
        game.state.object(obj).and_then(|o| o.attached_to)
    }

    fn tamanho_da_biblioteca(game: &Game) -> usize {
        turn::zone_objects(game, ZoneId::library(P0)).len()
    }

    /// Força já com as camadas aplicadas (CR 613). O `ModifyPT` do gatilho só
    /// aparece aqui — o que está impresso na carta não muda.
    fn forca_de(game: &Game, obj: ObjectId) -> i32 {
        layers::characteristics(game, obj)
            .map(|ch| ch.power)
            .unwrap_or_else(|| panic!("{obj} não tem características"))
    }

    fn zona_de(game: &Game, obj: ObjectId) -> ZoneKind {
        game.state
            .object(obj)
            .map(|o| o.zone.kind)
            .unwrap_or_else(|| panic!("{obj} não existe"))
    }

    fn oferece_ativacao(game: &Game, source: ObjectId) -> bool {
        cast::priority_actions(game, P0)
            .iter()
            .any(|a| matches!(a, Action::ActivateAbility { source: s, .. } if *s == source))
    }

    // -----------------------------------------------------------------------
    // Equipar (CR 702.6)
    // -----------------------------------------------------------------------

    #[test]
    fn equipar_anexa_a_criatura_alvo() {
        let mut game = cena(vec![equipamento(0, 1), criatura(1)], 5);
        let equip = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let urso = spawn(&mut game, 1, ZoneId::BATTLEFIELD);
        let index = indice_da_palavra_chave(&game, equip);

        let acao = Action::ActivateAbility {
            source: equip,
            index,
            targets: vec![TargetChoice::Object(urso)],
            x: 0,
            mana_plan: Vec::new(),
        };
        assert!(
            cast::priority_actions(&game, P0).contains(&acao),
            "a palavra-chave Equipar tem de virar habilidade ativada oferecida"
        );

        if let Err(e) = cast::execute(&mut game, P0, acao) {
            panic!("ativar Equipar falhou: {e}");
        }
        assert_eq!(
            game.state.stack.len(),
            1,
            "CR 602.2a — Equipar usa a pilha como qualquer habilidade ativada"
        );
        assert_eq!(anexado_a(&game, equip), None, "nada anexa antes de resolver");

        resolver_pilha(&mut game);
        assert_eq!(
            anexado_a(&game, equip),
            Some(urso),
            "CR 702.6a — o Equipamento fica anexado à criatura alvo"
        );
        assert!(
            game.state
                .object(urso)
                .is_some_and(|o| o.attachments.contains(&equip)),
            "o vínculo vale dos dois lados: o hospedeiro conhece o anexo"
        );
    }

    #[test]
    fn equipar_de_novo_solta_o_hospedeiro_anterior() {
        let mut game = cena(vec![equipamento(0, 1), criatura(1)], 9);
        let equip = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let primeiro = spawn(&mut game, 1, ZoneId::BATTLEFIELD);
        let segundo = spawn(&mut game, 1, ZoneId::BATTLEFIELD);
        let index = indice_da_palavra_chave(&game, equip);

        for alvo in [primeiro, segundo] {
            let acao = Action::ActivateAbility {
                source: equip,
                index,
                targets: vec![TargetChoice::Object(alvo)],
                x: 0,
                mana_plan: Vec::new(),
            };
            if let Err(e) = cast::execute(&mut game, P0, acao) {
                panic!("ativar Equipar em {alvo} falhou: {e}");
            }
            resolver_pilha(&mut game);
            encher_pool(&mut game, 9);
        }

        assert_eq!(
            anexado_a(&game, equip),
            Some(segundo),
            "o Equipamento passou para o segundo hospedeiro"
        );
        assert!(
            game.state
                .object(primeiro)
                .is_some_and(|o| o.attachments.is_empty()),
            "CR 301.5c — o primeiro hospedeiro foi solto"
        );
    }

    #[test]
    fn equipar_nao_e_oferecido_fora_da_janela_de_feitico() {
        let mut game = cena(vec![equipamento(0, 1), criatura(1)], 5);
        let equip = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        spawn(&mut game, 1, ZoneId::BATTLEFIELD);
        game.state.step = Step::Upkeep;

        assert!(
            !oferece_ativacao(&game, equip),
            "CR 702.6c — Equipar só na janela de feitiço"
        );
    }

    #[test]
    fn equipar_sem_criatura_nao_e_oferecido() {
        let mut game = cena(vec![equipamento(0, 1), criatura(1)], 5);
        let equip = spawn(&mut game, 0, ZoneId::BATTLEFIELD);

        assert!(
            !oferece_ativacao(&game, equip),
            "CR 601.2c — sem criatura sua não há alvo legal para Equipar"
        );
    }

    // -----------------------------------------------------------------------
    // Ciclar (CR 702.29)
    // -----------------------------------------------------------------------

    #[test]
    fn ciclar_descarta_a_carta_como_custo_e_compra_outra() {
        let mut game = cena(vec![ciclador(0, 2)], 5);
        let carta = spawn(&mut game, 0, ZoneId::hand(P0));
        let index = indice_da_palavra_chave(&game, carta);
        let biblioteca_antes = tamanho_da_biblioteca(&game);

        let acao = Action::ActivateAbility {
            source: carta,
            index,
            targets: Vec::new(),
            x: 0,
            mana_plan: Vec::new(),
        };
        assert!(
            cast::priority_actions(&game, P0).contains(&acao),
            "Ciclar tem de ser oferecido como habilidade ativada da mão"
        );

        if let Err(e) = cast::execute(&mut game, P0, acao) {
            panic!("ativar Ciclar falhou: {e}");
        }
        assert_eq!(
            zona_de(&game, carta),
            ZoneKind::Graveyard,
            "CR 702.29a — descartar esta carta é CUSTO, pago na ativação"
        );
        assert_eq!(
            game.state.stack.len(),
            1,
            "a habilidade foi para a pilha depois de a fonte deixar a mão"
        );

        resolver_pilha(&mut game);
        assert_eq!(
            tamanho_da_biblioteca(&game),
            biblioteca_antes - 1,
            "a habilidade resolveu e comprou um card"
        );
    }

    #[test]
    fn ciclar_nao_e_oferecido_fora_da_mao() {
        let mut game = cena(vec![ciclador(0, 2)], 5);
        let carta = spawn(&mut game, 0, ZoneId::BATTLEFIELD);

        assert!(
            !oferece_ativacao(&game, carta),
            "CR 702.29a — ciclar só existe na mão"
        );
    }

    // -----------------------------------------------------------------------
    // Flashback (CR 702.34)
    // -----------------------------------------------------------------------

    #[test]
    fn flashback_lanca_do_cemiterio_pelo_custo_barato_e_exila() {
        // Pool de 3 contra custo impresso {9}: uma ação oferecida já prova que
        // o motor cobrou o custo de flashback, e não o da carta.
        let mut game = cena(vec![com_flashback(0, 9, 1)], 3);
        let carta = spawn(&mut game, 0, ZoneId::graveyard(P0));
        let vida_antes = game.state.player(P0).life;

        let acao = Action::CastSpell {
            object: carta,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        assert!(
            cast::priority_actions(&game, P0).contains(&acao),
            "CR 702.34a — a carta com flashback é lançável do cemitério"
        );

        if let Err(e) = cast::execute(&mut game, P0, acao) {
            panic!("lançar por flashback falhou: {e}");
        }
        assert_eq!(zona_de(&game, carta), ZoneKind::Stack, "a mágica foi à pilha");

        resolver_pilha(&mut game);
        assert_eq!(
            game.state.player(P0).life,
            vida_antes + 3,
            "a mágica resolveu: o efeito impresso aconteceu"
        );
        assert_eq!(
            zona_de(&game, carta),
            ZoneKind::Exile,
            "CR 702.34a — a mágica lançada por flashback é EXILADA, não volta ao cemitério"
        );
    }

    #[test]
    fn carta_com_flashback_lancada_da_mao_vai_para_o_cemiterio() {
        let mut game = cena(vec![com_flashback(0, 1, 1)], 5);
        let carta = spawn(&mut game, 0, ZoneId::hand(P0));

        let acao = Action::CastSpell {
            object: carta,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        if let Err(e) = cast::execute(&mut game, P0, acao) {
            panic!("lançar da mão falhou: {e}");
        }
        resolver_pilha(&mut game);

        assert_eq!(
            zona_de(&game, carta),
            ZoneKind::Graveyard,
            "CR 608.2m — lançada da mão, a mágica vai ao cemitério mesmo tendo flashback"
        );
    }

    /// CR 601.2h — lançamento com custo impagável é desfeito e nunca
    /// aconteceu. O registro de origem do flashback tem de sumir junto: se
    /// ficasse para trás, a mesma carta lançada da mão depois seria exilada
    /// por um lançamento que não existiu.
    #[test]
    fn flashback_revertido_nao_deixa_marca_que_exila_o_proximo_lancamento() {
        let mut game = cena(vec![com_flashback(0, 1, 4)], 0);
        let carta = spawn(&mut game, 0, ZoneId::graveyard(P0));

        let flashback = Action::CastSpell {
            object: carta,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        assert!(
            cast::execute(&mut game, P0, flashback).is_err(),
            "sem mana o flashback de {{4}} não pode ser pago"
        );
        assert_eq!(
            zona_de(&game, carta),
            ZoneKind::Graveyard,
            "o lançamento revertido devolve a carta ao cemitério"
        );

        // A carta volta à mão e é lançada normalmente, pelo custo impresso.
        turn::move_object(&mut game, carta, ZoneId::hand(P0));
        encher_pool(&mut game, 5);
        let normal = Action::CastSpell {
            object: carta,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        if let Err(e) = cast::execute(&mut game, P0, normal) {
            panic!("lançar da mão depois do flashback revertido falhou: {e}");
        }
        resolver_pilha(&mut game);

        assert_eq!(
            zona_de(&game, carta),
            ZoneKind::Graveyard,
            "lançada da mão, a mágica vai ao cemitério — a marca do flashback revertido não sobreviveu"
        );
    }

    #[test]
    fn carta_sem_flashback_nao_e_lancavel_do_cemiterio() {
        let mut def = card(0, "Feitiço Mudo", vec![CardType::Sorcery]);
        def.power = None;
        def.toughness = None;
        def.spell_effect = Some(Effect::GainLife {
            amount: Value::Const(1),
            player: PlayerRef::You,
        });
        let mut game = cena(vec![def], 5);
        let carta = spawn(&mut game, 0, ZoneId::graveyard(P0));

        assert!(
            !cast::priority_actions(&game, P0)
                .iter()
                .any(|a| matches!(a, Action::CastSpell { object, .. } if *object == carta)),
            "sem flashback o cemitério não é zona de lançamento"
        );
        assert_eq!(zona_de(&game, carta), ZoneKind::Graveyard);
    }

    // -----------------------------------------------------------------------
    // Ward (CR 702.21)
    // -----------------------------------------------------------------------

    /// Criatura com ward por um custo genérico.
    fn guardiao(id: u32, ward: u8) -> CardDef {
        let mut def = card(id, "Guardião de Teste", vec![CardType::Creature]);
        def.abilities = vec![Ability::Keyword(Keyword::Ward(Box::new(generico(ward))))];
        def
    }

    /// Feitiço que destrói a criatura alvo. Custo impresso zero de propósito: o
    /// único mana que estes testes cobram é o do ward, e um custo de lançamento
    /// misturaria os dois preços no mesmo pool.
    fn removedor(id: u32) -> CardDef {
        let mut def = card(id, "Remoção de Teste", vec![CardType::Sorcery]);
        def.power = None;
        def.toughness = None;
        def.spell_targets = vec![TargetSpec::single(
            TargetKind::Object(Selector::creatures()),
            "criatura alvo",
        )];
        def.spell_effect = Some(Effect::Destroy {
            target: ObjRef::Target(0),
            no_regeneration: false,
        });
        def
    }

    fn lancar_removedor(game: &mut Game, quem: PlayerId, magica: ObjectId, alvo: ObjectId) {
        let acao = Action::CastSpell {
            object: magica,
            face: 0,
            targets: vec![TargetChoice::Object(alvo)],
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        if let Err(e) = cast::execute(game, quem, acao) {
            panic!("lançar a remoção falhou: {e}");
        }
    }

    /// CR 702.21b — o oponente que não paga o ward tem a mágica anulada, e a
    /// criatura sobrevive. Antes de 24/08/2026 `Keyword::Ward` era palavra que o
    /// compilador emitia e nenhuma linha do motor lia: a remoção resolvia.
    #[test]
    fn ward_anula_a_magica_do_oponente_que_nao_paga() {
        // Pool de P1 vazio contra ward {2}: não pode pagar, e CR 118.5 trata
        // não poder e não querer do mesmo jeito. O feitiço é grátis, então a
        // falta de mana não impede o lançamento — só o pagamento do ward.
        //
        // `encher_pool_de` enche as SEIS reservas (cinco cores + incolor), então
        // pedir "1" daria seis manas e o ward de {2} seria pago sem querer.
        let mut game = cena_do_oponente(vec![guardiao(0, 2), removedor(1)], 0);
        let alvo = spawn_de(&mut game, P0, 0, ZoneId::BATTLEFIELD);
        let magica = spawn_de(&mut game, P1, 1, ZoneId::hand(P1));

        lancar_removedor(&mut game, P1, magica, alvo);
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "alvejar o permanente com ward tem de disparar exatamente um gatilho"
        );

        stack::put_triggers_on_stack(&mut game);
        assert!(
            matches!(
                stack::peek(&game).map(|i| i.kind.clone()),
                Some(StackItemKind::TriggeredAbility { .. })
            ),
            "o gatilho de ward entra ACIMA da mágica que ele vai anular"
        );

        resolver_pilha(&mut game);
        assert_eq!(
            zona_de(&game, alvo),
            ZoneKind::Battlefield,
            "a criatura sobreviveu: a remoção foi anulada pelo ward"
        );
        assert_eq!(
            zona_de(&game, magica),
            ZoneKind::Graveyard,
            "CR 701.5 — a mágica anulada vai para o cemitério do dono"
        );
    }

    /// CR 118.5 — pagar o ward deixa a mágica resolver. `FirstLegalAgent`
    /// responde `Confirm { yes: true }`, que é a primeira ação legal do pedido.
    #[test]
    fn ward_pago_deixa_a_magica_resolver() {
        let mut game = cena_do_oponente(vec![guardiao(0, 2), removedor(1)], 5);
        let alvo = spawn_de(&mut game, P0, 0, ZoneId::BATTLEFIELD);
        let magica = spawn_de(&mut game, P1, 1, ZoneId::hand(P1));
        let pool_antes = game.state.player(P1).mana_pool.total();

        lancar_removedor(&mut game, P1, magica, alvo);
        triggers::collect(&mut game);
        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);

        assert_eq!(
            zona_de(&game, alvo),
            ZoneKind::Graveyard,
            "ward pago não anula nada: a remoção resolveu e destruiu a criatura"
        );
        assert_eq!(
            pool_antes - game.state.player(P1).mana_pool.total(),
            2,
            "o custo de ward {{2}} saiu do pool de quem lançou, e não de outro lugar"
        );
    }

    /// CR 702.21b — ward só olha mágica de OPONENTE. A aura/pump do próprio
    /// controlador não pode anular a si mesma.
    #[test]
    fn ward_nao_dispara_contra_o_proprio_controlador() {
        let mut game = cena(vec![guardiao(0, 2), removedor(1)], 5);
        let alvo = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let magica = spawn(&mut game, 1, ZoneId::hand(P0));

        lancar_removedor(&mut game, P0, magica, alvo);
        triggers::collect(&mut game);

        assert!(
            game.state.pending_triggers.is_empty(),
            "ward do próprio controlador não dispara (CR 702.21b fala de oponente)"
        );
        resolver_pilha(&mut game);
        assert_eq!(
            zona_de(&game, alvo),
            ZoneKind::Graveyard,
            "sem gatilho, a mágica do próprio controlador resolve normalmente"
        );
    }

    /// Ward não impede a escolha do alvo (é o que `query::can_be_targeted`
    /// afirma). O par deste teste vive em `query.rs`; aqui o que se prova é o
    /// outro lado da mesma regra: o alvo é aceito e o preço vem depois.
    #[test]
    fn ward_nao_impede_o_lancamento_da_magica() {
        let mut game = cena_do_oponente(vec![guardiao(0, 2), removedor(1)], 0);
        let alvo = spawn_de(&mut game, P0, 0, ZoneId::BATTLEFIELD);
        let magica = spawn_de(&mut game, P1, 1, ZoneId::hand(P1));

        let acao = Action::CastSpell {
            object: magica,
            face: 0,
            targets: vec![TargetChoice::Object(alvo)],
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        assert!(
            cast::priority_actions(&game, P1).contains(&acao),
            "CR 702.21b — ward não é hexproof: o alvo continua legal na hora de lançar"
        );
    }

    // -----------------------------------------------------------------------
    // Exaltar (CR 702.83)
    // -----------------------------------------------------------------------

    /// CR 702.83a — exaltar mora em QUALQUER permanente, e quem cresce é a
    /// criatura que atacou sozinha, não a fonte.
    ///
    /// O teste de fidelidade contra o catálogo usa Akrasan Squire, que é uma
    /// criatura com exaltar: lá, fonte e atacante são o mesmo objeto, e um
    /// `ObjRef::SelfObject` errado passaria despercebido. Aqui a fonte é um
    /// encantamento, que nem P/T tem — se o motor pumpasse a fonte, nada
    /// aconteceria com a atacante e o assert cairia.
    #[test]
    fn exaltar_em_encantamento_cresce_a_atacante_e_nao_a_fonte() {
        let mut fonte = card(0, "Sigilo de Teste", vec![CardType::Enchantment]);
        fonte.power = None;
        fonte.toughness = None;
        fonte.abilities = vec![Ability::Keyword(Keyword::Exalted)];

        let mut game = cena(vec![fonte, criatura(1)], 0);
        let _sigilo = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let urso = spawn(&mut game, 1, ZoneId::BATTLEFIELD);
        let antes = forca_de(&game, urso);

        game.state
            .emit(GameEvent::AttackersDeclared { attackers: vec![urso] });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "o encantamento com exaltar dispara quando a criatura ataca sozinha"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(
            forca_de(&game, urso),
            antes + 1,
            "quem recebe +1/+1 é a atacante (CR 702.83a), e não o permanente com exaltar"
        );
    }

    // -----------------------------------------------------------------------
    // Aniquilador (CR 702.108)
    // -----------------------------------------------------------------------

    /// CR 702.108a — atacar dispara o gatilho, e quem sacrifica é o
    /// DEFENSOR (`P1`), não o atacante (`P0`) nem os dois: é exatamente a
    /// degradação que `ir::PlayerRef::TriggerPlayer` documenta evitar —
    /// escrito como `Opponents` cobraria de quem ataca também numa mesa de
    /// mais de dois.
    ///
    /// A prova contra a carta real do catálogo (Eldrazi Ravager) mora em
    /// `crates/mtg-core/tests/interactions_annihilator.rs`; aqui o teste
    /// sintético isola o `TriggeredAbility` que `derived::annihilator`
    /// produz, sem depender do `data/catalog.db` estar presente.
    #[test]
    fn aniquilador_faz_o_defensor_sacrificar_ao_atacar() {
        let mut fonte = card(0, "Ravager de Teste", vec![CardType::Creature]);
        fonte.abilities = vec![Ability::Keyword(Keyword::Annihilator(2))];
        let mut game = cena(
            vec![
                fonte,
                criatura(1),
                criatura(2),
                criatura(3),
            ],
            0,
        );
        let atacante = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        // Três permanentes do defensor: o aniquilador 2 só pode levar dois,
        // e o terceiro sobrando é o controle de que o efeito não zera o
        // campo inteiro por engano.
        let alvo_a = spawn_de(&mut game, P1, 1, ZoneId::BATTLEFIELD);
        let alvo_b = spawn_de(&mut game, P1, 2, ZoneId::BATTLEFIELD);
        let sobra = spawn_de(&mut game, P1, 3, ZoneId::BATTLEFIELD);

        game.state
            .emit(GameEvent::Attacked { object: atacante, defender: Defender::Player(P1) });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "aniquilador dispara quando a criatura ataca um jogador"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);

        let restantes = [alvo_a, alvo_b, sobra]
            .into_iter()
            .filter(|&o| zona_de(&game, o) == ZoneKind::Battlefield)
            .count();
        assert_eq!(
            restantes, 1,
            "aniquilador 2 sacrifica exatamente dois dos três permanentes do defensor"
        );
        assert_eq!(
            zona_de(&game, atacante),
            ZoneKind::Battlefield,
            "quem sacrifica é o defensor — o próprio atacante não sai do campo"
        );
    }

    /// Sem `TriggerPlayer` legível, `query::players_of` resolve a variante
    /// para lista VAZIA (CR 608.2b não define "o jogador defensor" quando o
    /// defensor é um planeswalker/batalha e o IR de hoje só nomeia esse
    /// jogador para `Defender::Player`) — e é essa lista vazia que garante
    /// que ninguém sacrifica por engano, em vez do gatilho degradar
    /// silenciosamente para `Opponents` e cobrar dos jogadores errados numa
    /// mesa de mais de dois.
    #[test]
    fn aniquilador_nao_cobra_de_ninguem_ao_atacar_planeswalker() {
        let mut fonte = card(0, "Ravager de Teste", vec![CardType::Creature]);
        fonte.abilities = vec![Ability::Keyword(Keyword::Annihilator(2))];
        let mut game = cena(vec![fonte, criatura(1)], 0);
        let atacante = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let permanente_do_defensor = spawn_de(&mut game, P1, 1, ZoneId::BATTLEFIELD);

        game.state.emit(GameEvent::Attacked {
            object: atacante,
            defender: Defender::Planeswalker(ObjectId(999)),
        });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "o gatilho de ataque dispara igual — o filtro é `IsSelf`, não olha o defensor"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);

        assert_eq!(
            zona_de(&game, permanente_do_defensor),
            ZoneKind::Battlefield,
            "sem jogador nomeado, `Effect::Sacrifice` não tem alvo e não sacrifica nada"
        );
    }

    // -----------------------------------------------------------------------
    // Teto de ativações por turno (CR 602.5f)
    // -----------------------------------------------------------------------

    #[test]
    fn uses_per_turn_volta_a_permitir_ativacao_no_turno_seguinte() {
        let mut def = card(0, "Fonte de Teste", vec![CardType::Artifact]);
        def.power = None;
        def.toughness = None;
        def.abilities = vec![Ability::Activated(ActivatedAbility {
            cost: Cost::Free,
            targets: Vec::new(),
            effect: Effect::GainLife {
                amount: Value::Const(1),
                player: PlayerRef::You,
            },
            timing: TimingRestriction::Instant,
            restriction: Condition::Always,
            uses_per_turn: Some(1),
            loyalty_change: None,
            text: "Ative somente uma vez a cada turno.".to_string(),
        })];
        let mut game = cena(vec![def], 5);
        let fonte = spawn(&mut game, 0, ZoneId::BATTLEFIELD);

        let acao = Action::ActivateAbility {
            source: fonte,
            index: 0,
            targets: Vec::new(),
            x: 0,
            mana_plan: Vec::new(),
        };
        assert!(
            cast::priority_actions(&game, P0).contains(&acao),
            "a habilidade começa disponível"
        );
        if let Err(e) = cast::execute(&mut game, P0, acao.clone()) {
            panic!("primeira ativação falhou: {e}");
        }
        resolver_pilha(&mut game);
        assert!(
            !cast::priority_actions(&game, P0).contains(&acao),
            "CR 602.5f — a segunda ativação no MESMO turno é ilegal"
        );

        game.state.emit(GameEvent::TurnBegan { player: P0, turn: 2 });
        triggers::collect(&mut game);

        assert!(
            cast::priority_actions(&game, P0).contains(&acao),
            "no turno seguinte o teto zera e a habilidade volta a ser ativável"
        );
    }

    // -----------------------------------------------------------------------
    // Bushido (CR 702.45)
    // -----------------------------------------------------------------------

    fn resistencia_de(game: &Game, obj: ObjectId) -> i32 {
        layers::characteristics(game, obj)
            .map(|ch| ch.toughness)
            .unwrap_or_else(|| panic!("{obj} não tem características"))
    }

    fn com_bushido(id: u32, n: u8) -> CardDef {
        let mut def = card(id, "Samurai de Teste", vec![CardType::Creature]);
        def.abilities = vec![Ability::Keyword(Keyword::Bushido(n))];
        def
    }

    /// Numai Outcast: bloquear é uma das duas metades da frase — quem ganha
    /// o bônus é a BLOQUEADORA.
    #[test]
    fn bushido_da_bonus_a_quem_bloqueia() {
        let mut game = cena(vec![com_bushido(0, 2), criatura(1)], 0);
        let atacante = spawn_de(&mut game, P1, 1, ZoneId::BATTLEFIELD);
        let bloqueadora = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let (poder_antes, resistencia_antes) =
            (forca_de(&game, bloqueadora), resistencia_de(&game, bloqueadora));

        game.state
            .emit(GameEvent::Blocked { attacker: atacante, blockers: vec![bloqueadora] });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "bushido dispara quando a criatura bloqueia"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(forca_de(&game, bloqueadora), poder_antes + 2, "CR 702.45a — +N/+N");
        assert_eq!(resistencia_de(&game, bloqueadora), resistencia_antes + 2);
    }

    /// Nezumi Ronin: a outra metade — quem ganha o bônus é a ATACANTE que se
    /// tornou bloqueada, não quem a bloqueou.
    #[test]
    fn bushido_da_bonus_a_quem_e_bloqueada() {
        let mut game = cena(vec![com_bushido(0, 1), criatura(1)], 0);
        let atacante = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let bloqueadora = spawn_de(&mut game, P1, 1, ZoneId::BATTLEFIELD);
        let poder_antes = forca_de(&game, atacante);
        let poder_bloqueadora_antes = forca_de(&game, bloqueadora);

        game.state
            .emit(GameEvent::Blocked { attacker: atacante, blockers: vec![bloqueadora] });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "bushido dispara quando a criatura se torna bloqueada"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(forca_de(&game, atacante), poder_antes + 1, "CR 702.45a — +N/+N");
        assert_eq!(
            forca_de(&game, bloqueadora),
            poder_bloqueadora_antes,
            "a bloqueadora sem bushido não muda"
        );
    }

    // -----------------------------------------------------------------------
    // Rampage (CR 702.23)
    // -----------------------------------------------------------------------

    fn com_rampage(id: u32, n: u8) -> CardDef {
        let mut def = card(id, "Gigante de Teste", vec![CardType::Creature]);
        def.abilities = vec![Ability::Keyword(Keyword::Rampage(n))];
        def
    }

    /// Craw Giant: três bloqueadoras contra rampage 1 dá +2/+2 — duas ALÉM da
    /// primeira, cada uma valendo N.
    #[test]
    fn rampage_escala_por_bloqueadora_alem_da_primeira() {
        let mut game = cena(vec![com_rampage(0, 1), criatura(1), criatura(2), criatura(3)], 0);
        let atacante = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let b1 = spawn_de(&mut game, P1, 1, ZoneId::BATTLEFIELD);
        let b2 = spawn_de(&mut game, P1, 2, ZoneId::BATTLEFIELD);
        let b3 = spawn_de(&mut game, P1, 3, ZoneId::BATTLEFIELD);
        let poder_antes = forca_de(&game, atacante);

        game.state
            .emit(GameEvent::Blocked { attacker: atacante, blockers: vec![b1, b2, b3] });
        triggers::collect(&mut game);
        assert_eq!(game.state.pending_triggers.len(), 1);

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(
            forca_de(&game, atacante),
            poder_antes + 2,
            "CR 702.23a — (3 bloqueadoras − 1) × rampage 1 = +2/+2"
        );
    }

    /// Bloqueada por uma só criatura: o gatilho dispara (CR 702.23a não exige
    /// "mais de uma"), mas (1 − 1) × N é zero — nenhum bônus visível.
    #[test]
    fn rampage_bloqueada_por_uma_so_nao_muda_o_poder() {
        let mut game = cena(vec![com_rampage(0, 2), criatura(1)], 0);
        let atacante = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let bloqueadora = spawn_de(&mut game, P1, 1, ZoneId::BATTLEFIELD);
        let poder_antes = forca_de(&game, atacante);

        game.state
            .emit(GameEvent::Blocked { attacker: atacante, blockers: vec![bloqueadora] });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "o gatilho dispara mesmo com uma bloqueadora só"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(forca_de(&game, atacante), poder_antes, "(1 − 1) × 2 = 0");
    }

    // -----------------------------------------------------------------------
    // Evolve (CR 702.100)
    // -----------------------------------------------------------------------

    fn com_evolve(id: u32) -> CardDef {
        let mut def = card(id, "Larva de Teste", vec![CardType::Creature]);
        def.abilities = vec![Ability::Keyword(Keyword::Evolve)];
        def
    }

    fn maior(id: u32, poder: i32, resistencia: i32) -> CardDef {
        let mut def = card(id, "Fera de Teste", vec![CardType::Creature]);
        def.power = Some(poder);
        def.toughness = Some(resistencia);
        def
    }

    /// Adaptive Snapjaw: uma criatura maior que ela entra sob seu controle —
    /// ganha um marcador +1/+1. `spawn_de` já limpa a fila de eventos ao
    /// terminar (documentado no cabeçalho da função), então o evento de
    /// entrada da SEGUNDA criatura é reemitido à mão, do mesmo jeito que
    /// `aniquilador_faz_o_defensor_sacrificar_ao_atacar` reemite `Attacked`.
    #[test]
    fn evolve_poe_marcador_quando_criatura_maior_entra() {
        let mut game = cena(vec![com_evolve(0), maior(1, 3, 3)], 0);
        let evoluidora = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let contador_antes = game.state.object(evoluidora).map(|o| o.counter(&CounterKind::PlusOnePlusOne));
        assert_eq!(contador_antes, Some(0));

        let maior_criatura = spawn(&mut game, 1, ZoneId::BATTLEFIELD);
        game.state.emit(GameEvent::EnteredBattlefield { object: maior_criatura, controller: P0 });
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "evolve dispara quando uma criatura maior entra sob seu controle"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(
            game.state.object(evoluidora).map(|o| o.counter(&CounterKind::PlusOnePlusOne)),
            Some(1),
            "CR 702.100a — marcador +1/+1"
        );
    }

    /// Uma criatura do MESMO tamanho não é "maior" — nem em poder, nem em
    /// resistência — e o gatilho não dispara.
    #[test]
    fn evolve_nao_dispara_para_criatura_do_mesmo_tamanho() {
        let mut game = cena(vec![com_evolve(0), criatura(1)], 0);
        let evoluidora = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let outra = spawn(&mut game, 1, ZoneId::BATTLEFIELD);

        game.state.emit(GameEvent::EnteredBattlefield { object: outra, controller: P0 });
        triggers::collect(&mut game);
        assert!(
            game.state.pending_triggers.is_empty(),
            "1/1 entrando não é maior que a 1/1 com evolve"
        );
        assert_eq!(game.state.object(evoluidora).map(|o| o.counter(&CounterKind::PlusOnePlusOne)), Some(0));
    }

    // -----------------------------------------------------------------------
    // Modular (CR 702.43)
    // -----------------------------------------------------------------------

    fn com_modular(id: u32, n: u8) -> CardDef {
        let mut def = card(id, "Arcbound de Teste", vec![CardType::Artifact, CardType::Creature]);
        def.abilities = vec![Ability::Keyword(Keyword::Modular(n))];
        def
    }

    fn criatura_artefato(id: u32) -> CardDef {
        card(id, "Servo de Teste", vec![CardType::Artifact, CardType::Creature])
    }

    /// Arcbound Whelp: entra com N marcadores +1/+1 — a metade de ENTRAR,
    /// pela mesma porta de substituição que Riot usa.
    #[test]
    fn modular_entra_com_marcadores() {
        let mut game = cena(vec![com_modular(0, 3)], 0);
        let engrenagem = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        assert_eq!(
            game.state.object(engrenagem).map(|o| o.counter(&CounterKind::PlusOnePlusOne)),
            Some(3),
            "CR 702.43a — entra com N marcadores +1/+1"
        );
    }

    /// A metade de MORRER: os marcadores vão para outra criatura-artefato
    /// alvo. `Value::CountersOn(TriggerObject, ..)` lê o retrato de última
    /// existência (CR 603.6d) — os marcadores já sumiram do objeto morto
    /// (CR 121.5) quando o efeito resolve.
    #[test]
    fn modular_move_marcadores_ao_morrer() {
        let mut game = cena(vec![com_modular(0, 2), criatura_artefato(1)], 0);
        let engrenagem = spawn(&mut game, 0, ZoneId::BATTLEFIELD);
        let alvo = spawn(&mut game, 1, ZoneId::BATTLEFIELD);

        turn::move_object(&mut game, engrenagem, ZoneId::graveyard(P0));
        triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "morrer dispara o gatilho opcional de mover os marcadores"
        );

        stack::put_triggers_on_stack(&mut game);
        resolver_pilha(&mut game);
        assert_eq!(
            game.state.object(alvo).map(|o| o.counter(&CounterKind::PlusOnePlusOne)),
            Some(2),
            "os dois marcadores +1/+1 migraram para o alvo"
        );
    }

    /// Sem criatura-artefato em jogo para receber os marcadores, o gatilho
    /// não tem alvo legal e `stack::prepare_trigger` o descarta (CR 603.3d) —
    /// nada quebra, e a pilha continua vazia.
    #[test]
    fn modular_sem_alvo_legal_nao_poe_nada_na_pilha() {
        let mut game = cena(vec![com_modular(0, 2)], 0);
        let engrenagem = spawn(&mut game, 0, ZoneId::BATTLEFIELD);

        turn::move_object(&mut game, engrenagem, ZoneId::graveyard(P0));
        triggers::collect(&mut game);
        assert_eq!(game.state.pending_triggers.len(), 1);

        stack::put_triggers_on_stack(&mut game);
        assert!(
            game.state.stack.is_empty(),
            "sem criatura-artefato para alvejar, o gatilho é removido, não crasha"
        );
    }
}

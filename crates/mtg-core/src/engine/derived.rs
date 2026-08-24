//! Habilidades que a carta tem sem que ninguém as tenha escrito.
//!
//! Uma palavra-chave como Equipar ou Ciclar **é** uma habilidade ativada: a
//! regra manda o jogo tratá-la como se o texto completo estivesse impresso
//! (CR 702.6a, CR 702.29a). O compilador de oráculo guarda essas palavras em
//! `Ability::Keyword`, e até aqui o motor lia e ignorava — o equipamento
//! entrava no campo e ficava inerte, a carta com ciclar era só uma carta cara.
//!
//! Este módulo é a tradução, e é deliberadamente a ÚNICA: em vez de inventar
//! uma segunda porta de ativação, ele devolve uma `ActivatedAbility` normal
//! que percorre o encanamento que já existe (`cast::activate_ability`,
//! `stack::push_activated`, `resolve::resolve_effect`). O índice da habilidade
//! derivada é o índice da própria palavra-chave na lista de habilidades da
//! carta, então `StackItemKind::ActivatedAbility { source, index }` continua
//! apontando para o lugar certo depois que a fonte muda de zona.
//!
//! O que **não** mora aqui: Flashback. Flashback não é habilidade ativada, é
//! permissão de lançar uma mágica de outra zona por outro custo (CR 702.34a),
//! e por isso vive em `cast` (enumeração/custo) e em `stack` (destino).
use crate::card::{Ability, ActivatedAbility};
use crate::ir::{
    Condition, Cost, Effect, Keyword, ObjRef, PlayerRef, Selector, TargetKind, TargetSpec,
    TimingRestriction, Value,
};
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
    //! Cada caso manda o motor rodar de verdade — enumera a ação, paga o
    //! custo, resolve da pilha — porque o defeito que estas palavras-chave
    //! tinham era exatamente "o tipo existe e nada acontece".
    use super::*;
    use crate::action::{Action, TargetChoice};
    use crate::card::CardDef;
    use crate::engine::stack::testkit::{card, game_with};
    use crate::engine::{cast, stack, triggers, turn, Game};
    use crate::event::{GameEvent, Step};
    use crate::ids::{CardDefId, ObjectId, PlayerId};
    use crate::mana::{ManaCost, ManaSymbol};
    use crate::types::CardType;
    use crate::zone::ZoneId;

    const P0: PlayerId = PlayerId::P0;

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
        let pool = &mut game.state.player_mut(P0).mana_pool;
        pool.colored = [mana; 5];
        pool.colorless = mana;
    }

    /// Tira um objeto da biblioteca, troca a carta dele pela pedida e o põe na
    /// zona. Trocar o `CardDefId` é o caminho curto para ter objetos de cartas
    /// diferentes num deck montado com uma carta só.
    fn spawn(game: &mut Game, card_id: u32, zona: ZoneId) -> ObjectId {
        let id = turn::zone_objects(game, ZoneId::library(P0))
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
}

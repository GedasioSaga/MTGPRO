#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Família F4 (ficha e marcador) em scripts inteiros. Scripts e tokenscripts
//! escritos à mão, com nomes inventados: nada do Forge entra no repositório.
use std::collections::HashMap;

use mtg_core::card::{Ability, ReplacementEvent};
use mtg_core::ir::{Effect, Filter, ObjRef, PlayerRef, Selector, TargetKind, Value, ZoneScope};
use mtg_core::types::{CardType, CounterKind};
use mtg_forge_ir::ficha::FonteFichas;
use mtg_forge_ir::{parse_script, traduzir_face, traduzir_face_com, Recusa, Traducao};

struct Fichas(HashMap<&'static str, &'static str>);

impl FonteFichas for Fichas {
    fn ficha(&self, nome: &str) -> Option<&str> {
        self.0.get(nome).copied()
    }
}

fn fichas() -> Fichas {
    Fichas(HashMap::from([
        ("w_1_1_soldado", "Name:Soldado Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldado\nPT:1/1\nOracle:\n"),
        ("u_1_1_voador", "Name:Voador Token\nManaCost:no cost\nColors:blue\nTypes:Artifact Creature Voador\nPT:1/1\nK:Flying\nOracle:Flying\n"),
        (
            "c_a_clue_draw",
            "Name:Clue Token\nManaCost:no cost\nTypes:Artifact Clue\n\
             A:AB$ Draw | Cost$ 2 Sac<1/CARDNAME/this token> | NumCards$ 1 | SpellDescription$ Draw a card.\n\
             SVar:SacMe:1\nOracle:{2}, Sacrifice this token: Draw a card.\n",
        ),
    ]))
}

fn traduz(script: &str) -> Result<Traducao, Recusa> {
    let s = parse_script(script);
    let f = fichas();
    traduzir_face_com(&s.faces[0], &f)
}

fn efeito(script: &str) -> Effect {
    traduz(script).unwrap().spell_effect.unwrap()
}

#[test]
fn ficha_simples_com_quantidade_e_dono() {
    let e = efeito(
        "Name:Alarme Inventado\nManaCost:2 W\nTypes:Instant\n\
         A:SP$ Token | TokenAmount$ 2 | TokenScript$ w_1_1_soldado | TokenOwner$ You | SpellDescription$ x\n\
         Oracle:Create two 1/1 white Soldado creature tokens.\n",
    );
    let Effect::CreateToken { spec, count, controller } = e else { panic!("esperava CreateToken: {e:?}") };
    assert_eq!(spec.name, "Soldado");
    assert_eq!(count, Value::Const(2));
    assert_eq!(controller, PlayerRef::You);
}

#[test]
fn artefato_criatura_e_artefato_de_verdade() {
    // O compilador de oráculo escreve "Artifact" como subtipo nesta forma
    // (achado do portão); o Forge diz o tipo, e é o certo.
    let Effect::CreateToken { spec, .. } =
        efeito("Name:A\nManaCost:1 U\nTypes:Sorcery\nA:SP$ Token | TokenScript$ u_1_1_voador\nOracle:x\n")
    else {
        panic!("esperava CreateToken")
    };
    assert_eq!(spec.type_line.types, vec![CardType::Artifact, CardType::Creature]);
    assert_eq!(spec.type_line.subtypes, vec!["Voador".to_string()]);
    assert_eq!(spec.keywords, vec![mtg_core::ir::Keyword::Flying]);
}

#[test]
fn ficha_virada_usa_a_substituicao_da_propria_ficha() {
    let t = traduz("Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado | TokenTapped$ True\nOracle:x\n")
        .unwrap();
    let Some(Effect::CreateToken { spec, .. }) = t.spell_effect else { panic!("esperava CreateToken") };
    let [Ability::Replacement(r)] = spec.abilities.as_slice() else { panic!("esperava a substituição: {:?}", spec.abilities) };
    assert_eq!(r.event, ReplacementEvent::EntersTapped);
    assert!(t.pecas.contains("API:Token/TokenTapped"), "virada é peça própria: {:?}", t.pecas);
}

#[test]
fn alvo_de_jogador_cria_para_o_alvo() {
    let t = traduz(
        "Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado | ValidTgts$ Opponent | TokenOwner$ Targeted\nOracle:x\n",
    )
    .unwrap();
    assert!(matches!(t.spell_effect, Some(Effect::CreateToken { controller: PlayerRef::Target(0), .. })));
    assert_eq!(t.spell_targets.len(), 1);
}

#[test]
fn investigar_le_o_clue_do_tokenscript() {
    let Effect::CreateToken { spec, count, controller } =
        efeito("Name:A\nManaCost:U\nTypes:Instant\nA:SP$ Investigate | Num$ 2\nOracle:Investigate twice.\n")
    else {
        panic!("esperava CreateToken")
    };
    assert_eq!(spec.name, "Clue");
    assert_eq!(spec.type_line.types, vec![CardType::Artifact]);
    assert_eq!(count, Value::Const(2));
    assert_eq!(controller, PlayerRef::You);
    let [Ability::Activated(a)] = spec.abilities.as_slice() else { panic!("Clue tem uma ativada") };
    assert_eq!(a.effect, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You });
}

#[test]
fn sem_fonte_de_fichas_a_ficha_recusa() {
    let s = parse_script("Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado\nOracle:x\n");
    assert_eq!(traduzir_face(&s.faces[0]).unwrap_err().peca, mtg_forge_ir::ficha::PECA_FICHA);
}

#[test]
fn marcador_em_si_em_alvo_e_em_todos() {
    // Sem alvo nem Defined$: a própria carta (padrão do Forge).
    let t = traduz(
        "Name:Leao Inventado\nManaCost:1 W\nTypes:Creature Cat\nPT:2/2\n\
         A:AB$ PutCounter | Cost$ 1 W | CounterType$ P1P1 | CounterNum$ 1\nOracle:x\n",
    )
    .unwrap();
    let Ability::Activated(a) = &t.abilities[0] else { panic!("esperava ativada") };
    assert_eq!(a.effect, Effect::AddCounters { target: ObjRef::SelfObject, kind: CounterKind::PlusOnePlusOne, count: Value::Const(1) });

    let e = efeito("Name:A\nManaCost:G\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 2\nOracle:x\n");
    assert_eq!(e, Effect::AddCounters { target: ObjRef::Target(0), kind: CounterKind::MinusOneMinusOne, count: Value::Const(2) });

    let e = efeito("Name:A\nManaCost:G\nTypes:Sorcery\nA:SP$ PutCounterAll | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1\nOracle:x\n");
    let sel = Selector { zone: ZoneScope::Battlefield, filter: Filter::HasType(CardType::Creature), owner_scope: Some(PlayerRef::You), max: None };
    assert_eq!(e, Effect::AddCounters { target: ObjRef::All(sel), kind: CounterKind::PlusOnePlusOne, count: Value::Const(1) });
}

#[test]
fn alvo_contado_vira_um_elo_por_posicao() {
    let t = traduz(
        "Name:A\nManaCost:G\nTypes:Sorcery\n\
         A:SP$ PutCounter | ValidTgts$ Creature | TgtPrompt$ Select up to two target creatures | TargetMin$ 0 | TargetMax$ 2 | CounterType$ P1P1 | CounterNum$ 1\nOracle:x\n",
    )
    .unwrap();
    let um = |i| Effect::AddCounters { target: ObjRef::Target(i), kind: CounterKind::PlusOnePlusOne, count: Value::Const(1) };
    assert_eq!(t.spell_effect, Some(Effect::Sequence(vec![um(0), um(1)])));
    assert_eq!((t.spell_targets.len(), t.spell_targets[0].min, t.spell_targets[0].max), (1, 0, 2));
    // "up to one": uma posição só, sem Sequence.
    let t = traduz(
        "Name:A\nManaCost:G\nTypes:Sorcery\nA:SP$ PutCounter | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | CounterType$ P1P1\nOracle:x\n",
    )
    .unwrap();
    assert_eq!(t.spell_effect, Some(um(0)));
    assert!(t.spell_targets[0].is_optional());
}

#[test]
fn ficha_para_cada_oponente() {
    let e = efeito("Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado | TokenOwner$ Opponent\nOracle:x\n");
    assert!(matches!(e, Effect::CreateToken { controller: PlayerRef::Opponents, .. }), "{e:?}");
}

#[test]
fn tirar_todos_e_dobrar_leem_o_que_o_objeto_tem() {
    let e = efeito("Name:A\nManaCost:B\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ All\nOracle:x\n");
    assert_eq!(
        e,
        Effect::RemoveCounters {
            target: ObjRef::Target(0),
            kind: CounterKind::PlusOnePlusOne,
            count: Value::CountersOn(ObjRef::Target(0), CounterKind::PlusOnePlusOne)
        }
    );
    let e = efeito("Name:A\nManaCost:G\nTypes:Instant\nA:SP$ MultiplyCounter | Defined$ Valid Creature.YouCtrl | CounterType$ P1P1\nOracle:x\n");
    let Effect::ForEach { over, do_ } = e else { panic!("dobrar em todos é ForEach") };
    assert_eq!(over.owner_scope, Some(PlayerRef::You));
    assert_eq!(
        *do_,
        Effect::AddCounters {
            target: ObjRef::Selected,
            kind: CounterKind::PlusOnePlusOne,
            count: Value::CountersOn(ObjRef::Selected, CounterKind::PlusOnePlusOne)
        }
    );
}

#[test]
fn copia_de_alvo() {
    let t = traduz("Name:A\nManaCost:2 U\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature.YouCtrl | NonLegendary$ True\nOracle:x\n").unwrap();
    let Some(Effect::CreateTokenCopy { source, controller, modifiers }) = t.spell_effect else { panic!("esperava cópia") };
    assert_eq!(source, ObjRef::Target(0));
    assert_eq!(controller, PlayerRef::You);
    assert!(modifiers.not_legendary);
    assert!(matches!(t.spell_targets[0].kind, TargetKind::Object(_)));
}

#[test]
fn recusas_da_familia_tem_a_peca_certa() {
    let r = |s: &str| traduz(s).unwrap_err().peca;
    // Monstrosity$ vem sem CounterType$: a recusa é o parâmetro especial.
    assert_eq!(
        r("Name:A\nManaCost:G\nTypes:Creature Beast\nPT:3/3\nA:AB$ PutCounter | Cost$ 5 G | Monstrosity$ True | CounterNum$ 3\nOracle:x\n"),
        "API:PutCounter/Monstrosity"
    );
    assert_eq!(r("Name:A\nManaCost:G\nTypes:Sorcery\nA:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2\nOracle:x\n"), "Marcador:ENERGY");
    assert_eq!(
        r("Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado | TokenOwner$ TriggeredCardController\nOracle:x\n"),
        "API:Token/TokenOwner"
    );
    // Alvo contado só com número literal; Targeted depois dele não aponta
    // para "os dois alvos".
    assert_eq!(
        r("Name:A\nManaCost:G\nTypes:Sorcery\nA:SP$ PutCounter | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ X | CounterType$ P1P1\nOracle:x\n"),
        "API:PutCounter/TargetMax"
    );
    assert_eq!(
        r("Name:A\nManaCost:G\nTypes:Sorcery\nA:SP$ PutCounter | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | CounterType$ P1P1 | SubAbility$ D\n\
           SVar:D:DB$ Destroy | Defined$ Targeted\nOracle:x\n"),
        "Def:Targeted"
    );
    assert_eq!(r("Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ nao_existe\nOracle:x\n"), mtg_forge_ir::ficha::PECA_FICHA);
    assert_eq!(
        r("Name:A\nManaCost:W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado | RememberTokens$ True\nOracle:x\n"),
        "API:Token/RememberTokens"
    );
    assert_eq!(
        r("Name:A\nManaCost:U\nTypes:Sorcery\nA:SP$ CopyPermanent | Defined$ Self | NumCopies$ 2\nOracle:x\n"),
        "API:CopyPermanent/NumCopies"
    );
    // Quantidade calculada é peça de Cnt:. Cnt:xPaid ganhou regra na família F1
    // (merge da Fase 3), então a quantidade X agora traduz e a peça aparece.
    let x = traduz("Name:A\nManaCost:X W\nTypes:Sorcery\nA:SP$ Token | TokenScript$ w_1_1_soldado | TokenAmount$ X\nSVar:X:Count$xPaid\nOracle:x\n").unwrap();
    assert!(x.pecas.contains("Cnt:xPaid"));
}

#[test]
fn entrada_hostil_da_familia_nao_entra_em_panico() {
    for corpo in [
        "SP$ Token | TokenScript$ ,",
        "SP$ Token | TokenScript$ w_1_1_soldado | TokenAmount$ 99999999999",
        "SP$ PutCounter | CounterType$",
        "SP$ RemoveCounter | CounterType$ P1P1 | CounterNum$ -1",
        "SP$ MultiplyCounter | Defined$ Valid",
        "SP$ PutCounterAll | ValidCards$ ,, | CounterType$ P1P1",
    ] {
        let _ = traduz(&format!("Name:A\nManaCost:W\nTypes:Sorcery\nA:{corpo}\nOracle:x\n"));
    }
}

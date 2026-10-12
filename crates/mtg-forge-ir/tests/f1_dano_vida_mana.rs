#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Família F1 (dano, vida, descarte, moinho, scry, surveil, mana): scripts
//! inteiros escritos à mão, com nomes inventados — nenhum arquivo do Forge
//! entra no repositório. Cada forma é a que o compilador emite para o mesmo
//! texto (medida no `definition` do gabarito).
use mtg_core::card::{Ability, ManaProduction};
use mtg_core::ir::{Cost, Effect, Filter, ObjRef, PlayerRef, Selector, TargetKind, Value};
use mtg_core::mana::{Color, ManaSymbol};
use mtg_core::types::CardType;
use mtg_forge_ir::{traduzir_script, Recusa};

fn magica(corpo: &str) -> Result<(Effect, Vec<mtg_core::ir::TargetSpec>), Recusa> {
    magica_com_oraculo(corpo, "Target player x.")
}

fn magica_com_oraculo(corpo: &str, oraculo: &str) -> Result<(Effect, Vec<mtg_core::ir::TargetSpec>), Recusa> {
    let script = format!("Name:Teste Inventado\nManaCost:2 R\nTypes:Sorcery\n{corpo}\nOracle:{oraculo}\n");
    let (_, t) = traduzir_script(&script)?;
    Ok((t.spell_effect.unwrap(), t.spell_targets))
}

fn artefato(linhas: &str) -> Result<Vec<Ability>, Recusa> {
    let script = format!("Name:Pedra Inventada\nManaCost:2\nTypes:Artifact\n{linhas}\nOracle:x\n");
    traduzir_script(&script).map(|(_, t)| t.abilities)
}

fn mana(a: &Ability) -> &mtg_core::card::ManaAbility {
    let Ability::Mana(m) = a else { panic!("esperava habilidade de mana: {a:?}") };
    m
}

// --- dano --------------------------------------------------------------

#[test]
fn dano_a_cada_um_de_ate_dois_alvos_e_um_dealdamage_por_posicao() {
    let (e, alvos) =
        magica("A:SP$ DealDamage | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | NumDmg$ 1 | SpellDescription$ x").unwrap();
    assert_eq!(
        e,
        Effect::Sequence(vec![
            Effect::DealDamage { amount: Value::Const(1), target: ObjRef::Target(0) },
            Effect::DealDamage { amount: Value::Const(1), target: ObjRef::Target(1) },
        ])
    );
    assert_eq!(alvos.len(), 1, "um spec contado, não dois");
    assert_eq!((alvos[0].min, alvos[0].max), (0, 2));
}

#[test]
fn ate_um_alvo_tem_a_mesma_forma_de_um_alvo() {
    let (e, alvos) =
        magica("A:SP$ DealDamage | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | NumDmg$ 3 | SpellDescription$ x").unwrap();
    assert_eq!(e, Effect::DealDamage { amount: Value::Const(3), target: ObjRef::Target(0) });
    assert_eq!((alvos[0].min, alvos[0].max), (0, 1));
}

#[test]
fn dano_dividido_vira_dividedamage_sobre_as_posicoes() {
    let (e, alvos) = magica(
        "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | TargetMin$ 1 | TargetMax$ 3 | DividedAsYouChoose$ 3 | SpellDescription$ x",
    )
    .unwrap();
    assert_eq!(e, Effect::DivideDamage { total: Value::Const(3), targets: vec![0, 1, 2] });
    assert!(matches!(alvos[0].kind, TargetKind::ObjectOrPlayer(_, PlayerRef::Each)));
    assert_eq!((alvos[0].min, alvos[0].max), (1, 3));
}

#[test]
fn dano_dividido_que_nao_bate_ou_sem_faixa_recusa() {
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | TargetMin$ 1 | TargetMax$ 2 | DividedAsYouChoose$ 4").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/DividedAsYouChoose");
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | DividedAsYouChoose$ 3").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/DividedAsYouChoose", "um alvo só não divide nada");
    // Borda do tipo: faixa vazia, invertida e variável.
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | TargetMin$ 0 | TargetMax$ 0").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/TargetMax");
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | TargetMin$ 3 | TargetMax$ 2").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/TargetMax");
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | TargetMin$ 0 | TargetMax$ MaxTgts").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/TargetMax");
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | TargetMax$ 300").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/TargetMax", "acima de u8 recusa em vez de truncar");
}

#[test]
fn fonte_de_dano_que_nao_e_a_carta_recusa() {
    let r = magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | DamageSource$ Targeted").unwrap_err();
    assert_eq!(r.peca, "API:DealDamage/DamageSource");
    assert!(magica("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | DamageSource$ Self").is_ok());
}

#[test]
fn mapa_de_dano_vira_sequencia_como_no_compilador() {
    // "deals 4 damage to any target and 2 damage to you" (Char).
    let (e, _) = magica(
        "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | DamageMap$ True | SubAbility$ DBDano | SpellDescription$ x\n\
         SVar:DBDano:DB$ DealDamage | Defined$ You | NumDmg$ 2 | SubAbility$ DBFim\n\
         SVar:DBFim:DB$ DamageResolve",
    )
    .unwrap();
    assert_eq!(
        e,
        Effect::Sequence(vec![
            Effect::DealDamage { amount: Value::Const(4), target: ObjRef::Target(0) },
            Effect::DealDamageToPlayer { amount: Value::Const(2), player: PlayerRef::You },
        ])
    );
}

#[test]
fn dano_em_massa_e_objetos_depois_jogadores() {
    let (e, alvos) = magica(
        "A:SP$ DamageAll | NumDmg$ 1 | ValidCards$ Creature.withoutFlying | ValidPlayers$ Player | ValidDescription$ x | SpellDescription$ x",
    )
    .unwrap();
    let sel = Selector::battlefield(Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Not(Box::new(Filter::HasKeyword(mtg_core::ir::Keyword::Flying))),
    ]));
    assert_eq!(
        e,
        Effect::Sequence(vec![
            Effect::DealDamage { amount: Value::Const(1), target: ObjRef::All(sel) },
            Effect::DealDamageToPlayer { amount: Value::Const(1), player: PlayerRef::Each },
        ])
    );
    assert!(alvos.is_empty());
    let (e, _) = magica("A:SP$ DamageAll | NumDmg$ 2 | ValidPlayers$ Player.Opponent").unwrap();
    assert_eq!(e, Effect::DealDamageToPlayer { amount: Value::Const(2), player: PlayerRef::Opponents });
    assert_eq!(magica("A:SP$ DamageAll | NumDmg$ 2").unwrap_err().peca, "API:DamageAll/ValidCards");
    assert_eq!(
        magica("A:SP$ DamageAll | NumDmg$ 2 | ValidCards$ Player").unwrap_err().peca,
        "API:DamageAll/ValidCards",
        "jogador não é seletor de objeto"
    );
}

#[test]
fn x_pago_vira_value_x() {
    let script = "Name:Bola Inventada\nManaCost:X R\nTypes:Sorcery\n\
                  A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | SpellDescription$ x\n\
                  SVar:X:Count$xPaid\nOracle:x\n";
    let (_, t) = traduzir_script(script).unwrap();
    assert_eq!(t.spell_effect.unwrap(), Effect::DealDamage { amount: Value::X, target: ObjRef::Target(0) });
    assert!(t.pecas.contains("Cnt:xPaid"));
}

// --- vida e veneno -----------------------------------------------------

#[test]
fn vida_definida_e_veneno() {
    let (e, _) = magica("A:SP$ SetLife | ValidTgts$ Player | LifeAmount$ 10").unwrap();
    assert_eq!(e, Effect::SetLife { amount: Value::Const(10), player: PlayerRef::Target(0) });
    let (e, _) = magica("A:SP$ Poison | Defined$ Player.Opponent | Num$ 2").unwrap();
    assert_eq!(e, Effect::AddPoisonCounters { amount: Value::Const(2), player: PlayerRef::Opponents });
    assert_eq!(magica("A:SP$ Poison | Defined$ You").unwrap_err().peca, "API:Poison/Num");
}

// --- descarte, moinho, scry, surveil --------------------------------------

#[test]
fn descarte_nos_tres_modos() {
    let (e, _) = magica("A:SP$ Discard | ValidTgts$ Opponent | NumCards$ 2 | Mode$ TgtChoose").unwrap();
    assert_eq!(
        e,
        Effect::Discard { count: Value::Const(2), player: PlayerRef::Target(0), filter: Filter::Any, random: false }
    );
    let (e, _) = magica("A:SP$ Discard | Defined$ You | Mode$ Random").unwrap();
    assert_eq!(e, Effect::Discard { count: Value::Const(1), player: PlayerRef::You, filter: Filter::Any, random: true });
    let (e, _) = magica("A:SP$ Discard | Mode$ Hand").unwrap();
    assert_eq!(
        e,
        Effect::Discard {
            count: Value::CardsInHandOf(PlayerRef::You),
            player: PlayerRef::You,
            filter: Filter::Any,
            random: false
        },
        "\"discard your hand\" do compilador"
    );
}

#[test]
fn revelar_e_voce_escolhe_imita_a_familia_thoughtseize() {
    let (e, alvos) =
        magica("A:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | DiscardValid$ Card.nonCreature+nonLand | NumCards$ 1")
            .unwrap();
    let mao = |filter| Selector {
        zone: mtg_core::ir::ZoneScope::Hand,
        filter,
        owner_scope: Some(PlayerRef::Target(0)),
        max: None,
    };
    let filtro = Filter::And(vec![
        Filter::Not(Box::new(Filter::HasType(CardType::Creature))),
        Filter::Not(Box::new(Filter::HasType(CardType::Land))),
    ]);
    assert_eq!(
        e,
        Effect::Sequence(vec![
            Effect::Reveal { source: mao(Filter::Any) },
            Effect::ChooseFromZone { source: mao(filtro), chooser: PlayerRef::You },
            Effect::DiscardObject { target: ObjRef::Remembered(0) },
        ])
    );
    assert_eq!(alvos[0].kind, TargetKind::Player(PlayerRef::Opponents));
}

#[test]
fn revelar_e_escolher_fora_da_forma_provada_recusa() {
    let r = magica("A:SP$ Discard | Defined$ Player.Opponent | Mode$ RevealYouChoose").unwrap_err();
    assert_eq!(r.peca, "API:Discard/Mode", "uma escolha entre as mãos de todos os oponentes");
    let r = magica("A:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | NumCards$ 2").unwrap_err();
    assert_eq!(r.peca, "API:Discard/NumCards");
    // Duas escolhas na mesma habilidade: o segundo Remembered(0) apontaria
    // para a carta da primeira.
    let r = magica(
        "A:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | SubAbility$ DBDe\n\
         SVar:DBDe:DB$ Discard | ValidTgts$ Player | Mode$ RevealYouChoose",
    )
    .unwrap_err();
    assert_eq!(r.peca, "API:Discard/Mode");
    assert!(r.motivo.contains("Remembered(0)"), "{r}");
}

#[test]
fn script_com_target_player_e_oraculo_com_target_opponent_recusa() {
    // Corpse Traders no Forge: redação anterior à errata no script.
    let corpo = "A:SP$ Discard | ValidTgts$ Player | Mode$ RevealYouChoose | NumCards$ 1";
    let r = magica_com_oraculo(corpo, "Target opponent reveals their hand. You choose a card from it.").unwrap_err();
    assert_eq!(r.peca, "Conferência:alvo de jogador");
    // O mesmo script com o oráculo que de fato diz "target player" passa, e
    // "target opponent" com `ValidTgts$ Opponent` também.
    assert!(magica_com_oraculo(corpo, "Target player reveals their hand.").is_ok());
    let corpo = "A:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | NumCards$ 1";
    assert!(magica_com_oraculo(corpo, "Target opponent reveals their hand.").is_ok());
    // "Any target" não é "target player": jogador ou objeto, sem a frase.
    assert!(magica_com_oraculo("A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2", "~ deals 2 damage to any target.").is_ok());
}

#[test]
fn descarte_que_o_ir_nao_diz_recusa() {
    let r = magica("A:SP$ Discard | ValidTgts$ Opponent | Mode$ LookYouChoose").unwrap_err();
    assert_eq!(r.peca, "API:Discard/Mode");
    let r = magica("A:SP$ Discard | Defined$ Player | Mode$ Hand").unwrap_err();
    assert_eq!(r.peca, "API:Discard/Mode", "mão de vários jogadores: soma errada no ChosenNumber");
    let r = magica("A:SP$ Discard | NumCards$ 1").unwrap_err();
    assert_eq!(r.peca, "API:Discard/Mode", "o Forge exige Mode$");
    let r = magica("A:SP$ Discard | Mode$ TgtChoose | DiscardValid$ Creature").unwrap_err();
    assert_eq!(r.peca, "API:Discard/DiscardValid");
}

#[test]
fn moinho_scry_e_surveil_com_os_padroes_do_java() {
    let (e, _) = magica("A:SP$ Mill | ValidTgts$ Player | NumCards$ 3").unwrap();
    assert_eq!(e, Effect::Mill { count: Value::Const(3), player: PlayerRef::Target(0) });
    let (e, _) = magica("A:SP$ Mill | Defined$ You").unwrap();
    assert_eq!(e, Effect::Mill { count: Value::Const(1), player: PlayerRef::You });
    let (e, _) = magica("A:SP$ Scry | ScryNum$ 2").unwrap();
    assert_eq!(e, Effect::Scry { count: Value::Const(2), player: PlayerRef::You });
    let (e, _) = magica("A:SP$ Surveil").unwrap();
    assert_eq!(e, Effect::Surveil { count: Value::Const(1), player: PlayerRef::You });
}

// --- mana --------------------------------------------------------------

#[test]
fn habilidades_de_mana_imitam_o_compilador() {
    let a = artefato(
        "A:AB$ Mana | Cost$ T | Produced$ C | Amount$ 2 | SpellDescription$ Add {C}{C}.\n\
         A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Add one mana of any color.\n\
         A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 3 | SpellDescription$ Add three mana of any one color.\n\
         A:AB$ Mana | Cost$ T | Produced$ Combo W U | SpellDescription$ Add {W} or {U}.\n\
         A:AB$ Mana | Cost$ 1 T | Produced$ R G | SpellDescription$ Add {R}{G}.",
    )
    .unwrap();
    assert_eq!(a.len(), 5);
    assert_eq!(mana(&a[0]).production, ManaProduction::Fixed(vec![ManaSymbol::Colorless, ManaSymbol::Colorless]));
    assert_eq!(mana(&a[0]).cost, Cost::Tap);
    assert_eq!(mana(&a[1]).production, ManaProduction::AnyColor(1));
    assert_eq!(mana(&a[2]).production, ManaProduction::AnyColor(3), "Gilded Lotus: três de UMA cor");
    assert_eq!(
        mana(&a[3]).production,
        ManaProduction::OneOf(vec![ManaSymbol::Colored(Color::White), ManaSymbol::Colored(Color::Blue)])
    );
    assert_eq!(
        mana(&a[4]).production,
        ManaProduction::Fixed(vec![ManaSymbol::Colored(Color::Red), ManaSymbol::Colored(Color::Green)])
    );
    assert!(mana(&a[0]).rider.is_none());
    assert_eq!(mana(&a[0]).text, "{T}: Add {C}{C}.");
}

#[test]
fn carona_sem_alvo_entra_e_com_alvo_recusa() {
    let a = artefato(
        "A:AB$ Mana | Cost$ T | Produced$ Combo W U | SubAbility$ DBDor | SpellDescription$ x\n\
         SVar:DBDor:DB$ DealDamage | NumDmg$ 1 | Defined$ You",
    )
    .unwrap();
    assert_eq!(mana(&a[0]).rider, Some(Effect::DealDamageToPlayer { amount: Value::Const(1), player: PlayerRef::You }));
    let r = artefato(
        "A:AB$ Mana | Cost$ T | Produced$ C | SubAbility$ DBAlvo | SpellDescription$ x\n\
         SVar:DBAlvo:DB$ DealDamage | NumDmg$ 1 | ValidTgts$ Any",
    )
    .unwrap_err();
    assert_eq!(r.peca, "API:Mana/SubAbility", "CR 605.1a: com alvo não é habilidade de mana");
}

#[test]
fn mana_que_o_ir_nao_diz_recusa() {
    // "two mana in any combination of colors": AnyColor(n) é UMA cor só.
    let r = artefato("A:AB$ Mana | Cost$ T | Produced$ Combo Any | Amount$ 2").unwrap_err();
    assert_eq!(r.peca, "API:Mana/Produced");
    // Borda do tipo: zero, acima de u8, símbolo que não é mana produzida.
    assert_eq!(artefato("A:AB$ Mana | Cost$ T | Produced$ G | Amount$ 0").unwrap_err().peca, "API:Mana/Amount");
    assert_eq!(artefato("A:AB$ Mana | Cost$ T | Produced$ G | Amount$ 300").unwrap_err().peca, "API:Mana/Amount");
    assert_eq!(artefato("A:AB$ Mana | Cost$ T | Produced$ 2").unwrap_err().peca, "API:Mana/Produced");
    assert_eq!(artefato("A:AB$ Mana | Cost$ T | Produced$ Chosen").unwrap_err().peca, "API:Mana/Produced");
    assert_eq!(artefato("A:AB$ Mana | Cost$ T | Produced$ R G | Amount$ 2").unwrap_err().peca, "API:Mana/Amount");
    assert_eq!(artefato("A:AB$ Mana | Cost$ T | Produced$ G | Defined$ Opponent").unwrap_err().peca, "API:Mana/Defined");
    assert_eq!(
        artefato("A:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Creature").unwrap_err().peca,
        "API:Mana/RestrictValid"
    );
    assert_eq!(artefato("A:AB$ Mana | Produced$ G").unwrap_err().peca, "API:Mana/Cost");
}

#[test]
fn mana_como_efeito_de_magica() {
    let (e, _) = magica("A:SP$ Mana | Produced$ B | Amount$ 3").unwrap();
    assert_eq!(
        e,
        Effect::AddMana { symbols: vec![ManaSymbol::Colored(Color::Black); 3], player: PlayerRef::You },
        "Dark Ritual da Lua"
    );
    let (e, _) = magica("A:SP$ Mana | Produced$ Combo Any | Amount$ 2").unwrap();
    assert_eq!(e, Effect::AddManaAnyColor { count: Value::Const(2), player: PlayerRef::You });
    assert_eq!(magica("A:SP$ Mana | Produced$ Any | Amount$ 2").unwrap_err().peca, "API:Mana/Produced");
    assert_eq!(magica("A:SP$ Mana | Produced$ Combo R G").unwrap_err().peca, "API:Mana/Produced");
}

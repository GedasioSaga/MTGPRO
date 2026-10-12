//! Terceira fonte de comportamento: o script do Forge.
//!
//! Só é consultada no braço em que as DUAS passadas do compilador falharam, e
//! só com a mesma condição de segurança da segunda passada (`clean`): carta
//! barrada por layout, linha de tipo, custo ou P/T não chega aqui. Assim o
//! Forge só pode transformar "não jogável" em jogável — nunca troca o IR de uma
//! carta que o compilador já compila. A contagem de `behavior_source =
//! compilador` com e sem `--forge-dir` tem de dar idêntica, e é essa a prova.
//!
//! Do script entram só os campos de COMPORTAMENTO. Nome, custo, tipo, P/T,
//! cores e arte continuam do Scryfall; a moldura do script é só CONFERIDA
//! contra eles, e o oráculo também. Divergiu = recusa.
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

use mtg_core::card::Ability;
use mtg_core::ir::{target_slot_count, Effect, TargetSpec};
use mtg_core::mana::{ColorSet, ManaCost};
use mtg_core::types::TypeLine;
use mtg_forge_ir::{liberacao, moldura, oraculo, parse_script, traduzir_face, Recusa};

use crate::forge_fonte::ForgeIndice;

/// Fontes de comportamento além do texto de oráculo.
#[derive(Clone, Copy, Default)]
pub struct Fontes<'a> {
    pub forge: Option<&'a ForgeIndice>,
}

impl<'a> Fontes<'a> {
    /// Só o compilador — o que todo teste e `compile_card` usam.
    pub fn nenhuma() -> Fontes<'static> {
        Fontes { forge: None }
    }

    pub fn com_forge(indice: &'a ForgeIndice) -> Fontes<'a> {
        Fontes { forge: Some(indice) }
    }
}

/// O que o Scryfall diz da face, para conferir o script do Forge.
pub struct MolduraScryfall<'a> {
    /// Nome da carta no catálogo (chave de busca do script).
    pub nome_carta: &'a str,
    /// Nome da face (como o oráculo fala de si).
    pub nome_face: &'a str,
    pub faces: usize,
    pub custo: &'a ManaCost,
    pub tipo: &'a TypeLine,
    pub poder: Option<i32>,
    pub resistencia: Option<i32>,
    pub lealdade: Option<i32>,
    pub cores: ColorSet,
    pub oraculo: &'a str,
}

/// Comportamento vindo do Forge, já com as habilidades intrínsecas de tipo.
#[derive(Debug, Clone)]
pub struct SaidaForge {
    pub abilities: Vec<Ability>,
    pub spell_effect: Option<Effect>,
    pub spell_targets: Vec<TargetSpec>,
    pub pecas: BTreeSet<String>,
}

/// Traduz a carta pelo Forge. `exigir_liberacao = false` é o modo do portão,
/// que mede a tradução antes de liberar qualquer regra.
///
/// Panic no tradutor vira recusa (o portão o conta como falha dura): uma carta
/// patológica não pode derrubar o sync das outras 35 mil.
pub fn terceira_passada(indice: &ForgeIndice, m: &MolduraScryfall, exigir_liberacao: bool) -> Result<SaidaForge, Recusa> {
    match catch_unwind(AssertUnwindSafe(|| traduzir(indice, m, exigir_liberacao))) {
        Ok(r) => r,
        Err(_) => Err(Recusa::new(PECA_PANIC, "panic no tradutor")),
    }
}

/// Peça da recusa por panic (o portão a separa como falha dura).
pub const PECA_PANIC: &str = "Tradutor:panic";

fn traduzir(indice: &ForgeIndice, m: &MolduraScryfall, exigir_liberacao: bool) -> Result<SaidaForge, Recusa> {
    if m.faces >= 2 {
        return Err(Recusa::new("Layout:multiface", "carta de mais de uma face (fica para a peça F6)"));
    }
    let texto = indice
        .script(m.nome_carta)
        .ok_or_else(|| Recusa::new("Forge:sem script", "carta sem script no Forge"))?;
    let script = parse_script(texto);
    let [face] = script.faces.as_slice() else {
        return Err(Recusa::new("Layout:multiface", "script do Forge de mais de uma face (fica para a peça F6)"));
    };
    let t = traduzir_face(face)?;
    conferir_moldura(face, m)?;
    let oraculo_forge = face
        .oraculo
        .as_deref()
        .ok_or_else(|| Recusa::new("Conferência:oráculo", "script sem linha Oracle"))?;
    if !oraculo::confere(m.oraculo, m.nome_face, oraculo_forge, face.nome.as_deref().unwrap_or_default()) {
        return Err(Recusa::new("Conferência:oráculo", "oráculo do Forge diverge do Scryfall"));
    }
    validar_alvos(&t.abilities, t.spell_effect.as_ref(), &t.spell_targets)?;
    if exigir_liberacao {
        liberacao::exigir_liberadas(&t.pecas)?;
    }
    let mut abilities = super::intrinsic_abilities(m.tipo);
    abilities.extend(t.abilities);
    Ok(SaidaForge { abilities, spell_effect: t.spell_effect, spell_targets: t.spell_targets, pecas: t.pecas })
}

/// Custo, tipo, P/T, lealdade e cores do script têm de bater com o Scryfall.
/// Errata diferente entre os dois é o caso que isto pega.
fn conferir_moldura(face: &mtg_forge_ir::FaceForge, m: &MolduraScryfall) -> Result<(), Recusa> {
    let f = moldura::moldura(face)?;
    if f.custo != *m.custo {
        return Err(Recusa::new("Conferência:custo", "custo do Forge diverge do Scryfall"));
    }
    if f.tipo != *m.tipo {
        return Err(Recusa::new("Conferência:tipo", "linha de tipo do Forge diverge do Scryfall"));
    }
    if (f.poder, f.resistencia) != (m.poder, m.resistencia) {
        return Err(Recusa::new("Conferência:P/T", "P/T do Forge diverge do Scryfall"));
    }
    if f.lealdade != m.lealdade {
        return Err(Recusa::new("Conferência:lealdade", "lealdade do Forge diverge do Scryfall"));
    }
    if f.cores != m.cores {
        return Err(Recusa::new("Conferência:cores", "cores do Forge divergem do Scryfall"));
    }
    Ok(())
}

/// Todo `Target(i)` referenciado tem posição na lista de alvos — a mesma
/// trava que a validação de carta do motor faria, antes de a carta chegar lá.
fn validar_alvos(abilities: &[Ability], spell: Option<&Effect>, spell_targets: &[TargetSpec]) -> Result<(), Recusa> {
    let cabe = |e: &Effect, alvos: &[TargetSpec]| e.max_target_index().is_none_or(|i| usize::from(i) < target_slot_count(alvos));
    let ok = spell.is_none_or(|e| cabe(e, spell_targets))
        && abilities.iter().all(|a| match a {
            Ability::Activated(x) => cabe(&x.effect, &x.targets),
            Ability::Triggered(x) => cabe(&x.effect, &x.targets),
            _ => true,
        });
    if ok {
        Ok(())
    } else {
        Err(Recusa::new("Tradutor:alvo", "efeito aponta para alvo que não existe"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::compile::{compile_card, compile_card_with, FonteComportamento};
    use crate::scryfall::ScryfallCard;
    use mtg_core::ir::{ObjRef, Value};
    use std::path::Path;

    /// Carta do Scryfall escrita à mão (nomes inventados).
    fn scryfall(nome: &str, custo: &str, tipo: &str, texto: &str, pt: Option<(&str, &str)>) -> ScryfallCard {
        let mut json = serde_json::json!({
            "oracle_id": format!("oracle-{nome}"),
            "name": nome,
            "mana_cost": custo,
            "type_line": tipo,
            "oracle_text": texto,
            "colors": ["R"],
            "color_identity": ["R"],
            "rarity": "common",
            "set": "tst",
            "collector_number": "1",
            "layout": "normal",
        });
        if let Some((p, r)) = pt {
            json["power"] = p.into();
            json["toughness"] = r.into();
        }
        serde_json::from_value(json).expect("carta de teste desserializa")
    }

    fn indice(scripts: &[(&str, &str)]) -> ForgeIndice {
        let arquivos = scripts
            .iter()
            .map(|(arq, texto)| (format!("forge-gui/res/cardsfolder/x/{arq}.txt"), texto.to_string()))
            .collect();
        ForgeIndice::de_arquivos(Path::new("forge-teste"), "abc1234".into(), arquivos)
    }

    /// Texto que o compilador não reconhece, mas que o script do Forge traduz.
    const TEXTO_ESTRANHO: &str = "Faisca Inventada hurls 3 damage, lightning-style, at any target.";
    const SCRIPT_ESTRANHO: &str = "Name:Faisca Inventada\nManaCost:R\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3\n\
        Oracle:Faisca Inventada hurls 3 damage, lightning-style, at any target.\n";

    #[test]
    fn carta_que_o_compilador_compila_nunca_vem_do_forge() {
        let card = scryfall("Voador Inventado", "{1}{R}", "Creature \u{2014} Goblin", "Flying", Some(("1", "1")));
        // Script do Forge presente e traduzível, até com efeito DIFERENTE.
        let idx = indice(&[(
            "voador",
            "Name:Voador Inventado\nManaCost:1 R\nTypes:Creature Goblin\nPT:1/1\nK:Haste\nOracle:Flying\n",
        )]);
        let sem = compile_card(&card, 0);
        let com = compile_card_with(&card, 0, &Fontes::com_forge(&idx));
        assert!(com.playable);
        assert_eq!(com.source, FonteComportamento::Compilador);
        assert_eq!(com.def, sem.def, "o Forge não toca o IR de quem o compilador já compila");
        assert!(com.forge_recusa.is_none());
    }

    #[test]
    fn terceira_passada_traduz_o_que_o_compilador_recusa() {
        let card = scryfall("Faisca Inventada", "{R}", "Instant", TEXTO_ESTRANHO, None);
        assert!(!compile_card(&card, 0).playable, "premissa: o compilador não lê este texto");
        let idx = indice(&[("faisca", SCRIPT_ESTRANHO)]);
        let custo = mtg_core::mana::ManaCost {
            symbols: vec![mtg_core::mana::ManaSymbol::Colored(mtg_core::mana::Color::Red)],
        };
        let tipo = TypeLine { types: vec![mtg_core::types::CardType::Instant], ..TypeLine::default() };
        let m = MolduraScryfall {
            nome_carta: "Faisca Inventada",
            nome_face: "Faisca Inventada",
            faces: 1,
            custo: &custo,
            tipo: &tipo,
            poder: None,
            resistencia: None,
            lealdade: None,
            cores: custo.colors(),
            oraculo: TEXTO_ESTRANHO,
        };
        let out = terceira_passada(&idx, &m, false).unwrap();
        assert_eq!(out.spell_effect, Some(Effect::DealDamage { amount: Value::Const(3), target: ObjRef::Target(0) }));
        assert!(out.pecas.contains("API:DealDamage"));

        // No sync a liberação é exigida: ou a regra já foi liberada pelo portão
        // e a carta joga pelo Forge, ou ela recusa por quarentena.
        let c = compile_card_with(&card, 0, &Fontes::com_forge(&idx));
        let tudo_liberado = out.pecas.iter().all(|p| liberacao::liberadas().contains(p.as_str()));
        if tudo_liberado {
            assert!(c.playable && c.source == FonteComportamento::Forge);
            assert!(c.compiler_reason.is_some(), "o motivo do compilador vai para a cobertura");
        } else {
            assert!(!c.playable);
            assert!(c.forge_recusa.as_deref().unwrap_or_default().contains("quarentena"), "{:?}", c.forge_recusa);
        }
    }

    #[test]
    fn conferencias_recusam_com_a_peca() {
        let card = scryfall("Faisca Inventada", "{R}", "Instant", TEXTO_ESTRANHO, None);
        let caso = |script: &str| {
            let idx = indice(&[("faisca", script)]);
            compile_card_with(&card, 0, &Fontes::com_forge(&idx)).forge_recusa.unwrap_or_default()
        };
        assert!(caso(&SCRIPT_ESTRANHO.replace("ManaCost:R", "ManaCost:1 R")).starts_with("Conferência:custo"));
        assert!(caso(&SCRIPT_ESTRANHO.replace("Types:Instant", "Types:Sorcery")).starts_with("Conferência:tipo"));
        assert!(caso(&SCRIPT_ESTRANHO.replace("hurls 3", "hurls 4")).starts_with("Conferência:oráculo"));
        assert!(caso("Name:Outra Carta\nTypes:Instant\n").starts_with("Forge:sem script"));
        assert!(caso(&SCRIPT_ESTRANHO.replace("NumDmg$ 3", "NumDmg$ 3 | ExcessSVar$ X")).starts_with("API:DealDamage/ExcessSVar"));
    }

    #[test]
    fn sem_indice_o_forge_nem_e_consultado() {
        let card = scryfall("Faisca Inventada", "{R}", "Instant", TEXTO_ESTRANHO, None);
        let c = compile_card_with(&card, 0, &Fontes::nenhuma());
        assert!(!c.playable);
        assert!(c.forge_recusa.is_none());
    }
}

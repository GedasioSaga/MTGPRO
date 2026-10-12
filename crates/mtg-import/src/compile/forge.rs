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
//!
//! No sync ([`Modo::Sync`]) a carta ainda passa por três barreiras que o
//! portão não aplica (ele mede a TRADUÇÃO, não decide quem joga): carta
//! bloqueada à mão, carta que o Java do Forge trata por nome, e regra fora de
//! `liberadas.txt`.
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use mtg_core::card::Ability;
use mtg_core::ir::{target_slot_count, Effect, TargetSpec};
use mtg_core::mana::{ColorSet, ManaCost};
use mtg_core::types::TypeLine;
use mtg_forge_ir::{liberacao, mapa, moldura, oraculo, parse_script, traduzir_face_com, Recusa};

use crate::forge_fonte::{normalizar_nome, ForgeIndice};

/// Fontes de comportamento além do texto de oráculo.
#[derive(Clone, Copy)]
pub struct Fontes<'a> {
    pub forge: Option<&'a ForgeIndice>,
    /// Barreiras por carta do sync (só valem quando `forge` existe).
    pub barreiras: &'a Barreiras,
}

impl<'a> Fontes<'a> {
    /// Só o compilador — o que todo teste e `compile_card` usam.
    pub fn nenhuma() -> Fontes<'static> {
        Fontes { forge: None, barreiras: &BARREIRAS_VAZIAS }
    }

    pub fn com_forge(indice: &'a ForgeIndice, barreiras: &'a Barreiras) -> Fontes<'a> {
        Fontes { forge: Some(indice), barreiras }
    }
}

/// Peça da recusa de carta em `mapa/bloqueadas.txt`.
pub const PECA_BLOQUEADA: &str = "Carta:bloqueada";
/// Peça da recusa de carta em `mapa/quarentena-java.txt`.
pub const PECA_JAVA: &str = "Carta:Java";

/// As barreiras POR CARTA, com o nome já normalizado como a busca de script
/// (`forge_fonte::normalizar_nome`): sem acento, minúsculo, apóstrofo reto.
#[derive(Debug, Default)]
pub struct Barreiras {
    /// nome normalizado → (motivo, data)
    bloqueadas: BTreeMap<String, (String, String)>,
    /// nome normalizado → módulos do Forge em que o nome aparece
    java: BTreeMap<String, String>,
}

static BARREIRAS_VAZIAS: Barreiras = Barreiras { bloqueadas: BTreeMap::new(), java: BTreeMap::new() };

impl Barreiras {
    /// A partir do texto de `bloqueadas.txt` e de `quarentena-java.txt`.
    pub fn de_textos(bloqueadas: &str, java: &str) -> Result<Barreiras, String> {
        let bloqueadas = mapa::ler_bloqueadas(bloqueadas)?
            .into_iter()
            .map(|b| (normalizar_nome(b.nome), (b.motivo.to_string(), b.data.to_string())))
            .collect();
        let java = mapa::ler_quarentena_java(java)?
            .into_iter()
            .map(|q| (normalizar_nome(q.nome), q.modulos.to_string()))
            .collect();
        Ok(Barreiras { bloqueadas, java })
    }

    /// As versionadas em `crates/mtg-forge-ir/mapa/`, lidas uma vez. Arquivo
    /// malformado é erro do sync inteiro, nunca barreira vazia em silêncio.
    pub fn embutidas() -> Result<&'static Barreiras, String> {
        static B: OnceLock<Result<Barreiras, String>> = OnceLock::new();
        B.get_or_init(|| Barreiras::de_textos(mapa::BLOQUEADAS, mapa::QUARENTENA_JAVA)).as_ref().map_err(Clone::clone)
    }

    pub fn total_bloqueadas(&self) -> usize {
        self.bloqueadas.len()
    }

    pub fn total_java(&self) -> usize {
        self.java.len()
    }

    /// Recusa a carta barrada. Confere o nome inteiro e cada face: o Java
    /// compara nome de FACE ("Fire"), o catálogo guarda "Fire // Ice".
    pub fn conferir(&self, nome_carta: &str) -> Result<(), Recusa> {
        let nomes = std::iter::once(nome_carta).chain(nome_carta.split(" // "));
        for nome in nomes {
            let chave = normalizar_nome(nome);
            if let Some((motivo, data)) = self.bloqueadas.get(&chave) {
                return Err(Recusa::new(PECA_BLOQUEADA, format!("{motivo} (bloqueada em {data})")));
            }
            if let Some(modulos) = self.java.get(&chave) {
                return Err(Recusa::new(
                    PECA_JAVA,
                    format!("o Forge trata esta carta por nome no Java ({modulos}): o script não tem a regra inteira"),
                ));
            }
        }
        Ok(())
    }
}

/// Quem pede a tradução.
#[derive(Clone, Copy)]
pub enum Modo<'a> {
    /// O portão: mede a tradução de toda carta, liberada ou não.
    Portao,
    /// O sync: só aceita carta fora das barreiras e com toda regra liberada.
    Sync(&'a Barreiras),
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

/// Traduz a carta pelo Forge. [`Modo::Portao`] mede a tradução antes de
/// liberar qualquer regra; [`Modo::Sync`] aplica as barreiras.
///
/// Panic no tradutor vira recusa (o portão o conta como falha dura): uma carta
/// patológica não pode derrubar o sync das outras 35 mil.
pub fn terceira_passada(indice: &ForgeIndice, m: &MolduraScryfall, modo: Modo) -> Result<SaidaForge, Recusa> {
    proteger(|| traduzir(indice, m, modo))
}

/// O `catch_unwind` da terceira passada, separado para o teste poder provar
/// que um panic de verdade vira recusa [`PECA_PANIC`] (o tradutor não tem
/// entrada conhecida que entre em pânico, então o teste entra com um closure).
fn proteger<T>(f: impl FnOnce() -> Result<T, Recusa>) -> Result<T, Recusa> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(payload) => Err(Recusa::new(PECA_PANIC, format!("panic no tradutor: {}", mensagem_de_panic(payload.as_ref())))),
    }
}

/// Texto legível de um payload de panic.
pub fn mensagem_de_panic(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        return (*s).to_string();
    }
    if let Some(s) = payload.downcast_ref::<String>() {
        return s.clone();
    }
    "panic sem mensagem legível".to_string()
}

/// Peça da recusa por panic (o portão a separa como falha dura).
pub const PECA_PANIC: &str = "Tradutor:panic";

fn traduzir(indice: &ForgeIndice, m: &MolduraScryfall, modo: Modo) -> Result<SaidaForge, Recusa> {
    if m.faces >= 2 {
        return Err(Recusa::new("Layout:multiface", "carta de mais de uma face (fica para a peça F6)"));
    }
    // Barreira por carta ANTES de traduzir: é barata e definitiva, e o motivo
    // dela é o que o ranking precisa mostrar (não o da tradução).
    if let Modo::Sync(barreiras) = modo {
        barreiras.conferir(m.nome_carta)?;
    }
    let texto = indice
        .script(m.nome_carta)
        .ok_or_else(|| Recusa::new("Forge:sem script", "carta sem script no Forge"))?;
    let script = parse_script(texto);
    let [face] = script.faces.as_slice() else {
        return Err(Recusa::new("Layout:multiface", "script do Forge de mais de uma face (fica para a peça F6)"));
    };
    let t = traduzir_face_com(face, indice)?;
    conferir_moldura(face, m)?;
    let oraculo_forge = face
        .oraculo
        .as_deref()
        .ok_or_else(|| Recusa::new("Conferência:oráculo", "script sem linha Oracle"))?;
    if !oraculo::confere(m.oraculo, m.nome_face, oraculo_forge, face.nome.as_deref().unwrap_or_default()) {
        return Err(Recusa::new("Conferência:oráculo", "oráculo do Forge diverge do Scryfall"));
    }
    validar_alvos(&t.abilities, t.spell_effect.as_ref(), &t.spell_targets)?;
    if let Modo::Sync(_) = modo {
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

    fn embutidas() -> &'static Barreiras {
        Barreiras::embutidas().expect("mapa/ embutido legível")
    }

    fn moldura_faisca<'a>(custo: &'a ManaCost, tipo: &'a TypeLine) -> MolduraScryfall<'a> {
        MolduraScryfall {
            nome_carta: "Faisca Inventada",
            nome_face: "Faisca Inventada",
            faces: 1,
            custo,
            tipo,
            poder: None,
            resistencia: None,
            lealdade: None,
            cores: custo.colors(),
            oraculo: TEXTO_ESTRANHO,
        }
    }

    fn custo_r() -> ManaCost {
        ManaCost { symbols: vec![mtg_core::mana::ManaSymbol::Colored(mtg_core::mana::Color::Red)] }
    }

    fn tipo_instant() -> TypeLine {
        TypeLine { types: vec![mtg_core::types::CardType::Instant], ..TypeLine::default() }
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
        let com = compile_card_with(&card, 0, &Fontes::com_forge(&idx, embutidas()));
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
        let (custo, tipo) = (custo_r(), tipo_instant());
        let m = moldura_faisca(&custo, &tipo);
        let out = terceira_passada(&idx, &m, Modo::Portao).unwrap();
        assert_eq!(out.spell_effect, Some(Effect::DealDamage { amount: Value::Const(3), target: ObjRef::Target(0) }));
        assert!(out.pecas.contains("API:DealDamage"));

        // No sync a liberação é exigida: ou a regra já foi liberada pelo portão
        // e a carta joga pelo Forge, ou ela recusa por quarentena.
        let c = compile_card_with(&card, 0, &Fontes::com_forge(&idx, embutidas()));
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
            compile_card_with(&card, 0, &Fontes::com_forge(&idx, embutidas())).forge_recusa.unwrap_or_default()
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

    #[test]
    fn carta_bloqueada_recusa_com_o_motivo_escrito() {
        // Critério 9 do plano: carta em bloqueadas.txt sai recusada com o motivo.
        let card = scryfall("Faisca Inventada", "{R}", "Instant", TEXTO_ESTRANHO, None);
        let idx = indice(&[("faisca", SCRIPT_ESTRANHO)]);
        let b = Barreiras::de_textos("faísca inventada\tdano vai para o lugar errado na mesa\t2026-10-12\n", "").unwrap();
        let c = compile_card_with(&card, 0, &Fontes::com_forge(&idx, &b));
        assert!(!c.playable);
        assert_eq!(
            c.forge_recusa.as_deref(),
            Some("Carta:bloqueada: dano vai para o lugar errado na mesa (bloqueada em 2026-10-12)"),
            "acento e caixa não salvam a carta da barreira"
        );
        // O portão mede a tradução mesmo assim: a barreira é do sync.
        let (custo, tipo) = (custo_r(), tipo_instant());
        assert!(terceira_passada(&idx, &moldura_faisca(&custo, &tipo), Modo::Portao).is_ok());
    }

    #[test]
    fn carta_da_quarentena_do_java_recusa_por_nome_de_face_tambem() {
        let b = Barreiras::de_textos("", "Gelo Inventado\tforge-gui\n").unwrap();
        assert_eq!(b.total_java(), 1);
        let r = b.conferir("Fogo Inventado // Gelo Inventado").unwrap_err();
        assert_eq!(r.peca, PECA_JAVA);
        assert!(r.motivo.contains("forge-gui"), "{}", r.motivo);
        assert!(b.conferir("Outra Carta").is_ok());
        assert!(Barreiras::de_textos("sem tab\n", "").is_err(), "arquivo malformado é erro, não barreira vazia");
    }

    #[test]
    fn marcadores_do_tradutor_sao_os_do_compilador() {
        // O tradutor não depende do compilador e guarda uma CÓPIA do léxico
        // de marcador de contabilidade: tudo que ele aceita o compilador
        // também aceita, com o mesmo `CounterKind` (nunca o contrário).
        use mtg_forge_ir::efeito::ficha_marcador::{tipo_de_marcador, MARCADORES_CONTABEIS};
        for nome in MARCADORES_CONTABEIS {
            assert_eq!(super::super::counters::counter_kind(nome), tipo_de_marcador(nome), "{nome}");
        }
        for (forge, oraculo) in [("P1P1", "+1/+1"), ("M1M1", "-1/-1"), ("CHARGE", "charge"), ("LOYALTY", "loyalty"), ("STUN", "stun")] {
            assert_eq!(super::super::counters::counter_kind(oraculo), tipo_de_marcador(forge), "{forge}");
        }
        for fora in ["shield", "energy", "flying", "indestructible"] {
            assert_eq!(super::super::counters::counter_kind(fora), None, "premissa: o compilador recusa '{fora}'");
            assert_eq!(tipo_de_marcador(fora), None, "{fora}");
        }
    }

    #[test]
    fn dobrar_todo_marcador_tem_a_lista_e_a_ordem_do_compilador() {
        // `MultiplyCounter` sem tipo e "double the number of each kind of
        // counter on ~": a lista de marcadores dos dois lados tem de ser a
        // MESMA, na mesma ordem (é ela que vira a `Sequence`).
        let mut t = super::super::targets::Targets::default();
        let compilado =
            super::super::counters::double_all_counters("double the number of each kind of counter on ~", &mut t)
                .unwrap()
                .unwrap();
        let s = parse_script("Name:A\nManaCost:G\nTypes:Instant\nA:SP$ MultiplyCounter | Defined$ Self\nOracle:x\n");
        let traduzido = mtg_forge_ir::traduzir_face(&s.faces[0]).unwrap();
        assert_eq!(traduzido.spell_effect, Some(compilado));

        // "remove all counters from ~" — a mesma lista, do lado de tirar.
        let mut t = super::super::targets::Targets::default();
        let compilado =
            super::super::counters::remove_all_counters("remove all counters from ~", &mut t).unwrap().unwrap();
        let s = parse_script(
            "Name:A\nManaCost:G\nTypes:Instant\nA:SP$ RemoveCounter | Defined$ Self | CounterType$ All | CounterNum$ All\nOracle:x\n",
        );
        let traduzido = mtg_forge_ir::traduzir_face(&s.faces[0]).unwrap();
        assert_eq!(traduzido.spell_effect, Some(compilado));
    }

    #[test]
    fn ficha_vem_do_tokenscript_do_indice() {
        // "Create two 1/1 white Soldier creature tokens." com nome inventado.
        let texto = "Faisca Inventada makes two little soldiers out of thin air.";
        let script = "Name:Faisca Inventada\nManaCost:R\nTypes:Instant\n\
            A:SP$ Token | TokenAmount$ 2 | TokenScript$ w_1_1_soldado_inventado | TokenOwner$ You\n\
            Oracle:Faisca Inventada makes two little soldiers out of thin air.\n";
        let mut arquivos: Vec<(String, String)> = vec![("forge-gui/res/cardsfolder/x/faisca.txt".into(), script.into())];
        arquivos.push((
            "forge-gui/res/tokenscripts/w_1_1_soldado_inventado.txt".into(),
            "Name:Soldado Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldado\nPT:1/1\nOracle:\n".into(),
        ));
        let idx = ForgeIndice::de_arquivos(Path::new("forge-teste"), "abc1234".into(), arquivos);
        let (custo, tipo) = (custo_r(), tipo_instant());
        let m = MolduraScryfall { oraculo: texto, ..moldura_faisca(&custo, &tipo) };
        let out = terceira_passada(&idx, &m, Modo::Portao).unwrap();
        let Some(Effect::CreateToken { spec, count, .. }) = out.spell_effect else { panic!("esperava CreateToken") };
        assert_eq!((spec.name.as_str(), spec.power, spec.toughness), ("Soldado", 1, 1));
        assert_eq!(count, Value::Const(2));
        assert!(out.pecas.contains("API:Token"));
    }

    #[test]
    fn panic_no_tradutor_vira_recusa_com_a_peca_de_panic() {
        // Não há script conhecido que derrube o tradutor; o teste entra pelo
        // MESMO invólucro que a terceira passada usa.
        let r = proteger::<SaidaForge>(|| panic!("índice fora do vetor (simulado)")).unwrap_err();
        assert_eq!(r.peca, PECA_PANIC);
        assert!(r.motivo.contains("índice fora do vetor (simulado)"), "{}", r.motivo);
        let r = proteger::<SaidaForge>(|| std::panic::panic_any(7_u8)).unwrap_err();
        assert!(r.motivo.contains("sem mensagem legível"));
        assert_eq!(proteger(|| Ok::<u8, Recusa>(3)).unwrap(), 3, "sem panic, o resultado passa intacto");
    }
}

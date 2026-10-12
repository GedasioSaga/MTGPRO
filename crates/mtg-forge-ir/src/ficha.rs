//! Tokenscript do Forge → `TokenSpec`.
//!
//! `TokenScript$ w_1_1_soldier` não diz o que a ficha é: o corpo mora em
//! `forge-gui/res/tokenscripts/w_1_1_soldier.txt`, no MESMO formato de carta
//! (`Name:`, `Types:`, `PT:`, `Colors:`, `K:`, `A:`...). O crate é puro e não
//! lê disco, então quem chama entrega os textos por [`FonteFichas`] (em
//! `mtg-import`, o índice único do Forge).
//!
//! A forma imita o compilador (`compile/effect_object.rs::create_token` e
//! `compile/token_body.rs`), medida no `definition` do gabarito:
//!
//! - nome sem o sufixo " Token" ("Soldier Token" → "Soldier", "Clue Token" →
//!   "Clue"); ficha com nome próprio (Ajani's Pridemate) fica como está;
//! - cores na ordem do script ("red,white" → `[Red, White]`, como o oráculo
//!   escreve "red and white"); `colorless` e ausência viram lista vazia;
//! - palavra-chave (`K:`) vai em `keywords`; o resto do corpo (`A:`, `T:`) vai
//!   em `abilities`, traduzido pelas MESMAS regras da carta — o Clue é
//!   `AB$ Draw | Cost$ 2 Sac<1/CARDNAME>`, que já é peça do tradutor;
//! - sem `PT:` (artefato, encantamento) é 0/0, como as fichas predefinidas do
//!   compilador; a SBA de resistência só olha criatura.
//!
//! As peças que o corpo da ficha usou entram nas peças da CARTA: a carta só
//! joga se a regra do corpo da ficha também estiver liberada.
use mtg_core::card::Ability;
use mtg_core::ir::TokenSpec;
use mtg_core::mana::Color;

use crate::coletor::Coletor;
use crate::recusa::Recusa;
use crate::script::parse_script;
use crate::{moldura, traduzir_face_em};

/// Quem tem os textos dos tokenscripts, pelo nome do arquivo sem `.txt`.
pub trait FonteFichas {
    fn ficha(&self, nome: &str) -> Option<&str>;
}

/// Ficha que cria ficha que cria ficha...: mais fundo que isto é recusa.
pub const PROFUNDIDADE_MAXIMA: u8 = 3;

/// Peça de toda recusa que nasce no tokenscript (não na carta que o usa).
pub const PECA_FICHA: &str = "Ficha:script";

/// `TokenScript$ <nome>` → `TokenSpec`, com as peças do corpo no coletor.
pub fn traduzir(nome: &str, col: &mut Coletor) -> Result<TokenSpec, Recusa> {
    let fonte = col
        .fichas()
        .ok_or_else(|| Recusa::new(PECA_FICHA, "sem fonte de tokenscripts (índice do Forge sem fichas)"))?;
    let profundidade = col.profundidade_ficha().saturating_add(1);
    if profundidade > PROFUNDIDADE_MAXIMA {
        return Err(Recusa::new(PECA_FICHA, format!("ficha dentro de ficha funda demais ('{nome}')")));
    }
    let texto = fonte
        .ficha(nome)
        .ok_or_else(|| Recusa::new(PECA_FICHA, format!("tokenscript ausente: {nome}")))?;
    let script = parse_script(texto);
    let [face] = script.faces.as_slice() else {
        return Err(Recusa::new(PECA_FICHA, format!("tokenscript de mais de uma face: {nome}")));
    };
    if script.modo_alternativo.is_some() {
        return Err(Recusa::new(PECA_FICHA, format!("tokenscript com AlternateMode: {nome}")));
    }
    let nome_ficha = face
        .nome
        .as_deref()
        .ok_or_else(|| Recusa::new(PECA_FICHA, format!("tokenscript sem Name: {nome}")))?;
    let custo = moldura::custo(face.custo.as_deref().unwrap_or_default())?;
    if !custo.symbols.is_empty() {
        return Err(Recusa::new(PECA_FICHA, format!("ficha com custo de mana: {nome}")));
    }
    if face.lealdade.is_some() || face.defesa.is_some() {
        return Err(Recusa::new(PECA_FICHA, format!("ficha com lealdade/defesa: {nome}")));
    }
    let type_line = moldura::tipo(face.tipos.as_deref().unwrap_or_default())?;
    let (power, toughness) = match face.pt.as_deref() {
        Some(t) => moldura::pt(t)?,
        None => (0, 0),
    };
    let colors = cores_em_ordem(face.cores.as_deref().unwrap_or("colorless"))?;

    let corpo = traduzir_face_em(face, col.fichas(), profundidade)?;
    if corpo.spell_effect.is_some() || !corpo.spell_targets.is_empty() {
        return Err(Recusa::new(PECA_FICHA, format!("ficha com efeito de mágica: {nome}")));
    }
    let mut keywords = Vec::new();
    let mut abilities = Vec::new();
    for a in corpo.abilities {
        match a {
            Ability::Keyword(k) => keywords.push(k),
            outra => abilities.push(outra),
        }
    }
    for p in corpo.pecas {
        col.peca(p);
    }
    Ok(TokenSpec {
        name: nome_ficha.strip_suffix(" Token").unwrap_or(nome_ficha).to_string(),
        type_line,
        colors,
        power,
        toughness,
        keywords,
        abilities,
        art_key: None,
    })
}

/// "red,white" → `[Red, White]`, na ordem do script (é a ordem do oráculo).
/// `moldura::cores` devolve conjunto, e o `TokenSpec` guarda lista.
fn cores_em_ordem(texto: &str) -> Result<Vec<Color>, Recusa> {
    let mut out = Vec::new();
    for nome in texto.split(',') {
        let cor = match nome.trim().to_ascii_lowercase().as_str() {
            "colorless" => continue,
            "white" => Color::White,
            "blue" => Color::Blue,
            "black" => Color::Black,
            "red" => Color::Red,
            "green" => Color::Green,
            outra => return Err(Recusa::new(PECA_FICHA, format!("cor de ficha '{outra}'"))),
        };
        if !out.contains(&cor) {
            out.push(cor);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Cost, Effect, Filter, Keyword, PlayerRef, Value};
    use mtg_core::mana::ManaSymbol;
    use mtg_core::types::CardType;
    use std::collections::{BTreeMap, HashMap};

    struct Fichas(HashMap<&'static str, &'static str>);

    impl FonteFichas for Fichas {
        fn ficha(&self, nome: &str) -> Option<&str> {
            self.0.get(nome).copied()
        }
    }

    fn fonte() -> Fichas {
        Fichas(HashMap::from([
            ("w_1_1_soldado", "Name:Soldado Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldado\nPT:1/1\nOracle:\n"),
            (
                "pista",
                "Name:Pista Token\nManaCost:no cost\nTypes:Artifact Pista\n\
                 A:AB$ Draw | Cost$ 2 Sac<1/CARDNAME/this token> | NumCards$ 1 | SpellDescription$ Draw a card.\n\
                 SVar:SacMe:1\nOracle:{2}, Sacrifice this token: Draw a card.\n",
            ),
            ("rw_voador", "Name:Anjo Token\nManaCost:no cost\nColors:red,white\nTypes:Creature Anjo\nPT:4/4\nK:Flying\nOracle:Flying\n"),
            ("recursiva", "Name:Eco Token\nManaCost:no cost\nTypes:Artifact Eco\nA:AB$ Token | Cost$ T | TokenScript$ recursiva\nOracle:\n"),
            ("com_custo", "Name:Cara Token\nManaCost:1 W\nTypes:Creature Cara\nPT:1/1\nOracle:\n"),
            ("variavel", "Name:Variavel Token\nManaCost:no cost\nTypes:Creature Variavel\nPT:*/*\nOracle:\n"),
            ("todas", "Name:Arco Token\nManaCost:no cost\nColors:all\nTypes:Creature Arco\nPT:1/1\nOracle:\n"),
        ]))
    }

    fn traduz(nome: &str) -> Result<(TokenSpec, Vec<String>), Recusa> {
        let f = fonte();
        let svars = BTreeMap::new();
        let mut c = Coletor::new("Carta", &svars).com_fichas(Some(&f), 0);
        let spec = traduzir(nome, &mut c)?;
        Ok((spec, c.pecas().iter().cloned().collect()))
    }

    #[test]
    fn criatura_simples_imita_o_compilador() {
        let (s, _) = traduz("w_1_1_soldado").unwrap();
        assert_eq!(s.name, "Soldado", "sufixo ' Token' sai do nome");
        assert_eq!(s.type_line.types, vec![CardType::Creature]);
        assert_eq!(s.type_line.subtypes, vec!["Soldado".to_string()]);
        assert_eq!(s.colors, vec![Color::White]);
        assert_eq!((s.power, s.toughness), (1, 1));
        assert!(s.keywords.is_empty() && s.abilities.is_empty());
    }

    #[test]
    fn palavra_chave_vai_para_keywords_e_cores_na_ordem_do_script() {
        let (s, pecas) = traduz("rw_voador").unwrap();
        assert_eq!(s.keywords, vec![Keyword::Flying]);
        assert!(s.abilities.is_empty());
        assert_eq!(s.colors, vec![Color::Red, Color::White]);
        assert!(pecas.contains(&"K:Flying".to_string()), "peça do corpo sobe para a carta: {pecas:?}");
    }

    #[test]
    fn corpo_ativado_usa_as_regras_da_carta() {
        let (s, pecas) = traduz("pista").unwrap();
        assert_eq!(s.name, "Pista");
        assert_eq!((s.power, s.toughness), (0, 0), "artefato sem PT é 0/0 como no compilador");
        assert!(s.colors.is_empty());
        let [Ability::Activated(a)] = s.abilities.as_slice() else { panic!("esperava uma ativada: {:?}", s.abilities) };
        assert_eq!(
            a.cost,
            Cost::Composite(vec![Cost::Mana(vec![ManaSymbol::Generic(2)]), Cost::Sacrifice(1, Filter::IsSelf)])
        );
        assert_eq!(a.effect, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You });
        for p in ["API:Draw", "Cost:Mana", "Cost:Sac"] {
            assert!(pecas.contains(&p.to_string()), "faltou {p}: {pecas:?}");
        }
    }

    #[test]
    fn o_que_nao_cabe_recusa_sem_panico() {
        assert_eq!(traduz("nao_existe").unwrap_err().peca, PECA_FICHA);
        assert!(traduz("nao_existe").unwrap_err().motivo.contains("ausente"));
        assert_eq!(traduz("com_custo").unwrap_err().peca, PECA_FICHA);
        assert_eq!(traduz("variavel").unwrap_err().peca, "Script:PT");
        assert_eq!(traduz("todas").unwrap_err().peca, PECA_FICHA);
        // A ficha que cria a si mesma para na profundidade máxima, sem estourar
        // a pilha (a recusa sobe pela regra de Token do corpo).
        let r = traduz("recursiva").unwrap_err();
        assert!(r.motivo.contains("funda demais"), "{r}");
    }

    #[test]
    fn sem_fonte_recusa_com_a_peca_da_ficha() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("Carta", &svars);
        let r = traduzir("w_1_1_soldado", &mut c).unwrap_err();
        assert_eq!(r.peca, PECA_FICHA);
        assert!(r.motivo.contains("sem fonte"));
    }
}

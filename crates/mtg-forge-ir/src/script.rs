//! Parser do formato `.txt` de carta do Forge.
//!
//! O arquivo é uma lista de linhas `Chave:Valor` (split no PRIMEIRO dois-pontos),
//! com faces separadas por uma linha `ALTERNATE`. Este módulo só **classifica**:
//! não decide o que uma habilidade faz, e nunca falha — linha que não entende
//! vai para [`FaceForge::estranhas`], e quem traduz recusa a carta por ela. Assim
//! o parser não engole em silêncio uma chave que mudaria a regra.
use std::collections::BTreeMap;

/// Chaves que só alimentam o construtor de deck e a IA do Forge. Não mudam
/// regra nenhuma de jogo.
const IGNORADAS: &[&str] = &["DeckHas", "DeckHints", "DeckNeeds", "AI"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptForge {
    pub faces: Vec<FaceForge>,
    /// `AlternateMode:` (DoubleFaced, Split, Adventure, Modal, Flip, Meld...).
    pub modo_alternativo: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoLinha {
    /// `K:` palavra-chave.
    K,
    /// `A:` habilidade (`SP$` mágica, `AB$` ativada).
    A,
    /// `T:` gatilho.
    T,
    /// `S:` estática.
    S,
    /// `R:` substituição.
    R,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinhaHab {
    pub tipo: TipoLinha,
    pub valor: String,
    /// Número da linha no arquivo, 1-based.
    pub numero: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Svar {
    pub valor: String,
    pub numero: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FaceForge {
    pub nome: Option<String>,
    pub custo: Option<String>,
    pub tipos: Option<String>,
    pub pt: Option<String>,
    pub lealdade: Option<String>,
    pub defesa: Option<String>,
    pub cores: Option<String>,
    /// Texto de oráculo do Forge, com `\n` literal já virado quebra de linha.
    pub oraculo: Option<String>,
    /// `K`, `A`, `T`, `S`, `R`, na ordem do arquivo.
    pub linhas: Vec<LinhaHab>,
    pub svars: BTreeMap<String, Svar>,
    /// Chave que o tradutor não conhece, linha malformada ou chave repetida:
    /// `(descrição, linha)`. Qualquer item aqui recusa a face.
    pub estranhas: Vec<(String, usize)>,
}

impl FaceForge {
    fn definir(campo: &mut Option<String>, chave: &str, valor: &str, numero: usize, estranhas: &mut Vec<(String, usize)>) {
        if campo.is_some() {
            estranhas.push((format!("{chave} repetida"), numero));
        } else {
            *campo = Some(valor.trim().to_string());
        }
    }
}

/// Lê o arquivo inteiro. Nunca falha: o que não entende fica registrado.
pub fn parse_script(texto: &str) -> ScriptForge {
    let mut script = ScriptForge::default();
    let mut face = FaceForge::default();
    for (i, bruta) in texto.lines().enumerate() {
        let numero = i + 1;
        let linha = bruta.trim_end_matches('\r');
        let aparada = linha.trim();
        if aparada.is_empty() || aparada.starts_with('#') {
            continue;
        }
        if aparada == "ALTERNATE" {
            script.faces.push(std::mem::take(&mut face));
            continue;
        }
        let Some((chave, valor)) = linha.split_once(':') else {
            face.estranhas.push(("linha sem dois-pontos".to_string(), numero));
            continue;
        };
        let chave = chave.trim();
        match chave {
            "Name" => FaceForge::definir(&mut face.nome, chave, valor, numero, &mut face.estranhas),
            "ManaCost" => FaceForge::definir(&mut face.custo, chave, valor, numero, &mut face.estranhas),
            "Types" => FaceForge::definir(&mut face.tipos, chave, valor, numero, &mut face.estranhas),
            "PT" => FaceForge::definir(&mut face.pt, chave, valor, numero, &mut face.estranhas),
            "Loyalty" => FaceForge::definir(&mut face.lealdade, chave, valor, numero, &mut face.estranhas),
            "Defense" => FaceForge::definir(&mut face.defesa, chave, valor, numero, &mut face.estranhas),
            "Colors" => FaceForge::definir(&mut face.cores, chave, valor, numero, &mut face.estranhas),
            "Oracle" => {
                let texto = valor.trim().replace("\\n", "\n");
                FaceForge::definir(&mut face.oraculo, chave, &texto, numero, &mut face.estranhas)
            }
            "AlternateMode" => script.modo_alternativo = Some(valor.trim().to_string()),
            "K" | "A" | "T" | "S" | "R" => {
                let tipo = match chave {
                    "K" => TipoLinha::K,
                    "A" => TipoLinha::A,
                    "T" => TipoLinha::T,
                    "S" => TipoLinha::S,
                    _ => TipoLinha::R,
                };
                face.linhas.push(LinhaHab { tipo, valor: valor.trim().to_string(), numero });
            }
            "SVar" => match valor.split_once(':') {
                Some((nome, corpo)) => match face.svars.entry(nome.trim().to_string()) {
                    std::collections::btree_map::Entry::Occupied(o) => {
                        face.estranhas.push((format!("SVar {} repetida", o.key()), numero));
                    }
                    std::collections::btree_map::Entry::Vacant(v) => {
                        v.insert(Svar { valor: corpo.trim().to_string(), numero });
                    }
                },
                None => face.estranhas.push(("SVar sem nome".to_string(), numero)),
            },
            outra if IGNORADAS.contains(&outra) => {}
            outra => face.estranhas.push((format!("chave {outra}"), numero)),
        }
    }
    script.faces.push(face);
    script
}

/// Corpo de habilidade: pares `Chave$ Valor` separados por `|`, na ordem.
///
/// O primeiro par diz o que a linha é (`SP$`, `AB$`, `DB$`, `Mode$`, `Event$`).
/// Pedaço sem `$` é corpo malformado: devolve o pedaço como erro.
pub fn pares(corpo: &str) -> Result<Vec<(&str, &str)>, String> {
    let mut out = Vec::new();
    for pedaco in corpo.split('|') {
        let pedaco = pedaco.trim();
        if pedaco.is_empty() {
            continue;
        }
        match pedaco.split_once('$') {
            Some((k, v)) => out.push((k.trim(), v.trim())),
            None => return Err(pedaco.to_string()),
        }
    }
    Ok(out)
}

/// SVar cujo corpo é uma habilidade (e não número, texto ou dica da IA).
pub fn svar_e_habilidade(valor: &str) -> bool {
    ["DB$", "AB$", "SP$", "Mode$", "Event$"].iter().any(|p| valor.trim_start().starts_with(p))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    const DUAS_FACES: &str = "Name:Frente Inventada\nManaCost:1 R\nTypes:Creature Goblin\nPT:2/1\n\
K:Haste\nA:AB$ Draw | Cost$ T | NumCards$ 1\nSVar:X:Count$xPaid\nDeckHas:Ability$Token\n\
Oracle:Haste\\n{T}: Draw a card.\nALTERNATE\nName:Verso Inventado\nTypes:Creature Goblin\nPT:3/3\n";

    #[test]
    fn separa_faces_e_classifica_linhas() {
        let s = parse_script(DUAS_FACES);
        assert_eq!(s.faces.len(), 2);
        let f = &s.faces[0];
        assert_eq!(f.nome.as_deref(), Some("Frente Inventada"));
        assert_eq!(f.custo.as_deref(), Some("1 R"));
        assert_eq!(f.pt.as_deref(), Some("2/1"));
        assert_eq!(f.oraculo.as_deref(), Some("Haste\n{T}: Draw a card."));
        assert_eq!(f.linhas.len(), 2);
        assert_eq!(f.linhas[0].tipo, TipoLinha::K);
        assert_eq!(f.linhas[1].tipo, TipoLinha::A);
        assert_eq!(f.linhas[1].numero, 6);
        assert_eq!(f.svars["X"].valor, "Count$xPaid");
        assert!(f.estranhas.is_empty(), "DeckHas é ignorada: {:?}", f.estranhas);
        assert_eq!(s.faces[1].nome.as_deref(), Some("Verso Inventado"));
    }

    #[test]
    fn chave_desconhecida_e_repetida_ficam_registradas() {
        let s = parse_script("Name:A\nName:B\nText:regra fora do script\nlinha solta\n");
        let e: Vec<&str> = s.faces[0].estranhas.iter().map(|(d, _)| d.as_str()).collect();
        assert_eq!(e, vec!["Name repetida", "chave Text", "linha sem dois-pontos"]);
    }

    #[test]
    fn corpo_vira_pares_na_ordem() {
        let p = pares("SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ x: y").unwrap();
        assert_eq!(p, vec![("SP", "DealDamage"), ("ValidTgts", "Any"), ("NumDmg", "3"), ("SpellDescription", "x: y")]);
        assert_eq!(pares("DB$ Draw | lixo").unwrap_err(), "lixo");
        assert!(pares("").unwrap().is_empty(), "corpo vazio não é erro");
    }

    #[test]
    fn svar_de_habilidade_e_de_dado() {
        assert!(svar_e_habilidade("DB$ Draw | NumCards$ 1"));
        assert!(svar_e_habilidade("Mode$ ChangesZone"));
        assert!(!svar_e_habilidade("Count$xPaid"));
        assert!(!svar_e_habilidade("TRUE"));
    }
}

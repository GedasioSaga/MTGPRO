//! Quarentena automática do Java (plano-tradutor.md §6.4 item 5).
//!
//! Algumas cartas não têm a regra inteira no script: o Java do Forge compara o
//! NOME delas em código (Serum Powder no mulligan, Helm of Obedience no laço,
//! as de draft de Conspiracy). Traduzir só o script dessas cartas daria uma
//! carta que joga diferente sem que nada recuse. O portão varre o Java atrás
//! de literal de string igual a nome de carta, numa linha que compara nome
//! (`getName()`, `isNamed(`, `CardName`...), e a carta vai para
//! `mapa/quarentena-java.txt`.
//!
//! Medido na Fase 0 (`fase0-tradutor.md` §5): forge-game 33 nomes, dos quais
//! 19 só dentro de `staticReplaceDamage` — previsão de dano da IA, "used by the
//! AI to forecast", que não muda regra e por isso é ignorada aqui; forge-ai
//! 37; forge-gui 16 (Serum Powder mora lá). forge-core fica de fora: os
//! literais de lá são os terrenos básicos e `Time Spiral` de catálogo de
//! edição, não regra de carta.
//!
//! Só leitura do clone. Nada daqui grava nele.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::ImportError;

/// Módulos varridos, na ordem do relatório.
pub const MODULOS: &[&str] = &["forge-game", "forge-ai", "forge-gui"];
/// Método cujo corpo é ignorado: só a IA do Forge o usa para prever dano.
pub const METODO_IGNORADO: &str = "staticReplaceDamage";

/// O que a varredura achou.
#[derive(Debug, Default)]
pub struct Varredura {
    pub arquivos: usize,
    pub linhas: usize,
    /// Carta → módulos em que o nome dela é comparado em código.
    pub cartas: BTreeMap<String, BTreeSet<String>>,
    /// Nomes que SÓ apareceram dentro de [`METODO_IGNORADO`].
    pub ignoradas: BTreeSet<String>,
    pub segundos: f64,
}

impl Varredura {
    /// Quantas cartas distintas por módulo (para conferir com a Fase 0).
    pub fn por_modulo(&self) -> BTreeMap<String, usize> {
        let mut out: BTreeMap<String, usize> = BTreeMap::new();
        for modulos in self.cartas.values() {
            for m in modulos {
                *out.entry(m.clone()).or_insert(0) += 1;
            }
        }
        out
    }
}

/// Varre os [`MODULOS`] do clone. Módulo ausente é ERRO: um sparse-checkout
/// sem o Java daria quarentena vazia, e quarentena vazia libera em silêncio
/// justamente as cartas que ela existe para barrar.
pub fn varrer(dir: &Path, nomes: &HashSet<String>) -> Result<Varredura, ImportError> {
    let inicio = Instant::now();
    let mut v = Varredura::default();
    let mut so_ignoradas: BTreeSet<String> = BTreeSet::new();
    for modulo in MODULOS {
        let raiz = dir.join(modulo);
        if !raiz.is_dir() {
            return Err(ImportError::Forge(format!(
                "o clone do Forge em {} não tem {modulo}/: a quarentena do Java não pode ser medida \
                 (sparse-checkout sem o Java?). Use --sem-java para pular de propósito",
                dir.display()
            )));
        }
        let mut arquivos = Vec::new();
        listar_java(&raiz, &mut arquivos)?;
        arquivos.sort();
        for arquivo in arquivos {
            let bytes = fs::read(&arquivo).map_err(|e| ImportError::Io { path: arquivo.display().to_string(), source: e })?;
            let texto = String::from_utf8_lossy(&bytes);
            v.arquivos += 1;
            v.linhas += texto.lines().count();
            for (nome, ignorado) in achados(&texto, nomes) {
                if ignorado {
                    so_ignoradas.insert(nome);
                } else {
                    v.cartas.entry(nome).or_default().insert((*modulo).to_string());
                }
            }
        }
    }
    // Um nome que aparece fora E dentro do método ignorado fica na quarentena.
    v.ignoradas = so_ignoradas.into_iter().filter(|n| !v.cartas.contains_key(n)).collect();
    v.segundos = inicio.elapsed().as_secs_f64();
    Ok(v)
}

fn listar_java(pasta: &Path, out: &mut Vec<PathBuf>) -> Result<(), ImportError> {
    let it = fs::read_dir(pasta).map_err(|e| ImportError::Io { path: pasta.display().to_string(), source: e })?;
    for entrada in it {
        let entrada = entrada.map_err(|e| ImportError::Io { path: pasta.display().to_string(), source: e })?;
        let p = entrada.path();
        if p.is_dir() {
            listar_java(&p, out)?;
        } else if p.extension().is_some_and(|e| e == "java") {
            out.push(p);
        }
    }
    Ok(())
}

/// Nomes de carta comparados em código num arquivo Java: `(nome, ignorado)`,
/// onde `ignorado` diz que a linha está dentro de [`METODO_IGNORADO`].
///
/// Heurística de linha, igual à da Fase 0 (`java_estrito.py`): linha de
/// comentário (`//`, `*`, `/*`) e bloco `/* */` ficam de fora; o literal
/// precisa ser IGUAL a um nome de carta; a linha precisa ter um dos
/// marcadores de comparação de nome. O corpo do método ignorado é achado pela
/// declaração (linha que tem `staticReplaceDamage(` e termina em `{`) e pela
/// contagem de chaves fora de literal e comentário.
pub fn achados(texto: &str, nomes: &HashSet<String>) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut em_bloco = false;
    let mut profundidade: i64 = 0;
    // Profundidade em que o método ignorado começou; `None` fora dele.
    let mut ignorando: Option<i64> = None;
    for linha in texto.lines() {
        let (codigo, literais, ainda_em_bloco) = separar(linha, em_bloco);
        em_bloco = ainda_em_bloco;
        let antes = profundidade;
        for c in codigo.chars() {
            match c {
                '{' => profundidade += 1,
                '}' => profundidade -= 1,
                _ => {}
            }
        }
        let declaracao = codigo.contains(&format!("{METODO_IGNORADO}(")) && codigo.trim_end().ends_with('{');
        if ignorando.is_none() && declaracao {
            ignorando = Some(antes);
        }
        let dentro = ignorando.is_some();
        let s = linha.trim_start();
        let comentario = s.starts_with("//") || s.starts_with('*') || s.starts_with("/*");
        if !comentario && compara_nome(&codigo) {
            for lit in literais {
                if nomes.contains(&lit) {
                    out.push((lit, dentro));
                }
            }
        }
        if ignorando.is_some_and(|d| profundidade <= d) {
            ignorando = None;
        }
    }
    out
}

/// Separa a linha em código (sem literais nem comentários, com os literais
/// trocados por `""`) e a lista de literais de string. Devolve também se a
/// linha termina dentro de um comentário de bloco.
fn separar(linha: &str, mut em_bloco: bool) -> (String, Vec<String>, bool) {
    let mut codigo = String::new();
    let mut literais = Vec::new();
    let cs: Vec<char> = linha.chars().collect();
    let mut i = 0;
    while let Some(&c) = cs.get(i) {
        let prox = cs.get(i + 1).copied();
        if em_bloco {
            if c == '*' && prox == Some('/') {
                em_bloco = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        match (c, prox) {
            ('/', Some('/')) => break,
            ('/', Some('*')) => {
                em_bloco = true;
                i += 2;
            }
            ('"', _) => {
                let (lit, fim) = literal(&cs, i + 1, '"');
                literais.push(lit);
                codigo.push_str("\"\"");
                i = fim;
            }
            ('\'', _) => {
                let (_, fim) = literal(&cs, i + 1, '\'');
                codigo.push_str("''");
                i = fim;
            }
            _ => {
                codigo.push(c);
                i += 1;
            }
        }
    }
    (codigo, literais, em_bloco)
}

/// Conteúdo cru de um literal que começa em `inicio` (logo depois da aspa) e
/// a posição logo depois da aspa de fechamento. Escape `\x` pula o caractere
/// seguinte; literal sem fechamento vai até o fim da linha.
fn literal(cs: &[char], inicio: usize, aspa: char) -> (String, usize) {
    let mut s = String::new();
    let mut i = inicio;
    while let Some(&c) = cs.get(i) {
        if c == '\\' {
            s.push(c);
            if let Some(&e) = cs.get(i + 1) {
                s.push(e);
            }
            i += 2;
            continue;
        }
        if c == aspa {
            return (s, i + 1);
        }
        s.push(c);
        i += 1;
    }
    (s, i)
}

/// A linha compara NOME? Mesmos marcadores do filtro estrito da Fase 0.
fn compara_nome(codigo: &str) -> bool {
    const TRECHOS: &[&str] = &[
        "getName()",
        "getCardName(",
        "getDraftNotes()",
        "isNamed(",
        "hasName(",
        "sharesName",
        "getNonFlippedName",
        "getOracleName",
        "NamedCard",
    ];
    TRECHOS.iter().any(|t| codigo.contains(t)) || palavra(codigo, "named") || card_name(codigo)
}

fn e_palavra(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// `\bnamed\b`.
fn palavra(s: &str, w: &str) -> bool {
    s.match_indices(w).any(|(i, _)| {
        let antes = s.get(..i).and_then(|a| a.chars().next_back());
        let depois = s.get(i + w.len()..).and_then(|d| d.chars().next());
        !e_palavra(antes) && !e_palavra(depois)
    })
}

/// `CardNames?\b` (sem fronteira à esquerda, como na Fase 0: pega
/// `getChosenCardName`).
fn card_name(s: &str) -> bool {
    s.match_indices("CardName").any(|(i, m)| {
        let resto = s.get(i + m.len()..).unwrap_or_default();
        let depois = resto.chars().next();
        !e_palavra(depois) || (depois == Some('s') && !e_palavra(resto.chars().nth(1)))
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn nomes(ns: &[&str]) -> HashSet<String> {
        ns.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn literal_em_comparacao_de_nome_entra_e_o_resto_nao() {
        let java = r#"
class X {
    void a(Card c) {
        if (c.getName().equals("Pó Inventado")) { mulligan(); }
        String s = "Pó Inventado"; // sem comparação de nome
        // if (c.getName().equals("Elmo Inventado")) comentário de linha
        /* c.getName().equals("Elmo Inventado") */
        if (c.isNamed("Nome Que Não É Carta")) {}
        log("x"); if (c.getName().equals("Elmo Inventado")) {}
    }
}"#;
        let a = achados(java, &nomes(&["Pó Inventado", "Elmo Inventado"]));
        assert_eq!(a, vec![("Pó Inventado".to_string(), false), ("Elmo Inventado".to_string(), false)]);
    }

    #[test]
    fn corpo_do_metodo_ignorado_e_marcado_e_so_ele() {
        let java = r#"
public abstract int staticReplaceDamage(final int damage, final Card source, final boolean isCombat);
public final int staticReplaceDamage(final int damage, final Card source, final boolean isCombat) {
    for (Card ca : getGame().getCardsIn(ZoneType.Battlefield)) {
        if (ca.getName().equals("Fornalha Inventada")) { restDamage *= 2; }
        String brace = "}"; char c = '{';
    }
    if (source.getName().equals("Unicórnio Inventado")) { restDamage -= 1; }
}
void depois(Card c) {
    if (c.getName().equals("Unicórnio Inventado")) {}
    int d = staticReplaceDamage(1, c, false);
}"#;
        let a = achados(java, &nomes(&["Fornalha Inventada", "Unicórnio Inventado"]));
        assert_eq!(
            a,
            vec![
                ("Fornalha Inventada".to_string(), true),
                ("Unicórnio Inventado".to_string(), true),
                ("Unicórnio Inventado".to_string(), false),
            ],
            "chave dentro de literal não muda a profundidade; a chamada não abre o método"
        );
    }

    #[test]
    fn marcadores_de_comparacao_seguem_a_fase_0() {
        assert!(compara_nome("if (c.getName() == x)"));
        assert!(compara_nome("card.getChosenCardName()"));
        assert!(compara_nome("List<String> CardNames = x"));
        assert!(!compara_nome("CardNameLength x"), "CardName seguido de letra não é o marcador");
        assert!(compara_nome("cards named x"));
        assert!(!compara_nome("unnamed x"));
        assert!(!compara_nome("equals(x)"));
    }

    #[test]
    fn clone_sem_o_java_e_erro_e_nao_quarentena_vazia() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let raiz = std::env::temp_dir().join(format!("mtgpro-java-teste-{}-{n}", std::process::id()));
        fs::create_dir_all(raiz.join("forge-game").join("src")).unwrap();
        fs::write(
            raiz.join("forge-game").join("src").join("A.java"),
            "class A { boolean b(Card c) { return c.getName().equals(\"Pó Inventado\"); } }\n",
        )
        .unwrap();
        let Err(e) = varrer(&raiz, &nomes(&["Pó Inventado"])) else { panic!("faltam forge-ai e forge-gui") };
        assert!(e.to_string().contains("forge-ai"), "{e}");
        fs::create_dir_all(raiz.join("forge-ai")).unwrap();
        fs::create_dir_all(raiz.join("forge-gui")).unwrap();
        let v = varrer(&raiz, &nomes(&["Pó Inventado"])).unwrap();
        assert_eq!(v.arquivos, 1);
        assert_eq!(v.por_modulo().get("forge-game"), Some(&1));
        let Err(e) = varrer(&raiz.join("nao-existe"), &nomes(&[])) else { panic!("clone ausente") };
        assert!(e.to_string().contains("forge-game"), "{e}");
        fs::remove_dir_all(&raiz).unwrap();
    }
}

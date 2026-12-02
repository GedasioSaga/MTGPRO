//! O slug que o EDHREC usa na URL de um comandante, e só ele.
//!
//! A regra foi tirada das páginas reais (conferida em 02/12/2026 contra
//! `json.edhrec.com/pages/commanders/<slug>.json`):
//!
//! | Nome | Slug |
//! |---|---|
//! | Krenko, Mob Boss | `krenko-mob-boss` |
//! | Minsc & Boo, Timeless Heroes | `minsc-boo-timeless-heroes` |
//! | Lim-Dûl the Necromancer | `lim-dul-the-necromancer` |
//! | Y'shtola, Night's Blessed | `yshtola-nights-blessed` |
//! | Éowyn, Lady of Rohan | `eowyn-lady-of-rohan` |
//! | Esika, God of the Tree // The Prismatic Bridge | `esika-god-of-the-tree` |
//! | Thrasios, Triton Hero + Tymna the Weaver | `thrasios-triton-hero-tymna-the-weaver` |
//!
//! - minúsculas; letra acentuada vira a letra sem acento (`û` → `u`);
//! - espaço e hífen separam palavras, e cada separação vira **um** `-`;
//! - qualquer outra pontuação some sem separar (`Night's` → `nights`,
//!   `Minsc & Boo` → `minsc-boo`, porque o `&` some e os dois espaços viram
//!   uma separação só).
//!
//! **Dupla face**: o EDHREC usa só a face da frente (a página de Esika é
//! `esika-god-of-the-tree`, e o nome dela lá é só "Esika, God of the Tree").
//!
//! **Parceiros** (Partner, Background, Friends forever): o EDHREC junta os
//! dois slugs com `-`, em ordem alfabética, e chama o par de
//! "Thrasios, Triton Hero // Tymna the Weaver". A ordem errada
//! (`tymna-the-weaver-thrasios-triton-hero`) responde 200 com
//! `{"redirect":"/commanders/thrasios-triton-hero-tymna-the-weaver"}`, que
//! `servico` segue uma vez.
//!
//! Por isso ` // ` no nome pedido é ambíguo (dupla face ou par de parceiros) e
//! gera dois candidatos: o par primeiro, a frente depois. Se o par não existe
//! no EDHREC (403), vale a frente. ` + ` é sempre par de parceiros. `&` não
//! serve de separador porque está no nome de "Minsc & Boo".

/// Teto de tamanho do slug: o maior par de parceiros real cabe com folga, e
/// texto livre maior que isso não vira URL.
pub const SLUG_MAX: usize = 120;

/// Teto do nome pedido, antes de qualquer processamento.
pub const NOME_MAX: usize = 300;

/// Separador de parceiros no nome pedido.
const SEPARADOR_PARCEIROS: &str = " + ";
/// Separador do MTGJSON/Scryfall entre as faces, e do EDHREC entre parceiros.
const SEPARADOR_FACES: &str = "//";

/// Um slug que já passou pela validação: só `[a-z0-9-]`, de 1 a
/// [`SLUG_MAX`] caracteres, sem `-` nas pontas. É o único texto vindo do
/// cliente que entra numa URL, e só por este tipo.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Slug(String);

impl Slug {
    pub fn novo(texto: &str) -> Option<Slug> {
        let valido = !texto.is_empty()
            && texto.len() <= SLUG_MAX
            && !texto.starts_with('-')
            && !texto.ends_with('-')
            && texto.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        valido.then(|| Slug(texto.to_string()))
    }

    pub fn como_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Slug {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Slug de UM nome de carta (sem separador de face ou de parceiro).
pub fn slug_do_nome(nome: &str) -> String {
    let mut saida = String::with_capacity(nome.len());
    let mut separar = false;
    for c in nome.chars().flat_map(char::to_lowercase) {
        if c.is_whitespace() || c == '-' {
            separar = true;
            continue;
        }
        let ascii = c.is_ascii_lowercase() || c.is_ascii_digit();
        let acentuada = if ascii { None } else { sem_acento(c) };
        if !ascii && acentuada.is_none() {
            // Pontuação: some sem separar.
            continue;
        }
        if separar && !saida.is_empty() {
            saida.push('-');
        }
        separar = false;
        match acentuada {
            Some(letras) => saida.push_str(letras),
            None => saida.push(c),
        }
    }
    saida
}

/// As letras ASCII de uma letra latina acentuada (já minúscula), ou `None`
/// para o que não é letra. Só o latim acentuado que aparece em nome de carta;
/// o resto some, como a pontuação.
fn sem_acento(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => "a",
        'æ' => "ae",
        'ç' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
        'ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => "o",
        'œ' => "oe",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' => "u",
        'ý' | 'ÿ' => "y",
        'ß' => "ss",
        _ => return None,
    })
}

/// Os slugs a tentar, em ordem, para o nome que o cliente mandou. Vazio
/// quando o nome não produz slug válido (só pontuação, longo demais...).
pub fn candidatos(nome: &str) -> Vec<Slug> {
    let nome = nome.trim();
    if nome.is_empty() || nome.len() > NOME_MAX {
        return Vec::new();
    }

    let mut brutos: Vec<String> = Vec::new();
    if nome.contains(SEPARADOR_PARCEIROS) {
        // Par explícito: cada parceiro pela face da frente.
        let partes: Vec<&str> = nome.split(SEPARADOR_PARCEIROS).map(frente).collect();
        brutos.push(par(&partes));
    } else if nome.contains(SEPARADOR_FACES) {
        let partes: Vec<&str> = nome.split(SEPARADOR_FACES).map(str::trim).collect();
        brutos.push(par(&partes));
        brutos.push(slug_do_nome(frente(nome)));
    } else {
        brutos.push(slug_do_nome(nome));
    }

    let mut saida: Vec<Slug> = Vec::with_capacity(brutos.len());
    for bruto in brutos {
        if let Some(slug) = Slug::novo(&bruto) {
            if !saida.contains(&slug) {
                saida.push(slug);
            }
        }
    }
    saida
}

/// Face da frente de um nome "A // B" (ou o nome inteiro, sem `//`).
fn frente(nome: &str) -> &str {
    nome.split(SEPARADOR_FACES).next().unwrap_or(nome).trim()
}

/// Slug de par: os slugs das partes não vazias em ordem alfabética, unidos
/// por `-` (a ordem que o EDHREC usa).
fn par(partes: &[&str]) -> String {
    let mut slugs: Vec<String> =
        partes.iter().map(|p| slug_do_nome(p)).filter(|s| !s.is_empty()).collect();
    slugs.sort();
    slugs.join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn so_texto(nome: &str) -> Vec<String> {
        candidatos(nome).into_iter().map(|s| s.0).collect()
    }

    #[test]
    fn nomes_reais_viram_o_slug_do_edhrec() {
        assert_eq!(slug_do_nome("Krenko, Mob Boss"), "krenko-mob-boss");
        assert_eq!(slug_do_nome("Minsc & Boo, Timeless Heroes"), "minsc-boo-timeless-heroes");
        assert_eq!(slug_do_nome("Lim-Dûl the Necromancer"), "lim-dul-the-necromancer");
        assert_eq!(slug_do_nome("Y'shtola, Night's Blessed"), "yshtola-nights-blessed");
        assert_eq!(slug_do_nome("Éowyn, Lady of Rohan"), "eowyn-lady-of-rohan");
        assert_eq!(slug_do_nome("Gríma, Saruman's Footman"), "grima-sarumans-footman");
        assert_eq!(slug_do_nome("Kiki-Jiki, Mirror Breaker"), "kiki-jiki-mirror-breaker");
    }

    #[test]
    fn parceiros_vao_em_ordem_alfabetica() {
        assert_eq!(
            so_texto("Tymna the Weaver + Thrasios, Triton Hero"),
            vec!["thrasios-triton-hero-tymna-the-weaver"]
        );
    }

    #[test]
    fn barra_dupla_tenta_o_par_e_depois_a_frente() {
        assert_eq!(
            so_texto("Esika, God of the Tree // The Prismatic Bridge"),
            vec!["esika-god-of-the-tree-the-prismatic-bridge", "esika-god-of-the-tree"]
        );
    }

    #[test]
    fn nome_sem_letra_vazio_ou_longo_nao_gera_slug() {
        assert!(candidatos("").is_empty());
        assert!(candidatos("   ").is_empty());
        assert!(candidatos("&&& ,,, '''").is_empty());
        assert!(candidatos("../../etc/passwd").iter().all(|s| s.0 == "etcpasswd"));
        assert!(candidatos(&"a".repeat(NOME_MAX + 1)).is_empty());
        // Cabe no teto do nome, mas o slug passaria de 120.
        assert!(candidatos(&"a".repeat(SLUG_MAX + 1)).is_empty());
    }

    #[test]
    fn slug_so_aceita_o_alfabeto_seguro() {
        assert!(Slug::novo("krenko-mob-boss").is_some());
        for ruim in ["", "-a", "a-", "A", "a.b", "a/b", "a b", "a%2e", "ação"] {
            assert!(Slug::novo(ruim).is_none(), "{ruim:?} passou");
        }
        assert!(Slug::novo(&"a".repeat(SLUG_MAX)).is_some());
        assert!(Slug::novo(&"a".repeat(SLUG_MAX + 1)).is_none());
    }
}

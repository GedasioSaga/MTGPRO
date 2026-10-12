//! Conferência de oráculo: o texto do script do Forge diz o mesmo que o do
//! Scryfall?
//!
//! Medido na Fase 0 (`data/ponte-forge/fase0-tradutor.md`): comparar só depois
//! de tirar o lembrete recusaria ~40% do catálogo, porque a divergência de
//! FORMATAÇÃO quase toda vem de auto-referência ("this creature" no Scryfall ×
//! nome da carta no Forge). Com as camadas abaixo sobra ~1% do gabarito, e aí
//! "divergiu = recusa" é barato.
//!
//! As camadas são as de `fase0.py` (`etapas`, e0 a e5), na mesma ordem. A sexta
//! camada da Fase 0 ("mesmas palavras em outra ordem") fica de fora DE
//! PROPÓSITO: ordenar palavras pode esconder mudança de sentido, e ela só
//! comprava 36 cartas do gabarito.

/// Palavras que "this <palavra>" usa para a carta falar de si.
const AUTO: &[&str] = &[
    "creature", "artifact", "enchantment", "land", "planeswalker", "permanent", "spell", "card", "Aura",
    "Equipment", "Vehicle", "battle", "Saga", "Class", "Room", "Case", "token", "Siege", "Background", "Food",
    "Clue", "Treasure", "Contraption", "Attraction", "Fortification", "Dungeon", "Plane", "Scheme", "Conspiracy",
];

/// `true` quando os dois textos dizem o mesmo depois da normalização.
pub fn confere(scryfall: &str, nome_scryfall: &str, forge: &str, nome_forge: &str) -> bool {
    normalizar(scryfall, nome_scryfall) == normalizar(forge, nome_forge)
}

/// Forma comparável de um texto de oráculo.
pub fn normalizar(texto: &str, nome: &str) -> String {
    let s = com_til(texto, nome);
    let e0 = ws(&s);
    let e1 = ws(&lealdade(&tipografia(&e0)));
    let e2 = ws(&sem_lembrete(&e1));
    let e3 = ws(&auto_referencia(&e2));
    let e4 = pontos_e_espacos(&e3.to_lowercase()).trim().to_string();
    ws(&e4.replace(" of their choice", "").replace(" of his or her choice", ""))
}

/// Nome próprio, `CARDNAME` e `NICKNAME` viram `~`. Carta lendária com vírgula
/// ("Isamaru, Hound of Konda") também se chama só pela parte antes dela.
fn com_til(texto: &str, nome: &str) -> String {
    let mut s = texto.replace("CARDNAME", "~").replace("NICKNAME", "~");
    let mut alvos: Vec<&str> = vec![nome];
    if let Some((curto, _)) = nome.split_once(',') {
        alvos.push(curto);
    }
    alvos.sort_by_key(|a| std::cmp::Reverse(a.len()));
    for a in alvos {
        if !a.is_empty() {
            s = s.replace(a, "~");
        }
    }
    s
}

fn ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tipografia(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2212}' | '\u{2014}' | '\u{2013}' => '-',
            '\u{2019}' | '\u{2018}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2022}' => '*',
            '\u{00A0}' => ' ',
            outro => outro,
        })
        .collect()
}

/// "[+1]:" vira "+1:" — a grafia de lealdade do Scryfall antigo.
fn lealdade(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '[' {
            if let Some((miolo, fim)) = miolo_de_lealdade(&cs, i + 1) {
                out.push_str(&miolo);
                out.push(':');
                i = fim;
                continue;
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

/// A partir de `inicio` (logo depois de `[`), reconhece `[+-]?(\d+|X)]:` e
/// devolve o miolo e o índice depois do `:`.
fn miolo_de_lealdade(cs: &[char], inicio: usize) -> Option<(String, usize)> {
    let mut j = inicio;
    let mut miolo = String::new();
    if let Some(&c) = cs.get(j) {
        if c == '+' || c == '-' {
            miolo.push(c);
            j += 1;
        }
    }
    if cs.get(j) == Some(&'X') {
        miolo.push('X');
        j += 1;
    } else {
        let antes = j;
        while let Some(&c) = cs.get(j) {
            if !c.is_ascii_digit() {
                break;
            }
            miolo.push(c);
            j += 1;
        }
        if j == antes {
            return None;
        }
    }
    if cs.get(j) == Some(&']') && cs.get(j + 1) == Some(&':') {
        Some((miolo, j + 2))
    } else {
        None
    }
}

/// Tira cada "(...)" sem parêntese dentro — o texto de lembrete. Uma passada
/// só, como o `re.sub` da Fase 0: em "(a (b) c)" sai só o "(b)".
fn sem_lembrete(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut aberto: Option<String> = None;
    for c in s.chars() {
        match c {
            '(' => {
                if let Some(buf) = aberto.take() {
                    out.push_str(&buf);
                }
                aberto = Some(String::from('('));
            }
            ')' => match aberto.take() {
                Some(_) => {}
                None => out.push(')'),
            },
            outro => match aberto.as_mut() {
                Some(buf) => buf.push(outro),
                None => out.push(outro),
            },
        }
    }
    if let Some(buf) = aberto {
        out.push_str(&buf);
    }
    out
}

fn palavra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// "this creature" / "This spell" (e as outras de [`AUTO`]) viram `~`.
fn auto_referencia(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < cs.len() {
        let fronteira = i == 0 || !palavra(cs[i - 1]);
        if fronteira && (cs[i] == 't' || cs[i] == 'T') && cs.get(i + 1..i + 5) == Some(&['h', 'i', 's', ' ']) {
            let mut j = i + 5;
            let mut w = String::new();
            while let Some(&c) = cs.get(j) {
                if !palavra(c) {
                    break;
                }
                w.push(c);
                j += 1;
            }
            if AUTO.contains(&w.as_str()) {
                out.push('~');
                i = j;
                continue;
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

/// Sequência de pontos e espaços vira um espaço só.
fn pontos_e_espacos(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut em_sequencia = false;
    for c in s.chars() {
        if c == '.' || c.is_whitespace() {
            if !em_sequencia {
                out.push(' ');
                em_sequencia = true;
            }
        } else {
            out.push(c);
            em_sequencia = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn auto_referencia_iguala_nome_e_this_creature() {
        assert!(confere(
            "When this creature enters, draw a card.",
            "Visionario Inventado",
            "When CARDNAME enters, draw a card.",
            "Visionario Inventado",
        ));
        assert!(confere(
            "Visionario Inventado deals 3 damage to any target.",
            "Visionario Inventado",
            "This spell deals 3 damage to any target.",
            "Visionario Inventado",
        ));
    }

    #[test]
    fn nome_curto_de_lendaria_vira_til() {
        assert_eq!(normalizar("Ana, a Inventada attacks. Ana gets +1/+1.", "Ana, a Inventada"), "~ attacks ~ gets +1/+1");
    }

    #[test]
    fn lembrete_tipografia_caixa_e_ponto() {
        assert!(confere(
            "Flying (This creature can't be blocked except by creatures with flying or reach.)",
            "X",
            "Flying",
            "X",
        ));
        assert!(confere("[+1]: You gain 2 life.", "X", "+1: You gain 2 life", "X"));
        // `\n` literal tem de ter virado quebra antes (script.rs faz isso).
        assert!(!confere("Choose one \u{2014}\n\u{2022} Draw a card.", "X", "Choose one -\\n* draw a card", "X"));
        assert!(confere("Choose one \u{2014}\n\u{2022} Draw a card.", "X", "Choose one -\n* draw a card", "X"));
        assert!(confere(
            "Each opponent sacrifices a creature of their choice.",
            "X",
            "Each opponent sacrifices a creature.",
            "X"
        ));
    }

    #[test]
    fn texto_diferente_de_verdade_continua_diferente() {
        assert!(!confere("Draw two cards.", "X", "Draw a card.", "X"));
        // Mesmas palavras em outra ordem NÃO é aceito (camada 6 da Fase 0 fica de fora).
        assert!(!confere("Reach, vigilance", "X", "Vigilance, reach", "X"));
        // "this creatures" não é auto-referência: a palavra inteira tem de casar.
        assert_eq!(normalizar("this creatures", "Q"), "this creatures");
    }

    #[test]
    fn lembrete_aninhado_sai_so_o_de_dentro() {
        assert_eq!(sem_lembrete("a (b (c) d) e"), "a (b  d) e");
        assert_eq!(sem_lembrete("sem fechar (x"), "sem fechar (x");
    }

    #[test]
    fn lealdade_so_casa_a_forma_completa() {
        assert_eq!(lealdade("[-2]: x [X]: y [+10]: z"), "-2: x X: y +10: z");
        assert_eq!(lealdade("[a]: x [1] y"), "[a]: x [1] y");
    }
}

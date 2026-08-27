//! Família **busca na biblioteca**: "search your library for ...".
//!
//! A frase tem sempre a mesma forma — um sintagma dizendo *o que* procurar,
//! seguido de cláusulas dizendo *o que fazer* com o que foi achado. O sintagma
//! vira `Filter`; as cláusulas viram o `SearchDest`.
//!
//! O destino é a carta. Evolving Wilds põe a terra no campo **virada**, Cultivate
//! põe uma na mão e Sylvan Scrying põe no topo: compilar uma como a outra troca
//! a carta por outra parecida, que é o erro que este compilador não pode cometer.
//! Por isso cláusula desconhecida devolve `Ok(None)` (carta fica de fora) em vez
//! de virar um destino "mais ou menos".
//!
//! # A biblioteca varrida nem sempre é a sua (24/08/2026)
//!
//! `Effect::SearchLibrary` sempre teve o campo `player`, e
//! `engine/resolve.rs::search_library` sempre varreu **a biblioteca daquele
//! jogador**, perguntando **àquele jogador** o que achar. Até esta data só a
//! forma "search your library for ..." era lida, então esse campo nunca chegava
//! a valer nada além de `You`: era encanamento ligado numa ponta só.
//!
//! Path to Exile, Ghost Quarter e Assassin's Trophy escrevem "its controller
//! may search **their** library"; Veteran Explorer escreve "each player may
//! search their library". O despachante de [`super::effect_player`] já resolve
//! esses sujeitos (`its controller`, `each player`, `target player`) e já
//! entrega o `PlayerRef` pronto — faltava esta família aceitar o possessivo
//! correspondente.
//!
//! ## O possessivo tem de bater, e é ele que trava o roubo de carta
//!
//! `SearchDest::Hand` significa "a mão de quem procurou", não "a sua mão" —
//! `put_found_card` recebe o mesmo `player` da busca. Então "search their
//! library ... put it into your hand" seria uma carta que o oráculo não
//! escreve e que roubaria a carta achada. [`Dono`] existe para isso: o
//! possessivo da abertura fica gravado e toda cláusula de destino é conferida
//! contra ele.
//!
//! ## Divergência conhecida: o "may" e o embaralhamento
//!
//! "Its controller **may** search their library" não vira [`Effect::May`], e a
//! razão é que `May` pergunta ao `ctx.controller` — quem lançou a mágica. Em
//! Path to Exile isso deixaria o dono do Path decidir se o oponente rampa, que
//! é carta bem diferente da impressa. Wrapper errado é pior que wrapper nenhum.
//!
//! O "may" é quase todo redundante: CR 701.19b diz que procurar em zona
//! escondida nunca obriga a achar, e o motor já implementa isso pedindo a
//! seleção com mínimo zero. O que sobra de diferença é o embaralhamento — quem
//! recusa a busca inteira não embaralha, e aqui a busca sempre acontece (com
//! zero cartas achadas), então a biblioteca sempre embaralha. Perde quem tinha
//! o topo arrumado e recusaria a rampa para preservá-lo.
//!
//! O conserto certo é do lado do IR e está reportado: `Effect::May` precisa de
//! um campo `who: PlayerRef`, como `Effect::UnlessPays` já tem. Enquanto ele
//! não vier, esta é a leitura que joga a carta certa em toda linha menos essa.

use mtg_core::ir::{Effect, Filter, PlayerRef, SearchDest, Value};

use crate::parse::{Parsed, Unsupported};

use super::amount::split_count;
use super::effect::parse_sentence;
use super::selector::parse_filter_phrase;
use super::targets::Targets;
use super::text::trim_for_reason;

/// De quem são a biblioteca varrida e as zonas de destino.
///
/// O oráculo é rígido no possessivo: quem procura na própria biblioteca lê
/// "your library" e manda a carta "into your hand"; quem procura por ordem
/// alheia lê "their library" e "into their hand". Guardar qual dos dois abriu a
/// frase e exigir o mesmo em toda cláusula é o que impede a mistura descrita no
/// cabeçalho do módulo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dono {
    Voce,
    Dele,
}

impl Dono {
    /// O possessivo com que este dono escreve as zonas de destino.
    fn possessivo(self) -> &'static str {
        match self {
            Dono::Voce => "your",
            Dono::Dele => "their",
        }
    }

    /// O sujeito que o despachante achou combina com o possessivo do texto?
    ///
    /// Sem esta conferência, um sujeito elidido (que vira `You`) casaria com
    /// "their library" e a busca cairia na biblioteca errada — erro que nenhum
    /// tipo pega, porque `PlayerRef` cabe em qualquer um dos dois.
    fn concorda_com(self, player: &PlayerRef) -> bool {
        matches!(player, PlayerRef::You) == (self == Dono::Voce)
    }
}

/// Abertura da frase: descarta o "may" redundante e diz de quem é a biblioteca.
///
/// O "may" sai aqui e não vira `Effect::May` de propósito — ver a divergência
/// documentada no cabeçalho do módulo. As formas em terceira pessoa
/// ("searches") vêm do oráculo quando o sujeito foi dito por extenso: "each
/// player searches their library", "its controller searches their library".
fn abre_busca(rest: &str) -> Option<(Dono, &str)> {
    let rest = rest.strip_prefix("may ").unwrap_or(rest);
    const ABERTURAS: [(&str, Dono); 5] = [
        ("search your library for ", Dono::Voce),
        ("search their library for ", Dono::Dele),
        ("searches their library for ", Dono::Dele),
        // Grafia anterior a 2015, ainda impressa em milhares de cartas antigas.
        ("search his or her library for ", Dono::Dele),
        ("searches his or her library for ", Dono::Dele),
    ];
    ABERTURAS
        .iter()
        .find_map(|(abertura, dono)| rest.strip_prefix(abertura).map(|body| (*dono, body)))
}

/// "search your library for a basic land card, put it onto the battlefield
/// tapped, then shuffle"
///
/// Gamble ("... put that card into your hand, discard a card at random, then
/// shuffle") acrescenta uma oração que não é cláusula de busca — é um efeito
/// à parte, de sujeito jogador. Antes esse segmento desconhecido reprovava a
/// frase inteira (`em_clausulas` já verdadeiro por causa do "put"). Agora,
/// só quando o dono é você — "their" pertence a outro jogador, e recompilar o
/// segmento aqui assumiria "you" implícito errado —, o segmento sobrando tenta
/// compilar pelo mesmo `parse_sentence` que qualquer frase solta usa; se
/// compilar, entra em sequência depois da busca. Se não compilar, o
/// comportamento é o de antes: a carta fica de fora.
pub(super) fn search_library(
    player: PlayerRef,
    rest: &str,
    t: &mut Targets,
) -> Parsed<Option<Effect>> {
    let Some((dono, body)) = abre_busca(rest) else {
        return Ok(None);
    };
    if !dono.concorda_com(&player) {
        return Ok(None);
    }
    // O sintagma é tudo o que vem antes da primeira cláusula reconhecida;
    // depois dela, um segmento desconhecido significa que a frase diz mais do
    // que este efeito faz — a não ser que ele próprio seja um efeito de
    // sujeito jogador que sequencia depois da busca (ver comentário acima).
    let mut what = String::new();
    let mut dest: Option<SearchDest> = None;
    let mut shuffles = false;
    let mut em_clausulas = false;
    let mut depois_da_busca: Vec<Effect> = Vec::new();
    let mut viu_embaralha = false;
    for (sep, seg) in segmentos(body) {
        match clausula(seg, dono) {
            Some(Clausula::SemEfeito) => em_clausulas = true,
            Some(Clausula::Embaralha) => {
                em_clausulas = true;
                shuffles = true;
                viu_embaralha = true;
            }
            Some(Clausula::Destino(d)) => {
                em_clausulas = true;
                // Dois destinos diferentes na mesma busca ("put one onto the
                // battlefield tapped and the other into your hand") repartem as
                // cartas achadas, e um `SearchDest` só sabe um destino para todas.
                if dest.is_some_and(|antigo| antigo != d) {
                    return Ok(None);
                }
                dest = Some(d);
            }
            None if em_clausulas => {
                if dono != Dono::Voce || viu_embaralha {
                    return Ok(None);
                }
                let seg = seg.strip_prefix("and ").unwrap_or(seg);
                match parse_sentence(seg, t) {
                    Ok(effeito) => depois_da_busca.push(effeito),
                    Err(_) => return Ok(None),
                }
            }
            None => {
                what.push_str(sep);
                what.push_str(seg);
            }
        }
    }
    let Some(dest) = dest else {
        return Ok(None);
    };
    let (count, filter) = search_subject(&what)?;
    let search = Effect::SearchLibrary { count, filter, player: player.clone(), dest };
    // O motor já embaralha ao fim da busca (CR 701.19c), mas o IR espelha o
    // texto impresso, não a conveniência do interpretador. A exceção é o topo:
    // lá o embaralhamento acontece **antes** de a carta ser posta por cima, e
    // repetí-lo depois enterraria de volta a carta que o texto manda deixar no
    // topo — o motor já faz a ordem certa dentro de `SearchDest::TopOfLibrary`.
    let redundante = dest == SearchDest::TopOfLibrary;
    let mut sequencia = vec![search];
    sequencia.append(&mut depois_da_busca);
    if shuffles && !redundante {
        sequencia.push(Effect::ShuffleLibrary { player });
    }
    Ok(Some(if sequencia.len() == 1 {
        // `sequencia.len() == 1` acabou de ser checado na condição do `if`
        // acima; nada entre a checagem e o `pop()` muta `sequencia`.
        #[allow(clippy::expect_used)]
        sequencia.pop().expect("sequencia tem ao menos a busca")
    } else {
        Effect::Sequence(sequencia)
    }))
}

/// O que um segmento depois do sintagma diz.
enum Clausula {
    /// Não muda estado de jogo (revelar, com a informação escondida do motor).
    SemEfeito,
    Embaralha,
    Destino(SearchDest),
}

/// Quebra o corpo em segmentos, guardando o separador que veio antes de cada um.
///
/// Vírgula e "and" separam cláusula, mas também aparecem **dentro** do sintagma
/// ("a basic island, mountain, or plains card", "basic land cards and/or gate
/// cards"), então o separador volta junto: o sintagma é remontado igual ao
/// impresso e o léxico de seletor recebe a frase que ele conhece.
fn segmentos(body: &str) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    for (i, apos_virgula) in body.split(", ").enumerate() {
        for (j, seg) in apos_virgula.split(" and ").enumerate() {
            let sep = if j > 0 {
                " and "
            } else if i > 0 {
                ", "
            } else {
                ""
            };
            out.push((sep, seg));
        }
    }
    out
}

/// Cláusula que vem depois do sintagma da busca; `None` é "isto ainda é sintagma".
///
/// A comparação é por igualdade da frase inteira, de propósito: "put one onto
/// the battlefield tapped and the other into your hand" tem "onto the
/// battlefield tapped" dentro, e casar por contém daria a essa carta o destino
/// errado para metade das cartas achadas.
fn clausula(part: &str, dono: Dono) -> Option<Clausula> {
    // "reveal it, and put it into your hand" — a última cláusula da lista vem
    // com o "and" colado. "and/or" não tem o espaço e passa batido, que é o
    // certo: ali o "and" é do sintagma, não da lista de cláusulas.
    let part = part.strip_prefix("and ").unwrap_or(part);
    // O oráculo conjuga o verbo quando o sujeito foi dito por extenso ("each
    // player searches ..., puts ..., then shuffles"). O `-s` é do sujeito, não
    // do efeito: normalizar aqui é o que faz uma cláusula só valer para as duas
    // grafias, em vez de duplicar a tabela inteira e deixar as duas divergirem.
    let part = despluraliza(part, "reveals ", "reveal ");
    let part = despluraliza(&part, "puts ", "put ");
    let part = despluraliza(&part, "shuffles", "shuffle");
    match part.as_str() {
        "reveal it" | "reveal them" | "reveal that card" | "reveal those cards" => {
            return Some(Clausula::SemEfeito);
        }
        "then shuffle" | "shuffle" => return Some(Clausula::Embaralha),
        _ => {}
    }
    // "put it into your hand" — o pronome é a carta achada, e o oráculo alterna
    // entre quatro formas para a mesma coisa.
    const PRONOMES: [&str; 4] = ["it", "them", "that card", "those cards"];
    let resto = part.strip_prefix("put ")?;
    let resto = PRONOMES
        .iter()
        .find_map(|p| resto.strip_prefix(p).and_then(|r| r.strip_prefix(' ')))?;
    let seu = dono.possessivo();
    let dest = match resto {
        _ if resto == format!("into {seu} hand") => SearchDest::Hand,
        _ if resto == format!("into {seu} graveyard") => SearchDest::Graveyard,
        "onto the battlefield" => SearchDest::Battlefield { tapped: false },
        "onto the battlefield tapped" => SearchDest::Battlefield { tapped: true },
        // "under their control" só aparece quando quem procura não é você, e é
        // redundante: `put_found_card` já põe a carta sob o controle de quem
        // procurou. Aceitá-la sem conferir o dono deixaria "put it onto the
        // battlefield under their control" numa busca sua virar entrada sob o
        // seu controle, que é outra carta.
        "onto the battlefield under their control" if dono == Dono::Dele => {
            SearchDest::Battlefield { tapped: false }
        }
        "onto the battlefield tapped under their control" if dono == Dono::Dele => {
            SearchDest::Battlefield { tapped: true }
        }
        "on top" | "on top in any order" => SearchDest::TopOfLibrary,
        _ if resto == format!("on top of {seu} library") => SearchDest::TopOfLibrary,
        _ => return None,
    };
    Some(Clausula::Destino(dest))
}

/// Troca a desinência de terceira pessoa pelo imperativo, se ela estiver ali.
fn despluraliza(part: &str, terceira: &str, imperativo: &str) -> String {
    match part.strip_prefix(terceira) {
        Some(resto) => format!("{imperativo}{resto}"),
        // "then shuffles" tem a conjugação no fim, não no começo.
        None => match part.strip_suffix(terceira) {
            Some(cabeca) => format!("{cabeca}{imperativo}"),
            None => part.to_string(),
        },
    }
}

/// "a basic land card" -> (1, terreno básico); "up to two creature cards" -> (2, criatura).
fn search_subject(phrase: &str) -> Parsed<(Value, Filter)> {
    let trimmed = phrase.trim();
    let (count, rest) = split_count(trimmed.strip_prefix("up to ").unwrap_or(trimmed));
    // Artigo não filtra nada: "a card" é uma carta qualquer.
    let rest = rest.trim_start_matches("an ").trim_start_matches("a ").trim();
    let (head, qualifier) = match rest.split_once(" with ") {
        Some((h, q)) => (h.trim(), Some(q.trim())),
        None => (rest, None),
    };
    // Na biblioteca o oráculo diz "card" onde o léxico de sintagma só conhece
    // nome de tipo; "permanent" é o substantivo que já significa `Filter::Any`.
    let noun = match head {
        "card" | "cards" => "permanent",
        other => other
            .strip_suffix(" cards")
            .or_else(|| other.strip_suffix(" card"))
            .ok_or_else(|| Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))))?,
    };
    let noun = distribuir_basico(noun);
    let text = match qualifier {
        Some(q) => format!("{noun} with {q}"),
        None => noun.clone(),
    };
    let parsed = parse_filter_phrase(&text)?;
    if parsed.owner.is_some() {
        return Err(Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))));
    }
    Ok((Value::Const(i32::from(count)), parsed.filter))
}

/// "basic island, mountain, or plains" -> "basic island, basic mountain, basic plains".
///
/// O oráculo escreve o supertipo uma vez só, mas ele qualifica **cada**
/// alternativa. Sem distribuir, o "ou" da lista prenderia `basic` só na primeira
/// parcela e a busca aceitaria uma Montanha não-básica — carta melhor que a
/// impressa, que é o erro que este compilador não pode cometer.
fn distribuir_basico(noun: &str) -> String {
    let Some(lista) = noun.strip_prefix("basic ") else {
        return noun.to_string();
    };
    if !lista.contains(", ") && !lista.contains(" or ") {
        return noun.to_string();
    }
    let mut out = String::with_capacity(noun.len() * 2);
    for (i, parcela) in lista.split(", ").enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        for (j, alternativa) in parcela.split(" or ").enumerate() {
            if j > 0 {
                out.push_str(" or ");
            }
            out.push_str("basic ");
            out.push_str(alternativa.strip_prefix("or ").unwrap_or(alternativa));
        }
    }
    out
}

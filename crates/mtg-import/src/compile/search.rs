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
//!
//! # Duas famílias medidas nesta rodada (28/08/2026) e por que ficaram de fora
//!
//! ## "search your library and/or graveyard for a card named X" (41 cartas)
//!
//! Quase toda a família Superfriends de March of the Machine: "you may search
//! your library and/or graveyard for a card named <planeswalker>, reveal it,
//! and put it into your hand. If you search your library this way, shuffle."
//! O sintagma sozinho abriria (`abre_busca` ganharia uma terceira abertura, e
//! o cemitério viraria um `Effect::ChooseFromZone` com `Selector { zone:
//! Graveyard, filter: HasName(...) }` seguido de `Effect::ReturnToHand {
//! target: ObjRef::Remembered(0) }` — o mesmo par que Duress já usa para
//! "that player discards that card"). O que trava é a ÚLTIMA oração: "If you
//! search your library this way, shuffle." vem depois de um PONTO, então
//! `text::split_sentences` a entrega para `effect::parse_effect_block` como
//! frase própria — e nenhuma regra reconhece "if you search ... this way,
//! shuffle" como frase de jogador. Sem um rider ali (do mesmo tipo que
//! `NEW_TARGETS_RIDER` já é para "you may choose new targets for the copy"),
//! a frase 2 desta função nunca chega a ser tentada: a carta reprova na frase
//! 3, que mora em `effect.rs`, fora do escopo deste arquivo. Pedido de IR:
//! nenhum — pedido de RIDER em `effect::parse_effect_block`.
//!
//! ## "search your library for a card named ~" (17 cartas: Screaming Seahawk,
//! Avarax, Elvish Clancaller, Whisper Squad...)
//!
//! Todas buscam OUTRA cópia de SI MESMAS. `search_noun_phrase` recusa `~` de
//! propósito (ver o comentário lá): o nome verdadeiro da carta já virou `~`
//! em `text::paragraphs`, bem antes de `rest`/`body` chegarem a esta função, e
//! um `Filter::HasName("~")` procuraria uma carta que não existe — busca vazia
//! e muda para sempre. O conserto não é vocabulário de IR novo (`HasName(String)`
//! já bastaria com o nome de verdade); é ENCANAMENTO: `PlayerRule` (registry.rs)
//! não carrega o nome da carta, só `player`/`rest`/`t`. Threading o nome por
//! toda a tabela de `PLAYER_RULES` — cada função já implementada teria a
//! assinatura mudada — é mudança grande demais para uma rodada de escopo
//! fechado em dois arquivos; fica registrado para quem tiver escopo em
//! `registry.rs` inteiro.

use mtg_core::ir::{Effect, Filter, PlayerRef, SearchDest, Value};

use crate::parse::{Parsed, Unsupported};

use super::amount::{parse_amount, split_count};
use super::effect::parse_sentence;
use super::selector::{is_permanent_card_head, parse_filter_phrase, permanent_card_filter};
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
    let mut duplo: Option<(SearchDest, SearchDest)> = None;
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
                // battlefield tapped and the other into your hand") chegam por
                // `Clausula::DestinoDuplo`, não por aqui — misturar as duas
                // formas na mesma frase não é nada que o oráculo escreva.
                if duplo.is_some() || dest.is_some_and(|antigo| antigo != d) {
                    return Ok(None);
                }
                dest = Some(d);
            }
            Some(Clausula::DestinoDuplo(a, b)) => {
                em_clausulas = true;
                if dest.is_some() || duplo.is_some() {
                    return Ok(None);
                }
                duplo = Some((a, b));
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
    // "a card named X and/or a card named Y" (Alpine Houndmaster) é DUAS
    // buscas por nome independentes, não uma alternativa dentro de uma busca
    // só — ver a nota em `named_duo`. Intercepta ANTES de `search_subject`
    // porque aquela função (via `search_noun_phrase`) só sabe ler UM
    // sintagma e devolveria erro para o "and/or" inteiro.
    if let Some((a, b)) = named_duo(&what) {
        if duplo.is_some() {
            return Ok(None);
        }
        let Some(dest) = dest else {
            return Ok(None);
        };
        let mut sequencia = vec![
            Effect::SearchLibrary { count: Value::Const(1), filter: a, player: player.clone(), dest },
            Effect::SearchLibrary { count: Value::Const(1), filter: b, player, dest },
        ];
        sequencia.append(&mut depois_da_busca);
        // Mesmo motivo do ramo `duplo` logo abaixo: cada `SearchLibrary` já
        // embaralha sozinha (CR 701.19c), então duas buscas já embaralham
        // duas vezes sem precisar de um terceiro efeito.
        return Ok(Some(Effect::Sequence(sequencia)));
    }
    let (count, filter) = search_subject(&what)?;
    // "put one onto the battlefield tapped and the other into your hand"
    // reparte as cartas achadas entre DOIS destinos, e um `SearchLibrary` só
    // conhece um. A tradução fiel não é escolher um dos dois (pior: as duas
    // cartas iriam para o mesmo lugar, um upgrade que o oráculo não imprime) —
    // é reconhecer que "até duas, uma aqui e a outra ali" é o mesmo que duas
    // buscas independentes de "até uma" cada, uma por destino. `ask_select`
    // já pede seleção com mínimo zero (CR 701.19b), então declinar a primeira
    // e aceitar a segunda dá ao jogador exatamente a mesma escolha que o texto
    // describe para quando só uma carta é achada. Só fecha quando a busca
    // original pedia exatamente duas: "a outra" não existe para nenhum outro
    // número.
    if let Some((a, b)) = duplo {
        if count != Value::Const(2) {
            return Ok(None);
        }
        let mut sequencia = vec![
            Effect::SearchLibrary { count: Value::Const(1), filter: filter.clone(), player: player.clone(), dest: a },
            Effect::SearchLibrary { count: Value::Const(1), filter, player, dest: b },
        ];
        sequencia.append(&mut depois_da_busca);
        // O motor já embaralha ao fim de CADA `SearchLibrary` (CR 701.19c), então
        // as duas buscas desta sequência já embaralham a biblioteca duas vezes
        // sozinhas — o "then shuffle" do texto não precisa de um terceiro efeito.
        return Ok(Some(Effect::Sequence(sequencia)));
    }
    let Some(dest) = dest else {
        return Ok(None);
    };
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
    /// "put one X and the other Y" — um destino para cada carta achada.
    DestinoDuplo(SearchDest, SearchDest),
}

/// Quebra o corpo em segmentos, guardando o separador que veio antes de cada um.
///
/// Vírgula e "and" separam cláusula, mas também aparecem **dentro** do sintagma
/// ("a basic island, mountain, or plains card", "basic land cards and/or gate
/// cards"), então o separador volta junto: o sintagma é remontado igual ao
/// impresso e o léxico de seletor recebe a frase que ele conhece.
///
/// NÃO quebra por ponto final: `effect::parse_effect_block` já cortou o
/// parágrafo em orações por `text::split_sentences` antes de qualquer
/// reconhecedor de frase ver o texto (é o mesmo mecanismo do `NEW_TARGETS_RIDER`
/// em `effect.rs`), então `body` aqui nunca atravessa um ponto — Fork in the
/// Road ("... and reveal them. Put one ... and the other .... Then shuffle.")
/// chega em TRÊS chamadas independentes, não uma, e a segunda ("Put one ...")
/// não tem como saber que veio de uma busca. Ver o pedido de IR no relatório
/// desta rodada: precisa de um rider em `parse_effect_block`, e aquele arquivo
/// está fora do escopo desta tarefa.
fn segmentos(body: &str) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    for (i, apos_virgula) in body.split(", ").enumerate() {
        let sep_virgula = if i > 0 { ", " } else { "" };
        // "put one onto the battlefield tapped and the other into your hand"
        // é UMA cláusula de destino duplo, não duas: quebrar pelo " and " comum
        // a partiria em "put one onto the battlefield tapped" e "the other into
        // your hand", e nenhuma das duas metades sozinha diz para onde a carta
        // vai. Fica inteira para `clausula` reconhecer o par.
        if apos_virgula.contains(" and the other ") {
            out.push((sep_virgula, apos_virgula));
            continue;
        }
        for (j, seg) in apos_virgula.split(" and ").enumerate() {
            let sep = if j > 0 { " and " } else { sep_virgula };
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
    // "put one onto the battlefield tapped and the other into your hand" — cada
    // metade descreve um destino, e as duas juntas são a cláusula inteira: só
    // vale como par, nunca como duas cláusulas soltas (ver `segmentos`).
    if let Some(resto) = part.strip_prefix("put one ") {
        let (a_txt, b_txt) = resto.split_once(" and the other ")?;
        let a = parse_dest_phrase(a_txt, dono)?;
        let b = parse_dest_phrase(b_txt, dono)?;
        return Some(Clausula::DestinoDuplo(a, b));
    }
    // "put it into your hand" — o pronome é a carta achada, e o oráculo alterna
    // entre estas formas para a mesma coisa. "the card"/"the cards" aparecem
    // quando a frase já revelou o achado numa cláusula anterior ("reveal it,
    // then shuffle and put the card on top") e volta a ele por artigo definido
    // em vez de demonstrativo.
    const PRONOMES: [&str; 6] =
        ["it", "them", "that card", "those cards", "the card", "the cards"];
    let resto = part.strip_prefix("put ")?;
    let resto = PRONOMES
        .iter()
        .find_map(|p| resto.strip_prefix(p).and_then(|r| r.strip_prefix(' ')))?;
    parse_dest_phrase(resto, dono).map(Clausula::Destino)
}

/// O que vem depois do verbo "put" (e do pronome, quando há um): "into your
/// hand", "onto the battlefield tapped", "on top". Compartilhado entre a
/// cláusula de destino único e as duas metades de [`Clausula::DestinoDuplo`],
/// porque o vocabulário de destino é o mesmo nos dois lugares — só muda o que
/// vem antes dele na frase.
fn parse_dest_phrase(resto: &str, dono: Dono) -> Option<SearchDest> {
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
    Some(dest)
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

/// "a card named X and/or a card named Y" (Alpine Houndmaster) — DUAS buscas
/// por nome independentes, cada uma opcional por conta própria (CR 701.19b já
/// dá seleção com mínimo zero a cada uma), não uma alternativa "X ou Y" de uma
/// busca só. A diferença importa: com `Filter::Or` você acha NO MÁXIMO uma das
/// duas; o texto promete que você pode achar as duas ao mesmo tempo. Por isso
/// vira uma sequência de duas `Effect::SearchLibrary` de `count: 1`, como o
/// destino duplo de "put one X and the other Y" logo abaixo — a mesma ideia,
/// só que a dualidade aqui é do FILTRO, não do destino.
///
/// `b.contains("card named")` recusa uma terceira cláusula encadeada ("X
/// and/or a card named Y and/or a card named Z"): sem a checagem, `b` viraria
/// "y and/or a card named z" inteiro dentro de um único `Filter::HasName`, que
/// não bate com carta nenhuma e faria a segunda busca voltar vazia sempre, em
/// silêncio — o erro que este compilador não pode cometer. Nenhuma carta do
/// catálogo encadeia três nomes assim; a checagem é só a rede de segurança.
fn named_duo(what: &str) -> Option<(Filter, Filter)> {
    let rest = what.trim().strip_prefix("a card named ")?;
    let (a, b) = rest.split_once(" and/or a card named ")?;
    // "~" é a autorreferência que `text::substitute_name` já trocou pelo nome
    // verdadeiro da carta — ver a nota de módulo sobre por que ela não chega
    // até aqui. Um nome com "~" faria a mesma busca vazia e silenciosa.
    if a.contains('~') || b.contains('~') || b.contains("card named") {
        return None;
    }
    Some((Filter::HasName(a.trim().to_string()), Filter::HasName(b.trim().to_string())))
}

/// "a basic land card" -> (1, terreno básico); "up to two creature cards" -> (2, criatura);
/// "any number of land cards" -> (sem teto, terreno); "up to x basic land
/// cards, where x is the number of lands you control" -> (contagem dinâmica,
/// terreno básico).
fn search_subject(phrase: &str) -> Parsed<(Value, Filter)> {
    let trimmed = phrase.trim();
    // A quantidade NÃO é o "X" pago no lançamento (CR 107.3h): a cláusula
    // "where x is ..." amarra o valor na MESMA frase, do mesmo jeito que
    // `amount::parse_amount` já lê para todo efeito comum ("scry x, where x
    // is..."). Reaproveitar aquela função é o que evita duplicar o léxico de
    // contagem aqui — Boundless Realms e Rampant Rejuvenator só precisavam
    // disto, o resto do sintagma ("basic land cards") já é o mesmo caminho de
    // sempre.
    if let Some(depois_de_x) = trimmed.strip_prefix("up to x ") {
        if let Some((sintagma, formula)) = depois_de_x.split_once(", where x is ") {
            let count = parse_amount(formula)?;
            let filter = search_noun_phrase(sintagma)?;
            return Ok((count, filter));
        }
    }
    let (count, rest) = match trimmed.strip_prefix("any number of ") {
        // O texto não põe teto nenhum — quem limita é a própria biblioteca, e
        // `search_library` já capa a seleção em `candidates.len()`
        // (`engine/resolve.rs`, CR 701.19b). Um `Value::Const` bem acima de
        // qualquer biblioteca real expressa "sem limite" sem precisar de uma
        // variante nova em `Value`.
        Some(rest) => (Value::Const(i32::MAX), rest),
        None => {
            let (n, rest) = split_count(trimmed.strip_prefix("up to ").unwrap_or(trimmed));
            (Value::Const(i32::from(n)), rest)
        }
    };
    Ok((count, search_noun_phrase(rest)?))
}

/// O sintagma que descreve QUAL carta procurar, já sem a quantidade na frente
/// ("a card named X", "basic land card", "creature card with power 4 or
/// greater"). Extraído de [`search_subject`] para que a forma de quantidade
/// dinâmica ("up to x ..., where x is ...") e a forma comum leiam o MESMO
/// sintagma pelo mesmo caminho — duplicar aqui abriria as duas para divergir
/// no dia em que uma delas ganhasse uma forma nova.
///
/// `pub(super)` desde 29/08/2026: `effect_player::reveal_top_card_if_type` lê
/// o MESMO sintagma de tipo ("a creature card", "a land card", "a snow card",
/// "a noncreature, nonland card") na cláusula "if it's a \<tipo\> card, you
/// may reveal it..." que fecha "look at the top card of your library" — é o
/// mesmo léxico de tipo de carta que a busca já sabia ler, só que aplicado a
/// uma carta olhada em vez de procurada. Duplicar o léxico ali divergiria do
/// dia em que um dos dois ganhasse uma forma nova, o mesmo motivo pelo qual
/// esta função já não vive dentro de `search_subject`.
pub(super) fn search_noun_phrase(rest: &str) -> Parsed<Filter> {
    // Artigo não filtra nada: "a card" é uma carta qualquer.
    let rest = rest.trim_start_matches("an ").trim_start_matches("a ").trim();
    // "a card named Boulderborn Dragon" e "a card named X or Y" — busca por
    // NOME, não por tipo. "~" fica de fora de propósito: esta função só vê o
    // texto já normalizado, e o nome verdadeiro da carta (trocado por "~" em
    // `text::substitute_name`) não chega até aqui — um `Filter::HasName("~")`
    // procuraria uma carta que não existe e a busca voltaria vazia em
    // silêncio, sempre, que é o erro que este compilador não pode cometer.
    if let Some(nomes) = rest.strip_prefix("card named ") {
        // "Alpine Watchdog and/or a card named Igneous Cur" NÃO é "X or Y": são
        // DUAS buscas por nome independentes (você pode achar uma, a outra, ou
        // as duas), não uma alternativa dentro de uma busca só. "and/or" não
        // tem espaço antes do "or" e por isso não casa o separador abaixo — sem
        // este guarda, a frase inteira viraria um `Filter::HasName` com a
        // segunda cláusula colada dentro do nome, que não bate com carta
        // nenhuma e faria a busca voltar vazia sempre, em silêncio.
        if nomes.contains('~') || nomes.contains("and/or") || nomes.contains("card named") {
            return Err(Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))));
        }
        let mut alternativas = nomes.split(" or ").map(|n| n.trim().to_string());
        let primeiro = alternativas
            .next()
            .ok_or_else(|| Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))))?;
        let outras: Vec<Filter> = alternativas.map(Filter::HasName).collect();
        let filtro = if outras.is_empty() {
            Filter::HasName(primeiro)
        } else {
            let mut todas = vec![Filter::HasName(primeiro)];
            todas.extend(outras);
            Filter::Or(todas)
        };
        return Ok(filtro);
    }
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
    let parsed = match parse_filter_phrase(&text) {
        Ok(p) => p,
        // "a nonland card", "a legendary card" — o adjetivo sozinho não é
        // sintagma nenhum, é o substantivo "card" que faltou: esta função já
        // descartou "card"/"cards" da ponta ANTES de montar `text`, e
        // `parse_filter_phrase("nonland")` reprova por falta de núcleo. Repor
        // "card" é o MESMO conserto que `amount::parse_card_filter` já aplica
        // para "historic cards" em qualquer outro efeito — só faltava chegar
        // até a busca. Só tenta sem qualificador: a forma "X with Y" já monta
        // a frase inteira, e um "card" extra no meio mudaria a posição que o
        // léxico de seletor espera.
        Err(e) if qualifier.is_none() => parse_filter_phrase(&format!("{text} card")).map_err(|_| e)?,
        Err(e) => return Err(e),
    };
    if parsed.owner.is_some() {
        return Err(Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))));
    }
    // "permanent" vira `Any` no léxico (no campo todo objeto é permanente), mas
    // na biblioteca "a Mercenary permanent card" (Rathi Assassin) NÃO pode
    // devolver instantâneo nem feitiço.
    if is_permanent_card_head(head) {
        return Ok(Filter::And(vec![parsed.filter, permanent_card_filter()]));
    }
    Ok(parsed.filter)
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

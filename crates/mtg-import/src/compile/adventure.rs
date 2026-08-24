//! Layout `adventure` (CR 715).
//!
//! A carta tem duas faces lançáveis da mão — a criatura (face 0) e a aventura
//! (face 1) —, cada uma com o custo dela. O que separa este layout de um
//! `split` é o que acontece quando a aventura **resolve**: a carta vai para o
//! EXÍLIO, e de lá o dono ainda pode lançar a criatura (CR 715.3d). Ignorar o
//! exílio faria a carta virar duas mágicas independentes, que é outra carta.
//!
//! O motor executa a regra inteira sozinho a partir de `FaceLayout::Adventure`:
//! `hand_faces` oferece as duas faces da mão, `face_goes_on_adventure` exila a
//! carta em vez de mandá-la ao cemitério, e `adventure_return_faces` devolve a
//! criatura — só ela — do exílio. Daqui só falta o portão: dizer quais cartas
//! de moldura de aventura de fato jogam assim.

use crate::parse::{Parsed, Unsupported};
use crate::scryfall::ScryfallCard;

/// Subtipo que a face de trás precisa ter para o exílio da CR 715 valer.
const ADVENTURE: &str = "Adventure";

/// Recusa a carta de moldura de aventura cuja face de trás **não** é uma
/// Aventura.
///
/// O caso real é o subtipo `Omen`: mesma moldura, mesmo lançar-da-mão, mas ao
/// resolver a carta é EMBARALHADA na biblioteca em vez de exilada, e não há
/// como lançar a criatura depois. `FaceLayout::Adventure` exila sempre, então
/// aceitar um Omen daria uma carta que devolve o recurso errado e oferece uma
/// jogada que não existe — errado em silêncio, que é a falha que este projeto
/// não aceita. São 13 cartas do bulk; elas voltam quando o motor tiver a regra.
pub(super) fn back_face_is_an_adventure(card: &ScryfallCard) -> Parsed<()> {
    let back = card.face_type_line(Some(1)).unwrap_or_default();
    if back.contains(ADVENTURE) {
        return Ok(());
    }
    Err(Unsupported::new(format!(
        "layout 'adventure': a face de tras e '{}', que nao exila como a Aventura",
        subtype_or_whole(back)
    )))
}

/// A parte de subtipo da linha de tipo, para o motivo dizer **o que** veio no
/// lugar da Aventura. Sem travessão não há subtipo, e aí a linha inteira já é
/// a informação.
fn subtype_or_whole(type_line: &str) -> &str {
    match type_line.split_once('\u{2014}') {
        Some((_, subtypes)) => subtypes.trim(),
        None => type_line.trim(),
    }
}

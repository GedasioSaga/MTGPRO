//! Cartas cujas **faces todas** viram `CardDef`.
//!
//! `split`, `modal_dfc` e `transform` não cabem numa definição só: cada face
//! tem nome, custo, linha de tipo, P/T e habilidades próprios. Este módulo
//! compila cada uma pelo mesmo caminho de uma carta comum e devolve a carta
//! física já com o `FaceSet` montado.
//!
//! # Tudo ou nada
//!
//! Se **qualquer** face falhar, a carta inteira fica não jogável. Meia carta de
//! duas faces é o mesmo erro silencioso que meia habilidade: o motor lançaria a
//! frente e não saberia o que fazer com o verso, e a partida seguiria como se
//! nada faltasse. É a mesma regra que `imported_card` aplica ao descartar IR
//! parcial.
//!
//! # Quem é lançável de onde não se decide aqui
//!
//! Este módulo só diz **quais** faces existem e em que ordem. O que cada layout
//! permite — split lança as metades e nunca a carta inteira, transform lança só
//! a frente — é `CardDatabase::hand_faces`, olhando o `FaceLayout` registrado.
//! Espalhar essa regra por dois lugares é como ela passa a divergir.

use mtg_core::card::{FaceLayout, FaceSet};

use super::{compile_face, Compiled, Fontes};
use crate::scryfall::ScryfallCard;

/// `None` quando este caminho não se aplica — aí `compile_card` segue o normal.
pub(super) fn compile_every_face(card: &ScryfallCard, id: u32) -> Option<Compiled> {
    let layout = layout_de(card.layout.as_deref().unwrap_or("normal"))?;
    // Moldura de aventura com face de tras que NAO e Aventura (o subtipo `Omen`)
    // embaralha na biblioteca em vez de exilar. `FaceLayout::Adventure` exila
    // sempre, entao aceita-la daria uma jogada que nao existe.
    if layout == FaceLayout::Adventure {
        if let Err(why) = super::adventure::back_face_is_an_adventure(card) {
            let mut reprovada =
                compile_face(card, id, Some(0), card.name.clone().unwrap_or_default(), Some(why), &Fontes::nenhuma());
            reprovada.faces = None;
            return Some(reprovada);
        }
    }
    let total = card.face_count();
    // Layout de duas faces sem `card_faces` é dado incoerente do bulk, não
    // carta exótica. Cair no caminho normal faz a carta ser julgada pelo texto
    // que veio, que é o comportamento honesto.
    if total < 2 {
        return None;
    }

    // A face 0 carrega a identidade da CARTA: é o nome da raiz que vira chave
    // única na tabela e é por ele que a busca acha ("Fire // Ice"). As faces
    // 1..n usam o nome DELAS, porque é assim que o texto de oráculo fala de si
    // e é o que a normalização troca por `~`.
    let nome_da_carta = card.name.clone().unwrap_or_default();
    // Faces ainda não passam pelo Forge (peça F6): só o compilador.
    let mut face0 = compile_face(card, id, Some(0), nome_da_carta, None, &Fontes::nenhuma());

    // O texto do CATÁLOGO é o da carta física, com todas as metades.
    //
    // `compile_face` guarda só o texto da face que compilou, e isso está certo
    // para a compilação — é dele que sai o IR. Mas a linha do banco representa
    // a carta inteira, e é por este campo que a busca por texto procura: sem as
    // outras faces, "Fire // Ice" deixa de ser encontrada por "Tap target
    // permanent", que é metade do que a carta faz.
    //
    // As faces 1..n mantêm o texto delas em `alternates` — lá o campo é da
    // face, não da carta.
    face0.def.oracle_text = super::all_faces_text(card);

    let mut alternates = Vec::with_capacity(total - 1);
    for i in 1..total {
        let nome = card.face_name(Some(i)).to_string();
        let compilada = compile_face(card, id, Some(i), nome, None, &Fontes::nenhuma());
        if !compilada.playable {
            // A face 0 pode ter compilado; o veredito é da carta.
            face0.playable = false;
            face0.reason = compilada.reason.or_else(|| {
                Some(format!("face {i} de {total} não compila"))
            });
            face0.pattern = compilada.pattern;
            face0.faces = None;
            return Some(face0);
        }
        alternates.push(compilada.def);
    }

    if !face0.playable {
        face0.faces = None;
        return Some(face0);
    }

    face0.faces = Some(FaceSet { layout, alternates });
    Some(face0)
}

/// O `FaceLayout` do IR para o layout do Scryfall.
///
/// Os quatro que `mtg_oracle::layouts::compiles_every_face` aceita. Adventure
/// entra pelo mesmo caminho: o que a distingue — a carta ir para o exílio ao
/// resolver a aventura, e a criatura ainda ser lançável de lá (CR 715.3d) — é
/// regra de RESOLUÇÃO, executada pelo motor a partir do `FaceLayout`, não regra
/// de compilação.
fn layout_de(bruto: &str) -> Option<FaceLayout> {
    match bruto.trim() {
        "split" => Some(FaceLayout::Split),
        "modal_dfc" => Some(FaceLayout::ModalDfc),
        "transform" => Some(FaceLayout::Transform),
        "adventure" => Some(FaceLayout::Adventure),
        _ => None,
    }
}

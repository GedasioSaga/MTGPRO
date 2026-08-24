//! Família **transformar** (CR 701.28).
//!
//! Existe separada porque só há uma frase, e ela é a única do compilador cujo
//! efeito depende de a carta ter face de trás registrada: sem `FaceSet`, o
//! motor resolve `Effect::Transform` sem fazer nada (CR 701.28c). Por isso o
//! portão de layout e este reconhecedor têm de andar juntos — liberar a frase
//! sem compilar as duas faces daria uma carta que diz "transforme" e não
//! transforma.

use mtg_core::ir::{Effect, ObjRef};

use crate::parse::Parsed;

use super::targets::Targets;

/// "Transform this creature", "Transform Delver of Secrets".
///
/// Só a forma que fala de **si**. "transform it" e "transform target creature"
/// ficam de fora de propósito: o `it` do oráculo tanto aponta para a fonte
/// quanto para um objeto citado na frase anterior, e adivinhar errado
/// transformaria o permanente errado sem o log dizer nada.
pub(super) fn transform_self(s: &str, _targets: &mut Targets) -> Parsed<Option<Effect>> {
    match s.trim() {
        "transform ~" => Ok(Some(Effect::Transform { target: ObjRef::SelfObject })),
        _ => Ok(None),
    }
}

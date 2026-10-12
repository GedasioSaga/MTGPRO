//! Expressões do Forge que aparecem dentro dos parâmetros.
//!
//! | Arquivo | Expressão | Vira |
//! |---|---|---|
//! | [`valid`] | `ValidTgts$`, `ValidCard$`, filtro de custo | `TargetKind` / `Filter` |
//! | [`defined`] | `Defined$` | `PlayerRef` / `ObjRef` |
//! | [`count`] | `NumDmg$`, `LifeAmount$`, `NumCards$` | `Value` |
//!
//! Na Fase 1 cada uma cobre o nível das peças mais frequentes; o resto recusa
//! com o nome da peça (`Prop:...`, `Def:...`, `Cnt:...`) e entra por append nas
//! fases seguintes.
pub mod carta;
pub mod count;
pub mod defined;
pub mod valid;

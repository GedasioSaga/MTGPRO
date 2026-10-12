//! Motor do Forge como alternativa ao motor MTGPRO, por partida.
//!
//! O Forge roda numa JVM separada, pela ponte Java de `tools/forge-ponte`,
//! que fala JSON por linha no stdin/stdout. Plano completo em
//! `data/ponte-forge/plano-motor-forge.md`; medições em `fase0-ponte.md`.
//!
//! - [`fio`]: os tipos de cada linha da ponte e a conversão para `ServerFrame`.
//! - [`processo`]: achar Java/jar/clone, subir a JVM, ler com prazo, matar.
//! - [`mesa`]: uma partida do `start` ao `done` (Fase 1: só bots).
pub mod fio;
pub mod mesa;
pub mod processo;

pub use mesa::{estado_do_motor, run_partida_com_config, run_partida_forge, PedidoForge};
pub use processo::{ConfigForge, ErroForge};

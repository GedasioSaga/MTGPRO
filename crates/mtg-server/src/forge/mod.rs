//! Motor do Forge como alternativa ao motor MTGPRO, por partida.
//!
//! O Forge roda numa JVM separada, pela ponte Java de `tools/forge-ponte`,
//! que fala JSON por linha no stdin/stdout. Plano completo em
//! `data/ponte-forge/plano-motor-forge.md`; medições em `fase0-ponte.md`.
//!
//! - [`fio`]: os tipos de cada linha nos dois sentidos e a conversão para
//!   `ServerFrame`.
//! - [`processo`]: achar Java/jar/clone, subir a JVM, ler com prazo, escrever,
//!   matar.
//! - [`mesa`]: uma partida do `start` ao `done` (Fase 2: duelo construído,
//!   humano x IA do Forge ou IA x IA).
//! - [`reserva`]: a JVM que o lobby põe para subir antes do clique, e que a
//!   partida seguinte leva.
pub mod fio;
pub mod mesa;
pub mod processo;
pub mod reserva;

pub use fio::LinhaPonte;
pub use mesa::{
    estado_do_motor, estado_do_motor_e_reserva, run_partida_com_config, run_partida_forge, AssentoForge,
    PedidoForge,
};
pub use processo::{ConfigForge, ErroForge};

//! Cartas novas sem atualizar o app (plano "MTGPRO autossuficiente", 04/12).
//!
//! O instalador leva uma base de cartas do Forge (`forge/res-base`); o app
//! guarda cópias dela em `%LOCALAPPDATA%\mtgpro\forge\ambientes`, e a ponte
//! sobe sempre no ambiente que `atual.json` aponta.
//!
//! - [`ambiente`]: os ambientes imutáveis, o ponteiro `atual.json` com troca
//!   atômica e o perfil isolado do Forge de cada um.
//! - [`github`]: os scripts novos do Forge oficial (carta, edição e token)
//!   que a base não tem, baixados e conferidos pelo SHA-1 do blob.
//! - [`validar`]: a ponte julgando os scripts novos (`--validar`, fumaça) e
//!   o smoke de `ready` do ambiente novo.
//! - [`orquestrador`]: a checagem ao abrir, que junta tudo e só troca o
//!   `atual.json` depois do `ready`; o ambiente novo vale na próxima abertura.
//! - [`estado`]: o que a tela lê (aceitas não vistas e recusadas).
pub mod ambiente;
pub mod estado;
pub mod github;
pub mod orquestrador;
pub mod validar;

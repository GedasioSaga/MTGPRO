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
pub mod ambiente;
pub mod github;

//! Laboratório: o baralho do jogador contra três baralhos dele, em lote, com
//! quatro bots do Forge por mesa, para tirar estatística.
//!
//! - [`rodada`]: o estado e a agenda de uma rodada, sem I/O nenhum — quem
//!   roda a seguir, o que vira falha, quando enfileirar substituta, quando a
//!   rodada fecha. É o que os testes exercitam sem JVM.
//! - [`motor`]: a partida de verdade (uma JVM do Forge por mesa) atrás de um
//!   trait, e a condução assíncrona que dispara no máximo `paralelas` de uma
//!   vez. O motor é injetável: o teste troca por uma partida falsa.
//! - [`rotas`]: `POST/GET/DELETE /api/lab/rodadas`, com a validação da
//!   entrada (hostil) e o teto de corpo.
pub mod motor;
pub mod rodada;
pub mod rotas;

//! `POST/GET/DELETE /api/lab/rodadas` — o contrato da tela do Laboratório.
//!
//! - `POST /api/lab/rodadas` com `{deck, mesas: [{oponentes: [3 assentos],
//!   posicao, semente}], paralelas}` → `202 {"id"}`. Um assento é o MESMO de
//!   `ClientMessage::Start::seats` (`SeatRequest`), sempre bot. Uma rodada
//!   por vez: `409` se já há uma rodando.
//! - `GET /api/lab/rodadas/<id>` → o estado (`rodada::Rodada`), `404` se não
//!   existe (ou já saiu das [`RODADAS_GUARDADAS`] últimas).
//! - `DELETE /api/lab/rodadas/<id>` → cancela e devolve o estado.
//!
//! A entrada é hostil: cada mesa passa pela mesma montagem da partida do
//! Forge (`routes::montar_partida_forge`, com os tetos de baralho embutido),
//! e o corpo tem teto ([`LIMITE_DO_CORPO`]). Nenhum caminho vem do cliente —
//! Java, jar e Forge saem do ambiente, como na mesa do jogador.
//!
//! [`RODADAS_GUARDADAS`]: super::rodada::RODADAS_GUARDADAS
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::motor::{conduzir, travar, Conducao, MotorDeMesa, MotorForge, PRAZO_DA_PARTIDA_S, TEMPO_DA_IA_S};
use super::rodada::{MesaDoLab, Registro, Rodada};
use crate::forge::{ConfigForge, PedidoForge};
use crate::protocol::{Perspective, SeatRequest};
use crate::routes::{montar_partida_forge, AppState};

/// Mesas por rodada. A tela manda 20; 100 é o teto para um corpo enorme não
/// virar horas de JVM.
pub const MAX_MESAS: usize = 100;

/// Partidas ao mesmo tempo: cada uma é uma JVM do Forge (~1 GB de heap).
pub const MAX_PARALELAS: usize = 4;

/// Paralelas quando o pedido não diz.
const PARALELAS_PADRAO: u64 = 3;

/// Oponentes por mesa: o Laboratório joga Commander de 4.
const OPONENTES_POR_MESA: usize = 3;

/// Teto do corpo do `POST`. 20 mesas de 3 baralhos de 100 cartas por lista
/// embutida (o pior caso da tela) dão ~350 KB; 100 mesas, ~1,7 MB. 4 MiB
/// cobre o teto de mesas com folga e ainda barra corpo sem sentido.
pub const LIMITE_DO_CORPO: usize = 4 * 1024 * 1024;

/// Estado das rotas: o catálogo e os decks (para montar a mesa) e as rodadas.
pub struct Laboratorio {
    app: Arc<AppState>,
    registro: Arc<Mutex<Registro>>,
}

pub fn rotas(app: Arc<AppState>) -> Router {
    let estado = Arc::new(Laboratorio { app, registro: Arc::new(Mutex::new(Registro::default())) });
    Router::new()
        .route("/api/lab/rodadas", post(criar_rodada))
        .route("/api/lab/rodadas/:id", get(ver_rodada).delete(cancelar_rodada))
        .layer(DefaultBodyLimit::max(LIMITE_DO_CORPO))
        .with_state(estado)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeRodada {
    pub deck: SeatRequest,
    pub mesas: Vec<MesaPedida>,
    /// Larga (`u64`) de propósito: `paralelas: 1000` chega e é recusado
    /// com mensagem, em vez de virar erro de tipo do JSON.
    #[serde(default)]
    pub paralelas: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MesaPedida {
    pub oponentes: Vec<SeatRequest>,
    pub posicao: u64,
    pub semente: u32,
}

/// Um pedido validado: os baralhos de cada mesa prontos para a ponte e o que
/// a agenda precisa de cada uma.
#[derive(Debug)]
pub struct RodadaValidada {
    pub pedidos: Vec<PedidoForge>,
    pub mesas: Vec<MesaDoLab>,
    pub paralelas: usize,
}

#[derive(Debug, Serialize)]
struct Erro {
    error: String,
}

fn erro(status: StatusCode, mensagem: impl Into<String>) -> Response {
    (status, Json(Erro { error: mensagem.into() })).into_response()
}

#[derive(Debug, Serialize)]
struct Criada {
    id: String,
}

/// Confere o pedido inteiro e monta cada mesa. Toda mensagem diz QUAL mesa
/// e qual assento está errado, como a validação do `start` da partida.
pub fn validar(app: &AppState, pedido: PedidoDeRodada) -> Result<RodadaValidada, String> {
    let quantas = pedido.mesas.len();
    if !(1..=MAX_MESAS).contains(&quantas) {
        return Err(format!("mesas: de 1 a {MAX_MESAS} por rodada, vieram {quantas}"));
    }
    let paralelas = pedido.paralelas.unwrap_or(PARALELAS_PADRAO);
    let paralelas = usize::try_from(paralelas)
        .ok()
        .filter(|p| (1..=MAX_PARALELAS).contains(p))
        .ok_or_else(|| format!("paralelas: de 1 a {MAX_PARALELAS}, veio {paralelas}"))?;
    if pedido.deck.human {
        return Err("deck: o Laboratório só joga bots (human: true não vale aqui)".to_string());
    }

    let mut pedidos = Vec::with_capacity(quantas);
    let mut mesas = Vec::with_capacity(quantas);
    for (i, mesa) in pedido.mesas.into_iter().enumerate() {
        let n = i + 1;
        if mesa.oponentes.len() != OPONENTES_POR_MESA {
            return Err(format!(
                "Mesa {n}: são {OPONENTES_POR_MESA} oponentes por mesa, vieram {}",
                mesa.oponentes.len()
            ));
        }
        if mesa.oponentes.iter().any(|o| o.human) {
            return Err(format!("Mesa {n}: o Laboratório só joga bots (oponente com human: true)"));
        }
        let posicao = usize::try_from(mesa.posicao)
            .ok()
            .filter(|p| *p <= OPONENTES_POR_MESA)
            .ok_or_else(|| format!("Mesa {n}: posicao de 0 a {OPONENTES_POR_MESA}, veio {}", mesa.posicao))?;
        let mut assentos = mesa.oponentes;
        assentos.insert(posicao, pedido.deck.clone());
        let mut forge = montar_partida_forge(
            app,
            &assentos,
            None,
            None,
            Some(mtg_cards::Format::Commander.slug()),
            Perspective::Spectator,
            u64::from(mesa.semente),
        )
        .map_err(|msg| format!("Mesa {n}: {msg}"))?;
        forge.start.match_timeout_s = PRAZO_DA_PARTIDA_S;
        forge.start.ai_timeout_s = Some(TEMPO_DA_IA_S);
        let oponentes = forge
            .start
            .seats
            .iter()
            .enumerate()
            .filter(|(assento, _)| *assento != posicao)
            .map(|(_, s)| s.name.clone())
            .collect();
        // `posicao` passou por `<= 3` acima: cabe em u8.
        let posicao = u8::try_from(posicao).map_err(|_| format!("Mesa {n}: posicao fora da faixa"))?;
        mesas.push(MesaDoLab { oponentes, posicao, semente: mesa.semente });
        pedidos.push(forge);
    }
    Ok(RodadaValidada { pedidos, mesas, paralelas })
}

/// `POST /api/lab/rodadas`.
async fn criar_rodada(
    State(lab): State<Arc<Laboratorio>>,
    corpo: Result<Json<PedidoDeRodada>, JsonRejection>,
) -> Response {
    let Json(pedido) = match corpo {
        Ok(corpo) => corpo,
        // Corpo grande demais mantém o 413; o resto (JSON malformado, campo
        // com tipo errado, sem Content-Type) vira 400 com a frase do serde.
        Err(rejeicao) if rejeicao.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return erro(StatusCode::PAYLOAD_TOO_LARGE, format!("corpo maior que {LIMITE_DO_CORPO} bytes"));
        }
        Err(rejeicao) => return erro(StatusCode::BAD_REQUEST, format!("pedido inválido: {}", rejeicao.body_text())),
    };
    let app = Arc::clone(&lab.app);
    // Validar monta os baralhos e procurar o Java percorre o PATH: os dois
    // fora do executor.
    let preparo = tokio::task::spawn_blocking(move || {
        let validada = validar(&app, pedido).map_err(|m| (StatusCode::BAD_REQUEST, m))?;
        let cfg = ConfigForge::do_ambiente()
            .map_err(|motivo| (StatusCode::SERVICE_UNAVAILABLE, format!("motor do Forge indisponível: {motivo}")))?;
        Ok::<_, (StatusCode, String)>((validada, cfg))
    })
    .await;
    let (validada, cfg) = match preparo {
        Ok(Ok(pronto)) => pronto,
        Ok(Err((status, mensagem))) => return erro(status, mensagem),
        Err(err) => return erro(StatusCode::INTERNAL_SERVER_ERROR, format!("falha ao validar a rodada: {err}")),
    };

    let motor: Arc<dyn MotorDeMesa> = Arc::new(MotorForge::new(cfg));
    let id = {
        let mut registro = travar(&lab.registro);
        if registro.alguma_rodando() {
            return erro(StatusCode::CONFLICT, "já há uma rodada do Laboratório rodando; espere ou cancele");
        }
        let carimbo = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(0);
        let id = registro.novo_id(carimbo);
        registro.inserir(Rodada::nova(id.clone(), &validada.mesas, validada.paralelas));
        id
    };
    tokio::spawn(conduzir(Conducao {
        registro: Arc::clone(&lab.registro),
        id: id.clone(),
        mesas: Arc::new(validada.pedidos),
        motor,
    }));
    (StatusCode::ACCEPTED, Json(Criada { id })).into_response()
}

/// `GET /api/lab/rodadas/<id>`.
async fn ver_rodada(State(lab): State<Arc<Laboratorio>>, UrlPath(id): UrlPath<String>) -> Response {
    let rodada = travar(&lab.registro).rodada(&id).cloned();
    match rodada {
        Some(r) => Json(r).into_response(),
        None => erro(StatusCode::NOT_FOUND, "rodada não encontrada"),
    }
}

/// `DELETE /api/lab/rodadas/<id>`: acende o sinal que mata as JVMs das
/// partidas em curso (cada uma morre em até ~0,5 s, o tique da leitura da
/// ponte) e devolve o estado já cancelado. Rodada que já fechou volta igual.
async fn cancelar_rodada(State(lab): State<Arc<Laboratorio>>, UrlPath(id): UrlPath<String>) -> Response {
    let rodada = {
        let mut registro = travar(&lab.registro);
        registro.rodada_mut(&id).map(|r| {
            r.cancelar();
            r.clone()
        })
    };
    match rodada {
        Some(r) => Json(r).into_response(),
        None => erro(StatusCode::NOT_FOUND, "rodada não encontrada"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// Os decks reais do catálogo, como `routes::tests::table_state`.
    fn estado() -> Arc<AppState> {
        let (db, decks) = crate::catalog::load().expect("catálogo");
        Arc::new(AppState::new(Arc::new(db), decks))
    }

    /// O id de um deck de Commander do catálogo (declara comandante).
    fn deck_de_commander(app: &AppState) -> String {
        app.decks.iter().find(|d| d.commander.is_some()).map(|d| d.id.clone()).expect("deck de Commander")
    }

    fn pedido(json: serde_json::Value) -> PedidoDeRodada {
        serde_json::from_value(json).unwrap()
    }

    fn mesa_valida(deck: &str, posicao: u64, semente: u32) -> serde_json::Value {
        serde_json::json!({
            "oponentes": [{"deck": deck}, {"deck": deck}, {"deck": deck}],
            "posicao": posicao,
            "semente": semente,
        })
    }

    #[test]
    fn valida_e_poe_o_deck_na_posicao_pedida() {
        let app = estado();
        let deck = deck_de_commander(&app);
        let mesas: Vec<_> = (0..4).map(|p| mesa_valida(&deck, p, 40 + u32::try_from(p).unwrap())).collect();
        let feita = validar(&app, pedido(serde_json::json!({"deck": {"deck": deck}, "mesas": mesas, "paralelas": 2})))
            .expect("pedido válido");
        assert_eq!(feita.paralelas, 2);
        assert_eq!(feita.pedidos.len(), 4);
        for (i, (p, m)) in feita.pedidos.iter().zip(&feita.mesas).enumerate() {
            assert_eq!(usize::from(m.posicao), i);
            assert_eq!(p.start.seats.len(), 4);
            assert_eq!(p.start.format, "commander");
            assert_eq!(p.start.match_timeout_s, PRAZO_DA_PARTIDA_S);
            assert_eq!(p.start.ai_timeout_s, Some(TEMPO_DA_IA_S));
            let linha = serde_json::to_value(&p.start).expect("start serializa");
            assert_eq!(linha["aiTimeoutS"], serde_json::json!(TEMPO_DA_IA_S), "a ponte lê aiTimeoutS");
            assert!(p.start.seats.iter().all(|s| !s.human && s.commanders.len() == 1));
            assert_eq!(m.oponentes.len(), 3);
            assert_eq!(p.seed, u64::from(m.semente));
        }
    }

    #[test]
    fn recusa_com_mensagem_o_que_foge_do_contrato() {
        let app = estado();
        let deck = deck_de_commander(&app);
        let caso = |json: serde_json::Value, trecho: &str| {
            let msg = validar(&app, pedido(json)).expect_err("tinha de recusar");
            assert!(msg.contains(trecho), "mensagem {msg:?} sem {trecho:?}");
        };
        let um = vec![mesa_valida(&deck, 0, 1)];
        caso(serde_json::json!({"deck": {"deck": deck}, "mesas": []}), "mesas: de 1 a 100");
        let cento_e_uma: Vec<_> = (0..101).map(|_| mesa_valida(&deck, 0, 1)).collect();
        caso(serde_json::json!({"deck": {"deck": deck}, "mesas": cento_e_uma}), "vieram 101");
        caso(serde_json::json!({"deck": {"deck": deck}, "mesas": um, "paralelas": 0}), "paralelas: de 1 a 4");
        caso(serde_json::json!({"deck": {"deck": deck}, "mesas": um, "paralelas": 5}), "veio 5");
        caso(serde_json::json!({"deck": {"deck": deck}, "mesas": um, "paralelas": u64::MAX}), "paralelas");
        caso(serde_json::json!({"deck": {"deck": deck, "human": true}, "mesas": um}), "só joga bots");
        caso(
            serde_json::json!({"deck": {"deck": deck}, "mesas": [{"oponentes": [{"deck": deck}], "posicao": 0, "semente": 1}]}),
            "Mesa 1: são 3 oponentes",
        );
        caso(
            serde_json::json!({"deck": {"deck": deck}, "mesas": [um[0].clone(), mesa_valida(&deck, 4, 1)]}),
            "Mesa 2: posicao de 0 a 3, veio 4",
        );
        caso(
            serde_json::json!({"deck": {"deck": deck}, "mesas": [{"oponentes": [{"deck": deck, "human": true}, {"deck": deck}, {"deck": deck}], "posicao": 0, "semente": 1}]}),
            "Mesa 1: o Laboratório só joga bots",
        );
        // Deck desconhecido e lista embutida hostil passam pela montagem da
        // partida do Forge, com a mensagem dela.
        caso(serde_json::json!({"deck": {"deck": "nao-existe"}, "mesas": um}), "Mesa 1:");
        let enorme = "x".repeat(10_000);
        caso(
            serde_json::json!({"deck": {"deckList": [{"name": enorme, "count": 1}], "commander": "Krenko, Mob Boss"}, "mesas": um}),
            "Mesa 1:",
        );
    }

    #[test]
    fn paralelas_ausente_vira_tres() {
        let app = estado();
        let deck = deck_de_commander(&app);
        let feita = validar(&app, pedido(serde_json::json!({"deck": {"deck": deck}, "mesas": [mesa_valida(&deck, 3, 0)]})))
            .expect("válido");
        assert_eq!(feita.paralelas, 3);
        assert_eq!(feita.mesas[0].posicao, 3);
    }
}

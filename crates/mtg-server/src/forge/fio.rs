//! O fio entre o `mtg-server` e a ponte Java do Forge (`tools/forge-ponte`).
//!
//! Uma linha JSON por mensagem, UTF-8, terminada em `'\n'` (seção 4.3 do
//! plano `data/ponte-forge/plano-motor-forge.md`). O estado e os eventos são
//! os MESMOS tipos de `mtg_core::view`: a ponte já traduz o Forge para o nosso
//! contrato, e o lado Rust só embrulha em `ServerFrame` sem reinterpretar.
//!
//! Campo a mais numa linha (`seed`, `winner`, `status` do `done`, por
//! exemplo) é ignorado de propósito: a ponte pode ganhar informação sem
//! quebrar o servidor. Tipo de linha desconhecido, ao contrário, é erro: o
//! Rust não sabe o que fazer com ele, e engolir em silêncio esconderia uma
//! pergunta ao jogador que nunca seria respondida.
use mtg_core::state::GameOutcome;
use mtg_core::view::{GameView, MatchEvent};
use serde::Deserialize;

use crate::protocol::ServerFrame;

/// Uma linha que a ponte Java escreve no stdout.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum QuadroPonte {
    /// O `FModel` subiu e a JVM está pronta. Só handshake: não vai ao cliente.
    Ready(InfoReady),
    /// A partida foi montada. `players` são os nomes por assento do lobby.
    Init { players: Vec<String>, view: GameView },
    /// Os eventos desde o último quadro, com o `view` completo depois deles.
    Events { events: Vec<MatchEvent>, view: GameView },
    /// Fim da partida.
    Done(FimDaPartida),
    /// A ponte recusou o pedido ou caiu de um jeito que ela mesma percebeu.
    Error { message: String },
}

/// O que a ponte informa ao ficar pronta. Tudo opcional menos o que o
/// servidor de fato usa: um campo informativo nulo não pode derrubar a mesa.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoReady {
    /// Commit do Forge contra o qual a ponte foi compilada (`FORGE_VERSION`).
    pub forge_commit: Option<String>,
    /// Commit que o clone do Forge tem agora (`.git/HEAD`).
    pub forge_commit_real: Option<String>,
    /// Cartas únicas que o Forge carregou.
    pub cards: u32,
    /// Quanto o `FModel.initialize` levou, em ms.
    pub init_ms: u64,
    pub java: Option<String>,
    pub heap_max_mb: Option<u64>,
    /// Versão da ponte.
    pub ponte: Option<String>,
}

/// O quadro `done`. `seed`, `winner` e `status` são extras da ponte, só para
/// log: o cliente recebe exatamente o `ServerFrame::Done` do motor MTGPRO.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FimDaPartida {
    pub outcome: GameOutcome,
    pub turns: u32,
    pub duration_ms: u64,
    /// `long` no Java: com sinal, por isso não é `u64`.
    pub seed: Option<i64>,
    pub winner: Option<String>,
    /// `ok`, `prazo`, `interrompido`, `erro: ...` ou `falhas de traducao: ...`.
    pub status: Option<String>,
}

impl QuadroPonte {
    /// Lê uma linha do fio.
    ///
    /// Apara `'\r'` e `'\n'` do fim: o `println` do Java no Windows emite
    /// `\r\n` (medido na Fase 0), e um checkout com `autocrlf` faz o mesmo
    /// com as fixtures. Só o fim da linha — `\r` no meio de uma string JSON
    /// já vem escapado pela ponte, e cru seria JSON inválido de qualquer jeito.
    pub fn ler(linha: &str) -> Result<QuadroPonte, serde_json::Error> {
        serde_json::from_str(linha.trim_end_matches(['\r', '\n']))
    }

    /// O frame que vai ao cliente, ou `None` para o que é só handshake.
    ///
    /// `seed` vem do `start` do cliente: o `init` do motor MTGPRO devolve a
    /// semente pedida, e a mesa usa esse campo do mesmo jeito nos dois motores.
    pub fn para_frame(self, seed: u64) -> Option<ServerFrame> {
        match self {
            QuadroPonte::Ready(_) => None,
            QuadroPonte::Init { players, view } => Some(ServerFrame::Init { view, players, seed }),
            QuadroPonte::Events { events, view } => Some(ServerFrame::Events { events, view }),
            QuadroPonte::Done(fim) => Some(ServerFrame::Done {
                outcome: fim.outcome,
                turns: fim.turns,
                duration_ms: fim.duration_ms,
            }),
            QuadroPonte::Error { message } => {
                Some(ServerFrame::Error { message: format!("motor do Forge: {message}") })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ids::PlayerId;
    use std::collections::BTreeSet;

    /// As fixtures são as MESMAS que o lado Java grava e confere
    /// (`ContratoJsonTest`). Ler daqui, e não de uma cópia, é o que faz uma
    /// mudança de formato num lado quebrar o teste do outro.
    macro_rules! contrato {
        ($arquivo:literal) => {
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tools/forge-ponte/src/test/resources/contrato/",
                $arquivo
            ))
        };
    }

    #[test]
    fn ready_desserializa_com_os_campos_do_handshake() {
        let QuadroPonte::Ready(info) = QuadroPonte::ler(contrato!("quadro-ready.json")).unwrap() else {
            panic!("quadro-ready.json não virou Ready");
        };
        assert_eq!(info.cards, 33563);
        assert_eq!(info.init_ms, 5235);
        assert_eq!(info.forge_commit.as_deref(), Some("3a025afacf8f1c522ea528ff9bdeaf6e8324abfe"));
        assert_eq!(info.heap_max_mb, Some(768));
    }

    #[test]
    fn init_traz_nomes_por_assento_e_view() {
        let quadro = QuadroPonte::ler(contrato!("quadro-init.json")).unwrap();
        let QuadroPonte::Init { ref players, ref view } = quadro else {
            panic!("quadro-init.json não virou Init");
        };
        assert_eq!(players.len(), 2);
        assert_eq!(view.players.len(), 2);
        let Some(ServerFrame::Init { seed, players, .. }) = quadro.para_frame(42) else {
            panic!("Init da ponte não virou ServerFrame::Init");
        };
        assert_eq!(seed, 42, "o init devolve a semente do start do cliente");
        assert_eq!(players.len(), 2);
    }

    #[test]
    fn events_cobre_as_vinte_e_quatro_variantes() {
        let QuadroPonte::Events { events, .. } = QuadroPonte::ler(contrato!("quadro-events.json")).unwrap()
        else {
            panic!("quadro-events.json não virou Events");
        };
        let variantes: BTreeSet<String> = events
            .iter()
            .map(|e| {
                let v = serde_json::to_value(e).unwrap();
                v["type"].as_str().unwrap().to_string()
            })
            .collect();
        assert_eq!(variantes.len(), 24, "variantes vistas: {variantes:?}");
    }

    /// "Sem reinterpretar" medido: o que o servidor reserializa para o
    /// cliente é o mesmo JSON que a ponte escreveu. Campo da ponte que o tipo
    /// Rust não conhece, ou que ele reescreve, apareceria aqui como diferença.
    #[test]
    fn events_reserializa_identico_ao_que_a_ponte_escreveu() {
        let bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-events.json")).unwrap();
        let QuadroPonte::Events { events, view } = QuadroPonte::ler(contrato!("quadro-events.json")).unwrap()
        else {
            panic!("quadro-events.json não virou Events");
        };
        assert_eq!(serde_json::to_value(&events).unwrap(), bruto["events"]);
        assert_eq!(serde_json::to_value(&view).unwrap(), bruto["view"]);
    }

    #[test]
    fn done_de_vitoria_e_de_empate() {
        let Some(ServerFrame::Done { outcome, turns, duration_ms }) =
            QuadroPonte::ler(contrato!("quadro-done-vitoria.json")).unwrap().para_frame(1)
        else {
            panic!("done de vitória não virou ServerFrame::Done");
        };
        assert_eq!(outcome, GameOutcome::Winner(PlayerId(1)));
        assert_eq!((turns, duration_ms), (32, 7016));

        let QuadroPonte::Done(fim) = QuadroPonte::ler(contrato!("quadro-done-empate.json")).unwrap() else {
            panic!("done de empate não virou Done");
        };
        assert_eq!(fim.outcome, GameOutcome::Draw);
        assert_eq!(fim.status.as_deref(), Some("prazo"));
        assert!(fim.winner.is_none(), "winner null tem de virar None, não erro");
    }

    #[test]
    fn error_da_ponte_vira_error_do_servidor() {
        let Some(ServerFrame::Error { message }) =
            QuadroPonte::ler(contrato!("quadro-error.json")).unwrap().para_frame(0)
        else {
            panic!("error da ponte não virou ServerFrame::Error");
        };
        assert!(message.starts_with("motor do Forge: falta --assets"), "{message}");
    }

    /// As duas partidas reais: toda linha desserializa, na ordem do contrato
    /// (ready, init, events..., done), com vencedor. As fixtures saem do
    /// checkout com `\r\n` quando o git converte fim de linha — o mesmo que o
    /// `println` do Java faria —, então isto também prova que o `\r` é aparado.
    #[test]
    fn partidas_reais_desserializam_linha_a_linha() {
        for (nome, texto, vencedor) in [
            ("seed1-espectador", contrato!("autoteste-seed1-espectador.jsonl"), 1u8),
            ("seed3-assento0", contrato!("autoteste-seed3-assento0.jsonl"), 0u8),
        ] {
            let quadros: Vec<QuadroPonte> = texto
                .split('\n')
                .filter(|l| !l.trim().is_empty())
                .map(|l| QuadroPonte::ler(l).unwrap_or_else(|e| panic!("{nome}: linha não desserializa: {e}")))
                .collect();
            assert!(quadros.len() >= 4, "{nome}: só {} quadros", quadros.len());
            assert!(matches!(quadros[0], QuadroPonte::Ready(_)), "{nome}: 1º quadro não é ready");
            assert!(matches!(quadros[1], QuadroPonte::Init { .. }), "{nome}: 2º quadro não é init");
            let meio = &quadros[2..quadros.len() - 1];
            assert!(meio.iter().all(|q| matches!(q, QuadroPonte::Events { .. })), "{nome}: meio fora de ordem");
            let Some(QuadroPonte::Done(fim)) = quadros.last() else {
                panic!("{nome}: último quadro não é done");
            };
            assert_eq!(fim.outcome, GameOutcome::Winner(PlayerId(vencedor)), "{nome}");
        }
    }

    #[test]
    fn linha_fora_do_contrato_e_erro_e_nao_padrao() {
        // `ask` é da Fase 2: até o Rust saber responder, ele não pode fingir
        // que entendeu.
        assert!(QuadroPonte::ler(r#"{"type":"ask","seq":1}"#).is_err());
        assert!(QuadroPonte::ler("").is_err());
        assert!(QuadroPonte::ler("\r\n").is_err());
        assert!(QuadroPonte::ler("Exception in thread \"main\"").is_err());
        assert!(QuadroPonte::ler(r#"{"type":"done","outcome":"Draw"}"#).is_err(), "done sem turns");
    }

    #[test]
    fn ready_e_so_handshake() {
        let q = QuadroPonte::ler(r#"{"type":"ready","cards":1,"initMs":2,"forgeCommit":null}"#).unwrap();
        assert!(q.para_frame(0).is_none());
    }
}

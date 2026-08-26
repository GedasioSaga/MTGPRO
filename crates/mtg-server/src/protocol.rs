//! Tipos de fio do servidor: WebSocket `/ws/match` e respostas REST.
//!
//! Os nomes de campo aqui são contrato com o frontend (ver
//! `docs/ENGINE_CONTRACT.md`, seção "Protocolo de rede") — mudar um nome
//! quebra o cliente sem aviso de compilador, então não renomeie por conta
//! própria.
use mtg_core::state::GameOutcome;
use mtg_core::view::{GameView, MatchEvent};
use serde::{Deserialize, Serialize};

/// Um assento pedido pelo cliente no frame `start`.
///
/// `deck` é o id de `GET /api/decks`. `bot` e `commander` são opcionais: bot
/// ausente cai no padrão do servidor, comandante ausente usa o que a própria
/// lista declara (CR 903.3).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeatRequest {
    pub deck: String,
    #[serde(default)]
    pub bot: Option<String>,
    #[serde(default)]
    pub commander: Option<String>,
    /// Quem senta aqui é o usuário, não um bot. Só UM assento pode pedir isto
    /// numa partida: a conexão é uma só, e dois assentos humanos na mesma
    /// conexão não teriam como distinguir de quem é a resposta que chega.
    /// `routes.rs` recusa o segundo.
    #[serde(default)]
    pub human: bool,
}

/// Mensagem recebida do cliente em `/ws/match`.
///
/// # Duas formas de `start`
///
/// A forma nova traz `seats[]` (2 a 4) e `format`. A antiga traz `deckA`/
/// `deckB` e nada mais — continua aceita porque cliente já publicado não pode
/// quebrar por causa de campo novo. Por isso os quatro campos são opcionais no
/// fio: quem decide qual forma chegou é `routes.rs`, e pedido que não é nem uma
/// nem outra vira `ServerFrame::Error`, não pânico de desserialização.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ClientMessage {
    Start {
        #[serde(default)]
        deck_a: Option<String>,
        #[serde(default)]
        deck_b: Option<String>,
        /// Slug do formato (`commander`, `standard`, `modern`, `pauper`,
        /// `casual`). Ausente na forma antiga, onde o duelo é sempre casual.
        #[serde(default)]
        format: Option<String>,
        #[serde(default)]
        seats: Vec<SeatRequest>,
        seed: u64,
        #[serde(default = "default_speed")]
        speed: f64,
        /// De quem e a visao transmitida. Omitido = "player0", que e o que o
        /// espectador espera: mao de baixo aberta, mao de cima de costas.
        /// "omniscient" existe para analise, mas precisa ser pedido.
        #[serde(default)]
        perspective: Perspective,
    },
    Pause,
    Resume,
    Step,
    /// Resposta do humano a um `ServerFrame::Choice`.
    ///
    /// `index` é posição na lista `options` que o servidor mandou — **nunca**
    /// uma `Action` remontada pelo cliente. Duas razões, e as duas importam:
    /// remontar abriria uma segunda fonte de verdade das regras (o cliente
    /// passaria a decidir o que é legal), e um índice é trivial de validar
    /// contra a faixa, enquanto uma `Action` arbitrária exigiria revalidar o
    /// jogo inteiro contra entrada hostil.
    ///
    /// `seq` é o número da pergunta. Sem ele, uma resposta que chega DEPOIS
    /// do tempo limite ficaria no canal e seria consumida pela pergunta
    /// seguinte — o jogador clicaria em "passar" numa pergunta e veria o
    /// efeito na próxima. O agente descarta o que não bate com a pergunta em
    /// aberto.
    Choice {
        seq: u64,
        index: usize,
    },
}

fn default_speed() -> f64 {
    1.0
}

/// Quem esta assistindo. O padrao NAO e onisciente de proposito: default que
/// revela informacao oculta transforma bug de esquecimento em vazamento.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Perspective {
    #[default]
    Player0,
    Player1,
    /// Assentos 3 e 4 da mesa de Commander. Existiam só dois enquanto a
    /// transmissão era sempre de duelo; com um humano na mesa passaram a ser
    /// necessários, porque quem senta no assento 3 precisa ver a MÃO DELE —
    /// sem isto ele jogaria olhando a mão do jogador 1, que é a única coisa
    /// pior do que não ver mão nenhuma.
    Player2,
    Player3,
    Spectator,
    Omniscient,
}

impl Perspective {
    pub fn observer(self) -> mtg_core::view::Observer {
        use mtg_core::view::Observer;
        match self {
            Perspective::Player0 => Observer::Player(mtg_core::ids::PlayerId(0)),
            Perspective::Player1 => Observer::Player(mtg_core::ids::PlayerId(1)),
            Perspective::Player2 => Observer::Player(mtg_core::ids::PlayerId(2)),
            Perspective::Player3 => Observer::Player(mtg_core::ids::PlayerId(3)),
            Perspective::Spectator => Observer::Spectator,
            Perspective::Omniscient => Observer::Omniscient,
        }
    }

    /// A perspectiva do assento `index`, para o humano ver a própria mão.
    ///
    /// Fora da faixa cai em `Spectator`, e não em `Player0`: um índice
    /// inesperado virando "veja a mão do jogador 1" seria vazamento de
    /// informação oculta por engano de digitação. Espectador não vê mão
    /// nenhuma, que é o erro seguro.
    pub fn for_seat(index: usize) -> Perspective {
        match index {
            0 => Perspective::Player0,
            1 => Perspective::Player1,
            2 => Perspective::Player2,
            3 => Perspective::Player3,
            _ => Perspective::Spectator,
        }
    }
}

/// Frame enviado ao cliente em `/ws/match`.
///
/// `Init`, `Events` e `Done` são o contrato. `Error` é extensão nossa: sem
/// ela um pedido malformado deixaria o cliente esperando em silêncio.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ServerFrame {
    Init {
        view: GameView,
        /// Nomes dos jogadores, na ordem dos assentos. Era `[String; 2]`
        /// enquanto só havia duelo; virou `Vec` para a mesa de três e quatro.
        /// O JSON é o mesmo (lista de strings), então o cliente não muda.
        players: Vec<String>,
        seed: u64,
    },
    Events {
        events: Vec<MatchEvent>,
        view: GameView,
    },
    Done {
        outcome: GameOutcome,
        turns: u32,
        duration_ms: u64,
    },
    Error {
        message: String,
    },
    /// O motor parou e está esperando o humano. A thread da simulação fica
    /// bloqueada até chegar um `ClientMessage::Choice` com o mesmo `seq`, ou
    /// até o tempo limite — ver `human.rs`.
    Choice {
        seq: u64,
        /// Assento de quem decide. O cliente só desenha o painel se for o
        /// assento dele; os outros assentos nunca recebem `Choice`.
        player: usize,
        /// O que está sendo perguntado, em português e já pronto para a tela.
        prompt: String,
        options: Vec<ChoiceOption>,
        /// Milissegundos até o servidor decidir sozinho por um bot. O cliente
        /// usa para desenhar o relógio; quem manda é o servidor.
        timeout_ms: u64,
    },
}

/// Uma opção legal, já rotulada pelo servidor.
///
/// O rótulo é montado onde há `&Game` (`human.rs`), e não no cliente, porque
/// só ali dá para resolver `ObjectId` para nome de carta com as camadas
/// aplicadas — um Grizzly Bears encantado se chama outra coisa. O cliente
/// desenha texto; ele não interpreta regra.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceOption {
    pub index: usize,
    pub label: String,
    /// Objetos que a opção toca, para o cliente poder destacar as cartas
    /// correspondentes no campo. Vazio quando a ação não fala de objeto.
    pub objects: Vec<u32>,
}

// ---------------------------------------------------------------------------
// REST
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub status: &'static str,
    pub cards: usize,
    pub decks: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub colors: Vec<String>,
    pub card_count: usize,
    /// Slug do formato para o qual a lista foi montada.
    pub format: String,
    pub commander: Option<String>,
    /// Veredito por formato, para a tela de abertura poder mostrar o que está
    /// errado ANTES de pedir a partida. A checagem é a mesma que o `start`
    /// refaz — aqui ela só chega cedo.
    pub legality: Vec<DeckLegality>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckLegality {
    pub format: String,
    pub legal: bool,
    /// Mensagens já em português, prontas para a tela. Vazio quando `legal`.
    pub violations: Vec<String>,
}

/// Um formato jogável, com as regras de construção que a UI precisa exibir.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatSummary {
    pub slug: String,
    pub name: String,
    /// Mínimo de cartas. CR 100.2a nos construídos, CR 903.5a em Commander.
    pub min_deck_size: u32,
    /// `Some` só onde o tamanho é fechado (Commander, 100).
    pub exact_deck_size: Option<u32>,
    pub max_copies: Option<u8>,
    pub requires_commander: bool,
    pub min_players: usize,
    pub max_players: usize,
    /// Quantos decks do servidor passam na validação deste formato.
    pub deck_count: usize,
}

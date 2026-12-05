//! Tipos de fio do servidor: WebSocket `/ws/match` e respostas REST.
//!
//! Os nomes de campo aqui são contrato com o frontend (ver
//! `docs/ENGINE_CONTRACT.md`, seção "Protocolo de rede") — mudar um nome
//! quebra o cliente sem aviso de compilador, então não renomeie por conta
//! própria.
use std::collections::BTreeMap;

use mtg_core::event::{Defender, Step};
use mtg_core::ids::ObjectId;
use mtg_core::state::GameOutcome;
use mtg_core::view::{GameView, MatchEvent};
use serde::{Deserialize, Serialize};

/// Uma carta do baralho embutido de um assento: nome exato e quantidade na
/// biblioteca (comandante não entra aqui — ver `SeatRequest::commander`).
///
/// `count` é `u8` de propósito, e não um inteiro maior: nenhum formato real
/// aceita mais que 255 cópias de uma carta, então um valor que não cabe em
/// `u8` só pode ser entrada hostil, e a MESMA regra que já vale para
/// `DeckList::cards` (`mtg-format`) evita reinventar o teto — um corpo com
/// `"count": 99999` falha a desserialização da mensagem inteira, sem chegar
/// perto de alocar nada.
#[derive(Debug, Clone, Deserialize)]
pub struct EmbeddedCard {
    pub name: String,
    pub count: u8,
}

/// Um assento pedido pelo cliente no frame `start`.
///
/// ## Duas origens de baralho, mutuamente exclusivas
///
/// `deck` é o id de `GET /api/decks` — o baralho pré-montado do catálogo,
/// forma original. `deckList` é a lista de cartas embutida na própria
/// mensagem — o baralho que o jogador montou no Editor de Deck do
/// navegador, que só existe no `localStorage` dele e nunca foi salvo no
/// servidor (por isso a mensagem carrega o baralho inteiro, e não um id).
/// Um assento manda EXATAMENTE UM dos dois; `routes.rs` recusa nenhum, os
/// dois, ou uma lista que não resolve inteira contra o catálogo — mesma
/// validação de CR 100.2/903 nos dois casos (não existe caminho mais frouxo
/// para o baralho embutido).
///
/// `bot` e `commander` são opcionais nos dois casos: bot ausente cai no
/// padrão do servidor. Comandante ausente, com `deck`, usa o que a própria
/// lista do catálogo declara (CR 903.3); com `deckList` não há lista prévia
/// nenhuma para declarar nada, então `commander` é a ÚNICA fonte — ausente
/// e `format` exigindo comandante vira a mesma violação `MissingCommander`
/// que um deck do catálogo sem comandante receberia.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeatRequest {
    #[serde(default)]
    pub deck: Option<String>,
    #[serde(default)]
    pub deck_list: Option<Vec<EmbeddedCard>>,
    #[serde(default)]
    pub bot: Option<String>,
    #[serde(default)]
    pub commander: Option<String>,
    /// O nome do baralho do Editor, para a mesa e o fim de partida chamarem o
    /// assento pelo nome que o jogador deu. Só faz sentido com `deckList`: o
    /// baralho do catálogo já tem nome no servidor. Ausente (cliente antigo),
    /// vazio ou só espaço, o assento continua "Baralho personalizado".
    #[serde(default)]
    pub deck_name: Option<String>,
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
        /// Qual motor roda a partida. Omitido = `mtgpro`, que é o que todo
        /// cliente publicado antes deste campo existir espera.
        #[serde(default)]
        engine: Engine,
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
    /// Ataque montado par a par pelo cliente (defeito 9): um `(objeto,
    /// defensor)` por clique, sem passar pelo cardápio enumerado de
    /// `ServerFrame::Choice`. Existe porque `attack_options` (`mtg-core`)
    /// enumera um cardápio heurístico e capado, e a combinação que o jogador
    /// quer pode simplesmente não estar nele.
    ///
    /// `assignments` são IDENTIFICADORES crus (objeto + `Defender`), nunca uma
    /// `Action` serializada — o servidor é quem monta `Action::Attack` a
    /// partir disto, e SÓ depois de `Game::validate_combat_action` aprovar o
    /// conjunto inteiro (tudo ou nada). `seq` é a mesma pergunta em aberto de
    /// sempre; fora dela, ou se a validação falhar, o servidor manda
    /// `ServerFrame::Rejected` e a pergunta continua esperando — a jogada
    /// nunca é aplicada parcialmente nem trocada por outra em silêncio.
    DeclareAttack {
        seq: u64,
        assignments: Vec<(ObjectId, Defender)>,
    },
    /// Bloqueio montado par a par: `(bloqueador, atacante)` por clique. Mesma
    /// regra de confiança zero e mesmo caminho de recusa que `DeclareAttack`.
    DeclareBlock {
        seq: u64,
        assignments: Vec<(ObjectId, ObjectId)>,
    },
    /// Arma ou desarma uma parada persistente num PASSO, para o assento do
    /// próprio cliente (defeito 11). Diferente de `Choice`/`DeclareAttack`/
    /// `DeclareBlock`, NÃO é resposta a nenhuma pergunta em aberto — é um
    /// pedido de ESTADO que vale enquanto durar, mesmo que nada tenha mudado
    /// no jogo. É o "stop de verdade" (MTGO) que o comentário de `Cena`
    /// (`human.rs`) já previa antes de existir: hoje o motor só pergunta
    /// quando há escolha real (`vale_perguntar`); com a parada armada, ele
    /// para mesmo quando a única ação legal é passar — porque foi o jogador
    /// quem pediu isso ao armar.
    ///
    /// `seat` é o assento que está armando. `routes.rs` recusa qualquer
    /// valor que não seja o assento humano da mesa: entrada de cliente é
    /// hostil, e uma parada armada no assento de OUTRO jogador não existe.
    ArmStop {
        seat: usize,
        step: Step,
        armed: bool,
    },
    /// Desiste da partida (defeito "concede-nao-concede",
    /// `docs/partidas/interface.md`, achado 3). Igual a `ArmStop`, NÃO é
    /// resposta a uma pergunta em aberto — chega a qualquer momento, e por
    /// isso não carrega `seq`. `seat` é o assento de quem desiste;
    /// `routes.rs` recusa qualquer valor que não seja o assento humano desta
    /// mesa, mesma checagem de `ArmStop` (entrada de cliente é hostil).
    ///
    /// Antes deste frame existir, o botão "Concede" do dock só fechava o
    /// socket e voltava ao menu (`web/src/components/forge/ForgeMatch.tsx`)
    /// — `Action::Concede` (`mtg-core`) nunca era despachada, e o motor não
    /// distinguia uma desistência de uma queda de conexão.
    Concede {
        seat: usize,
    },
    /// A divisão do dano de combate que o jogador montou no painel da mesa,
    /// em resposta a um `ServerFrame::Choice` com `combat_damage` (motor do
    /// Forge, `kind` `divideCombatDamage`): quanto vai a cada bloqueador e
    /// quanto ao defensor (atropelar). Igual a `DeclareAttack`, são
    /// identificadores crus e o servidor não valida nada — quem confere a
    /// regra (soma, letal antes do jogador) é o Forge, e divisão ilegal volta
    /// como `ServerFrame::Rejected` com a pergunta ainda aberta.
    AssignCombatDamage {
        seq: u64,
        assignments: Vec<(ObjectId, u32)>,
        #[serde(default)]
        to_defender: u32,
    },
    /// Resposta a uma pergunta de DIVIDIR (`ServerFrame::Choice` com
    /// `divide`, motor do Forge): uma quantia por alvo, na ordem de
    /// `divide.targets`. Mesma confiança zero de `DeclareAttack`: quem
    /// confere soma, mínimo e teto é o motor (a ponte), e a divisão inválida
    /// volta como `ServerFrame::Rejected` com o motivo, pergunta aberta.
    Divide {
        seq: u64,
        amounts: Vec<u32>,
    },
    /// Resposta a uma pergunta de REORDENAR (`ServerFrame::Choice` com
    /// `order`): índices de `order.items`, cada grupo de cima para baixo.
    /// Na ordem simples (`sequence`) tudo vai em `top` e `bottom` vem vazio.
    /// Cada item exatamente uma vez — o motor recusa com o motivo.
    Order {
        seq: u64,
        #[serde(default)]
        top: Vec<usize>,
        #[serde(default)]
        bottom: Vec<usize>,
    },
}

/// Teto de itens numa resposta `Divide`/`Order`. A maior pergunta real é uma
/// vidência ou uma mesa de quatro com dezenas de alvos; lista maior que isto
/// é entrada hostil, e não segue para o motor. É o mesmo teto da ponte
/// (`Comando.MAX_ITENS`).
pub const MAX_ITENS_POR_RESPOSTA: usize = 256;

fn default_speed() -> f64 {
    1.0
}

/// O motor de regras de uma partida (plano da ponte com o Forge, seção 6.4).
///
/// `mtgpro` é o motor deste repositório (`mtg-core`). `forge` é o motor do
/// Forge rodando numa JVM pela ponte de `tools/forge-ponte` (`forge/`). Valor
/// desconhecido falha a desserialização do `start` inteiro — virar `mtgpro`
/// em silêncio esconderia do jogador que o motor pedido não existe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Engine {
    #[default]
    Mtgpro,
    Forge,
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

/// O resumo de uma partida do Forge, como a ponte o manda no `done`
/// (`tools/forge-ponte/.../modelo/Resumo.java`; golden em
/// `src/test/resources/contrato/quadro-done-resumo.json`). Os nomes do JSON
/// são os do Java, nos dois sentidos: o Laboratório repassa este tipo ao
/// navegador sem traduzir nada.
///
/// Tipado, e não `serde_json::Value`: são quinze campos planos, e o tipo é
/// o que prova o contrato no teste contra o golden. A leitura é tolerante
/// (`fio::resumo_tolerante`): resumo que não casa com o tipo vira ausente,
/// nunca derruba o `done`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoPartida {
    /// Assento do vencedor; `null` no empate.
    pub winner_seat: Option<u32>,
    pub turns: u32,
    pub rounds: u32,
    pub seats: Vec<ResumoAssento>,
}

/// Um assento do [`ResumoPartida`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumoAssento {
    pub seat: u32,
    pub name: String,
    pub won: bool,
    /// `life`, `commanderDamage`, `conceded`... `null` para quem venceu.
    pub loss_reason: Option<String>,
    /// `int` no Java, e negativa quando o assento morreu por vida.
    pub final_life: i32,
    pub mulligans: u32,
    pub opening_hand: Vec<String>,
    pub lands_in_opening_hand: u32,
    pub lands_by_turn: Vec<u32>,
    pub commander_cast_turns: Vec<u32>,
    /// Carta → quantas vezes. `BTreeMap` para a ordem do JSON ser estável.
    pub drawn: BTreeMap<String, u32>,
    pub cast: BTreeMap<String, u32>,
    pub lands_played: BTreeMap<String, u32>,
    /// `int` no Java; com sinal para não recusar o resumo inteiro por um
    /// valor que a ponte calcule por diferença.
    pub damage_dealt: i64,
    /// A volta da mesa em que o assento perdeu; `None` para quem não perdeu
    /// e para ponte antiga, que não manda o campo. Não dá para tirar de
    /// `lands_by_turn`: quem morre antes de fechar o próprio turno na volta
    /// k tem k-1 entradas lá.
    #[serde(default)]
    pub loss_round: Option<u32>,
    /// Cartas do baralho que a IA do Forge nunca joga (`AI:RemoveDeck:All`
    /// no script). Vazio em ponte antiga, que não manda o campo.
    #[serde(default)]
    pub ai_unplayable: Vec<String>,
    /// Carta → o turno próprio do jogador em que ela chegou à mão pela
    /// primeira vez por compra; `0` = mão inicial. Vazio em ponte antiga.
    #[serde(default)]
    pub first_seen: BTreeMap<String, u32>,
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
        /// O resumo da partida que a ponte do Forge manda no `done` (desde a
        /// ponte do commit 2186b44). Ausente no motor MTGPRO e em ponte
        /// antiga — e então fora do JSON, para o cliente de hoje não mudar.
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<ResumoPartida>,
        /// O `status` do `done` da ponte (`ok`, `prazo`, ...). Só para quem
        /// consome o frame dentro do processo (o Laboratório distingue o
        /// empate por prazo do empate de regra); nunca vai ao cliente.
        #[serde(skip)]
        status: Option<String>,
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
        /// O tipo da pergunta (`priority`, `targets`, `attack`...), quando o
        /// motor sabe dizer. Hoje só o motor do Forge manda (o `kind` do `ask`
        /// da ponte): lá a escolha de alvo é uma pergunta PRÓPRIA, depois de
        /// conjurar, e a mesa precisa saber que é de alvo para abrir o modo de
        /// alvo sozinha — pelo formato das opções não dá (ordenar bloqueadores
        /// tem a mesma cara). No motor MTGPRO o alvo vem dentro da opção de
        /// conjurar e o campo fica ausente; cliente antigo não o lê.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        /// Só na pergunta de dividir o dano de combate (`kind`
        /// `divideCombatDamage`, motor do Forge): a criatura, o dano, os
        /// bloqueadores com o letal de cada um e o defensor quando a sobra
        /// pode ir a ele. A mesa abre o painel de divisão e responde com
        /// `ClientMessage::AssignCombatDamage`; as `options` continuam valendo
        /// (a 0 é a distribuição padrão), então um cliente que não conhece o
        /// campo ainda consegue seguir.
        ///
        /// Em `Box` porque é grande (~100 bytes) e raro: inline, ele sozinho
        /// deixava `Choice` mais de 200 bytes maior que o resto do enum
        /// (`clippy::large_enum_variant`), e todo frame paga o maior. O JSON
        /// é o mesmo.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        combat_damage: Option<Box<DivisaoDeDanoDeCombate>>,
        /// Só na pergunta de escolher várias (`kind` `pickMany`, motor do
        /// Forge): quantos itens a resposta pode ter no mínimo e no máximo,
        /// para a mesa mostrar "Escolhidas X de N". Ausentes quando a ponte
        /// não sabe a faixa; o motor MTGPRO não manda. Cliente antigo não lê.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<u32>,
        /// O detalhe das perguntas com forma própria na mesa (dividir,
        /// reordenar, pagar com o modo manual), achatado no frame: o JSON leva
        /// `divide`, `order` ou `mana` ao lado de `options`, e nenhum deles nas
        /// perguntas de sempre. Hoje só o motor do Forge preenche.
        #[serde(flatten)]
        detalhe: DetalheDaPergunta,
    },
    /// Um `ClientMessage::DeclareAttack`/`DeclareBlock` foi recusado pela
    /// validação do motor — id inventado, criatura de outro jogador, criatura
    /// virada, defensor ilegal, ou violação de uma restrição de conjunto
    /// (Ameaçar). A pergunta `seq` continua ABERTA: isto não é `Error`
    /// (`playback_loop` trata `Error` como fim de conexão) e não consome o
    /// prazo além do que já passou — o cliente pode montar de novo e mandar
    /// outra vez, como um clique errado que só não "pega".
    Rejected {
        seq: u64,
        message: String,
    },
    /// Aviso best-effort, sem pergunta nem erro: a prioridade do assento
    /// `player` passou em SILÊNCIO (nenhuma escolha possível — `human.rs::
    /// vale_perguntar` devolveu `false`) enquanto havia mana no pool, que CR
    /// 500.4 esvazia ao fim do passo sem avisar ninguém. Sem isto o relato
    /// era "virei 3 land e do nada acabou o meu turno": o motor estava
    /// CERTO em não perguntar (não havia escolha de verdade), só a tela não
    /// sabia dizer por quê o turno tinha andado sozinho. Não fecha nem abre
    /// pergunta — a `seq` em aberto (se houver) continua exatamente a mesma.
    Notice {
        player: usize,
        message: String,
        /// As cartas reveladas ou olhadas (Dark Confidant, Telepathy), inteiras,
        /// para a mesa mostrar e não só listar os nomes do texto. Só o motor do
        /// Forge manda; vazio fica fora do JSON e cliente antigo não lê.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cards: Vec<mtg_core::view::CardView>,
    },
}

/// Uma opção legal, já rotulada pelo servidor.
///
/// O rótulo é montado onde há `&Game` (`human.rs`), e não no cliente, porque
/// só ali dá para resolver `ObjectId` para nome de carta com as camadas
/// aplicadas — um Grizzly Bears encantado se chama outra coisa. O cliente
/// desenha texto; ele não interpreta regra.
///
/// `Deserialize` existe pelo motor do Forge: a ponte Java já manda as opções
/// nesta mesma forma (`ask`, `forge/fio.rs`), e o servidor só as repassa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceOption {
    pub index: usize,
    pub label: String,
    /// Objetos que a opção toca, para o cliente poder destacar as cartas
    /// correspondentes no campo. Vazio quando a ação não fala de objeto.
    pub objects: Vec<u32>,
    /// Jogadores que a opção toca como ALVO, por índice de assento.
    ///
    /// Existe separado de `objects` porque jogador não tem `ObjectId`: o
    /// motor guarda alvo de jogador em `TargetChoice::Player`, e o cliente
    /// ancora nele por `data-player-id`, não por `data-card-id`. Sem este
    /// campo, "Lightning Bolt no jogador 2" chega com `objects` contendo só
    /// a própria Bolt, e o cliente não tem como saber que existe um alvo
    /// para acender — que é exatamente o defeito 7.
    ///
    /// `serde(default)` para um cliente antigo continuar desserializando um
    /// frame novo sem quebrar.
    #[serde(default)]
    pub players: Vec<usize>,
}

/// O que a mesa precisa para o jogador dividir o dano de combate de uma
/// criatura (`ServerFrame::Choice::combat_damage`). Espelho de
/// `DivisaoDeDano.java` da ponte do Forge, que é quem preenche.
///
/// Os bloqueadores vêm na ordem de atribuição, cada um com o dano letal que
/// falta nele (1 com toque mortal, CR 702.2c). `defender` só vem quando a
/// sobra pode ir ao defensor (atropelar, CR 702.19c). `any_order`: os
/// bloqueadores em qualquer ordem; sem ele, letal em ordem.
/// `lethal_before_defender`: o defensor só recebe depois de todo bloqueador
/// ter o letal. `default_*` é a divisão padrão, a mesma do botão "Padrão".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DivisaoDeDanoDeCombate {
    pub attacker: ObjectId,
    #[serde(default)]
    pub attacker_name: Option<String>,
    pub damage: u32,
    pub blockers: Vec<BloqueadorNaDivisao>,
    #[serde(default)]
    pub defender: Option<Defender>,
    #[serde(default)]
    pub trample: bool,
    #[serde(default)]
    pub deathtouch: bool,
    #[serde(default)]
    pub any_order: bool,
    #[serde(default)]
    pub lethal_before_defender: bool,
    #[serde(default)]
    pub default_assignment: Vec<(ObjectId, u32)>,
    #[serde(default)]
    pub default_to_defender: u32,
}

/// Um bloqueador da divisão: id do `view`, nome e o letal que falta nele.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BloqueadorNaDivisao {
    pub id: ObjectId,
    #[serde(default)]
    pub name: Option<String>,
    pub lethal: u32,
}

// ---------------------------------------------------------------------------
// Perguntas com forma própria (motor do Forge, Fase 3 da ponte)
// ---------------------------------------------------------------------------

/// O que uma pergunta traz além do cardápio, quando a mesa tem um painel
/// próprio para ela. No máximo um dos três vem preenchido; nas perguntas de
/// sempre, nenhum — e aí nada sai no JSON (`skip_serializing_if`), que é o
/// que mantém o frame idêntico ao de antes para quem não sabe deles.
///
/// O cardápio (`options`) continua valendo nas três: a resposta por índice é
/// o padrão (prazo, cliente antigo). A resposta rica é `ClientMessage::Divide`
/// / `Order`; o pagamento manual responde por índice mesmo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetalheDaPergunta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divide: Option<PedidoDeDivisao>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<PedidoDeOrdem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana: Option<PedidoDeMana>,
    /// As cartas que as opções tocam e o `view` não tem (grimório do tutor,
    /// mão do oponente mostrada, as olhadas de uma revelação adiada),
    /// inteiras: sem elas a mesa só tinha o nome para desenhar um botão. Não
    /// é painel próprio (fica fora de `e_vazio`); vazio fica fora do JSON.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<mtg_core::view::CardView>,
}

impl DetalheDaPergunta {
    /// Pergunta sem painel próprio.
    pub fn nenhum() -> DetalheDaPergunta {
        DetalheDaPergunta::default()
    }

    pub fn e_vazio(&self) -> bool {
        self.divide.is_none() && self.order.is_none() && self.mana.is_none()
    }
}

/// Dividir uma quantia entre alvos já escolhidos: dano dividido (Arc
/// Lightning), escudos de prevenção, marcadores, mana em qualquer combinação
/// de cores. A soma das quantias é exatamente `total`; cada alvo recebe entre
/// `min` e o seu `max`.
///
/// Os números são `i32` como os do Forge (`int`): a ponte nunca manda
/// negativo, mas um tipo sem sinal faria um valor inesperado derrubar a
/// pergunta inteira na desserialização — e com ela a partida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeDivisao {
    pub total: i32,
    pub min: i32,
    /// O que se divide, em português ("dano", "marcadores", "prevenção", "mana").
    pub unit: String,
    /// A carta que divide, quando a ponte sabe.
    #[serde(default)]
    pub source: Option<u32>,
    pub targets: Vec<AlvoDaDivisao>,
}

/// Um alvo da divisão: carta (`objects`), jogador (`players`, assento) ou cor
/// de mana (só o rótulo, com o símbolo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlvoDaDivisao {
    pub label: String,
    #[serde(default)]
    pub objects: Vec<u32>,
    #[serde(default)]
    pub players: Vec<usize>,
    pub max: i32,
    /// A quantia da divisão padrão (o prazo e o botão "Padrão").
    pub suggested: i32,
}

/// Reordenar: uma lista só (`Sequence`: Ponder, Brainstorm, gatilhos
/// simultâneos) ou cada item no topo ou no fundo (`TopBottom`: vidência e
/// vigilância de várias cartas).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeOrdem {
    pub mode: ModoDaOrdem,
    /// Na ordem em que o motor os deu (a ordem padrão).
    pub items: Vec<ItemDaOrdem>,
    /// O que a posição 1 significa ("Mais perto do topo", "Resolve primeiro").
    pub first_label: String,
    #[serde(default)]
    pub top_label: Option<String>,
    #[serde(default)]
    pub bottom_label: Option<String>,
    /// A ordem dentro do grupo de baixo conta (vidência sim; cemitério não).
    #[serde(default)]
    pub bottom_ordered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModoDaOrdem {
    Sequence,
    TopBottom,
}

/// Um item a ordenar. `card` vem inteira porque a carta pode estar no
/// grimório, fora do `view` — sem ela a mesa não teria nome nem arte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDaOrdem {
    pub label: String,
    #[serde(default)]
    pub objects: Vec<u32>,
    #[serde(default)]
    pub card: Option<mtg_core::view::CardView>,
}

/// O pagamento de mana com o modo manual: o que falta, e qual opção do
/// cardápio é qual (índices de `options`), para a mesa não ler rótulo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedidoDeMana {
    /// O que ainda falta pagar, em símbolos ("{1}{R}").
    pub remaining: String,
    /// "Pagar automaticamente", o botão principal.
    #[serde(default)]
    pub auto: Option<usize>,
    /// "Cancelar": o motor desfaz o que já foi pago.
    #[serde(default)]
    pub cancel: Option<usize>,
    /// Uma por fonte que ainda paga; a carta está em `objects` da opção.
    #[serde(default)]
    pub sources: Vec<usize>,
    /// Mana já flutuando, uma por cor.
    #[serde(default)]
    pub pool: Vec<usize>,
    /// Pagar 2 de vida por um símbolo phyrexiano.
    #[serde(default)]
    pub life: Option<usize>,
    /// Fontes de mana que NÃO pagam agora, e por quê (hoje: criatura com
    /// enjoo de invocação). Não têm opção no cardápio: servem só para a mesa
    /// dizer o motivo em vez de a carta sumir calada. A ponte omite o campo
    /// quando não há nenhuma (`Json.java`), e aqui ele sai do JSON nas mesmas
    /// condições — o frame das perguntas de sempre não muda.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<FonteIndisponivel>,
}

/// Uma fonte de mana que não paga agora (`Pagamento.Indisponivel` da ponte):
/// o nome, a carta em `objects` (ids do `view`, como nas opções) e o motivo,
/// já em português.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FonteIndisponivel {
    pub label: String,
    #[serde(default)]
    pub objects: Vec<u32>,
    pub reason: String,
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

/// `GET /api/engines`: quais motores o lobby pode oferecer agora.
#[derive(Debug, Clone, Serialize)]
pub struct EnginesResponse {
    pub mtgpro: EngineStatus,
    pub forge: EngineStatus,
}

/// Se um motor está disponível e, se não está, por quê.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub ok: bool,
    /// Pronto para a tela; só quando `ok` é falso.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// Commit do clone do Forge. Só no motor `forge`, e só quando dá para ler.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forge_commit: Option<String>,
}

impl EngineStatus {
    pub fn pronto() -> EngineStatus {
        EngineStatus { ok: true, motivo: None, forge_commit: None }
    }
}

/// `GET /api/forge/decks`: os `.dck` que o usuário tem no Forge de mesa, para
/// a tela importar com um botão. Ver `decks_forge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeDecksResponse {
    /// Caminho absoluto da pasta lida (ou da que se tentou ler).
    pub pasta: String,
    /// Ordenados por `grupo` e depois por `arquivo`.
    pub decks: Vec<ForgeDeckArquivo>,
    /// Pasta inexistente ou ilegível, ou mais arquivos que o teto de leitura.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aviso: Option<String>,
    /// Arquivos `.dck` que existem mas não deu para ler, com o motivo.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignorados: Vec<ForgeDeckIgnorado>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeDeckArquivo {
    /// Só o nome do arquivo, com extensão (`Krenko.dck`).
    pub arquivo: String,
    /// Subpasta direta de `decks/` (`commander`, `constructed`...); `""` para
    /// arquivo solto na raiz.
    pub grupo: String,
    /// Conteúdo do arquivo; byte fora de UTF-8 vira U+FFFD e o BOM sai.
    pub texto: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeDeckIgnorado {
    /// Caminho relativo à pasta de decks, com `/` (`commander/Krenko.dck`).
    pub arquivo: String,
    /// Pronto para a tela.
    pub motivo: String,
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

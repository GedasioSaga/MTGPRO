//! Projeção do estado para a interface.
//!
//! A UI nunca recebe `GameState` cru: recebe `GameView`, já com características
//! calculadas (P/T depois das camadas, palavras-chave concedidas, se pode
//! atacar) e com zonas ocultas redigidas conforme o observador. Isso mantém
//! regra fora do frontend — o React desenha, não decide.
use crate::event::{Defender, Phase, Step};
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{ColorSet, ManaPool};
use crate::state::GameOutcome;
use crate::zone::ZoneKind;
use serde::{Deserialize, Serialize};

/// Carta como a UI precisa dela. Tudo já resolvido, nada a calcular no cliente.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardView {
    pub id: ObjectId,
    /// `None` quando a carta está oculta para o observador.
    pub name: Option<String>,
    pub mana_cost: Option<String>,
    pub mana_value: u32,
    pub type_line: Option<String>,
    pub oracle_text: Option<String>,
    pub flavor_text: Option<String>,
    pub colors: ColorSet,
    /// P/T atuais, já com camadas e marcadores aplicados.
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// P/T impressos, para a UI mostrar o buff em destaque.
    pub base_power: Option<i32>,
    pub base_toughness: Option<i32>,
    pub loyalty: Option<i32>,
    pub damage: i32,
    pub tapped: bool,
    pub face_down: bool,
    pub summoning_sick: bool,
    pub attacking: Option<Defender>,
    pub blocking: Vec<ObjectId>,
    pub blocked_by: Vec<ObjectId>,
    pub counters: Vec<(String, i32)>,
    pub keywords: Vec<String>,
    pub attached_to: Option<ObjectId>,
    pub attachments: Vec<ObjectId>,
    pub is_token: bool,
    pub controller: PlayerId,
    pub owner: PlayerId,
    pub zone: ZoneKind,
    pub art_key: Option<String>,
    pub rarity: Option<String>,
    pub set_code: Option<String>,
    /// Verdadeiro quando este objeto é alvo legal da decisão pendente.
    pub is_legal_target: bool,
    /// Verdadeiro quando o observador pode agir com esta carta agora.
    pub is_actionable: bool,
    /// CR 903.3 — verdadeiro quando este objeto é o comandante do dono, em
    /// qualquer zona. `false` fora de Commander.
    pub is_commander: bool,
    /// CR 903.8 — {2} genérico a mais por já ter sido lançado da zona de
    /// comando este tanto de vezes nesta partida. `None` quando não é
    /// comandante; `Some(0)` é comandante que ainda não pagou taxa.
    pub commander_tax: Option<u32>,
    /// CR 702.26 — permanente em fase: segue em `battlefield`, mas conta como
    /// inexistente até voltar. `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub phased_out: bool,
    /// Jogador a que esta aura (maldição) está presa; `attached_to` só cobre
    /// hospedeiro carta. `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub enchanted_player: Option<PlayerId>,
    /// A outra face de carta de duas faces (transformável, modal, meld), se o
    /// observador vê a carta. `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub other_face: Option<FaceView>,
    /// CR 712 — transformável com o verso para cima. Modal jogada pelo verso
    /// não conta. `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub transformed: bool,
    /// Face real de carta virada para baixo que o observador pode olhar (o
    /// dono do morph). `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub real_face: Option<FaceView>,
    /// Carta que exilou esta (Oblivion Ring, Hostage Taker), enquanto ela
    /// segue no exílio. `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub exiled_with: Option<ObjectId>,
    /// Tipo escolhido ao entrar (Vanquisher's Banner, Herald's Horn).
    /// `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub chosen_type: Option<String>,
    /// Cores escolhidas ao entrar, em inglês minúsculo como o Forge
    /// ("green"). `default` para ponte antiga sem o campo.
    #[serde(default)]
    pub chosen_colors: Vec<String>,
    /// Nomes de carta escolhidos (Pithing Needle). `default` para ponte
    /// antiga sem o campo.
    #[serde(default)]
    pub named_cards: Vec<String>,
    /// Jogador escolhido ao entrar (Stuffy Doll). `default` para ponte antiga
    /// sem o campo.
    #[serde(default)]
    pub chosen_player: Option<PlayerId>,
}

/// Uma face que não está para cima: verso, lado terreno da modal ou face real
/// de carta virada. Mesmas convenções de `CardView` (custo vazio = sem custo).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceView {
    pub name: Option<String>,
    pub mana_cost: Option<String>,
    pub type_line: Option<String>,
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub colors: ColorSet,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub loyalty: Option<i32>,
    pub art_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub id: PlayerId,
    pub name: String,
    pub life: i32,
    pub poison: i32,
    /// Todos os marcadores do jogador por nome (veneno, energia, experiência,
    /// rad, ticket); `poison` segue à parte. `default` para ponte antiga.
    #[serde(default)]
    pub counters: Vec<(String, i32)>,
    pub mana_pool: ManaPool,
    pub hand_count: usize,
    pub library_count: usize,
    pub graveyard_count: usize,
    pub exile_count: usize,
    pub lands_played_this_turn: u8,
    pub max_lands_per_turn: u8,
    pub has_lost: bool,
    pub is_active: bool,
    pub has_priority: bool,
    /// CR 903.10 — dano de combate recebido de cada comandante que já feriu
    /// este jogador, por objeto-fonte. 21 do MESMO comandante derrota,
    /// independente da vida. Vazio fora de Commander.
    pub commander_damage: Vec<(ObjectId, i32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackItemView {
    pub id: ObjectId,
    pub name: String,
    pub text: String,
    pub controller: PlayerId,
    pub targets: Vec<ObjectId>,
    pub target_players: Vec<PlayerId>,
    pub is_ability: bool,
    pub source_card: ObjectId,
    pub art_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    pub turn: u32,
    pub step: Step,
    pub step_label: String,
    pub phase: Phase,
    pub active_player: PlayerId,
    pub priority_player: Option<PlayerId>,
    pub outcome: GameOutcome,
    pub players: Vec<PlayerView>,
    /// Todas as cartas visíveis ao observador, indexadas por id.
    pub cards: Vec<CardView>,
    pub battlefield: Vec<Vec<ObjectId>>,
    pub hands: Vec<Vec<ObjectId>>,
    pub graveyards: Vec<Vec<ObjectId>>,
    pub exiles: Vec<Vec<ObjectId>>,
    /// CR 903.6 — zona de comando, por jogador. Zona pública: quem olha vê
    /// sempre a carta, não só a contagem. Vazia fora de Commander.
    pub command: Vec<Vec<ObjectId>>,
    pub stack: Vec<StackItemView>,
    /// Descrição da decisão pendente, para a UI legendar.
    pub prompt: Option<String>,
    pub log_tail: Vec<String>,
}

// ---------------------------------------------------------------------------
// Eventos de animação
// ---------------------------------------------------------------------------

/// Delta semântico entre dois estados, o suficiente para a UI animar.
/// Sem isso o frontend só consegue trocar um estado por outro, e a partida
/// vira slideshow em vez de jogo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MatchEvent {
    TurnStart { turn: u32, player: PlayerId },
    StepChange { step: Step, label: String },
    CardMoved { card: ObjectId, from: ZoneKind, to: ZoneKind, owner: PlayerId, reveal: bool },
    CardDrawn { card: ObjectId, player: PlayerId },
    SpellCast { card: ObjectId, player: PlayerId, targets: Vec<ObjectId> },
    SpellResolved { card: ObjectId },
    SpellCountered { card: ObjectId },
    AbilityTriggered { source: ObjectId, text: String },
    Tapped { card: ObjectId },
    Untapped { card: ObjectId },
    AttackersDeclared { attackers: Vec<(ObjectId, Defender)> },
    BlockersDeclared { blocks: Vec<(ObjectId, Vec<ObjectId>)> },
    DamageDealt { source: ObjectId, target: ObjectId, amount: i32, lethal: bool },
    DamageToPlayer { source: ObjectId, player: PlayerId, amount: i32 },
    LifeChanged { player: PlayerId, delta: i32, total: i32 },
    /// CR 122.4 — marcador(es) de veneno mudou(aram) num jogador. Espelha
    /// `LifeChanged` de propósito: Infecção e Tóxico não perdem vida, então a
    /// UI precisa de um sinal próprio para animar o contador certo.
    PoisonChanged { player: PlayerId, delta: i32, total: i32 },
    CountersChanged { card: ObjectId, kind: String, delta: i32 },
    TokenCreated { card: ObjectId, controller: PlayerId },
    Died { card: ObjectId },
    Destroyed { card: ObjectId },
    Exiled { card: ObjectId },
    PlayerLost { player: PlayerId, reason: String },
    GameOver { outcome: GameOutcome },
    Log { text: String },
}

impl MatchEvent {
    /// Duração sugerida da animação, em milissegundos. A UI pode ignorar, mas
    /// ter o ritmo definido no motor mantém desktop e mobile sincronizados.
    ///
    /// **Os valores caíram ~3× em 27/08/2026, e o motivo é que o produto
    /// mudou.** Esta tabela foi calibrada quando o MTGPRO era um simulador
    /// que se ASSISTE: dois bots jogando, o humano olhando. Ali, pausa longa
    /// é ritmo — dá tempo de ler o que aconteceu.
    ///
    /// Hoje o humano SENTA na mesa, e a mesma pausa vira espera. Num turno
    /// tranquilo o ritmo antigo somava `900` de `TurnStart` mais doze
    /// `StepChange` de `220` — quase 4 segundos parado por turno, por
    /// jogador, sem nada acontecendo na tela. O relato foi "as animações são
    /// lentas" e "EXTREMAMENTE TRAVADO".
    ///
    /// E metade dessa espera pagava por animação que **não existe mais**: a
    /// `FxLayer` saiu da mesa no mesmo dia (banner de turno, vinheta, tremor,
    /// partícula — nada disso está no Forge desktop). `TurnStart` esperava
    /// 900 ms pela faixa que anunciava o turno; a faixa foi apagada, então a
    /// espera passou a ser por tela nenhuma. Por isso ele é o que mais cai.
    ///
    /// O que a duração ainda compra, e por isso não vai a zero: o tempo de
    /// LER a mesa mudar. Carta que entra, criatura que morre, vida que muda —
    /// tudo isso precisa de um instante para o olho registrar, ou a partida
    /// vira um piscar. A ordem relativa entre os eventos foi preservada:
    /// quanto mais consequência o evento tem, mais tempo ele segura.
    ///
    /// Quem quiser mais lento ainda tem o controle de velocidade do dock
    /// (`0,5×` a `8×`, `matchStore::clampSpeed`), que divide estes valores.
    pub fn suggested_duration_ms(&self) -> u32 {
        match self {
            MatchEvent::TurnStart { .. } => 260,
            MatchEvent::StepChange { .. } => 90,
            MatchEvent::SpellCast { .. } => 260,
            MatchEvent::SpellResolved { .. } => 180,
            MatchEvent::SpellCountered { .. } => 240,
            MatchEvent::AbilityTriggered { .. } => 220,
            MatchEvent::CardMoved { .. } | MatchEvent::CardDrawn { .. } => 150,
            MatchEvent::AttackersDeclared { .. } => 280,
            MatchEvent::BlockersDeclared { .. } => 260,
            MatchEvent::DamageDealt { .. } | MatchEvent::DamageToPlayer { .. } => 200,
            MatchEvent::LifeChanged { .. } | MatchEvent::PoisonChanged { .. } => 160,
            MatchEvent::Died { .. } | MatchEvent::Destroyed { .. } => 220,
            // O fim da partida continua sendo um MOMENTO, não um evento —
            // é a única pausa que o jogador quer que exista.
            MatchEvent::GameOver { .. } => 900,
            _ => 100,
        }
    }
}

/// Quem está olhando. `Spectator` enxerga tudo que é público; `Player` enxerga
/// também a própria mão. `Omniscient` é só para debug e replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Observer {
    Player(PlayerId),
    Spectator,
    Omniscient,
}

impl Observer {
    pub fn can_see_hand(&self, p: PlayerId) -> bool {
        match self {
            Observer::Player(me) => *me == p,
            Observer::Spectator => false,
            Observer::Omniscient => true,
        }
    }
    pub fn can_see_library(&self) -> bool {
        matches!(self, Observer::Omniscient)
    }
}

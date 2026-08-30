//! IR de efeitos: a linguagem em que as cartas são escritas.
//!
//! Carta não é código Rust — é uma árvore de dados serializável, guardada no
//! banco e interpretada pelo motor. Adicionar carta nova é inserir linha, não
//! recompilar. O preço é que o interpretador precisa cobrir o vocabulário.
use crate::ids::PlayerId;
use crate::mana::{Color, ManaSymbol};
use crate::types::{CardType, CounterKind, Supertype, TypeLine};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Referências
// ---------------------------------------------------------------------------

/// A quem um efeito se refere quando fala de jogador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerRef {
    /// Controlador da fonte do efeito.
    You,
    /// Cada oponente do controlador.
    Opponents,
    /// Todos os jogadores, na ordem de turno a partir do jogador ativo.
    Each,
    /// N-ésimo alvo escolhido, que precisa ser jogador.
    Target(u8),
    ControllerOf(Box<ObjRef>),
    OwnerOf(Box<ObjRef>),
    ActivePlayer,
    /// O jogador do evento que disparou o gatilho — o jogador defensor de
    /// "sempre que esta criatura ataca", quem controlava a criatura que morreu,
    /// quem lançou a mágica.
    ///
    /// Não é açúcar de `ControllerOf(TriggerObject)`, e a diferença aparece em
    /// mesa de mais de dois: "o jogador defensor sacrifica dois permanentes"
    /// (Aniquilador) escrito como `Opponents` cobraria dos TRÊS oponentes, e
    /// escrito como `ControllerOf(TriggerObject)` cobraria do próprio atacante.
    /// O único lugar que sabe quem é esse jogador é o contexto capturado no
    /// instante do disparo (`TriggerContext::trigger_player`), e é de lá que
    /// esta variante lê.
    ///
    /// Fora de gatilho não resolve para ninguém: efeito de mágica não tem
    /// evento disparador, e inventar um jogador aí seria pior que não fazer
    /// nada (CR 608.2).
    TriggerPlayer,
}

/// A que objeto um efeito se refere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjRef {
    /// A própria fonte do efeito.
    SelfObject,
    /// N-ésimo alvo escolhido na hora de colocar na pilha.
    Target(u8),
    /// Item corrente dentro de `ForEach`.
    Selected,
    /// O que esta aura/equipamento está anexado.
    Attached,
    /// Objeto que disparou o gatilho (ex.: a criatura que morreu).
    TriggerObject,
    /// Objeto secundário do evento (ex.: quem causou o dano).
    TriggerSource,
    /// Todos os objetos que casam com o seletor.
    All(Selector),
    /// Objeto lembrado por efeito anterior no mesmo Sequence.
    Remembered(u8),
    /// Topo da biblioteca de `who`, como objeto — "the top card of your
    /// library" (Abbot of Keral Keep, Theater of Horrors, Circu, Dimir
    /// Lobotomist... texto real, 29/08/2026). `who` que resolve para mais de
    /// um jogador ("each opponent's library") devolve um objeto POR jogador
    /// (`engine/query.rs::resolve_objects`), não um só.
    ///
    /// Ao contrário de `Remembered(u8)` — que fixa a identidade da carta no
    /// INSTANTE de uma revelação anterior (`RevealTopOfLibrary`/
    /// `RevealUntil`), justamente para uma frase seguinte reler com segurança
    /// depois que a carta já pode ter mudado de zona —, esta variante é uma
    /// CONSULTA: resolve olhando a biblioteca de `who` de novo, toda vez que
    /// é avaliada. Estável para o uso que esta família precisa (um efeito que
    /// olha o topo UMA vez por habilidade: "Exile the top card of your
    /// library.", sem "that card"/"it" numa frase seguinte da MESMA
    /// habilidade) e ERRADA para reler depois que a carta mudou de zona —
    /// reavaliar depois de mover acharia a PRÓXIMA carta da biblioteca, não a
    /// que saiu. O compilador nunca liga anáfora a ela por isso
    /// (`mtg-import::compile::selector::parse_top_of_library_phrase`); carta
    /// cujo oráculo precisa da segunda leitura ("if it's a land card...")
    /// continua reprovando — dar a ela o mesmo mecanismo de `ctx.remembered`
    /// que a família de revelação usa é pedido de IR fora do escopo desta
    /// variante, e reportado como tal.
    TopOfLibrary(PlayerRef),
}

// ---------------------------------------------------------------------------
// Seleção e filtros
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneScope {
    Battlefield,
    Graveyard,
    Hand,
    Library,
    Exile,
    Stack,
    Anywhere,
}

/// Conjunto de objetos descrito declarativamente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selector {
    pub zone: ZoneScope,
    pub filter: Filter,
    /// Limita a objetos controlados/possuídos por estes jogadores.
    #[serde(default)]
    pub owner_scope: Option<PlayerRef>,
    /// `None` = sem limite de quantidade.
    #[serde(default)]
    pub max: Option<u8>,
}

impl Selector {
    pub fn battlefield(filter: Filter) -> Self {
        Selector { zone: ZoneScope::Battlefield, filter, owner_scope: None, max: None }
    }
    pub fn creatures() -> Self {
        Selector::battlefield(Filter::HasType(CardType::Creature))
    }
    pub fn yours(mut self) -> Self {
        self.owner_scope = Some(PlayerRef::You);
        self
    }
    pub fn opponents(mut self) -> Self {
        self.owner_scope = Some(PlayerRef::Opponents);
        self
    }
}

/// Predicado composicional sobre um objeto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    Any,
    And(Vec<Filter>),
    Or(Vec<Filter>),
    Not(Box<Filter>),

    HasType(CardType),
    HasSubtype(String),
    HasSupertype(Supertype),
    HasName(String),
    HasColor(Color),
    Colorless,
    Multicolored,
    HasKeyword(Keyword),
    HasCounter(CounterKind),

    Tapped,
    Untapped,
    Attacking,
    Blocking,
    Blocked,
    Unblocked,
    Token,
    NonToken,
    /// Entrou no campo de batalha neste turno (enjoo de invocação).
    SummoningSick,

    PowerAtLeast(i32),
    PowerAtMost(i32),
    ToughnessAtLeast(i32),
    ToughnessAtMost(i32),
    ManaValueAtLeast(u32),
    ManaValueAtMost(u32),
    ManaValueExactly(u32),

    ControlledBy(PlayerRef),
    OwnedBy(PlayerRef),
    /// É a própria fonte do efeito.
    IsSelf,
    /// É outro objeto que não a fonte ("outra criatura").
    IsOther,
    /// É o objeto a que **esta fonte** está anexada — o que a aura encanta, o
    /// que o equipamento equipa (CR 301.5c).
    ///
    /// O sentido é fácil de inverter e a inversão não aparece no tipo: isto
    /// **não** é "objetos que têm algo anexado". `Lightning Greaves` concede
    /// ímpeto à criatura equipada, não a si mesmo.
    AttachedHost,
    /// Pode ser alvo legal (checa hexproof/shroud/proteção/ward).
    Targetable,
}

impl Filter {
    pub fn all(fs: impl IntoIterator<Item = Filter>) -> Filter {
        Filter::And(fs.into_iter().collect())
    }
    pub fn creature() -> Filter {
        Filter::HasType(CardType::Creature)
    }
}

// ---------------------------------------------------------------------------
// Valores numéricos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Value {
    Const(i32),
    /// Valor de X escolhido ao lançar/ativar.
    X,
    /// Quantidade de objetos que casam com o seletor.
    Count(Selector),
    PowerOf(ObjRef),
    ToughnessOf(ObjRef),
    ManaValueOf(ObjRef),
    LifeOf(PlayerRef),
    CardsInHandOf(PlayerRef),
    CountersOn(ObjRef, CounterKind),
    /// "aquela quantidade" / "aquele tanto": o número **produzido** pelo passo
    /// anterior da mesma resolução.
    ///
    /// Quem grava é `engine/resolve.rs::note_produced` — ver a lista de passos
    /// que produzem quantidade lá. Quem lê é `engine/query.rs::eval_value`.
    ///
    /// A gravação acontece no instante em que a quantidade é produzida, e não
    /// na hora da leitura, porque a fonte do número quase sempre deixa de valer
    /// no meio da resolução: em "descarte todas as cartas da sua mão, então
    /// compre aquela quantidade de cartas" (Heartwarming Redemption) recalcular
    /// `CardsInHandOf(You)` depois do descarte devolveria zero, e a mágica
    /// compraria nada sem sinal nenhum de erro.
    ChosenNumber,
    /// A magnitude do EVENTO que disparou o gatilho — o dano de "sempre que ~
    /// sofrer dano, ela causa aquele tanto de dano a qualquer alvo" (Boros
    /// Reckoner), a vida ganha/perdida do evento, quantos marcadores acabaram
    /// de ser colocados.
    ///
    /// **Não é [`ChosenNumber`](Value::ChosenNumber), mesmo as duas às vezes
    /// nascendo do mesmo texto "that much".** `ChosenNumber` lê o número
    /// PRODUZIDO por uma frase anterior desta MESMA resolução
    /// (`engine/resolve.rs::note_produced`); esta variante lê
    /// `TriggerContext::amount` (`state.rs`), gravado no instante em que o
    /// EVENTO disparou o gatilho — antes da resolução começar, e sem passo
    /// anterior nenhum. Confundir as duas compila e devolve o número errado em
    /// silêncio: Boros Reckoner tomaria dano e o efeito devolveria zero,
    /// porque nenhuma frase anterior "produziu" nada nesta resolução — o
    /// número inteiro já estava no evento que passou antes de a habilidade
    /// sequer entrar na pilha.
    ///
    /// Quem grava é `engine/triggers.rs::match_condition`, só nas famílias de
    /// `TriggerCondition` que carregam magnitude de verdade (dano, marcador,
    /// vida — nunca compra/descarte/terreno jogado, que preenchem o mesmo
    /// campo com 1 fixo, não com a grandeza do evento); quem lê é
    /// `engine/query.rs::eval_value`. Fora de corpo de gatilho — mágica solta
    /// com "that much" — o compilador nunca emite esta variante: não há
    /// evento nenhum de onde tirar o número, e o motor devolveria 0 de um
    /// `TriggerContext` vazio, silenciando a mágica inteira.
    TriggerAmount,
    Add(Box<Value>, Box<Value>),
    Sub(Box<Value>, Box<Value>),
    Mul(Box<Value>, Box<Value>),
    Neg(Box<Value>),
    Max(Box<Value>, Box<Value>),
    Min(Box<Value>, Box<Value>),
}

impl Value {
    pub fn c(n: i32) -> Value {
        Value::Const(n)
    }
}

impl From<i32> for Value {
    fn from(n: i32) -> Value {
        Value::Const(n)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    Always,
    Never,
    Compare(Value, Cmp, Value),
    /// Existe ao menos um objeto que casa.
    Exists(Selector),
    /// O objeto referenciado casa com o filtro.
    Matches(ObjRef, Filter),
    IsYourTurn,
    IsMainPhase,
    /// Você controla ao menos N objetos do filtro.
    YouControlAtLeast(u8, Filter),
    /// "If you do, ..." (CR 608.2b) — verdadeiro quando o PASSO IMEDIATAMENTE
    /// ANTERIOR desta mesma resolução de fato aconteceu.
    ///
    /// Não é "a ação foi tentada". `Effect::May` recusado, `Effect::Sacrifice`/
    /// `SacrificeObject` sem nada para sacrificar, `Effect::Discard`/
    /// `DiscardObject` sem carta para descartar, `Effect::DrawCards` com a
    /// biblioteca vazia, e `Effect::Exile`/`Tap` cujo alvo já não existe mais
    /// gravam `false` aqui — é exatamente a diferença
    /// entre "o jogador não quis" e "não havia como" que "if you do" tem de
    /// respeitar (CR 608.2b não distingue as duas leituras, mas o motor
    /// PRECISA, porque um `Effect::May` recusado e um `Sacrifice` sem alvo
    /// válido são estados de jogo diferentes que só coincidem em devolver
    /// `false` aqui).
    ///
    /// Quem GRAVA é sempre o efeito que resolve — este `Condition` só LÊ
    /// `EvalCtx::last_action_happened` via `engine/query.rs::eval_condition`.
    /// O compilador (`mtg_import::compile::effect::if_then`) só emite esta
    /// variante quando a frase anterior da mesma `Sequence` é uma das que
    /// grava (`produces_last_action_signal`) — nunca por adivinhação. "If you
    /// don't, ..." é a mesma leitura, negada: `Condition::Not(Box::new(
    /// Condition::LastActionHappened))`.
    LastActionHappened,
    And(Vec<Condition>),
    Or(Vec<Condition>),
    Not(Box<Condition>),
}

// ---------------------------------------------------------------------------
// Multiplicador de dano
// ---------------------------------------------------------------------------

/// Recorte de dano por tipo. Existe porque a família se divide de verdade:
/// Solphim, Mayhem Dominus só dobra dano **que não seja de combate**, e ler o
/// texto dele como "todo dano" faria o comandante dobrar o próprio combate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DamageKindScope {
    #[default]
    All,
    Combat,
    Noncombat,
}

/// CR 614 — "se uma fonte *S* causaria dano a *T*, ela causa N vezes aquele
/// dano em vez disso" (Furnace of Rath, Angrath's Marauders, Fiery
/// Emancipation, Gratuitous Violence, Calamity Bearer, Twinflame Tyrant…).
///
/// **Não é um booleano "dobra dano".** Três coisas variam de carta para carta e
/// tratar a família como bandeira erra as três:
///
///   - o **fator** — Fiery Emancipation e City on Fire triplicam;
///   - a **fonte** afetada — "uma fonte" (Furnace of Rath) é diferente de "uma
///     fonte que você controla" (Angrath's Marauders), de "uma criatura que
///     você controla" (Gratuitous Violence) e de "uma fonte Gigante que você
///     controla" (Calamity Bearer);
///   - o **alvo** afetado — Twinflame Tyrant só dobra o dano que vai para o
///     lado do oponente, e Goldnight Castigator só o que vem na direção dele
///     mesmo.
///
/// Por isso as três variam em campo, e por isso `sources`/`affected_*` são
/// `Filter`/`PlayerRef` avaliados com o **controlador do multiplicador** como
/// `You`: é ele quem define de quem é "você".
///
/// `factor` de 0 ou 1 é neutro, nunca apagador de dano: carta que multiplica
/// por zero não existe, e um IR malformado tem de virar "nada acontece" em vez
/// de silenciar o dano do jogo inteiro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageMultiplier {
    /// 2 para "o dobro", 3 para "o triplo".
    pub factor: u8,
    /// Quais fontes de dano. `Filter::Any` é "uma fonte".
    pub sources: Filter,
    /// Quais permanentes afetados. `None` é "nenhum permanente" — o lado de
    /// Fiendish Duo, que só fala de jogador.
    #[serde(default)]
    pub affected_objects: Option<Filter>,
    /// Quais jogadores afetados. `None` é "nenhum jogador".
    #[serde(default)]
    pub affected_players: Option<PlayerRef>,
    #[serde(default)]
    pub kind: DamageKindScope,
}

// ---------------------------------------------------------------------------
// Palavras-chave
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keyword {
    Flying,
    Reach,
    Trample,
    FirstStrike,
    DoubleStrike,
    Deathtouch,
    Lifelink,
    Vigilance,
    Haste,
    Menace,
    Defender,
    Flash,
    Hexproof,
    Shroud,
    Indestructible,
    Prowess,
    Intimidate,
    Fear,
    Skulk,
    Exalted,
    Riot,
    Convoke,
    Delve,
    Cascade,
    Storm,
    Protection(Color),
    Ward(Box<Cost>),
    Flashback(Box<Cost>),
    Kicker(Box<Cost>),
    Cycling(Box<Cost>),
    Equip(Box<Cost>),
    Enchant(Box<Filter>),
    Landwalk(String),
    Annihilator(u8),
    Afflict(u8),
    Split(u8),
    /// CR 702.90a — "Infecção". TROCA o caminho do dano por completo (CR
    /// 702.90b/c): dano desta fonte a uma criatura vira marcadores -1/-1 em
    /// vez de dano marcado, e dano desta fonte a um jogador vira marcadores
    /// de veneno em vez de perda de vida. As duas redireções são LIDAS por
    /// `engine::damage` — `Damage::infect` — porque CR 119.1a não distingue
    /// combate de mágica/habilidade aqui: qualquer dano desta fonte redireciona,
    /// não só o de combate.
    ///
    /// Não confundir com [`Keyword::Toxic`]: Infecção troca o dano inteiro;
    /// Tóxico soma um gatilho por cima do dano normal, sem tocar nele.
    Infect,
    /// CR 702.164a — "Tóxico N". Ao contrário de Infecção, NÃO redireciona
    /// dano nenhum: o dano de combate desta fonte a um jogador continua
    /// normal (perda de vida) e, ALÉM disso, aquele jogador recebe N
    /// marcadores de veneno. É uma habilidade DISPARADA (`engine::derived`),
    /// não um desvio no funil de `engine::damage` — por isso o parâmetro é
    /// SOMA, e uma criatura pode ter Tóxico de mais de uma fonte ao mesmo
    /// tempo (cada gatilho soma o seu N).
    Toxic(u8),
    /// CR 702.45a — "Bushido N" significa "sempre que esta criatura bloqueia
    /// ou se torna bloqueada, ela recebe +N/+N até o final do turno". As duas
    /// metades (bloquear e ser bloqueada) são o MESMO gatilho com dois eventos
    /// possíveis — ver `engine::derived::bushido`, que as junta num só
    /// `TriggerCondition::Any` em vez de duas habilidades separadas: a carta
    /// real nunca dispara duas vezes no mesmo combate (uma criatura não pode
    /// atacar e bloquear ao mesmo tempo), então uma `TriggeredAbility` cobre a
    /// regra inteira sem risco de dobrar o bônus.
    Bushido(u8),
    /// CR 702.23a — "Rampage N" significa "sempre que esta criatura se tornar
    /// bloqueada, ela recebe +N/+N até o final do turno para cada criatura
    /// bloqueando-a além da primeira". Bloqueada por só uma criatura ainda
    /// dispara o gatilho (CR 702.23a não exige "mais de uma"), só que o
    /// multiplicador (bloqueadoras − 1) resulta em +0/+0 — ver
    /// `engine::derived::rampage`, que não precisa de condição de
    /// intervenção nenhuma por causa disso.
    Rampage(u8),
    /// CR 702.100a — "Evolve" significa "sempre que uma criatura que você
    /// controla entrar, se aquela criatura tiver poder ou resistência maior
    /// que esta criatura, coloque um marcador +1/+1 nesta criatura". A
    /// comparação é feita no INSTANTE da entrada, contra o poder/resistência
    /// JÁ com camadas aplicadas de quem entrou — `engine::derived::evolve` usa
    /// `Condition::Or` com as duas metades (poder OU resistência), exatamente
    /// como o texto.
    Evolve,
    /// CR 702.43a — "Modular N" significa "esta criatura entra no campo de
    /// batalha com N marcadores +1/+1 e, quando morre, você pode colocar os
    /// marcadores +1/+1 dela em uma criatura-artefato alvo". As DUAS metades
    /// nascem da MESMA palavra-chave por dois caminhos de tradução diferentes
    /// — `engine::derived::modular_enters` (substituição de entrada,
    /// CR 614.12, a mesma porta de `Riot`) e `engine::derived::modular_dies`
    /// (habilidade disparada opcional, a mesma porta de `Ward`/`Afflict`) —
    /// porque o IR não tem um único tipo de habilidade que expresse as duas
    /// juntas. Só a primeira metade sem a segunda (ou vice-versa) faria a
    /// carta mentir sobre o que a palavra-chave promete, e por isso as duas
    /// entram sempre juntas, nunca uma sozinha.
    Modular(u8),
    /// CR 702.28a — "Sombreamento": só bloqueia ou é bloqueada por criaturas
    /// que também tenham Sombreamento. Ao contrário de Voar, a restrição é
    /// simétrica: uma criatura COM sombreamento não passa por cima de uma sem,
    /// porque as duas fogem do combate normal, não uma da outra.
    Shadow,
    /// Habilidade nomeada de Portal Three Kingdoms: "só pode ser bloqueada por
    /// criaturas com cavalaria". Ao contrário de Sombreamento, a restrição é
    /// unidirecional — a criatura com cavalaria não perde a capacidade de
    /// bloquear uma criatura comum, só a de SER bloqueada por uma.
    Horsemanship,
    /// CR 702.24a/b — "Flanqueio": quando uma criatura sem flanqueio bloqueia
    /// esta, a bloqueadora recebe -1/-1 até o final do turno. Não é um gatilho
    /// que usa a pilha (CR 702.24b) — o efeito é aplicado no instante da
    /// declaração de bloqueadores, e é lá, em `engine::combat`, que este
    /// motor faz o mesmo.
    Flanking,
    /// "~ can block only creatures with flying" — restrição sobre a própria
    /// bloqueadora, o espelho de Voar: quem tem isto só bloqueia atacante que
    /// tenha Voar, mesmo sem ter Voar ela própria.
    CanBlockOnlyFlying,
    /// "~ can't be blocked by more than one creature" — restrição de
    /// CONJUNTO sobre o bloqueio desta atacante, irmã de Ameaçar (que exige
    /// PELO MENOS dois); esta exige NO MÁXIMO um.
    CantBeBlockedByMoreThanOne,
    /// CR 701.5c — "This spell can't be countered": nenhum efeito que use a
    /// palavra "anular" — de mágica (`Effect::CounterSpell`, Counterspell,
    /// Clash of Wills) ou de habilidade (Ward, Stifle e qualquer futura
    /// prima) — remove esta mágica da pilha.
    ///
    /// Casa duas formas de superfície com o MESMO significado: "this spell
    /// can't be countered" e "~ can't be countered" (a carta nomeando a si
    /// mesma em vez de dizer "this spell", como em Kevin, Questing Dragon).
    /// As duas falam da MÁGICA, nunca do permanente — CR 701.5 só deixa
    /// mágica e habilidade serem alvo de "anular"; um permanente resolvido
    /// nunca é, então "~ can't be countered" impresso numa criatura não é
    /// uma restrição nova sobre ela em jogo, é a mesma restrição de sempre
    /// sobre a mágica que a pôs lá.
    ///
    /// Único ponto do motor que precisa perguntar por esta palavra-chave é
    /// `engine::stack::counter_item` — o choke point por onde toda anulação
    /// passa (mágica e habilidade convergem ali antes de remover o item da
    /// pilha), então checar aqui cobre as duas fontes de uma vez.
    CantBeCountered,
    /// CR 614 — multiplicador de dano; ver [`DamageMultiplier`].
    ///
    /// Mora em `Keyword`, e não em `StaticMod`, porque `StaticMod` descreve
    /// modificação de **característica** de outro objeto (poder, cor, tipo,
    /// habilidade) e passa pelo sistema de camadas de CR 613. Um multiplicador
    /// de dano não muda característica nenhuma: ele modifica um **evento**
    /// (CR 614), e não tem camada em que se aplicar. O que ele é, do ponto de
    /// vista do motor, é uma habilidade intrínseca do permanente — e é isso que
    /// `Keyword` modela: a lista lida por `Characteristics::keywords`, que a
    /// camada 6 dá e tira. Assim "perde todas as habilidades" desliga o
    /// multiplicador de graça, o que é a regra certa.
    ///
    /// Em `Box` porque `Keyword` é clonado em toda leitura de características e
    /// esta é a única variante grande: sem o `Box` o enum inteiro cresceria
    /// para o tamanho dela.
    DamageMultiplier(Box<DamageMultiplier>),
    /// CR 702.73a — "Mudável" é habilidade definidora de característica: "este
    /// objeto é todos os tipos de criatura". Ao contrário de qualquer outra
    /// variante desta lista, ela muda o TIPO (camada 4, CR 613.1c), não a
    /// habilidade (camada 6) — e funciona em QUALQUER zona (CR 604.3), não só
    /// no campo de batalha: um Mudável no cemitério já é todo tipo de criatura
    /// para "devolva um cartão de criatura", e um Mudável na mão já é todo tipo
    /// para uma busca por tipo específico.
    ///
    /// A lista de tipos que ela concede é `crate::types::CREATURE_TYPES` — não
    /// mora nesta variante porque não é dado por carta, é uma constante do
    /// motor inteiro, e repeti-la em cada `Keyword::Changeling` variant duplicaria
    /// 334 `String`s por objeto à toa.
    ///
    /// Quem lê esta palavra-chave para de fato acrescentar os tipos é
    /// `engine::layers::compute` — junto de `printed_keywords`, sem passar pela
    /// guarda de reentrância de habilidade estática (não avalia `Condition`
    /// nem `Selector`, então não corre o risco que essa guarda existe para
    /// evitar).
    Changeling,
}

impl Keyword {
    /// Palavras-chave que só alteram evasão em combate.
    pub fn is_evasion(&self) -> bool {
        matches!(
            self,
            Keyword::Flying
                | Keyword::Menace
                | Keyword::Intimidate
                | Keyword::Fear
                | Keyword::Skulk
                | Keyword::Landwalk(_)
        )
    }
    /// Nome curto para exibição na UI.
    pub fn label(&self) -> String {
        match self {
            Keyword::Protection(c) => format!("Protection from {c:?}"),
            Keyword::Landwalk(s) => format!("{s}walk"),
            Keyword::Annihilator(n) => format!("Annihilator {n}"),
            Keyword::DamageMultiplier(m) => format!("Damage x{}", m.factor),
            Keyword::Afflict(n) => format!("Afflict {n}"),
            Keyword::Split(n) => format!("Split {n}"),
            Keyword::Toxic(n) => format!("Toxic {n}"),
            Keyword::Bushido(n) => format!("Bushido {n}"),
            Keyword::Rampage(n) => format!("Rampage {n}"),
            Keyword::Modular(n) => format!("Modular {n}"),
            other => format!("{other:?}")
                .split('(')
                .next()
                .unwrap_or("")
                .to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Custos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cost {
    Mana(Vec<ManaSymbol>),
    Tap,
    Untap,
    PayLife(Value),
    Discard(u8, Filter),
    Sacrifice(u8, Filter),
    ExileFromGraveyard(u8, Filter),
    RemoveCounters(u8, CounterKind),
    AddCountersToSelf(u8, CounterKind),
    /// Vira criaturas desviradas que você controla.
    TapOther(u8, Filter),
    Composite(Vec<Cost>),
    Free,
}

impl Cost {
    pub fn mana(symbols: impl IntoIterator<Item = ManaSymbol>) -> Cost {
        Cost::Mana(symbols.into_iter().collect())
    }
    pub fn tap_and(mana: Vec<ManaSymbol>) -> Cost {
        Cost::Composite(vec![Cost::Mana(mana), Cost::Tap])
    }
}

// ---------------------------------------------------------------------------
// Efeitos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Duration {
    /// Efeito único, sem continuidade.
    Instant,
    EndOfTurn,
    /// Enquanto a fonte permanecer no campo de batalha.
    WhileSourcePresent,
    /// Até o começo do seu próximo turno.
    YourNextTurn,
    Permanent,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSpec {
    pub name: String,
    pub type_line: TypeLine,
    pub colors: Vec<Color>,
    pub power: i32,
    pub toughness: i32,
    #[serde(default)]
    pub keywords: Vec<Keyword>,
    /// Corpo da ficha além das palavras-chave (CR 111.4): o que está impresso
    /// **na ficha**, não na carta que a criou. É o "{T}, sacrifique: adicione
    /// um mana de qualquer cor" do Treasure e o "{2}, {T}, sacrifique: ganhe 3
    /// pontos de vida" do Food — as duas fichas mais comuns do jogo, e nenhuma
    /// das duas tem carta no catálogo de onde o motor pudesse ler isso.
    ///
    /// Lista vazia preserva o comportamento anterior: ficha cujo nome bate com
    /// uma carta real continua herdando as habilidades daquela carta. Quando
    /// há habilidade aqui, ela é a autoridade — a ficha é literal (CR 111.1) e
    /// não empresta corpo de ninguém.
    ///
    /// O tipo vem de `card` e não daqui porque habilidade é característica de
    /// objeto, não vocabulário de efeito; a ficha só é mais um portador dela.
    #[serde(default)]
    pub abilities: Vec<crate::card::Ability>,
    #[serde(default)]
    pub art_key: Option<String>,
}

/// Ajustes de "..., except ..." sobre [`Effect::CreateTokenCopy`] (CR 707.2).
///
/// Não é geral — cobre só as combinações que o catálogo real usa de forma
/// simples. `Default` é cópia pura, sem exceção nenhuma: todo campo
/// "desligado" (`false`/`None`/vazio) deixa a característica copiada intacta.
/// O que o oráculo pede e não cabe aqui (renomear a ficha, herdar lealdade
/// inicial, colar habilidade nova por texto livre, substituir tipo/cor por
/// inteiro sem "in addition to its other types") reprova na compilação — ver
/// `compile::effect_object::create_token_copy` para a lista exata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyModifiers {
    /// "except it isn't legendary" / "except the token/copy isn't legendary".
    pub not_legendary: bool,
    /// "except it's an artifact/[Subtipo] in addition to its other types" —
    /// SOMA aos tipos e subtipos herdados da cópia, nunca substitui.
    pub add_types: TypeLine,
    /// "except it's a 1/1 ..." — SUBSTITUI o P/T copiado (a exceção descreve
    /// a ficha como ela É, não um bônus por cima).
    pub set_pt: Option<(i32, i32)>,
    /// Cor explícita na mesma cláusula de tipo ("... black Zombie ..."): o
    /// oráculo fala da cor como característica do RESULTADO, não um bônus, e
    /// por isso substitui em vez de somar — igual a `set_pt`.
    pub set_colors: Option<Vec<Color>>,
    /// "except it has haste".
    pub add_keywords: Vec<Keyword>,
}

/// Onde a carta achada por [`Effect::SearchLibrary`] vai parar.
///
/// Substituiu o `to_hand: bool`, que só sabia dizer mão ou campo desvirado e
/// por isso deixava fora o texto mais repetido do jogo depois de terra básica:
/// "procure um card de terreno básico, coloque-o no campo de batalha virado".
/// A cláusula "virado" é do destino, não do efeito — é a mesma entrada no
/// campo, com a substituição de CR 614.12 já aplicada por quem move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchDest {
    Hand,
    /// Campo de batalha. `tapped` é a cláusula "entra virado" do próprio texto
    /// da busca, e não uma habilidade da carta achada — uma terra que já entra
    /// virada por conta própria continua entrando virada com `false`.
    Battlefield { tapped: bool },
    /// Topo da biblioteca do jogador que procurou.
    TopOfLibrary,
    Graveyard,
}

/// Onde uma carta revelada do topo da biblioteca ([`Effect::SortRevealed`])
/// vai parar.
///
/// Cinco formas — o catálogo inteiro das duas famílias que produzem
/// `SortRevealed` ("reveal the top N" e "reveal ... until ...", ver
/// [`Effect::RevealUntil`]) só usa estas: nunca a mão/cemitério de OUTRO
/// jogador (ver o comentário de `SortRevealed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevealDest {
    Hand,
    Graveyard,
    /// "onto the battlefield" / "onto the battlefield tapped" — só aparece
    /// como destino da carta que CASOU (nunca do resto), e sempre sob o
    /// controle de quem revelou: nenhuma carta do catálogo entrega a
    /// permanente achada ao dono da biblioteca revelada quando os dois
    /// divergem, porque a família inteira só revela a PRÓPRIA biblioteca
    /// (29/08/2026, ver [`Effect::RevealUntil`]).
    Battlefield { tapped: bool },
    /// "exile all other cards revealed this way" — sempre o resto, nunca a
    /// carta casada (Sacred Guide, Aesthetic Consultation, Spoils of the
    /// Vault): o catálogo usa isto para "queimar" o que não serviu, e exílio
    /// aqui é zona compartilhada — CR 400.2 não amarra exílio a dono.
    Exile,
    /// Embaixo da biblioteca. `random` distingue "in a random order" (embaralha
    /// o lote antes de empilhar — Muxus, Niv-Mizzet Reborn) de "in any order"
    /// (ordem à escolha de quem revelou). O motor não modela a segunda escolha
    /// por jogador; como nenhuma carta do catálogo observa essa ordem de fora
    /// de uma consulta ao topo da própria biblioteca, manter a ordem em que as
    /// cartas foram reveladas é uma escolha legal entre as que "any order"
    /// permite, nunca uma aproximação da carta.
    BottomOfLibrary { random: bool },
}

/// Um modo de [`Effect::ModalTargeted`]: rótulo, alvos **do modo** e efeito.
///
/// A numeração de `ObjRef::Target(i)` dentro de `effect` é local: `Target(0)`
/// é o primeiro item de `targets` deste modo, não o primeiro alvo da mágica.
/// Sem isso, dois modos que pedem alvo disputariam as mesmas posições e a
/// carta apontaria para o alvo do outro modo — erro que nenhum tipo pega.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalOption {
    pub label: String,
    #[serde(default)]
    pub targets: Vec<TargetSpec>,
    pub effect: Effect,
}

/// CR 601.2b / 700.2d — modos válidos de uma escolha modal: dentro da faixa,
/// sem repetição e na ordem impressa (que é a ordem de resolução, não a ordem
/// em que o jogador escolheu).
///
/// Escolha malformada cai nos primeiros `choose` modos em vez de virar lista
/// vazia: mágica que não faz nada é pior que mágica que faz o modo errado,
/// porque o motor seguiria sem sinal nenhum de que houve problema.
pub fn normalize_modes(modes: &[u8], choose: u8, count: usize) -> Vec<u8> {
    let wanted = (choose as usize).min(count);
    if wanted == 0 {
        return Vec::new();
    }
    let mut out: Vec<u8> = modes.iter().copied().filter(|m| (*m as usize) < count).collect();
    out.sort_unstable();
    out.dedup();
    if out.len() != wanted {
        out = (0..wanted as u8).collect();
    }
    out
}

// ---------------------------------------------------------------------------
// Conjunto de cores disponível
// ---------------------------------------------------------------------------

/// De onde sai o conjunto de cores de "adicione um mana de qualquer cor **que
/// ...**" — Fellwar Stone, Exotic Orchard, Mox Amber, Path of Ancestry.
///
/// Existe porque compilar essas cartas como "qualquer cor" é errado de um jeito
/// que o motor não acusa: Fellwar Stone passaria a produzir mana que a carta
/// não produz, e o jogador lançaria mágica que não poderia lançar. A restrição
/// tem de estar no IR; quem a calcula é `engine/query.rs::color_pool`.
///
/// A escolha continua sendo do jogador (CR 106.1b) — isto só diz **entre
/// quais** cores. Conjunto vazio produz mana nenhum, que é exatamente o que
/// acontece com Exotic Orchard quando o oponente não controla terreno.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorPool {
    /// As cinco cores. É o `AddManaAnyColor` de sempre, escrito como pool.
    Any,
    /// Cores que os permanentes casados pelo seletor **poderiam produzir**
    /// (Fellwar Stone, Exotic Orchard, Reflecting Pool, Star Compass).
    ///
    /// Leva um [`Selector`] inteiro, e não um `PlayerRef`, porque o recorte
    /// real das cartas não é só "de quem": em 24/08/2026 o catálogo tem
    /// "a land an opponent controls" (4 cartas), "a land you control" e
    /// "a **basic** land you control" — esta última é um filtro de tipo, que um
    /// `PlayerRef` sozinho não sabe escrever. Com `Selector` as três são a
    /// mesma variante com `filter` diferente, e o dia em que aparecer
    /// "um artefato que ... poderia produzir" já está coberto.
    CouldProduce(Selector),
    /// Cores **dos objetos** que casam com o seletor — "entre as criaturas
    /// lendárias e planeswalkers que você controla" (Mox Amber).
    ///
    /// Note a diferença para a variante acima: aqui a cor é característica do
    /// permanente, não o que ele produz. Mox Amber ao lado de uma lenda verde
    /// dá verde mesmo que ela não tenha habilidade de mana nenhuma, e um
    /// Pântano — que produz preto — não dá preto nenhum por ser incolor.
    ColorsOf(Selector),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Nothing,
    Sequence(Vec<Effect>),

    // --- dano e vida ---
    DealDamage { amount: Value, target: ObjRef },
    DealDamageToPlayer { amount: Value, player: PlayerRef },
    /// Divide N de dano entre os alvos escolhidos.
    DivideDamage { total: Value, targets: Vec<u8> },
    GainLife { amount: Value, player: PlayerRef },
    LoseLife { amount: Value, player: PlayerRef },
    SetLife { amount: Value, player: PlayerRef },
    /// CR 122.4 — marcadores de veneno num JOGADOR, não num objeto (por isso
    /// não é `Effect` genérico de contador: aquele caminho — `AddCountersToSelf`
    /// e afins — sempre mira `ObjRef`). Hoje só [`Keyword::Toxic`] produz este
    /// efeito (via `engine::derived::toxic`); Infecção não passa por aqui —
    /// ela troca o dano inteiro dentro de `engine::damage`, e SOMAR os dois
    /// caminhos contaria veneno em dobro para uma fonte com as duas.
    AddPoisonCounters { amount: Value, player: PlayerRef },

    // --- cartas ---
    DrawCards { count: Value, player: PlayerRef },
    Discard { count: Value, player: PlayerRef, filter: Filter, random: bool },
    /// CR 701.8 — descarta um objeto ESPECÍFICO já escolhido, ao contrário de
    /// `Discard` acima (que sempre deixa quem descarta escolher entre uma
    /// quantidade e um filtro). Existe para "you choose a nonland card from
    /// it. That player discards that card." (Duress, Thoughtseize, Inquisition
    /// of Kozilek e a família): a escolha já aconteceu numa frase anterior,
    /// feita por quem CONTROLA o efeito, não pelo dono da mão — e `target`
    /// aponta para ela via `ObjRef::Remembered`, o mesmo elo que
    /// `Effect::ChooseFromZone` deixa para trás.
    DiscardObject { target: ObjRef },
    Mill { count: Value, player: PlayerRef },
    Scry { count: Value, player: PlayerRef },
    Surveil { count: Value, player: PlayerRef },
    SearchLibrary { count: Value, filter: Filter, player: PlayerRef, dest: SearchDest },
    ShuffleLibrary { player: PlayerRef },
    /// CR 701.16 — torna os objetos que casam `source` informação pública
    /// ("target opponent reveals their hand"). O motor não modela informação
    /// oculta por jogador: toda consulta (`query::matches_filter`) já enxerga
    /// a mão inteira, revelada ou não, então este efeito não desbloqueia
    /// escolha nenhuma por si só — ele existe para a PARTIDA registrar o que
    /// aconteceu (log e evento público), que é exatamente o que "revelar" quer
    /// dizer e nenhum efeito produzia antes (28/08/2026).
    Reveal { source: Selector },
    /// "Reveal the top N cards of your library." — abre a família mais comum
    /// de "reveal the top" do catálogo (Mulch, Merfolk Wayfinder, Sylvan
    /// Messenger, Wrenn and Seven...). Ao contrário de `Reveal` acima, este
    /// efeito MOVE informação para fora da resolução: as cartas saem da
    /// biblioteca para um lote transitório, guardado em `ctx.remembered`, que
    /// a frase seguinte da mesma habilidade (`SortRevealed`) reparte. Até lá
    /// as cartas continuam fisicamente na biblioteca — CR 701.16 não muda
    /// zona por si só —, mas já saíram da ordem de topo, então nada mais pode
    /// vê-las nem revelá-las de novo enquanto o lote não for repartido.
    RevealTopOfLibrary { count: Value, player: PlayerRef },
    /// "Reveal cards from the top of your library until you reveal a
    /// \<filter\> card." — a outra metade da família "reveal the top", ao
    /// lado de `RevealTopOfLibrary`: ali a contagem revelada é FIXA e escrita
    /// no texto; aqui é a CONDIÇÃO DE PARADA que decide quantas cartas saem —
    /// o motor revela do topo, uma de cada vez, até achar `count` que casem
    /// `filter` (CR 701.16a: biblioteca curta revela o que houver e para
    /// mesmo sem achar, nunca trava a resolução). Toda carta revelada pelo
    /// caminho — casada ou não — cai no MESMO lote transitório de
    /// `ctx.remembered` que `RevealTopOfLibrary` usa.
    ///
    /// O compilador (`compile::effect_player::reveal_until`) só emite `count
    /// == 1`: é o único caso em que "a última carta revelada" é
    /// inequivocamente "a carta que casou", que é a leitura que
    /// `SortLastRevealed` (abaixo) precisa para repartir sem reafirmar
    /// `filter` na segunda frase — o oráculo desta forma singular nunca
    /// reescreve o filtro, só diz "that card". Quando o oráculo REAFIRMA o
    /// filtro na segunda frase ("put all \<filtro\> cards revealed this
    /// way..."), a partilha correta continua sendo `SortRevealed`, a mesma
    /// que `RevealTopOfLibrary` usa — as duas famílias produzem o mesmo lote
    /// e aceitam o mesmo consumidor.
    RevealUntil { filter: Filter, count: Value, player: PlayerRef },
    /// "Put all \<filtro\> cards revealed this way into \<matched\> and the
    /// rest into \<rest\>." — fecha a família aberta por `RevealTopOfLibrary`
    /// (mesmo `Sequence`, sentença seguinte). Opera sobre o lote que aquele
    /// efeito acabou de guardar em `ctx.remembered`, e não sobre um
    /// `Selector`: as cartas já saíram da biblioteca no instante desta
    /// resolução, e um seletor por zona não teria mais o que encontrar nela.
    /// O destino de cada carta é sempre a zona do PRÓPRIO dono — a família
    /// inteira do catálogo fala de "sua mão"/"seu cemitério", nunca da mão de
    /// outro jogador —, então nenhum `PlayerRef` extra é necessário aqui.
    SortRevealed { matches: Filter, matched: RevealDest, rest: RevealDest },
    /// "Put that card into \<matched\> and the rest \<rest\>." — a OUTRA forma
    /// de repartir o lote de `ctx.remembered`, irmã de `SortRevealed` acima e
    /// exclusiva de [`Effect::RevealUntil`] com `count` igual a 1: o oráculo
    /// desta família nunca reafirma o filtro na segunda frase (só diz "that
    /// card", nunca "the \<filtro\> card revealed this way"), então não há
    /// `Filter` aqui para reler — quem decidiu qual carta é "essa" já foi a
    /// resolução de `RevealUntil`, e o sinal chega por `ctx.chosen_number`
    /// (1 achou, 0 biblioteca esgotou sem achar — CR 701.16a), não por um
    /// campo deste `Effect`. Sem esse sinal a última carta revelada por uma
    /// busca QUE FALHOU (um MISS, não a carta que o texto promete) pararia na
    /// mão ou no campo como se tivesse casado — o mesmo erro silencioso que a
    /// regra da capacidade proíbe.
    SortLastRevealed { matched: RevealDest, rest: RevealDest },
    /// "you choose a X card from it" (Duress e a família Thoughtseize) — quem
    /// escolhe é `chooser`, o controlador do EFEITO, não o dono da zona: a
    /// inversão que `Sacrifice`/`Discard` nunca carregam (CR 701.1, 701.8
    /// sempre deixam quem PERDE o objeto escolher). A escolha some ao fim da
    /// resolução, mas fica lembrada para o resto do MESMO `Sequence` via
    /// `ObjRef::Remembered(0)` — igual ao que `Effect::CreateToken` já faz
    /// para "essa ficha" (ver `engine/resolve.rs`).
    ChooseFromZone { source: Selector, chooser: PlayerRef },
    PutOnTopOfLibrary { target: ObjRef },
    PutOnBottomOfLibrary { target: ObjRef },
    ReturnToHand { target: ObjRef },
    ReturnFromGraveyardToBattlefield { target: ObjRef },

    // --- permanentes ---
    Destroy { target: ObjRef, no_regeneration: bool },
    Exile { target: ObjRef, until_source_leaves: bool },
    Sacrifice { player: PlayerRef, count: Value, filter: Filter },
    /// Sacrifica um objeto JÁ IDENTIFICADO, ao contrário de `Sacrifice` acima
    /// (que sempre deixa um JOGADOR escolher entre uma quantidade e um
    /// filtro). Existe para "Sacrifice it." / "Sacrifice ~ unless ..." (Tar
    /// Pit Warrior, Rotting Giant — texto real, 29/08/2026): o objeto já foi
    /// identificado por um alvo anterior ou pelo próprio gatilho, e `target`
    /// aponta para ele via `ObjRef` — nunca via `Filter`, porque `Filter` não
    /// tem variante de identidade para um `ObjRef` arbitrário (só
    /// `Filter::IsSelf`, que é sempre a FONTE, nunca `Target(i)` nem
    /// `TriggerObject`). O irmão exato de `Effect::DiscardObject` acima, pelo
    /// mesmo motivo (CR 701.1, 701.8, 701.20a): quem sacrifica é o
    /// CONTROLADOR DO OBJETO apontado, nunca o controlador do efeito — os
    /// dois divergem sempre que a carta rouba ou mata algo alheio.
    SacrificeObject { target: ObjRef },
    Tap { target: ObjRef },
    Untap { target: ObjRef },
    /// Não desvira no próximo passo de desvirar do controlador.
    Freeze { target: ObjRef },
    GainControl { target: ObjRef, player: PlayerRef, duration: Duration },
    AttachTo { equipment: ObjRef, target: ObjRef },
    Unattach { equipment: ObjRef },
    Transform { target: ObjRef },
    CreateToken { spec: TokenSpec, count: Value, controller: PlayerRef },
    /// "create a token that's a copy of ~/target creature you control/it/
    /// that creature/..." (CR 707.2) — ao contrário de `CreateToken` acima,
    /// o corpo da ficha não vem escrito na carta: vem de COPIAR `source` no
    /// instante da resolução. `source` aponta para um objeto já existente
    /// (permanente ou outra ficha), nunca para um `TokenSpec` literal.
    ///
    /// Só as características COPIÁVEIS entram — nome, tipos, cor, P/T base e
    /// texto de regras (CR 707.2). Marcador, dano marcado e efeito contínuo
    /// que já agia sobre o original (anthem, +N/+N de aura, troca de
    /// controle) ficam de fora: quem lê é
    /// `engine/resolve.rs::create_token_copy`, e ele lê
    /// `layers::base_characteristics` exatamente porque essa é a única
    /// consulta do motor que já pula por cima de TODAS as camadas contínuas
    /// (ver o cabeçalho de `layers.rs`) — ler `characteristics` (com camada)
    /// aqui copiaria o bônus de um anthem para dentro da ficha nova, que é
    /// precisamente o erro que CR 707.2 proíbe.
    ///
    /// `modifiers` é o "except ..." que multiplica quase toda carta real
    /// desta família — ver [`CopyModifiers`].
    CreateTokenCopy { source: ObjRef, controller: PlayerRef, modifiers: CopyModifiers },
    /// CR 701.15 — põe um escudo de regeneração no alvo. O escudo fica no
    /// objeto e a **próxima** destruição o consome no lugar de acontecer;
    /// quem o consome é `resolve::destroy` e a SBA, não este efeito.
    RegenerationShield { target: ObjRef },

    // --- modificações contínuas ---
    ModifyPT { target: ObjRef, power: Value, toughness: Value, duration: Duration },
    SetPT { target: ObjRef, power: Value, toughness: Value, duration: Duration },
    GrantKeywords { target: ObjRef, keywords: Vec<Keyword>, duration: Duration },
    LoseKeywords { target: ObjRef, keywords: Vec<Keyword>, duration: Duration },
    /// "Target creature gains "<ability>" until end of turn." (CR 613.6,
    /// rodada 17) — concede a `target` a habilidade CITADA inteira (estática,
    /// ativada, disparada ou substituição), não só uma palavra-chave. Irmã de
    /// `GrantKeywords`, mesma duração travada em `push_continuous`.
    GrantAbility { target: ObjRef, ability: Box<crate::card::Ability>, duration: Duration },
    AddCounters { target: ObjRef, kind: CounterKind, count: Value },
    RemoveCounters { target: ObjRef, kind: CounterKind, count: Value },
    CantBeBlocked { target: ObjRef, duration: Duration },
    CantAttackOrBlock { target: ObjRef, duration: Duration },

    // --- pilha ---
    CounterSpell { target: ObjRef, unless_pays: Option<Cost> },
    CopySpell { target: ObjRef, count: Value, may_choose_new_targets: bool },

    // --- mana ---
    AddMana { symbols: Vec<ManaSymbol>, player: PlayerRef },
    AddManaAnyColor { count: Value, player: PlayerRef },
    /// "adicione N mana de qualquer cor **que ...**" — ver [`ColorPool`].
    ///
    /// Separado de `AddManaAnyColor` de propósito: aquele já está no catálogo
    /// serializado com centenas de cartas, e transformá-lo em variante com
    /// campo novo obrigaria a migrar o banco. Com `pool: ColorPool::Any` os
    /// dois fazem a mesma coisa, e o compilador escolhe qual emitir.
    AddManaRestricted { count: Value, player: PlayerRef, pool: ColorPool },

    // --- combate ---
    Fight { a: ObjRef, b: ObjRef },
    PutOntoBattlefieldAttacking { spec: TokenSpec, controller: PlayerRef },
    ExtraCombatPhase { player: PlayerRef },
    ExtraTurn { player: PlayerRef },

    // --- controle de fluxo ---
    Conditional { cond: Condition, then_do: Box<Effect>, else_do: Option<Box<Effect>> },
    ForEach { over: Selector, do_: Box<Effect> },
    Repeat { times: Value, do_: Box<Effect> },
    /// Opcional: o controlador escolhe se executa.
    May { do_: Box<Effect>, prompt: String },
    /// CR 118.5 — "\<efeito\> a menos que \<jogador\> pague \<custo\>".
    ///
    /// Quem decide é o jogador de `who`, **não** o controlador do efeito: em
    /// "sacrifique ~ a menos que você pague {2}" quem escolhe é o dono do
    /// permanente, e em "descarte uma carta a menos que aquele jogador pague
    /// {1}" é o oponente. Não pagar e não *poder* pagar dão no mesmo: em ambos
    /// `otherwise` acontece.
    ///
    /// Não é açúcar de `Conditional`: pagar é uma AÇÃO no meio da resolução,
    /// com custo cobrado de verdade, e nenhuma `Condition` do IR muda estado.
    ///
    /// `who` que resolve para vários jogadores pergunta a cada um em separado e
    /// roda `otherwise` uma vez por quem não pagou. Como o IR não tem
    /// `PlayerRef` para "o jogador a quem se está perguntando", `otherwise`
    /// **não** consegue falar do pagador — só do controlador do efeito. Forma
    /// cujo castigo recai sobre o próprio pagador só é fiel com `who` de um
    /// jogador só.
    UnlessPays { who: PlayerRef, cost: Cost, otherwise: Box<Effect> },
    /// Modal — o controlador escolhe `choose` opções entre as disponíveis.
    Modal { choose: u8, options: Vec<(String, Effect)> },
    /// Modal em que **cada modo tem os seus próprios alvos** (CR 601.2b).
    ///
    /// `Modal` não expressa "destrua alvo de artefato **ou** alvo de
    /// encantamento": a lista de alvos é da habilidade inteira, então os dois
    /// modos exigiriam os dois alvos e a mágica escolheria alvo a mais.
    ///
    /// O acordo entre `cast`, `stack` e `resolve` é um só: os alvos dos modos
    /// escolhidos ficam **no fim** da lista de alvos do item de pilha, na
    /// ordem impressa dos modos. Quem monta essa cauda é
    /// [`Effect::modal_target_specs`]; quem a desfaz é o interpretador.
    ///
    /// Cabe em `CardDef::spell_effect`. Em habilidade ativada ou disparada
    /// **não** cabe: `Action::ActivateAbility` não carrega modo, então o item
    /// de pilha chegaria à resolução com a lista de modos vazia e os alvos
    /// escolhidos para um modo seriam lidos por outro. Modal de habilidade
    /// segue sendo caso de `Unsupported` até o modo virar campo da ação.
    ModalTargeted { choose: u8, options: Vec<ModalOption> },

    // --- fim de jogo ---
    WinGame { player: PlayerRef },
    LoseGame { player: PlayerRef },
}

impl Effect {
    pub fn seq(effects: impl IntoIterator<Item = Effect>) -> Effect {
        Effect::Sequence(effects.into_iter().collect())
    }

    /// O `ModalTargeted` desta árvore, se houver.
    ///
    /// Mais de um por habilidade não é suportado de propósito: o item de pilha
    /// guarda **uma** lista de alvos, e dois modais disputariam as mesmas
    /// posições dela. O primeiro encontrado é o que vale.
    pub fn modal_targeted(&self) -> Option<(u8, &[ModalOption])> {
        match self {
            Effect::ModalTargeted { choose, options } => Some((*choose, options)),
            Effect::Sequence(list) => list.iter().find_map(|e| e.modal_targeted()),
            Effect::Conditional { then_do, else_do, .. } => then_do
                .modal_targeted()
                .or_else(|| else_do.as_ref().and_then(|e| e.modal_targeted())),
            Effect::ForEach { do_, .. } | Effect::Repeat { do_, .. } | Effect::May { do_, .. } => {
                do_.modal_targeted()
            }
            Effect::UnlessPays { otherwise, .. } => otherwise.modal_targeted(),
            _ => None,
        }
    }

    /// Especificações de alvo dos modos escolhidos, na ordem em que entram na
    /// cauda da lista de alvos da habilidade.
    ///
    /// Fonte única da regra de layout: `cast` usa isto para enumerar e validar,
    /// `stack` para rechecar legalidade na resolução (CR 608.2b) e o
    /// interpretador para fatiar a cauda de volta por modo. Três cópias da
    /// mesma aritmética seriam três chances de discordar em silêncio.
    pub fn modal_target_specs(&self, modes: &[u8]) -> Vec<TargetSpec> {
        let Some((choose, options)) = self.modal_targeted() else {
            return Vec::new();
        };
        normalize_modes(modes, choose, options.len())
            .into_iter()
            .filter_map(|m| options.get(m as usize))
            .flat_map(|opt| opt.targets.iter().cloned())
            .collect()
    }

    /// Maior índice de alvo referenciado — usado para validar a definição da carta.
    pub fn max_target_index(&self) -> Option<u8> {
        let mut max: Option<u8> = None;
        self.walk_own_scope(&mut |e| {
            for r in e.direct_refs() {
                if let ObjRef::Target(i) = r {
                    max = Some(max.map_or(i, |m: u8| m.max(i)));
                }
            }
            if let Effect::DivideDamage { targets, .. } = e {
                for i in targets {
                    max = Some(max.map_or(*i, |m: u8| m.max(*i)));
                }
            }
        });
        max
    }

    fn direct_refs(&self) -> Vec<ObjRef> {
        use Effect::*;
        match self {
            DealDamage { target, .. }
            | Destroy { target, .. }
            | Exile { target, .. }
            | Tap { target }
            | Untap { target }
            | Freeze { target }
            | ReturnToHand { target }
            | ReturnFromGraveyardToBattlefield { target }
            | PutOnTopOfLibrary { target }
            | PutOnBottomOfLibrary { target }
            | Transform { target }
            | ModifyPT { target, .. }
            | SetPT { target, .. }
            | GrantKeywords { target, .. }
            | GrantAbility { target, .. }
            | LoseKeywords { target, .. }
            | AddCounters { target, .. }
            | RemoveCounters { target, .. }
            | CantBeBlocked { target, .. }
            | CantAttackOrBlock { target, .. }
            | CounterSpell { target, .. }
            | CopySpell { target, .. }
            | RegenerationShield { target }
            | SacrificeObject { target }
            | GainControl { target, .. } => vec![target.clone()],
            // `source` é um `ObjRef` de posição igual a `target` nas variantes
            // acima — sem esta linha, "create a token that's a copy of target
            // creature you control" teria `max_target_index` menor que o real
            // e a validação da carta aceitaria uma definição para a qual o
            // motor não consegue montar `ctx.targets` grande o bastante.
            CreateTokenCopy { source, .. } => vec![source.clone()],
            Fight { a, b } => vec![a.clone(), b.clone()],
            AttachTo { equipment, target } => vec![equipment.clone(), target.clone()],
            _ => Vec::new(),
        }
    }

    /// Percorre a árvore aplicando `f` em cada nó.
    pub fn walk(&self, f: &mut impl FnMut(&Effect)) {
        self.walk_inner(true, f);
    }

    /// Como [`walk`](Effect::walk), mas sem entrar nos modos de
    /// `ModalTargeted`: lá dentro a numeração de alvo é local ao modo e não
    /// pertence ao escopo desta habilidade.
    fn walk_own_scope(&self, f: &mut impl FnMut(&Effect)) {
        self.walk_inner(false, f);
    }

    fn walk_inner(&self, into_modes: bool, f: &mut impl FnMut(&Effect)) {
        f(self);
        match self {
            Effect::Sequence(v) => v.iter().for_each(|e| e.walk_inner(into_modes, f)),
            Effect::Conditional { then_do, else_do, .. } => {
                then_do.walk_inner(into_modes, f);
                if let Some(e) = else_do {
                    e.walk_inner(into_modes, f);
                }
            }
            Effect::ForEach { do_, .. } | Effect::Repeat { do_, .. } | Effect::May { do_, .. } => {
                do_.walk_inner(into_modes, f)
            }
            // `otherwise` vive no MESMO escopo de alvos da habilidade: quem não
            // descer aqui devolve `max_target_index` menor que o real e a
            // validação da carta passa numa definição que o motor não consegue
            // alvejar.
            Effect::UnlessPays { otherwise, .. } => otherwise.walk_inner(into_modes, f),
            Effect::Modal { options, .. } => {
                options.iter().for_each(|(_, e)| e.walk_inner(into_modes, f))
            }
            Effect::ModalTargeted { options, .. } if into_modes => {
                options.iter().for_each(|o| o.effect.walk_inner(into_modes, f))
            }
            _ => {}
        }
    }
}

/// Especificação de um alvo exigido por uma habilidade.
///
/// `min`/`max` são a **quantidade** que esta única instância da palavra
/// "target" escolhe: alvo comum é `1..=1`, "up to two target creatures" é
/// `0..=2`, "one or two target creatures" é `1..=2`. Um booleano "opcional" não
/// daria conta do segundo caso, e a diferença não é cosmética: CR 601.2c deixa
/// lançar uma mágica de "up to one target" sem alvo nenhum e proíbe lançar uma
/// de "target" quando não há alvo legal — são legalidades de lançamento
/// diferentes, não graus da mesma coisa.
///
/// **Layout de posição — invariante do motor inteiro.** Cada spec reserva
/// [`slots`](TargetSpec::slots) (= `max`) posições consecutivas em
/// `ctx.targets`, preenchidas ou não. `ObjRef::Target(i)` indexa POSIÇÃO, não
/// spec; com todo alvo sendo `1..=1` as duas coisas coincidem, e é por isso que
/// nada precisou migrar. Posição não preenchida guarda
/// [`TargetChoice::EMPTY`](crate::action::TargetChoice::EMPTY) — o mesmo
/// sentinela que CR 608.2b já usava para alvo que ficou ilegal. Com isso a
/// resolução não ganha caminho novo: "não escolhi" e "ficou ilegal" produzem o
/// mesmo nada, e efeito que quer os dois alvos de um "up to two" só referencia
/// as duas posições.
///
/// As posições preenchidas de um spec ficam **na frente** das vazias — forma
/// canônica, conferida no lançamento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSpec {
    pub kind: TargetKind,
    /// Texto para a UI ("alvo de criatura que um oponente controla").
    pub description: String,
    /// Quantidade mínima. Zero é "up to N" — lançável sem alvo nenhum.
    ///
    /// `default` de 1 porque catálogo já serializado (data/catalog.db) não tem
    /// o campo, e alvo sem quantidade escrita sempre foi obrigatório.
    #[serde(default = "target_count_one")]
    pub min: u8,
    /// Quantidade máxima, e também quantas posições o spec ocupa.
    #[serde(default = "target_count_one")]
    pub max: u8,
}

fn target_count_one() -> u8 {
    1
}

impl TargetSpec {
    /// Um alvo obrigatório — a forma que 100% do catálogo usava antes de
    /// existir contagem. É o construtor curto de propósito: quem compila
    /// "target creature" não deveria ter de pensar em quantidade.
    pub fn single(kind: TargetKind, description: impl Into<String>) -> Self {
        TargetSpec { kind, description: description.into(), min: 1, max: 1 }
    }

    /// "up to N target ..." — `0..=n`, lançável sem alvo nenhum.
    pub fn up_to(n: u8, kind: TargetKind, description: impl Into<String>) -> Self {
        TargetSpec::count(0, n, kind, description)
    }

    /// Faixa qualquer. "one or two target creatures" é `count(1, 2, ..)`.
    ///
    /// Normaliza em vez de reprovar: `max` zero não existe em carta nenhuma, e
    /// um spec de zero posições seria invisível para todo o resto do motor.
    pub fn count(min: u8, max: u8, kind: TargetKind, description: impl Into<String>) -> Self {
        let max = max.max(1);
        TargetSpec { kind, description: description.into(), min: min.min(max), max }
    }

    /// Quantas posições de `ctx.targets` este spec ocupa.
    pub fn slots(&self) -> usize {
        self.max.max(1) as usize
    }

    /// Mínimo já saneado contra `max` — deserialização pode trazer par inválido.
    pub fn min_count(&self) -> usize {
        (self.min as usize).min(self.slots())
    }

    /// Alvo que o lançamento pode dispensar por inteiro (CR 601.2c).
    pub fn is_optional(&self) -> bool {
        self.min_count() == 0
    }
}

/// Quantas posições uma lista de specs ocupa em `ctx.targets`.
///
/// Fonte única da aritmética de posição: lançamento, pilha e resolução modal
/// medem por aqui. Enquanto todo spec era `1..=1` isto era `specs.len()`, e
/// cada `len()` esquecido por aí vira alvo lido da posição errada em silêncio.
pub fn target_slot_count(specs: &[TargetSpec]) -> usize {
    specs.iter().map(TargetSpec::slots).sum()
}

/// Posição inicial de cada spec, na ordem em que aparecem.
pub fn target_slot_bases(specs: &[TargetSpec]) -> Vec<usize> {
    let mut base = 0usize;
    specs
        .iter()
        .map(|spec| {
            let start = base;
            base += spec.slots();
            start
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetKind {
    Object(Selector),
    Player(PlayerRef),
    /// Criatura ou jogador — dano tipo Shock.
    ObjectOrPlayer(Selector, PlayerRef),
    SpellOnStack(Filter),
}

/// Momento em que uma habilidade ativada pode ser usada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimingRestriction {
    /// Qualquer momento em que se tem prioridade.
    Instant,
    /// Só no seu turno, fase principal, pilha vazia.
    Sorcery,
}

/// Contexto mínimo de quem controla a fonte de um efeito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceContext {
    pub controller: PlayerId,
}

// ---------------------------------------------------------------------------
// Modificação contínua já resolvida
// ---------------------------------------------------------------------------

/// Versão de `StaticMod` com valores já calculados. Efeito contínuo criado por
/// resolução trava seus números no momento da resolução (CR 611.2c); efeito de
/// habilidade estática recalcula sempre. Por isso os dois tipos são distintos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaticModRuntime {
    ModifyPT(i32, i32),
    SetPT(i32, i32),
    GrantKeywords(Vec<Keyword>),
    LoseKeywords(Vec<Keyword>),
    /// "Target creature gains "<ability>" until end of turn." (rodada 17) — a
    /// versão TRAVADA de `crate::card::StaticMod::GrantAbility`: os números já
    /// foram resolvidos e a lista de afetados já é explícita (CR 611.2c), a
    /// mesma leitura que separa `StaticModRuntime` de `StaticMod` no cabeçalho
    /// deste tipo. Não participa do sistema de camadas — `engine/layers.rs` a
    /// ignora com `continue`, e quem a lê é `Game::abilities_of`.
    GrantAbility(Box<crate::card::Ability>),
    SetColors(Vec<Color>),
    AddTypes(TypeLine),
    GainControl(PlayerId),
    CantAttack,
    CantBlock,
    CantBeBlocked,
    CantBeBlockedExceptBy(Filter),
    CantAttackOrBlock,
    PreventAllDamage,
    PreventCombatDamage,
    PreventNoncombatDamage,
    /// Não desvira no próximo passo de desvirar.
    DoesNotUntap,
}

impl StaticModRuntime {
    /// Camada do sistema de camadas (CR 613). A ordem de aplicação é o que
    /// separa um motor que acerta "Humility + Opalescence" de um que não.
    pub fn layer(&self) -> u8 {
        match self {
            StaticModRuntime::GainControl(_) => 2,
            StaticModRuntime::AddTypes(_) => 4,
            StaticModRuntime::SetColors(_) => 5,
            StaticModRuntime::GrantKeywords(_)
            | StaticModRuntime::GrantAbility(_)
            | StaticModRuntime::LoseKeywords(_)
            | StaticModRuntime::CantAttack
            | StaticModRuntime::CantBlock
            | StaticModRuntime::CantBeBlocked
            | StaticModRuntime::CantBeBlockedExceptBy(_)
            | StaticModRuntime::CantAttackOrBlock
            | StaticModRuntime::PreventAllDamage
            | StaticModRuntime::PreventCombatDamage
            | StaticModRuntime::PreventNoncombatDamage
            | StaticModRuntime::DoesNotUntap => 6,
            // 7b: define P/T; 7c: modifica P/T.
            StaticModRuntime::SetPT(_, _) => 7,
            StaticModRuntime::ModifyPT(_, _) => 8,
        }
    }
}

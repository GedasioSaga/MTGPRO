//! Definição estática de carta e suas habilidades.
//!
//! `CardDef` é imutável e compartilhado: é o que está impresso. O estado que
//! muda durante a partida vive em `state::ObjectState`.
use crate::ids::CardDefId;
use crate::ir::*;
use crate::mana::{ColorSet, ManaCost, ManaSymbol};
use crate::types::{CounterKind, Rarity, TypeLine};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Gatilhos
// ---------------------------------------------------------------------------

/// Condição que faz uma habilidade disparada disparar. Casada contra `GameEvent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerCondition {
    EntersBattlefield(Selector),
    LeavesBattlefield(Selector),
    Dies(Selector),
    Sacrificed(Selector),
    Exiled(Selector),
    SpellCast(Selector),
    AbilityActivated(Selector),
    Attacks(Selector),
    AttacksAlone(Selector),
    Blocks(Selector),
    BecomesBlocked(Selector),
    DealsCombatDamage(Selector),
    DealsCombatDamageToPlayer(Selector),
    DealtDamage(Selector),
    Taps(Selector),
    Untaps(Selector),
    CounterAdded(Selector, CounterKind),
    /// CR 115.7 — "sempre que \[algo\] se tornar alvo de ...".
    ///
    /// `targeted` descreve o objeto **alvejado** (para ward e heroísmo é
    /// `Filter::IsSelf`); `by` restringe quem controla a mágica/habilidade que
    /// alveja (ward: `Opponents`; heroísmo: `You`); `spells_only` corta as
    /// habilidades, porque heroísmo só olha mágica e ward olha as duas.
    ///
    /// Três campos e não um seletor só porque o evento tem três partes
    /// independentes: quem foi alvejado, quem alvejou e com o quê. Enfiar o
    /// controlador da mágica no `owner_scope` do seletor faria o seletor falar
    /// do objeto errado — `owner_scope` fala de quem controla o ALVO.
    BecomesTarget {
        targeted: Selector,
        by: PlayerRef,
        #[serde(default)]
        spells_only: bool,
    },

    BeginningOfUpkeep(PlayerRef),
    BeginningOfDrawStep(PlayerRef),
    BeginningOfPrecombatMain(PlayerRef),
    BeginningOfCombat(PlayerRef),
    EndOfCombat(PlayerRef),
    BeginningOfEndStep(PlayerRef),
    /// Fim da limpeza — raro, mas existe.
    Cleanup(PlayerRef),

    LifeGained(PlayerRef),
    LifeLost(PlayerRef),
    CardDrawn(PlayerRef),
    CardDiscarded(PlayerRef),
    LandPlayed(PlayerRef),
    /// Disparo de "quando isto entra ou ataca", agregando várias condições.
    Any(Vec<TriggerCondition>),
}

// ---------------------------------------------------------------------------
// Habilidades
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggeredAbility {
    pub trigger: TriggerCondition,
    /// Condição de intervenção ("se você controlar um Elfo").
    #[serde(default = "Condition::always")]
    pub intervening_if: Condition,
    #[serde(default)]
    pub targets: Vec<TargetSpec>,
    pub effect: Effect,
    /// "Você pode..." — o controlador escolhe se resolve.
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub once_per_turn: bool,
    /// Dispara mesmo estando fora do campo de batalha (ex.: gatilho de morte).
    #[serde(default)]
    pub triggers_from_graveyard: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedAbility {
    pub cost: Cost,
    #[serde(default)]
    pub targets: Vec<TargetSpec>,
    pub effect: Effect,
    pub timing: TimingRestriction,
    #[serde(default = "Condition::always")]
    pub restriction: Condition,
    #[serde(default)]
    pub uses_per_turn: Option<u8>,
    /// Habilidade de lealdade de planeswalker: custo em marcadores.
    #[serde(default)]
    pub loyalty_change: Option<i32>,
    pub text: String,
}

/// Habilidade de mana: resolve imediatamente, não usa a pilha (CR 605.3a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaAbility {
    pub cost: Cost,
    pub production: ManaProduction,
    #[serde(default = "Condition::always")]
    pub restriction: Condition,
    /// CR 605.1a — cláusula-carona: o efeito que a habilidade faz **além** de
    /// produzir mana ("This land deals 1 damage to you", "Draw a card").
    ///
    /// Mora aqui, e não numa `ActivatedAbility`, porque a carona não muda a
    /// natureza da habilidade: ela continua sendo habilidade de mana, resolve
    /// na hora e não pode ser respondida. Compilá-la como ativada comum
    /// mudaria a regra em partida e, pior, esconderia a fonte de mana de
    /// `engine/cast.rs::collect_sources` — o bot nem viraria a carta.
    ///
    /// A carona resolve **depois** do mana entrar no pool, em
    /// `engine/cast.rs::activate_mana_ability`: é essa ordem que deixa Ancient
    /// Tomb pagar um custo com o mana que ela mesma produziu antes de o dano
    /// eventualmente matar o controlador.
    #[serde(default)]
    pub rider: Option<Effect>,
    /// Teto de ativações ("Activate only once each turn"), conferido em
    /// `engine/cast.rs` contra `ObjectState::ability_uses` — o mesmo campo e o
    /// mesmo espaço de índices que `ActivatedAbility::uses_per_turn` usa.
    #[serde(default)]
    pub uses_per_turn: Option<u8>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManaProduction {
    Fixed(Vec<ManaSymbol>),
    /// N de mana de qualquer cor, escolhida na hora.
    AnyColor(u8),
    /// Uma entre as cores listadas.
    OneOf(Vec<ManaSymbol>),
    /// Quantidade dependente do estado do jogo.
    Dynamic { symbol: ManaSymbol, amount: Value },
    /// N mana de uma cor escolhida dentro de um cardápio **calculado em jogo**
    /// — Fellwar Stone, Exotic Orchard, Reflecting Pool, Mox Amber.
    ///
    /// Existe como variante de `ManaProduction`, e não só como
    /// [`Effect::AddManaRestricted`], porque a diferença não é cosmética: CR
    /// 605.1a diz que habilidade de mana **não usa a pilha e não pode ser
    /// respondida**. Compilada como habilidade ativada comum, a carta até
    /// funciona, mas joga diferente — e, pior, some de
    /// `engine/cast.rs::collect_sources`, que é a única lista que o
    /// solucionador de mana consulta. Um bot que precise de {U} no meio do
    /// pagamento de outra mágica simplesmente não enxerga o Fellwar Stone.
    ///
    /// O cardápio vazio é resposta legítima e **não** vira "as cinco cores":
    /// Exotic Orchard sem terreno do oponente na mesa produz mana nenhum, e
    /// tanto `production_units` quanto `produced_mana` devolvem lista vazia.
    ///
    /// Quem calcula o conjunto é `engine/query.rs::color_pool`. Note que
    /// `producible_colors` (mesmo arquivo) devolve **nada** para esta variante,
    /// de propósito: sem isso, dois Exotic Orchards, um de cada lado da mesa,
    /// se perguntariam a cor um ao outro em recursão infinita.
    Restricted { count: u8, pool: ColorPool },
}

/// CR 601.2f — custo adicional impresso na carta ("como custo adicional para
/// lançar esta mágica, sacrifique uma criatura").
///
/// Mora em `abilities` e não num campo de `CardDef` porque nada aqui é
/// característica: é uma cláusula do custo total, que `cast` monta somando
/// esta parte ao custo de mana. Quem tem custo adicional impagável não pode
/// lançar a mágica — a checagem é a mesma do mana, em `can_pay_from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdditionalCostAbility {
    pub cost: Cost,
    pub text: String,
}

/// Efeito contínuo enquanto a fonte está no campo (anthem, lord, restrição).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticAbility {
    #[serde(default = "Condition::always")]
    pub condition: Condition,
    pub affects: Selector,
    pub modification: StaticMod,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaticMod {
    /// Camada 7c — modificação de P/T.
    ModifyPT(Value, Value),
    /// Camada 7b — define P/T.
    SetPT(Value, Value),
    /// Camada 7a — P/T característico (CR 613.4b): o `*` de "poder igual ao
    /// número de criaturas que você controla".
    ///
    /// É camada 7a e não 7b porque vem **antes** de qualquer efeito que defina
    /// ou modifique P/T: um anthem sobre uma criatura `*/*` soma ao valor
    /// calculado, e "esta criatura é 0/1" o sobrescreve. Trocar 7a por 7b
    /// inverte as duas coisas e o erro não aparece em carta nenhuma isolada.
    ///
    /// A habilidade é intrínseca ao objeto: `affects` é ignorado e o cálculo
    /// vale em qualquer zona, não só no campo de batalha.
    CharacteristicPT(Value, Value),
    /// Camada 6 — concede habilidade.
    GrantKeywords(Vec<Keyword>),
    LoseKeywords(Vec<Keyword>),
    /// CR 613.6 — concede a `affects` a habilidade CITADA inteira, não só uma
    /// palavra-chave (rodada 17): "Enchanted creature has "<ability>"." /
    /// "Equipped creature has "<ability>"." A habilidade pode ser qualquer
    /// variante de [`Ability`] — estática, ativada, disparada, substituição —
    /// exatamente como se estivesse impressa no permanente que a recebe.
    ///
    /// `affects` é sempre `Selector::battlefield(Filter::AttachedHost)`, sem
    /// escopo de dono: é a forma ESTRUTURAL que `Game::abilities_of`
    /// reconhece direto por `attached_to`, sem passar pelo avaliador geral de
    /// seletor (que reentraria em `characteristics()` — ver o comentário de
    /// `abilities_of` em `engine/mod.rs`). Por isso esta variante NÃO participa
    /// do sistema de camadas (`engine/layers.rs` a ignora com `continue`): quem
    /// a lê é `abilities_of`, não `ModKind`/`apply`.
    ///
    /// `Box` porque `Ability` é maior que o resto de `StaticMod` somado —
    /// sem ele todo `StaticMod` cresceria para caber o maior variante de
    /// `Ability`, mesmo nos 99% dos casos que não são esta variante.
    GrantAbility(Box<Ability>),
    /// Camada 5 — muda cor.
    SetColors(Vec<crate::mana::Color>),
    /// Camada 4 — muda tipo.
    AddTypes(TypeLine),
    CantAttack,
    CantBlock,
    /// CR 509.1b absoluto — "esta criatura não pode ser bloqueada".
    ///
    /// Não é `CantBeBlockedExceptBy(Not(Any))`: escrever a restrição absoluta
    /// como um filtro que nunca casa obrigaria o combate a avaliar uma consulta
    /// por bloqueador candidato para chegar sempre ao mesmo `false`, e apagaria
    /// a diferença entre "ninguém pode" e "só quem casa pode" na hora de ler o
    /// IR de volta.
    CantBeBlocked,
    CantBeBlockedExceptBy(Filter),
    /// Reduz custo genérico de lançamento.
    CostReduction(Value, Filter),
    CostIncrease(Value, Filter),
    /// CR 615 — escudo contínuo: previne QUALQUER dano ao alvo (não é
    /// substituição CR 614; ver a nota de módulo em `engine/damage.rs` sobre
    /// por que as duas são efeitos diferentes).
    PreventAllDamage,
    /// Como `PreventAllDamage`, mas só dano de combate (CR 510.2) — "Prevent
    /// all combat damage that would be dealt to ~".
    PreventCombatDamage,
    /// Como `PreventAllDamage`, mas só dano que NÃO é de combate — "Prevent
    /// all noncombat damage that would be dealt to ~".
    PreventNoncombatDamage,
    /// CR 502-family — "~ doesn't untap during its controller's untap step."
    /// A leitura no passo de desvirar (`engine/turn.rs::untap_permanent`) e o
    /// `ModKind::DoesNotUntap` de `engine/layers.rs` já existiam e estavam
    /// testados; faltava só esta variante de autoria para o compilador ter
    /// o que emitir.
    DoesNotUntap,
}

/// Efeito de substituição (CR 614). Aplicado antes do evento acontecer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementAbility {
    pub event: ReplacementEvent,
    pub replacement: Effect,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplacementEvent {
    /// Entra no campo de batalha com marcadores.
    EntersWithCounters(CounterKind, Value),
    /// Entra virado.
    EntersTapped,
    /// Entra virado **a menos que** a condição valha no instante da entrada.
    ///
    /// Não é açúcar sobre `EntersTapped` com condição externa: a habilidade de
    /// substituição não tem campo de condição, e pôr um ali obrigaria toda
    /// substituição do jogo a carregá-lo. Aqui a condição pertence ao evento —
    /// é a pergunta que o ciclo das *check lands* faz ao campo de batalha
    /// enquanto o terreno entra, e só ele a faz.
    EntersTappedUnless(Condition),
    /// Entra virado **a menos que** o controlador aceite pagar um custo no
    /// instante da entrada (CR 614.12) — o ciclo das *shocklands*.
    ///
    /// Não é açúcar sobre `EntersTappedUnless`, e a diferença não é de estilo:
    /// aquela variante faz uma **pergunta** ao estado do jogo, respondida sem
    /// que ninguém decida nada e sem que nada mude — por isso
    /// `query::eval_condition` recebe `&Game` imutável, e tem de continuar
    /// recebendo. Esta é uma **oferta** ao controlador: alguém decide, e a
    /// decisão gasta recurso (a vida sai antes de o terreno entrar). Enfiar
    /// isso num `Condition` obrigaria toda avaliação de condição do motor a
    /// pedir `&mut Game` e a poder perguntar ao agente, o que tornaria
    /// impossível avaliar condição durante uma varredura de camadas.
    ///
    /// Também não é gatilho de entrada: gatilho vê o permanente **já** em jogo
    /// e desvirado, então a shockland entraria desvirada e só depois cobraria a
    /// vida — carta diferente da impressa, e visível para "sempre que um
    /// terreno entrar virado".
    EntersTappedUnlessPay(Cost),
    /// Dano que seria causado ao alvo é prevenido/redirecionado.
    DamageWouldBeDealt(Selector),
    /// Em vez de ir pro cemitério, vai para o exílio.
    WouldDieReplace(Selector),
    /// Compra extra por evento de compra.
    IfWouldDraw(PlayerRef),
    /// "As ~ enters, choose a creature type." (24/08/2026)
    ///
    /// Mesma família de `EntersTappedUnlessPay`, e pelo mesmo motivo: CR 614.12
    /// diz que a escolha é feita **enquanto** o permanente entra, antes de ele
    /// estar em jogo para qualquer efeito enxergar. Gatilho de entrada
    /// aconteceria DEPOIS — o permanente já estaria no campo sem tipo escolhido
    /// durante uma janela inteira de prioridade, e "criaturas do tipo escolhido"
    /// leria o vazio nessa janela.
    ///
    /// Sem parâmetro porque a variante já diz tudo o que a frase diz: o que é
    /// escolhido (um tipo de criatura), quando (na entrada) e por quem (o
    /// controlador). O resultado da escolha vai para `state::ObjectState::chosen`
    /// e é lido por `engine/layers.rs`.
    AsEntersChooseCreatureType,
    /// CR 702.153a — "Riot" significa "este permanente entra no campo de
    /// batalha com sua escolha de um marcador +1/+1 ou ímpeto." (24/08/2026)
    ///
    /// Mesma família de `AsEntersChooseCreatureType`: a escolha acontece
    /// ENQUANTO o permanente entra, então nenhum ramo (marcador ou ímpeto) pode
    /// nascer de um gatilho de entrada — o permanente já estaria em jogo e
    /// visível a outros efeitos antes de a escolha valer.
    ///
    /// As duas opções não pesam igual no evento: o marcador é campo do próprio
    /// evento de entrada (`EntersBattlefield::counters`, igual a
    /// `EntersWithCounters`), mas ímpeto não é — CR 614 só descreve "virar" e
    /// "marcadores" como parte do que uma entrada pode trazer. Por isso o ramo
    /// de ímpeto é efeito ACOMPANHANTE (`EntersBattlefield::extra`, a mesma
    /// porta que `WouldDieReplace` usa): roda depois que o permanente já está
    /// totalmente em jogo, concedendo a palavra-chave por
    /// `Duration::WhileSourcePresent` — que dura o tempo certo (enquanto ELE
    /// for este permanente) sem precisar de um campo novo em `ObjectState`.
    ///
    /// Sem parâmetro pelo mesmo motivo de `AsEntersChooseCreatureType`: a
    /// variante já diz tudo o que a palavra-chave diz.
    AsEntersChooseCounterOrHaste,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ability {
    Keyword(Keyword),
    Static(StaticAbility),
    Activated(ActivatedAbility),
    Triggered(TriggeredAbility),
    Mana(ManaAbility),
    Replacement(ReplacementAbility),
    AdditionalCost(AdditionalCostAbility),
}

impl Ability {
    pub fn text(&self) -> String {
        match self {
            Ability::Keyword(k) => k.label(),
            Ability::Static(a) => a.text.clone(),
            Ability::Activated(a) => a.text.clone(),
            Ability::Triggered(a) => a.text.clone(),
            Ability::Mana(a) => a.text.clone(),
            Ability::Replacement(a) => a.text.clone(),
            Ability::AdditionalCost(a) => a.text.clone(),
        }
    }
    pub fn as_keyword(&self) -> Option<&Keyword> {
        match self {
            Ability::Keyword(k) => Some(k),
            _ => None,
        }
    }
}

/// Filtros sobre uma lista de habilidades **solta**.
///
/// Existem separados dos métodos de `CardDef` porque nem todo objeto tem carta:
/// a ficha carrega as habilidades dela no `TokenSpec`, e sem estas funções cada
/// chamador teria que repetir o `match` — que é onde uma variante esquecida
/// vira habilidade silenciosamente invisível. `CardDef` delega aqui.
pub fn mana_abilities(abilities: &[Ability]) -> impl Iterator<Item = (usize, &ManaAbility)> {
    abilities.iter().enumerate().filter_map(|(i, a)| match a {
        Ability::Mana(m) => Some((i, m)),
        _ => None,
    })
}

pub fn activated_abilities(abilities: &[Ability]) -> impl Iterator<Item = (usize, &ActivatedAbility)> {
    abilities.iter().enumerate().filter_map(|(i, a)| match a {
        Ability::Activated(t) => Some((i, t)),
        _ => None,
    })
}

pub fn triggered_abilities(abilities: &[Ability]) -> impl Iterator<Item = (usize, &TriggeredAbility)> {
    abilities.iter().enumerate().filter_map(|(i, a)| match a {
        Ability::Triggered(t) => Some((i, t)),
        _ => None,
    })
}

pub fn static_abilities(abilities: &[Ability]) -> impl Iterator<Item = (usize, &StaticAbility)> {
    abilities.iter().enumerate().filter_map(|(i, a)| match a {
        Ability::Static(t) => Some((i, t)),
        _ => None,
    })
}

pub fn replacement_abilities(
    abilities: &[Ability],
) -> impl Iterator<Item = (usize, &ReplacementAbility)> {
    abilities.iter().enumerate().filter_map(|(i, a)| match a {
        Ability::Replacement(t) => Some((i, t)),
        _ => None,
    })
}

impl Condition {
    /// Default do serde para campos de condição omitidos.
    pub fn always() -> Condition {
        Condition::Always
    }
}

// ---------------------------------------------------------------------------
// Carta
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDef {
    pub id: CardDefId,
    pub name: String,
    pub mana_cost: ManaCost,
    pub type_line: TypeLine,
    /// Sobrescreve a cor derivada do custo (ex.: indicador de cor).
    #[serde(default)]
    pub color_override: Option<ColorSet>,
    #[serde(default)]
    pub power: Option<i32>,
    #[serde(default)]
    pub toughness: Option<i32>,
    #[serde(default)]
    pub loyalty: Option<i32>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    /// Efeito de instantâneo/feitiço ao resolver.
    #[serde(default)]
    pub spell_effect: Option<Effect>,
    #[serde(default)]
    pub spell_targets: Vec<TargetSpec>,
    pub oracle_text: String,
    #[serde(default)]
    pub flavor_text: Option<String>,
    pub rarity: Rarity,
    pub set_code: String,
    #[serde(default)]
    pub collector_number: String,
    #[serde(default)]
    pub artist: Option<String>,
    /// Chave da arte no object storage / CDN.
    #[serde(default)]
    pub art_key: Option<String>,
}

impl CardDef {
    pub fn colors(&self) -> ColorSet {
        self.color_override.unwrap_or_else(|| self.mana_cost.colors())
    }
    pub fn mana_value(&self) -> u32 {
        self.mana_cost.mana_value()
    }
    pub fn is_permanent(&self) -> bool {
        self.type_line.is_permanent()
    }
    pub fn keywords(&self) -> impl Iterator<Item = &Keyword> {
        self.abilities.iter().filter_map(|a| a.as_keyword())
    }
    pub fn has_keyword(&self, k: &Keyword) -> bool {
        self.keywords().any(|x| x == k)
    }
    pub fn triggered(&self) -> impl Iterator<Item = (usize, &TriggeredAbility)> {
        triggered_abilities(&self.abilities)
    }
    pub fn activated(&self) -> impl Iterator<Item = (usize, &ActivatedAbility)> {
        activated_abilities(&self.abilities)
    }
    pub fn mana_abilities(&self) -> impl Iterator<Item = (usize, &ManaAbility)> {
        mana_abilities(&self.abilities)
    }
    pub fn statics(&self) -> impl Iterator<Item = (usize, &StaticAbility)> {
        static_abilities(&self.abilities)
    }
    /// CR 601.2f — parte não-mana do custo total, vinda dos custos adicionais
    /// impressos. Várias cláusulas viram um `Composite`: todas são pagas, e a
    /// mágica só pode ser lançada se todas puderem ser pagas.
    pub fn additional_cost(&self) -> Option<Cost> {
        let mut parts: Vec<Cost> = self
            .abilities
            .iter()
            .filter_map(|a| match a {
                Ability::AdditionalCost(c) => Some(c.cost.clone()),
                _ => None,
            })
            .collect();
        match parts.len() {
            0 => None,
            1 => parts.pop(),
            _ => Some(Cost::Composite(parts)),
        }
    }
    pub fn replacements(&self) -> impl Iterator<Item = (usize, &ReplacementAbility)> {
        replacement_abilities(&self.abilities)
    }
}

// ---------------------------------------------------------------------------
// Faces
// ---------------------------------------------------------------------------

/// Como as faces de uma carta física se relacionam.
///
/// O que separa um layout do outro **não** é quantas faces existem: é quem é
/// lançável, e de onde. Duas cartas com duas faces cada podem jogar de modos
/// opostos — a de trás de uma `Transform` é inalcançável da mão, a de trás de
/// uma `ModalDfc` é uma das duas mágicas que a carta oferece. Por isso o motor
/// nunca decide nada olhando o layout direto: ele pergunta a
/// `CardDatabase::hand_faces`, e o layout é só como essa lista é montada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FaceLayout {
    /// Uma face só. `FaceSet::alternates` vazio.
    #[default]
    Normal,
    /// CR 709 — duas metades, cada uma com custo próprio, ambas lançáveis da
    /// mão. A face 0 é a carta inteira ("Fire // Ice") e **não** é lançável:
    /// o objeto que vai para a pilha é sempre uma das metades.
    Split,
    /// CR 715 — criatura com Aventura. A face 0 é a criatura e a face 1 é a
    /// aventura; as duas saem da mão. A aventura exila em vez de ir ao
    /// cemitério, e de lá a criatura ainda pode ser lançada (CR 715.3d).
    Adventure,
    /// CR 712.9 — carta de duas faces modal: as duas faces são jogáveis da mão
    /// e nunca coexistem. A de trás pode ser terreno, e aí é **jogada**, não
    /// lançada.
    ModalDfc,
    /// CR 712.4 — carta de duas faces que transforma: só a frente é jogável.
    /// A de trás só existe no campo de batalha, alcançada por transformação.
    Transform,
}

/// Faces alternativas de uma carta física, índices 1..n.
///
/// A face 0 nunca está aqui: ela é o próprio `CardDef` no catálogo. Isso é o
/// que faz uma carta de uma face só custar zero — nem entrada no mapa ela tem —
/// e o que faz toda leitura antiga (`db.get(id)`) continuar devolvendo a face
/// que a carta apresenta por padrão.
///
/// Cada face é um `CardDef` inteiro de propósito: uma face **tem**
/// características completas (nome, custo, linha de tipo, habilidades), e assim
/// todo o motor que já sabia ler `CardDef` lê uma face sem saber que é uma.
/// `alternates` das faces é sempre vazio — face de face não existe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceSet {
    pub layout: FaceLayout,
    pub alternates: Vec<CardDef>,
}

/// Catálogo carregado do banco. Indexado por `CardDefId`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CardDatabase {
    pub cards: Vec<CardDef>,
    /// Faces alternativas, só para as cartas que têm. Fora do vetor `cards`
    /// porque face não é carta: ela não entra em deck, não conta no catálogo e
    /// não pode ser achada por `by_name`.
    #[serde(default)]
    pub faces: BTreeMap<CardDefId, FaceSet>,
}

impl CardDatabase {
    /// Catálogo de cartas de uma face só — o caso de quase todo teste.
    pub fn new(cards: Vec<CardDef>) -> CardDatabase {
        CardDatabase { cards, faces: BTreeMap::new() }
    }
    pub fn get(&self, id: CardDefId) -> Option<&CardDef> {
        self.cards.get(id.0 as usize)
    }
    /// Registra as faces alternativas de uma carta já presente no catálogo.
    ///
    /// Chame **depois** de `reindex`: o mapa é chaveado pelo id da carta, e
    /// registrar antes prenderia as faces a um id que a renumeração vai mudar.
    pub fn set_faces(&mut self, id: CardDefId, layout: FaceLayout, mut alternates: Vec<CardDef>) {
        // O id de uma face é o da carta física. A face não tem identidade
        // própria — não entra em deck, não é achada por nome — e deixar um id
        // solto ali faria qualquer leitura de `def.id` apontar para outra carta.
        for face in alternates.iter_mut() {
            face.id = id;
        }
        self.faces.insert(id, FaceSet { layout, alternates });
    }
    pub fn face_set(&self, id: CardDefId) -> Option<&FaceSet> {
        self.faces.get(&id)
    }
    pub fn layout(&self, id: CardDefId) -> FaceLayout {
        self.face_set(id).map(|f| f.layout).unwrap_or_default()
    }
    /// Quantas faces a carta tem, contando a 0.
    pub fn face_count(&self, id: CardDefId) -> u8 {
        1 + self.face_set(id).map_or(0, |f| f.alternates.len().min(u8::MAX as usize - 1) as u8)
    }
    /// Definição da face pedida. Índice fora do alcance cai na face 0: um
    /// índice inválido é bug de quem chamou, e devolver `None` faria a carta
    /// sumir do jogo em silêncio — que é o modo de falhar que este projeto não
    /// aceita.
    pub fn face(&self, id: CardDefId, face: u8) -> Option<&CardDef> {
        if face == 0 {
            return self.get(id);
        }
        match self.face_set(id).and_then(|f| f.alternates.get(face as usize - 1)) {
            Some(def) => Some(def),
            None => self.get(id),
        }
    }
    /// Faces que o jogador pode pôr em jogo partindo da **mão**: lançando, ou
    /// jogando como terreno quando a face é terreno.
    ///
    /// É esta lista que a enumeração de ações percorre. O layout entra aqui e
    /// em mais lugar nenhum — quem pergunta "posso lançar isto?" pergunta pela
    /// face, não pelo nome do layout.
    pub fn hand_faces(&self, id: CardDefId) -> Vec<u8> {
        let Some(set) = self.face_set(id) else { return vec![0] };
        let last = set.alternates.len() as u8;
        match set.layout {
            // Face 0 é a carta inteira; só as metades vão para a pilha.
            FaceLayout::Split => (1..=last).collect(),
            // A de trás não sai da mão: só se chega nela transformando no campo.
            FaceLayout::Transform | FaceLayout::Normal => vec![0],
            FaceLayout::Adventure | FaceLayout::ModalDfc => (0..=last).collect(),
        }
    }
    /// Face que uma instrução de transformar alcança a partir da atual
    /// (CR 701.28). `None` quando a carta não transforma — e aí a instrução
    /// não faz nada, como manda CR 701.28c.
    pub fn transform_face(&self, id: CardDefId, current: u8) -> Option<u8> {
        let set = self.face_set(id)?;
        if set.layout != FaceLayout::Transform || set.alternates.is_empty() {
            return None;
        }
        // Só duas faces transformam entre si; a lista existe para o `Split`.
        Some(u8::from(current == 0))
    }
    /// CR 715.3 — a aventura exila ao resolver em vez de ir para o cemitério, e
    /// é de lá que a criatura é lançada depois.
    pub fn face_goes_on_adventure(&self, id: CardDefId, face: u8) -> bool {
        self.face_set(id)
            .is_some_and(|f| f.layout == FaceLayout::Adventure && face == 1)
    }
    /// CR 715.3d — faces lançáveis do **exílio** por uma carta que já foi para
    /// a aventura. É a criatura, e só ela.
    pub fn adventure_return_faces(&self, id: CardDefId) -> Vec<u8> {
        match self.layout(id) {
            FaceLayout::Adventure => vec![0],
            _ => Vec::new(),
        }
    }
    pub fn by_name(&self, name: &str) -> Option<&CardDef> {
        self.cards.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }
    pub fn id_by_name(&self, name: &str) -> Option<CardDefId> {
        self.by_name(name).map(|c| c.id)
    }
    pub fn len(&self) -> usize {
        self.cards.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
    /// Reindexa os ids para casar com a posição no vetor.
    ///
    /// O mapa de faces anda junto: ele é chaveado pelo id da carta física, e
    /// renumerar as cartas sem renumerar o mapa faria as faces de uma carta
    /// aparecerem em outra — erro que não dá exceção nenhuma, só uma partida
    /// jogando a carta errada.
    pub fn reindex(&mut self) {
        let mut moved: BTreeMap<CardDefId, CardDefId> = BTreeMap::new();
        for (i, c) in self.cards.iter_mut().enumerate() {
            let new_id = CardDefId(i as u32);
            if c.id != new_id {
                moved.insert(c.id, new_id);
            }
            c.id = new_id;
        }
        if moved.is_empty() || self.faces.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.faces);
        self.faces = old
            .into_iter()
            .map(|(key, mut set)| {
                let key = moved.get(&key).copied().unwrap_or(key);
                for face in set.alternates.iter_mut() {
                    face.id = key;
                }
                (key, set)
            })
            .collect();
    }
}

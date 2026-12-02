//! Ponto de registro único dos reconhecedores.
//!
//! Este arquivo existe para que adicionar uma capacidade nova ao compilador
//! custe **uma linha compartilhada**, e nada mais: a função vive no arquivo da
//! sua família, e aqui só entra o nome dela na tabela certa.
//!
//! # A ordem é comportamento, não estilo
//!
//! Cada tabela é tentada de cima para baixo e para no primeiro reconhecedor que
//! aceita. Duas consequências que não dá para ignorar:
//!
//! 1. Reconhecedor mais específico vem **antes** do mais genérico, senão o
//!    genérico rouba a frase e a compila errado.
//! 2. Quando nada reconhece, o motivo reportado é o do despachante — e o
//!    relatório de cobertura agrega por motivo. Mudar a ordem muda o relatório
//!    mesmo quando não muda uma carta jogável sequer.
//!
//! Por isso a tabela é uma lista literal e explícita, e não uma coleção montada
//! em tempo de execução: a ordem fica legível no diff.
//!
//! # Contrato dos reconhecedores
//!
//! Três respostas, e cada uma quer dizer uma coisa diferente:
//!
//! - `Ok(vec![])` / `Ok(None)` / `None` — "não é comigo", o despachante tenta o
//!   próximo.
//! - `Ok(vec![a, b])` / `Ok(Some(x))` / `Some(x)` — reconhecido e traduzido com
//!   fidelidade.
//! - `Err(Unsupported)` — "é comigo, mas o IR não expressa isto". Para a busca
//!   ali mesmo e a carta fica não jogável, que é o comportamento correto:
//!   compilar metade da frase seria imprimir outra carta.
//!
//! Nunca devolva habilidade de uma frase entendida pela metade.
//!
//! # Um parágrafo pode render VÁRIAS habilidades (21/08/2026)
//!
//! `AbilityRule` e `StaticRule` devolvem `Vec<Ability>`, não `Option<Ability>`.
//! O texto impresso não promete uma habilidade por parágrafo — "Flying. As long
//! as you control a Forest, ~ gets +1/+1" são duas, e o motor já as aplica
//! separadamente (camada 6 e camada 7c em `engine/layers.rs`). Enquanto a
//! assinatura era `Option`, a regra devolvia UMA, o IR ficava parcial e a carta
//! inteira era reprovada.
//!
//! O `Vec` vazio é o "não é comigo" — não existe regra que reconheça um
//! parágrafo de propósito e não produza habilidade nenhuma. Parágrafo assim
//! (`devoid`) é tratado por `sem_efeito_residual` antes do despachante.

use mtg_core::card::{Ability, TriggerCondition};
use mtg_core::ir::{Cost, Effect, Filter, Keyword, PlayerRef};

use crate::parse::Parsed;

use super::targets::Targets;
use super::{
    activated, cost, counters, effect, effect_object, effect_player, keyword, replacement, search,
    selector, static_ability, transform, trigger,
};

// ---------------------------------------------------------------------------
// Assinaturas
// ---------------------------------------------------------------------------

/// Parágrafo (ou segmento de parágrafo) de permanente: devolve **todas** as
/// habilidades que a regra extraiu dele. `Vec` vazio quer dizer "não é comigo".
pub(super) type AbilityRule = fn(lower: &str, original: &str) -> Parsed<Vec<Ability>>;

/// Prefixo de gatilho: devolve a condição, o que sobra da frase e se o gatilho
/// funciona com a carta no cemitério.
pub(super) type TriggerRule = fn(lower: &str) -> Option<(TriggerCondition, &str, bool)>;

/// As habilidades estáticas que a regra extraiu, já com a garantia de que o
/// parágrafo não é gatilho. `Vec` vazio quer dizer "não é comigo".
pub(super) type StaticRule = fn(lower: &str, original: &str) -> Parsed<Vec<Ability>>;

/// Um efeito de substituição de "entra em jogo". Continua devolvendo no máximo
/// uma: substituição descreve UM evento de entrada, e duas no mesmo parágrafo
/// se aplicariam à mesma entrada e se contradiriam (CR 616.1).
pub(super) type ReplacementRule = fn(lower: &str, original: &str) -> Option<Ability>;

/// Uma parcela de custo de ativação, já separada pelas vírgulas.
pub(super) type CostRule = fn(part: &str) -> Option<Parsed<Cost>>;

/// Uma palavra-chave isolada, simples ou com parâmetro.
pub(super) type KeywordRule = fn(word: &str) -> Option<Keyword>;

/// Uma frase de efeito completa.
pub(super) type SentenceRule = fn(s: &str, t: &mut Targets) -> Parsed<Option<Effect>>;

/// Frase cujo sujeito já foi resolvido como jogador; `rest` é o que vem depois
/// do sujeito.
pub(super) type PlayerRule =
    fn(player: PlayerRef, rest: &str, t: &mut Targets) -> Parsed<Option<Effect>>;

/// Qualificador de sintagma nominal, o que vem depois de " with ".
pub(super) type QualifierRule = fn(tail: &str) -> Option<Parsed<Filter>>;

// ---------------------------------------------------------------------------
// Tabelas
// ---------------------------------------------------------------------------

/// Parágrafo de permanente. Mana antes de ativada porque toda habilidade de
/// mana é uma ativada com forma especial; invertido, "{T}: Add {G}" viraria
/// habilidade ativada comum e o motor pediria a pilha para produzir mana.
pub(super) const ABILITY_RULES: &[AbilityRule] = &[
    activated::parse_mana_ability,
    trigger::parse_triggered,
    activated::parse_activated,
    static_ability::parse_static,
    replacement::parse_replacement,
];

/// Gatilhos. Os que falam de `~` vêm primeiro porque são os mais específicos;
/// as formas genéricas com sujeito livre ("whenever another creature dies")
/// fecham a lista.
pub(super) const TRIGGER_RULES: &[TriggerRule] = &[
    trigger::self_enters_battlefield,
    trigger::self_dies,
    trigger::self_leaves_battlefield,
    trigger::self_attacks,
    trigger::self_blocks,
    trigger::self_becomes_blocked,
    trigger::self_deals_combat_damage_to_player,
    trigger::self_becomes_tapped,
    trigger::beginning_of_upkeep,
    trigger::beginning_of_your_end_step,
    trigger::beginning_of_your_combat,
    trigger::beginning_of_each_end_step,
    trigger::beginning_of_your_draw_step,
    trigger::beginning_of_your_precombat_main,
    trigger::whenever_you_cast,
    trigger::whenever_enters,
    trigger::whenever_dies,
    trigger::self_or_equipped_event,
    trigger::self_compound,
    trigger::beginning_of_step,
    trigger::player_event,
    trigger::casts_spell,
    trigger::counters_put_on,
    // Mesmo motivo de `counters_put_on`: sujeito no plural antes do verbo
    // flexionado no plural ("deal", não "deals"), então não cabe em
    // `EVENT_TAILS` e precisa vir antes de `subject_permanent_event`.
    // (28/08/2026)
    trigger::one_or_more_creatures_deal_combat_damage,
    // Mais específica que `subject_permanent_event`: a cauda "is put into
    // your graveyard from the battlefield" nunca casa com o "a graveyard"
    // (sem dono) que `EVENT_TAILS` já cobre, então a ordem entre as duas não
    // muda carta nenhuma — só documentada aqui pela leitura (28/08/2026).
    trigger::dies_into_your_graveyard,
    trigger::subject_permanent_event,
];

/// Habilidades estáticas. `" get "` antes de `" gets "` só para manter a ordem
/// histórica do relatório; as duas formas nunca casam com a mesma frase.
pub(super) const STATIC_RULES: &[StaticRule] = &[
    static_ability::plural_pt_bonus,
    static_ability::singular_pt_bonus,
    static_ability::pt_bonus_per_selector,
    static_ability::set_pt,
    static_ability::grant_keywords,
    static_ability::grant_ability_citation,
    static_ability::cant_block,
    static_ability::cant_attack,
    static_ability::cant_be_blocked,
    static_ability::group_cant_be_blocked,
    static_ability::does_not_untap,
    static_ability::prevent_damage,
    static_ability::spell_cost_modifier,
];

/// Substituições de entrada em jogo.
pub(super) const REPLACEMENT_RULES: &[ReplacementRule] = &[
    replacement::enters_tapped_unless,
    replacement::enters_tapped_unless_pay,
    replacement::enters_tapped,
    replacement::enters_with_counters,
    // "a number of ... counters ... equal to <quantidade>" (28/08/2026): vem
    // DEPOIS de `enters_with_counters` porque as duas nunca casam a mesma
    // frase — aquela para em "counters on it" e devolve `None` assim que sobra
    // "equal to ..." depois do "it" — mas a ordem entre as duas continua sem
    // efeito sobre carta nenhuma, só documentada aqui pela leitura.
    replacement::enters_with_amount_counters,
];

/// Parcelas de custo. `{Q}` vem antes de mana porque também começa com `{` e
/// precisa reprovar em vez de virar símbolo desconhecido.
///
/// `counters::remove_counters_cost_rule` vem DEPOIS de
/// `remove_plus_one_counter`: o caso de +1/+1 casa nas duas e devolve o mesmo
/// `Cost`, então a ordem não muda carta nenhuma — só preserva qual das duas o
/// relatório credita quando o +1/+1 é o caso.
pub(super) const COST_RULES: &[CostRule] = &[
    cost::tap,
    cost::untap_symbol,
    cost::mana,
    cost::sacrifice_self,
    cost::sacrifice_filtered,
    cost::tap_other,
    cost::discard_a_card,
    cost::discard_filtered,
    cost::exile_from_graveyard,
    cost::pay_life,
    cost::remove_plus_one_counter,
    counters::remove_counters_cost_rule,
];

/// Palavras-chave. A tabela fechada vem antes das paramétricas porque é a
/// única forma exata; as paramétricas casam por prefixo.
pub(super) const KEYWORD_RULES: &[KeywordRule] = &[
    keyword::simple,
    keyword::protection,
    keyword::cost_parametric,
    keyword::enchant,
    keyword::annihilator,
    keyword::afflict,
    keyword::toxic,
    keyword::bushido,
    keyword::rampage,
    keyword::modular,
    keyword::landwalk,
];

/// Frases de efeito. `unless` abre a lista porque a exceção de CR 118.5 pende
/// do período inteiro: vindo depois, "sacrifice ~ unless you pay {2}" chegaria
/// inteira ao reconhecedor de sacrifício e "~ unless you pay {2}" viraria
/// posição de sintagma. Pelo mesmo motivo `you may` e `, then` vêm logo em
/// seguida — envolvem a frase e recompilam o resto por dentro; dano antes dos
/// despachantes de jogador e objeto porque "~ deals N damage to target player"
/// tem sujeito objeto e vítima jogador ao mesmo tempo.
pub(super) const SENTENCE_RULES: &[SentenceRule] = &[
    effect::unless_pays,
    effect::optional,
    effect::then_sequence,
    // "and" liga duas orações completas (verbo próprio nos dois lados) do
    // mesmo jeito que ", then" liga em `then_sequence`, logo acima — mesma
    // posição na tabela, pelo mesmo motivo. Vem ANTES de `damage` porque
    // "~ deals 2 damage to target creature and you gain 2 life" (Douse in
    // Gloom) já é duas orações nesta leitura; `damage`/`compound_victim`
    // continuam cobrindo as formas que `and_sequence` sozinho não fecha (vítima
    // composta sem verbo próprio do segundo lado, dano com vítima elidindo o
    // verbo). Ver o comentário de `effect::and_sequence` para as duas leituras
    // de " and " que ele deliberadamente NÃO separa. (28/08/2026)
    effect::and_sequence,
    effect::damage,
    // "if <condição>, <efeito>" (CR 608.2b): prefixo próprio ("if "), nunca
    // colide com nenhuma regra acima ou abaixo — entra aqui, depois de
    // `damage`, só para ficar perto da família de "then" que ela compartilha
    // (ver o comentário de `effect::if_then`). (29/08/2026)
    effect::if_then,
    // "sacrifice it" / "sacrifice it unless ...": pronome de objeto na
    // posição de sacrifício. Tem de vir ANTES de `parse_player_sentence` —
    // aquela função trata tudo depois de "sacrifice " como FILTRO de escolha
    // (a família comum, "sacrifice a creature") e propaga `Err` de
    // `parse_filter_phrase("it")?` assim que o sintagma é um pronome,
    // abortando a habilidade inteira antes de qualquer reconhecedor de
    // objeto ter a chance. `effect_object::sacrifice_object` só desvia
    // pronome ("it"/"him"/"her"/"he"/"she") e devolve `Ok(None)` para
    // qualquer substantivo, então a ordem não tira carta nenhuma da família
    // comum — só dá ao pronome uma saída que ele não tinha. (29/08/2026)
    effect_object::sacrifice_object,
    effect_player::parse_player_sentence,
    effect_object::parse_object_sentence,
];

/// Efeitos cujo sujeito é jogador, já resolvido pelo despachante.
pub(super) const PLAYER_RULES: &[PlayerRule] = &[
    effect_player::draw,
    effect_player::gain_life,
    effect_player::lose_life,
    effect_player::discard,
    effect_player::mill,
    effect_player::scry,
    effect_player::surveil,
    effect_player::sacrifice,
    effect_player::shuffle_library,
    effect_player::extra_turn,
    effect_player::win_game,
    effect_player::lose_game,
    effect_player::add_mana,
    // "reveals their hand" e "choose ... from it" não compartilham prefixo com
    // nenhuma regra desta tabela — a ordem entre as duas e o resto não muda
    // carta nenhuma; ficam juntas aqui só porque formam a mesma família
    // (Duress e o resto do bloco "reveals their hand" do relatório de
    // cobertura, 28/08/2026).
    effect_player::reveal_hand,
    effect_player::choose_from_revealed_hand,
    // "reveal the top N cards of your library" / "put all X revealed this way
    // into your hand and the rest into Y" (28/08/2026): duas frases da MESMA
    // família, cada uma reconhecida sozinha e ligadas em tempo de resolução
    // via `ctx.remembered` — não compartilham prefixo nem com o bloco acima
    // nem entre si, então a ordem das duas aqui não muda carta nenhuma.
    effect_player::reveal_top_of_library,
    effect_player::sort_revealed,
    // "look at the top N cards of X library", sem cláusula depois (29/08/2026):
    // família irmã de "reveal the top" acima, mesmo `Effect`, ver o comentário
    // de `look_at_top_of_library`. Não compartilha prefixo com nenhuma regra
    // desta tabela ("look "/"looks " é exclusivo dela), então a posição aqui
    // não muda carta nenhuma — fica perto da família que emite o mesmo efeito.
    effect_player::look_at_top_of_library,
    // "reveal cards from the top of your library until you reveal a <filtro>
    // card" / "put that card into X and the rest Y" (29/08/2026): MESMA
    // família de "reveal the top" acima, só que a contagem revelada é uma
    // condição de parada, não um número — ver o comentário de
    // `Effect::RevealUntil` (ir.rs) para o porquê de ter consumidor próprio
    // (`put_last_revealed`) em vez de reaproveitar `sort_revealed`.
    effect_player::reveal_until,
    effect_player::put_last_revealed,
    search::search_library,
    // "gain control of" casa pelo mesmo verbo "gain " de `gain_life`, mas o
    // teste `ganhar_controle_nao_e_ganhar_vida` (tests.rs) já cobre a ordem:
    // `gain_life` devolve `None` para "gain control of ..." porque a
    // quantidade de vida não reconhece "control", então chegar aqui depois
    // dele é seguro.
    effect_object::gain_control,
];

/// Efeitos cujo objeto é permanente ou mágica.
pub(super) const OBJECT_RULES: &[SentenceRule] = &[
    effect_object::attach,
    effect_object::destroy,
    effect_object::exile,
    // "tap or untap" casa o prefixo "tap " de `tap` primeiro sobrando "or
    // untap ..." como objeto — por isso o modo composto vem ANTES dos dois
    // verbos simples.
    effect_object::tap_or_untap,
    effect_object::tap,
    effect_object::untap,
    effect_object::return_from_graveyard,
    effect_object::return_to_hand,
    // "return that card to the battlefield under your control" sem cláusula
    // de cemitério: o sujeito já é o objeto do próprio gatilho de morte, não
    // um sintagma "from a/your graveyard" que `return_from_graveyard` (acima)
    // já teria consumido. As duas nunca casam a mesma frase, então a ordem
    // entre elas não muda carta nenhuma — só documentada aqui pela leitura.
    effect_object::return_dies_to_battlefield,
    effect_object::counter_spell,
    effect_object::copy_spell,
    effect_object::fight,
    // "create a token that's a copy of X[, except Y]" (CR 707.2): tem de vir
    // ANTES de `create_token`, não depois. `create_token` acha o corpo da
    // ficha cortando no primeiro " token" (com espaço) que aparecer na
    // frase — e "except the token isn't legendary"/"the token isn't
    // legendary" (grafia real de Living Laser) tem um SEGUNDO "token" depois
    // da vírgula. Com `create_token` primeiro, esse segundo "token" vira o
    // corte, o pedaço "isn't legendary" sobra como se fosse lista de
    // palavra-chave e a carta reprova com o motivo errado ("ficha 'isn't
    // legendary'") antes de `create_token_copy` sequer ver a frase — medido
    // batendo o gate deste arquivo, 30/08/2026. Testado primeiro, o prefixo
    // mais específico ganha a frase antes que o mais genérico possa se
    // confundir com ela.
    effect_object::create_token_copy,
    effect_object::create_token,
    effect_object::investigate,
    // "put its counters on X" antes de `counter_placement`: aquela função
    // também começa em "put " e trata "its" como se fosse "N tipo" — ver a
    // nota em `put_its_counters_on` (compile/counters.rs) para o motivo.
    counters::put_its_counters_on,
    effect_object::counter_placement,
    // O bônus somado a palavra-chave é mais específico que `pump` sozinho:
    // as duas casam o mesmo "... gets ...", e `pump` devolve `Ok(None)`
    // cedo demais para a forma composta se tentado primeiro.
    effect_object::pump_and_keyword,
    // Bônus escalado por "for each X" ANTES de `pump`: as duas casam o mesmo
    // "... gets ...", e `pump` devolve `Ok(None)` cedo demais para a cláusula
    // "for each" se tentado primeiro (a mesma ordem de `pump_and_keyword`
    // acima, pelo mesmo motivo).
    effect_object::pump_scaling,
    effect_object::pump,
    effect_object::cant_be_blocked,
    effect_object::cant_attack_or_block,
    // "remove all counters" (sem tipo) antes da forma nomeada por causa do
    // prefixo compartilhado "remove all ..." — ver a nota em
    // `remove_all_counters` (compile/counters.rs) para o motivo.
    counters::remove_all_counters,
    counters::remove_counters,
    // "each kind of counter" antes da forma nomeada por causa do prefixo
    // compartilhado "double the number of " — ver a nota em
    // `double_all_counters` (compile/counters.rs) para o motivo.
    counters::double_all_counters,
    counters::double_counters,
    effect_object::put_from_graveyard,
    effect_object::put_on_library,
    effect_object::regenerate,
    effect_object::freeze,
    transform::transform_self,
];

/// Qualificadores de sintagma nominal, o que vem depois de " with ".
pub(super) const QUALIFIER_RULES: &[QualifierRule] = &[
    selector::qualifier_keyword,
    selector::qualifier_power_or_toughness,
    selector::qualifier_mana_value,
    selector::qualifier_counter,
];

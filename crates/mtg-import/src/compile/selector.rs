//! Família **alvo / seletor / filtro**: quem o efeito acerta.
//!
//! Três posições sintáticas diferentes, e a diferença importa:
//!
//! - [`parse_object_phrase`] — objeto de um efeito. É a única que empurra alvo
//!   no [`Targets`], porque só aqui aparece a palavra "target".
//! - [`parse_selector_phrase`] — sujeito de estática ou de gatilho. Nunca tem
//!   alvo: "creatures you control get +1/+1" não escolhe nada.
//! - [`parse_player_phrase`] — sintagma de jogador.
//!
//! Vocabulário novo entra nos léxicos [`adjective_filter`] e [`noun_filter`],
//! um `match` cada — aqui a "linha nova" é literalmente um braço do `match`, e
//! como o arquivo é só desta família ninguém se atropela. Qualificador novo
//! (o que vem depois de " with ") é reconhecedor de verdade e entra em
//! `QUALIFIER_RULES`.

use std::cell::RefCell;

use mtg_core::ir::{Filter, ObjRef, PlayerRef, Selector, ZoneScope};
use mtg_core::types::{CardType, CounterKind, Supertype};

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::keyword::parse_keyword;
use super::registry;
use super::targets::Targets;
use super::text::{capitalize, color_by_name, trim_for_reason};

/// Um sintagma já resolvido: o filtro e, quando dito, de quem é o permanente.
#[derive(Debug, Clone)]
pub(super) struct FilterPhrase {
    pub(super) filter: Filter,
    pub(super) owner: Option<PlayerRef>,
}

/// "target creature you control" e afins, na posição de objeto de um efeito.
pub(super) fn parse_object_phrase(phrase: &str, t: &mut Targets) -> Parsed<ObjRef> {
    let phrase = phrase.trim();
    if phrase == "~" || phrase == "itself" {
        // Sem alvo nenhum para empurrar, a fonte citada como objeto só fica
        // rastreável para o "it" de uma frase seguinte se alguém a anotar —
        // "Put a +1/+1 counter on this creature. It gains menace." não tem
        // outro jeito de ligar as duas frases. (28/08/2026)
        t.note_self_object();
        return Ok(ObjRef::SelfObject);
    }
    // "target player's graveyard", "each opponent's graveyard": o objeto não é
    // um permanente que `parse_filter_phrase` saiba descrever — é a ZONA
    // inteira de um jogador. Vem antes da anáfora e do resto da função de
    // propósito: nenhum dos dois vocabulários fala de zona, e tentar encaixar
    // "graveyard" em `noun_filter` misturaria "creature in your graveyard"
    // (tipo de carta, família de outro arquivo) com "your graveyard" (a zona
    // toda), que são conceitos diferentes.
    if let Some(zone) = parse_zone_object_phrase(phrase, t) {
        return zone;
    }
    if let Some(top) = parse_top_of_library_phrase(phrase, t) {
        return top;
    }
    if let Some(antecedent) = resolve_anaphora(phrase, t) {
        return Ok(antecedent);
    }
    // "tap enchanted creature": na posição de objeto o que a aura encanta é um
    // objeto só, e o IR tem referência direta para ele. Exigir que o
    // substantivo seja sintagma conhecido é o que impede "enchanted creature's
    // controller" de virar a própria criatura.
    for prefix in ["enchanted ", "equipped "] {
        if let Some(rest) = phrase.strip_prefix(prefix) {
            if rest != "player" && parse_noun_group(rest).is_ok() {
                return Ok(ObjRef::Attached);
            }
        }
    }
    // "target player or planeswalker": nem jogador nem permanente sozinho
    // descreve a vítima. É a forma de "any target" sem criatura (CR 115.4), e
    // por isso o alvo é `ObjectOrPlayer`, não `Object`.
    if let Some(who) = match phrase {
        "target player or planeswalker" => Some(PlayerRef::Each),
        "target opponent or planeswalker" => Some(PlayerRef::Opponents),
        _ => None,
    } {
        return t.planeswalker_or_player(who, phrase);
    }
    // "another target creature": o adjetivo vem antes de "target", mas quem ele
    // qualifica é o alvo. Sem tratá-lo aqui a frase inteira cai como não
    // reconhecida, porque o sintagma não começa com "target ".
    let (exclude_self, core) = match phrase.strip_prefix("another ") {
        Some(rest) => (true, rest),
        None => (false, phrase),
    };
    if let Some(rest) = core.strip_prefix("target ") {
        // "target spell", "target instant or sorcery spell": a mágica ainda
        // está na pilha, não no campo de batalha — o alvo certo é
        // `TargetKind::SpellOnStack` (`Targets::spell`), não um seletor de
        // permanente. "another target spell" não é grafia do oráculo (a
        // exclusão de "outro" some com o alvo, não com a mágica), por isso a
        // tentativa fica atrás de `exclude_self`. (28/08/2026)
        if !exclude_self {
            if let Some(filter) = spell_object_filter(rest) {
                return t.spell(filter?, phrase);
            }
        }
        let parsed = parse_filter_phrase(rest)?;
        let filter = if exclude_self {
            Filter::And(vec![Filter::IsOther, parsed.filter])
        } else {
            parsed.filter
        };
        let mut selector = Selector::battlefield(filter);
        selector.owner_scope = parsed.owner;
        selector.max = Some(1);
        return t.object(selector, phrase);
    }
    for prefix in ["each ", "all "] {
        if let Some(rest) = phrase.strip_prefix(prefix) {
            // "all creatures target player controls", "each creature target
            // opponent controls": o dono aqui não é fixo como em `strip_owner`
            // — é um jogador que ESTA habilidade ainda escolhe (CR 115.1,
            // "target player" é alvo legal por si). Por isso empurra um alvo
            // de JOGADOR de verdade, e não um `PlayerRef` constante; o mesmo
            // acordo que `parse_zone_object_phrase` já usa para "target
            // player's graveyard", só que aqui o resultado é um seletor de
            // campo de batalha, não de cemitério.
            if let Some((core, who)) = strip_targeted_owner(rest) {
                let parsed = parse_filter_phrase(core)?;
                let target_player = t.player(who, phrase)?;
                let mut selector = Selector::battlefield(parsed.filter);
                selector.owner_scope = Some(target_player);
                t.note_all(selector.clone(), phrase);
                return Ok(ObjRef::All(selector));
            }
            let parsed = parse_filter_phrase(rest)?;
            let mut selector = Selector::battlefield(parsed.filter);
            selector.owner_scope = parsed.owner;
            t.note_all(selector.clone(), phrase);
            return Ok(ObjRef::All(selector));
        }
    }
    // Sintagma no plural sem "target" é conjunto: "creatures you control gain
    // flying" fala de todas elas.
    if phrase.ends_with('s') || phrase.contains("s you control") {
        if let Ok(parsed) = parse_filter_phrase(phrase) {
            let mut selector = Selector::battlefield(parsed.filter);
            selector.owner_scope = parsed.owner;
            t.note_all(selector.clone(), phrase);
            return Ok(ObjRef::All(selector));
        }
    }
    Err(Unsupported::new(format!("objeto '{}'", trim_for_reason(phrase))))
}

/// Filtro de "target spell", "target instant or sorcery spell", "target spell
/// with mana value 4 or less" — o mesmo léxico que
/// `effect_object::spell_filter` já usa para contramágica e cópia, replicado
/// aqui porque aquele é privado ao arquivo dele e as duas famílias não podem
/// compartilhar uma função sem mexer em `effect_object.rs`, fora desta rodada.
///
/// `None` quer dizer "não é sintagma de mágica" — o chamador segue para o
/// caminho de permanente. `Some(Err(_))` é sintagma de mágica reconhecido cujo
/// qualificador o IR não expressa (ex.: "target spell that targets you"); como
/// nenhuma frase de permanente usa a palavra "spell", um `Err` aqui nunca rouba
/// carta que o caminho de baixo compilaria.
///
/// Dono não entra: "target spell an opponent controls" escreve o dono DEPOIS
/// do substantivo "spell", e `Filter` não tem sufixo — só o `Selector` de
/// permanente tem `owner_scope`, e `TargetKind::SpellOnStack` não carrega um.
/// Mesma exclusão de `effect_object::spell_filter` (`parsed.owner.is_none()`).
fn spell_object_filter(rest: &str) -> Option<Parsed<Filter>> {
    let (head, qualifier) = match rest.split_once(" with ") {
        Some((h, q)) => (h.trim(), Some(q.trim())),
        None => (rest.trim(), None),
    };
    let base = if head == "spell" {
        Filter::Any
    } else {
        // "noncreature spell", "blue spell": o sintagma é só adjetivo, e
        // `parse_filter_phrase` exige substantivo. "card" é o substantivo
        // neutro do léxico — repõe a cabeça que "spell" ocupava sem estreitar
        // o conjunto.
        let noun = head.strip_suffix(" spell")?;
        let parsed = parse_filter_phrase(noun)
            .or_else(|_| parse_filter_phrase(&format!("{noun} card")))
            .ok()?;
        if parsed.owner.is_some() {
            return None;
        }
        parsed.filter
    };
    Some(match qualifier {
        Some(q) => parse_with_qualifier(q).map(|qf| Filter::And(vec![base, qf])),
        None => Ok(base),
    })
}

/// "target player's graveyard", "each opponent's graveyard", "all
/// graveyards": o efeito age sobre a zona INTEIRA de um ou mais jogadores, não
/// sobre um permanente escolhido dentro dela.
///
/// `None` quer dizer "não é este idioma" — o chamador segue para o resto de
/// `parse_object_phrase`. As formas com "target " empurram um alvo de
/// JOGADOR (CR 115.1: "target player" é alvo legal por si), e é o índice
/// desse alvo que vira `owner_scope`; as com "each " não têm alvo nenhum,
/// porque "each opponent" já nomeia o conjunto sem escolha.
fn parse_zone_object_phrase(phrase: &str, t: &mut Targets) -> Option<Parsed<ObjRef>> {
    if phrase == "all graveyards" {
        return Some(Ok(ObjRef::All(graveyard_selector(None))));
    }
    if let Some(rest) = phrase.strip_prefix("target ") {
        let pool = match rest {
            "player's graveyard" => PlayerRef::Each,
            "opponent's graveyard" => PlayerRef::Opponents,
            _ => return None,
        };
        return Some(
            t.player(pool, phrase).map(|who| ObjRef::All(graveyard_selector(Some(who)))),
        );
    }
    let who = match phrase {
        "each opponent's graveyard" => PlayerRef::Opponents,
        "each player's graveyard" => PlayerRef::Each,
        _ => return None,
    };
    Some(Ok(ObjRef::All(graveyard_selector(Some(who)))))
}

/// Seletor que varre o cemitério inteiro do(s) jogador(es) de `owner_scope`.
/// `None` cobre todos — é o que "all graveyards" pede (CR 400.2: cada
/// jogador tem o seu, e a carta fala dos de todo mundo juntos).
fn graveyard_selector(owner_scope: Option<PlayerRef>) -> Selector {
    Selector { zone: ZoneScope::Graveyard, filter: Filter::Any, owner_scope, max: None }
}

/// "the top card of your library", "the top card of target player's
/// library", "the top card of each opponent's library" — aponta para
/// `ObjRef::TopOfLibrary`, e não para a zona inteira como
/// [`parse_zone_object_phrase`] acima: esta família sempre fala de UMA
/// carta (a do topo), nunca da biblioteca toda.
///
/// "your"/"you" só pode significar o controlador desta habilidade — convenção
/// fixa do oráculo, que não depende de sujeito nenhum resolvido antes (ao
/// contrário de "your"/"their" na família de jogador em `effect_player.rs`,
/// que ecoam o sujeito da FRASE). Por isso a forma nua não precisa de
/// contexto extra e não aparece "the top card of their library" aqui: nenhuma
/// carta do catálogo escreve esta frase como objeto de um verbo imperativo
/// (`effect_object::exile`, o único chamador desta função) sem que o sujeito
/// já seja "você" (29/08/2026, `unsupported_reason` do banco).
///
/// As formas por extenso ("target player's", "each opponent's", "that
/// player's"...) delegam para [`parse_player_phrase`] — o MESMO reconhecedor
/// que já resolve "target player"/"each opponent"/"that player" em posição
/// de sujeito, aqui só na posição de dono de zona; é ele quem empurra o alvo
/// em `t` quando a posse é "target player's"/"target opponent's", e quem
/// resolve "that player's" contra o antecedente de um "a player" anterior
/// (CR 601.2c, via `t.last_player()`) ou contra `PlayerRef::TriggerPlayer`
/// dentro do corpo de um gatilho.
///
/// Vem ANTES da anáfora, no mesmo lugar que `parse_zone_object_phrase`: nem
/// "library" nem o sintagma de posse são vocabulário de `parse_filter_phrase`
/// (que só descreve permanente), e misturar os dois faria "top card" cair no
/// motivo genérico errado.
///
/// De propósito NÃO aceita o sufixo " face down" ("exile the top card of
/// your library face down", Moonring Mirror, Bomat Courier — texto real,
/// 29/08/2026): virar carta face para baixo muda a característica dela para
/// 2/2 incolor sem nome (CR 707), e o motor não tem efeito que produza esse
/// estado (`ObjectState::face_down` existe em `mtg-core/src/state.rs:99` mas
/// nada nunca o liga em `true` — nenhum `Effect::Manifest`/`Effect::Cloak`
/// existe em `ir.rs`). Aceitar a frase e ignorar o "face down" mostraria a
/// carta virada para cima, que é OUTRO jogo — melhor a carta continuar
/// reprovando com o motivo de sempre.
fn parse_top_of_library_phrase(phrase: &str, t: &mut Targets) -> Option<Parsed<ObjRef>> {
    let head = phrase.strip_prefix("the top card of ")?;
    if head == "your library" {
        return Some(Ok(ObjRef::TopOfLibrary(PlayerRef::You)));
    }
    let possessor = head.strip_suffix("'s library")?;
    match parse_player_phrase(possessor, t) {
        Ok(Some(who)) => Some(Ok(ObjRef::TopOfLibrary(who))),
        Ok(None) => None,
        Err(e) => Some(Err(e)),
    }
}

thread_local! {
    /// Antecedente que o **gatilho** oferece ao pronome do corpo: o objeto do
    /// evento ("whenever a creature you control dies, exile **it**").
    ///
    /// O valor é a descrição do objeto, no mesmo formato da descrição de alvo
    /// — é ela que decide se "that creature" retoma ou não.
    ///
    /// Escopo dinâmico porque a anáfora é resolvida aqui, no fundo do
    /// reconhecimento de sintagma, e o caminho do gatilho até aqui atravessa
    /// `effect`, `effect_object` e `amount`, que são de outra família. O lugar
    /// natural deste campo é o [`Targets`], que já viaja por esse caminho;
    /// enquanto ele não o carrega, esta célula evita mexer em quatro arquivos
    /// para uma capacidade só. (21/08/2026)
    static TRIGGER_ANTECEDENT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Enquanto viver, um antecedente de gatilho está ligado. O anterior volta no
/// `Drop`, inclusive quando o corpo do gatilho reprova no meio.
pub(super) struct TriggerAntecedent(Option<String>);

impl Drop for TriggerAntecedent {
    fn drop(&mut self) {
        TRIGGER_ANTECEDENT.with(|cell| *cell.borrow_mut() = self.0.take());
    }
}

/// Liga o antecedente do gatilho para o corpo que vem a seguir.
pub(super) fn push_trigger_antecedent(description: String) -> TriggerAntecedent {
    TriggerAntecedent(TRIGGER_ANTECEDENT.with(|cell| cell.borrow_mut().replace(description)))
}

thread_local! {
    /// A quem "they"/"their"/"that player" apontam quando usados como DONO de
    /// um conjunto — "the number of cards in **their** hand", "untapped lands
    /// **they** control", "untapped land **that player** controls" — CR 601.2c
    /// aplicado ao DONO em vez de ao objeto (essa outra metade já é
    /// [`TRIGGER_ANTECEDENT`]/`resolve_anaphora`, acima).
    ///
    /// Só guarda um [`PlayerRef`] que resolve a EXATAMENTE UM jogador em
    /// qualquer mesa — `You`, `Target`, `ControllerOf`, `OwnerOf`,
    /// `ActivePlayer`, `TriggerPlayer` — nunca `Each`/`Opponents`. O motivo é
    /// do motor, não da gramática: `engine/resolve.rs` (`LoseLife`, `GainLife`,
    /// dano em massa) calcula o `Value` **uma vez** (`value_of`) e aplica o
    /// MESMO número a todo `PlayerRef::Each`/`Opponents` do efeito
    /// (`players_of(...).len()` só multiplica o total, nunca recalcula por
    /// jogador). "Each player loses 1 life for each creature **they**
    /// control" pede uma conta POR JOGADOR que o motor não faz — aceitar o
    /// pronome ali daria o mesmo número de vida perdida para todo mundo,
    /// errado e silencioso. Por isso [`push_player_count_antecedent`] filtra
    /// as variantes de conjunto para `None`, e a frase continua reprovando
    /// pelo motivo de sempre. (30/08/2026)
    ///
    /// Escopo dinâmico pelo mesmo motivo de `TRIGGER_ANTECEDENT`: a leitura
    /// mora no fundo de `strip_owner`/`amount::count_of`, que não carregam
    /// `Targets`, e o caminho até lá atravessa `trigger`, `effect` e
    /// `effect_player` — três famílias diferentes.
    static PLAYER_COUNT_ANTECEDENT: RefCell<Option<PlayerRef>> = const { RefCell::new(None) };
}

/// Enquanto viver, um antecedente de dono está ligado. O anterior volta no
/// `Drop`, do mesmo jeito que [`TriggerAntecedent`] — inclusive quando o
/// corpo reprova no meio.
pub(super) struct PlayerCountAntecedent(Option<PlayerRef>);

impl Drop for PlayerCountAntecedent {
    fn drop(&mut self) {
        PLAYER_COUNT_ANTECEDENT.with(|cell| *cell.borrow_mut() = self.0.take());
    }
}

/// Liga (ou desliga, se `who` for um CONJUNTO) o antecedente de dono para o
/// que vem a seguir.
///
/// Dois chamadores, dois níveis:
/// - `trigger::parse_triggered` liga `PlayerRef::TriggerPlayer` para o corpo
///   INTEIRO do gatilho, antes de compilá-lo — é o antecedente-padrão de
///   "that player"/"they" quando nenhum alvo de jogador foi escolhido ainda
///   (Viseling, Mana Cache: o pronome nomeia quem disparou).
/// - `effect_player::parse_player_sentence` liga o SUJEITO já resolvido desta
///   frase, sempre — inclusive quando ele é um conjunto (`Each`/`Opponents`),
///   caso em que vira `None` e SOMBREIA o padrão do gatilho. Sem essa segunda
///   chamada incondicional, "each opponent loses 1 life for each creature
///   they control" dentro de um corpo de gatilho herdaria o antecedente de
///   TRIGGER_PLAYER de fora e resolveria "they" para o jogador errado —
///   sujeito local é sempre mais específico que o padrão externo (CR 601.2c:
///   antecedente mais próximo vence), mesmo quando o local é "não dá para
///   saber".
pub(super) fn push_player_count_antecedent(who: &PlayerRef) -> PlayerCountAntecedent {
    let resolved = matches!(
        who,
        PlayerRef::You
            | PlayerRef::Target(_)
            | PlayerRef::ControllerOf(_)
            | PlayerRef::OwnerOf(_)
            | PlayerRef::ActivePlayer
            | PlayerRef::TriggerPlayer
    )
    .then(|| who.clone());
    let previous = PLAYER_COUNT_ANTECEDENT.with(|cell| cell.replace(resolved));
    PlayerCountAntecedent(previous)
}

/// Lê o antecedente ligado agora, se algum. Usado por `strip_owner`, aqui
/// mesmo, e por `amount::count_of` (`ZONE_SUFFIXES` não alcança pronome).
pub(super) fn player_count_antecedent() -> Option<PlayerRef> {
    PLAYER_COUNT_ANTECEDENT.with(|cell| cell.borrow().clone())
}

/// "it" e as variantes de gênero que o oráculo usa para personagem con nome
/// próprio — objeto ("him"/"her": "put a +1/+1 counter on him", Wan Shi Tong,
/// Red Hulk) e sujeito ("he"/"she": "He gains indestructible", Hercules —
/// textos reais, 29/08/2026): mesmo pronome retomando o mesmo tipo de
/// antecedente, só que flexionado por gênero e caso gramatical. `Filter`/
/// `ObjRef` não têm gênero nem caso — a diferença é só de superfície, e por
/// isso as quatro caem no mesmo caminho de "it" em vez de pedir léxico novo.
fn is_it_pronoun(phrase: &str) -> bool {
    matches!(phrase, "it" | "him" | "her" | "he" | "she")
}

/// O pronome casa com este antecedente? "it" retoma qualquer objeto; "that
/// creature" só retoma antecedente cuja descrição diz "creature" — é o que
/// impede "aquele artefato" apontar para a criatura escolhida duas frases
/// atrás.
fn matches_antecedent(phrase: &str, description: &str) -> bool {
    if is_it_pronoun(phrase) {
        return true;
    }
    let Some(noun) = phrase.strip_prefix("that ") else { return false };
    if noun.split_whitespace().count() != 1 || noun_filter(noun).is_none() {
        return false;
    }
    // "card" e generico como "it": uma vez fora do campo de batalha (mao,
    // cemiterio, exilio) qualquer objeto - criatura, artefato, o que for - CR
    // 108.2 diz que ele so e uma carta, e o oraculo troca de substantivo por
    // isso. "When enchanted creature dies, return that card to its owner's
    // hand." (Demonic Vigor, Squee's Embrace) tem antecedente "permanent" (o
    // filtro de `enchanted creature` e `AttachedHost`, que `describe_filter`
    // em trigger.rs nao descreve por substantivo nenhum) - exigir "card" na
    // descricao reprovava as duas com o motivo `objeto 'that card'`, mesmo a
    // criatura que morreu sendo exatamente o antecedente certo. Os demais
    // substantivos continuam exigindo a palavra na descricao: so "card" vale
    // para qualquer tipo. (29/08/2026)
    //
    // "permanent" e o mesmo genérico do OUTRO lado da mesa: CR 110.1 chama de
    // "permanente" qualquer objeto no campo de batalha, e o oráculo troca por
    // ele quando o alvo anterior é uma disjunção de tipos ("target artifact
    // or creature... Untap that permanent.", Systems Override, Join the
    // Winning Team, Tawnos's Tinkering — texto real). `last_object` só
    // devolve alvo de `TargetKind::Object`/`ObjectOrPlayer`, e todo alvo desta
    // família que este arquivo cria é `Selector::battlefield` — "permanent"
    // nunca teria como retomar algo que já saiu do campo. (29/08/2026)
    matches!(noun, "card" | "permanent") || description.contains(noun)
}

/// Pronome ou demonstrativo que retoma um objeto já mencionado: "it", "that
/// creature".
///
/// Duas fontes de antecedente, e a ordem entre elas é a regra de leitura: o
/// alvo escolhido nesta habilidade é sempre mais recente que o objeto do
/// gatilho, porque a cláusula do gatilho vem antes de tudo no texto. Por isso
/// "when ~ enters, destroy target artifact. its controller draws a card" fala
/// do artefato, e "whenever a creature dies, exile it" fala do que morreu.
///
/// Só antecedente **anterior** serve, e isso é estrutural, não uma checagem:
/// a lista de alvos é preenchida na ordem do texto, e o antecedente de gatilho
/// só está ligado enquanto o corpo daquele gatilho é compilado. "Exile it." de
/// uma mágica continua reprovando, que é o certo.
fn resolve_anaphora(phrase: &str, t: &Targets) -> Option<ObjRef> {
    // "it"/"him"/"her" são o único pronome que a fonte também pode retomar —
    // "that creature" carrega tipo e a fonte não tem descrição para casar
    // contra ele, então esse continua só olhando alvo. `last_it_antecedent`
    // já decide sozinho entre alvo e fonte pela ordem do texto; só cai para o
    // antecedente de gatilho quando NENHUM dos dois existe nesta habilidade.
    if is_it_pronoun(phrase) {
        return t.last_it_antecedent().or_else(|| resolve_trigger_anaphora(phrase));
    }
    // "they"/"them" retomam o ÚLTIMO GRUPO (`ObjRef::All`) devolvido como
    // objeto — "Untap all creatures you control. They gain hexproof..."
    // (Join Shields, Flying Crane Technique, Wake the Past). O plural nunca
    // aponta para um alvo único, então não compartilha o caminho de "that X"/
    // `last_object` logo abaixo, que só sabe indexar alvo. (29/08/2026)
    if phrase == "they" || phrase == "them" {
        return t.last_all_antecedent();
    }
    // "those creatures", "those artifacts": o mesmo antecedente de "they"/
    // "them", só que com o substantivo dito — e por isso com uma checagem a
    // mais, para não retomar um grupo de tipo errado só porque foi o único
    // grupo desta habilidade. Só entra quando o antecedente NÃO mudou de zona
    // nem de composição entre as duas frases (contador, +N/+N, ganhar
    // palavra-chave, virar-se sob seu controle) — "destroy each creature X.
    // Those creatures..." não é este caminho: o efeito antes já tirou o grupo
    // do campo, e reconsultar o mesmo seletor aqui acharia zero objetos. Os
    // exemplos reais do oráculo ("Put a +1/+1 counter on each creature you
    // control. Those creatures gain vigilance...", Felidar Retreat; "Untap
    // those creatures", Call for Aid, War Flare, Mob Rule) nunca fazem isso —
    // um carteiro anterior tentou o caminho mais amplo ("those X" sempre que
    // há QUALQUER grupo antes, sem noun-check) e reverteu. (29/08/2026)
    if let Some(noun) = phrase.strip_prefix("those ") {
        let singular = noun.strip_suffix('s').unwrap_or(noun);
        if noun_filter(singular).is_some() {
            if let Some(obj) = t.last_all_matching(singular) {
                return Some(obj);
            }
        }
    }
    if let Some((index, description)) = t.last_object() {
        if matches_antecedent(phrase, description) {
            return Some(ObjRef::Target(index));
        }
    }
    resolve_trigger_anaphora(phrase)
}

/// A metade da anáfora que se resolve SEM a lista de alvos: só o antecedente
/// que o gatilho ofereceu.
///
/// Existe separada porque a família **quantidade** chega aqui por funções que
/// não carregam `Targets` — `amount::parse_amount` recebe um `&str` e nada
/// mais, e é chamada de seis arquivos diferentes. Só o ramo do gatilho é
/// seguro nesse caminho: o antecedente de gatilho tem guarda de escopo
/// (`TriggerAntecedent`), então nunca vaza para a habilidade seguinte, e o de
/// alvo depende de uma lista que este caminho não vê. (24/08/2026)
pub(super) fn resolve_trigger_anaphora(phrase: &str) -> Option<ObjRef> {
    TRIGGER_ANTECEDENT.with(|cell| {
        let borrowed = cell.borrow();
        let description = borrowed.as_deref()?;
        matches_antecedent(phrase, description).then_some(ObjRef::TriggerObject)
    })
}

/// "enchanted"/"equipped" + um ou dois substantivos, e mais nada: o que a aura
/// ou o equipamento tem preso, sem oração relativa nem conjunção grudada.
fn is_attached_noun_phrase(phrase: &str) -> bool {
    const NAO_E_SUBSTANTIVO: [&str; 10] = ["and", "or", "you", "can", "is", "are", "has", "have", "gets", "get"];
    let Some(rest) = phrase.strip_prefix("enchanted ").or_else(|| phrase.strip_prefix("equipped ")) else {
        return false;
    };
    let words: Vec<&str> = rest.split_whitespace().collect();
    (1..=2).contains(&words.len())
        && words.iter().all(|w| w.chars().all(|c| c.is_ascii_alphabetic()) && !NAO_E_SUBSTANTIVO.contains(w))
}

/// Sintagma na posição de sujeito de habilidade estática ou de gatilho:
/// "creatures you control", "another creature you control".
pub(super) fn parse_selector_phrase(phrase: &str) -> Parsed<Selector> {
    let phrase = phrase.trim();
    if phrase == "~" {
        return Ok(Selector::battlefield(Filter::IsSelf));
    }
    // Aura e equipamento falam do que está preso a elas, não de si (CR 301.5c).
    // O substantivo depois do adjetivo é redundante e por isso descartado: uma
    // aura de "enchanted creature" só é legal presa a uma criatura, e a SBA
    // 704.5m já manda ao cemitério a que não está. Guardar o tipo aqui daria
    // duas fontes para a mesma regra, livres para divergir.
    //
    // "enchanted player" fica de fora de propósito: jogador não é objeto, e
    // quem o reconhece é `parse_player_phrase`.
    //
    // Só o sintagma CURTO ("enchanted creature", "equipped creature", "enchanted
    // artifact creature"): descartar o resto sem olhar apagava o que o texto
    // dizia do sujeito — "equipped creature can't be blocked and" (Whispersilk
    // Cloak) virava "equipped creature" e a carta perdia o "can't be blocked".
    if phrase != "enchanted player" && is_attached_noun_phrase(phrase) {
        return Ok(Selector::battlefield(Filter::AttachedHost));
    }
    let parsed = parse_filter_phrase(phrase)?;
    let mut selector = Selector::battlefield(parsed.filter);
    selector.owner_scope = parsed.owner;
    Ok(selector)
}

/// Frases de jogador. `None` quando o sintagma não é jogador.
pub(super) fn parse_player_phrase(phrase: &str, t: &mut Targets) -> Parsed<Option<PlayerRef>> {
    let p = phrase.trim();
    // "that player" retoma o jogador que uma frase anterior escolheu como
    // alvo — CR 601.2c, o mesmo antecedente de `last_object` para objeto, só
    // que para jogador. Achando alvo, é ele sempre: um alvo explícito nesta
    // habilidade é mais específico que qualquer jogador do disparo, e os dois
    // nunca competem no oráculo (uma habilidade não escolhe alvo de jogador
    // E fala do disparo ao mesmo tempo).
    //
    // Sem alvo, o disparo decide: "Whenever an opponent casts a spell..., ~
    // deals 2 damage to that player" (Eidolon of the Great Revel, Mindsparker,
    // Spellshock — CR 603.2) e "At the beginning of each player's upkeep, ...
    // deals 1 damage to that player" (Copper Tablet, Sulfuric Vortex) não
    // escolhem alvo nenhum — quem "that player" nomeia é o jogador que o
    // MOTOR já grava no disparo (`TriggerContext::trigger_player`: o
    // controlador de quem conjurou/sacrificou/etc, ou o dono do passo —
    // `engine/triggers.rs::match_condition`), e `PlayerRef::TriggerPlayer` já
    // é exatamente essa leitura (é o mesmo `PlayerRef` de "defending player",
    // acima). `Targets::in_trigger_body` é o que distingue os dois corpos:
    // sem ele, "That player discards a card." (uma mágica solta, sem gatilho
    // e sem alvo algum) também resolveria para `TriggerPlayer` — que fora de
    // disparo o motor lê como conjunto vazio — e compilaria jogável fazendo
    // NADA em partida. O teste `aquele_jogador_sem_antecedente_nao_vira_voce`
    // prova que a mágica solta continua reprovando; quem liga o sinal para o
    // corpo de gatilho é `trigger.rs`, fora dos arquivos desta rodada — ver
    // `ficou_de_fora`. (29/08/2026)
    if p == "that player" {
        if let Some(i) = t.last_player() {
            return Ok(Some(PlayerRef::Target(i)));
        }
        return Ok(t.in_trigger_body().then_some(PlayerRef::TriggerPlayer));
    }
    // "that creature's controller", "~'s owner": o genitivo aponta para um
    // objeto, e quem reconhece objeto já existe. Só a própria fonte e a
    // anáfora entram aqui — abrir alvo novo numa frase de jogador mexeria na
    // lista de alvos por um caminho que ninguém espera que mexa.
    if let Some((head, role)) = split_genitive(p) {
        let wrap: Option<fn(Box<ObjRef>) -> PlayerRef> = match role {
            "controller" => Some(PlayerRef::ControllerOf),
            "owner" => Some(PlayerRef::OwnerOf),
            _ => None,
        };
        let obj = if head == "~" { Some(ObjRef::SelfObject) } else { resolve_anaphora(head, t) };
        if let (Some(wrap), Some(obj)) = (wrap, obj) {
            return Ok(Some(wrap(Box::new(obj))));
        }
    }
    let who = match p {
        "you" | "yourself" => PlayerRef::You,
        "each opponent" | "each of your opponents" | "your opponents" => PlayerRef::Opponents,
        "each player" => PlayerRef::Each,
        "target player" => return t.player(PlayerRef::Each, p).map(Some),
        "target opponent" => return t.player(PlayerRef::Opponents, p).map(Some),
        // "it deals 1 damage to defending player" (Falkenrath Perforator,
        // Tormentor's Helm, Barret Wallace — texto real, 29/08/2026): CR
        // 506.4d só define "defending player" dentro de combate, então ao
        // contrário de "that player" (pronome livre, comentário acima) esta
        // frase nunca aparece fora de um gatilho de ataque/bloqueio no
        // oráculo de verdade — não há corpo de mágica solta para ambiguar
        // contra. Mesmo `PlayerRef` que `strip_owner` já usa para "creatures
        // defending player controls"; fora de gatilho de ataque o motor
        // devolve conjunto vazio em vez de inventar alguém.
        "defending player" => PlayerRef::TriggerPlayer,
        _ => return Ok(None),
    };
    Ok(Some(who))
}

/// Corta o genitivo em (objeto, papel): "that creature's controller" ->
/// ("that creature", "controller").
///
/// "its owner" é o mesmo possessivo escrito sem apóstrofo, e é a forma que o
/// oráculo usa quando o objeto é pronome. Normalizá-lo para o pronome aqui é o
/// que faz "its controller" cair na mesma anáfora de "that creature's
/// controller", em vez de precisar de um caminho só dele.
pub(super) fn split_genitive(p: &str) -> Option<(&str, &str)> {
    if let Some(role) = p.strip_prefix("its ") {
        return Some(("it", role));
    }
    // O oráculo do Scryfall usa apóstrofo tipográfico em parte das coleções;
    // `parse_selector_phrase` já lia as duas grafias no prefixo "~'s", e aqui
    // só uma delas era lida. (24/08/2026)
    p.rsplit_once("'s ").or_else(|| p.rsplit_once("\u{2019}s "))
}

/// O coração do reconhecimento de sintagma: adjetivos, substantivo, qualificador.
pub(super) fn parse_filter_phrase(phrase: &str) -> Parsed<FilterPhrase> {
    let phrase = phrase.trim();
    // "~" na posição de OBJETO ("sacrifice ~", "exile ~"). `parse_selector_phrase`
    // já o reconhecia na posição de sujeito, e `parse_object_phrase` na de
    // objeto quando o efeito pede `ObjRef`; faltava aqui, para o efeito que pede
    // `Filter`. Sem esta linha a família toda reprovava com `substantivo '~'`.
    // (21/08/2026)
    if phrase == "~" {
        return Ok(FilterPhrase { filter: Filter::IsSelf, owner: None });
    }
    // "a creature of their choice": quem sacrifica é quem escolhe, e escolher é
    // o padrão do efeito — a frase não muda o conjunto, só o diz por extenso.
    // "of an opponent's choice" fica de fora de propósito: ali quem escolhe é
    // outro jogador, e o IR não carrega quem escolhe.
    //
    // "a creature of their choice with flying" (Run Afoul, Clip Wings): a
    // marca também aparece no MEIO do sintagma, com um qualificador depois
    // dela — não só no fim. Ela é ruído em qualquer posição, então sai como
    // infixo quando não for sufixo; só aloca quando de fato casa infixo,
    // para não pagar o custo na frase comum que não tem a marca no meio.
    // (24/08/2026)
    let owned_choice;
    let phrase = if let Some(rest) = phrase.strip_suffix(" of their choice") {
        rest
    } else if phrase.contains(" of their choice ") {
        owned_choice = phrase.replacen(" of their choice ", " ", 1);
        owned_choice.as_str()
    } else {
        phrase
    };

    // "creature you control that's a Wolf or a Werewolf": a oração relativa
    // restringe o conjunto que veio antes dela, e o corte tem de ser aqui,
    // antes de tudo — deixado para depois, o " or " do fim engoliria a cabeça e
    // "creature you control that's a Wolf" viraria uma das parcelas.
    for marker in [" that's ", " that is ", " that are "] {
        if let Some((head, tail)) = phrase.split_once(marker) {
            let head = parse_filter_phrase(head)?;
            let tail = parse_filter_phrase(tail)?;
            // Dono dito dentro da relativa ("that are creatures you control")
            // não é frase de oráculo; se aparecer é sinal de corte errado.
            if tail.owner.is_some() {
                return Err(Unsupported::new(format!(
                    "sintagma '{}'",
                    trim_for_reason(phrase)
                )));
            }
            return Ok(FilterPhrase {
                filter: Filter::And(vec![head.filter, tail.filter]),
                owner: head.owner,
            });
        }
    }

    // "creature you own" NÃO é "creature you control": o dono não muda quando o
    // controle muda (CR 108.3), e trocar um pelo outro dá alvo errado em partida
    // com roubo de controle. Por isso a posse vira `Filter::OwnedBy`, que
    // `engine/query.rs` resolve por `view.owner()`, e não `owner_scope` — este
    // último, em zona compartilhada, é o CONTROLADOR (CR 108.4). (21/08/2026)
    let (phrase, posse) = strip_ownership(phrase);

    // "creature other than ~", "permanent other than enchanted creature": o
    // oráculo escreve a mesma exclusão de "another X" depois do substantivo em
    // vez de antes, quando o que exclui não é "outro" genérico mas um objeto
    // nomeado por extenso. Sem recortar aqui, "than" (e o que vem depois) caem
    // em `parse_noun_group` palavra por palavra, e nenhuma das duas é
    // substantivo nem adjetivo conhecido.
    let (phrase, other_than) = strip_other_than(phrase);

    let (mut rest, mut owner) = strip_owner(phrase);

    // O dono pode ser dito antes do qualificador ("creature an opponent
    // controls with mana value 3 or less") ou depois dele ("creature with
    // flying you control"); por isso o sufixo de dono é tentado dos dois lados
    // do corte, e não só no começo.
    let mut extra: Vec<Filter> = Vec::new();
    if let Some(f) = posse {
        extra.push(f);
    }
    if let Some(f) = other_than {
        extra.push(f);
    }
    for (separator, negated) in [(" without ", true), (" with ", false)] {
        if let Some((head, tail)) = rest.split_once(separator) {
            let qualifier = parse_with_qualifier(tail)?;
            let (head, tail_owner) = strip_owner(head.trim());
            if !negated {
                if let Some(filter) = creature_qualifier_on_last_alternative(head, &qualifier) {
                    return Ok(FilterPhrase { filter: combine(filter, extra), owner: owner.or(tail_owner) });
                }
            }
            extra.push(if negated { Filter::Not(Box::new(qualifier)) } else { qualifier });
            rest = head;
            owner = owner.or(tail_owner);
            break;
        }
    }

    // "nonartifact, nonblack creature" — vírgula SEM "and"/"or" nenhum entre as
    // parcelas não é enumeração (o oráculo sempre escreve o conectivo antes da
    // última parcela quando quer "ou"/"e"); é adjetivo coordenado, e o
    // substantivo do fim vale para todas. Tentada antes de `parse_comma_list`
    // porque as duas nunca competem pela mesma frase: uma exige "and"/"or"
    // ausente, a outra quase sempre o tem antes da última parcela.
    if rest.contains(", ") {
        if let Some(f) = parse_comma_adjectives(rest) {
            return Ok(FilterPhrase { filter: combine(f, extra), owner });
        }
    }

    // "creature, planeswalker, or battle" — lista com vírgula. Só vale quando
    // TODAS as parcelas são sintagma; assim "target creature, then proliferate"
    // continua reprovando em vez de virar um "ou" que o texto não diz.
    if rest.contains(", ") {
        if let Some(alts) = parse_comma_list(rest) {
            return Ok(FilterPhrase { filter: combine(Filter::Or(alts), extra), owner });
        }
    }

    // "artifact or enchantment" — disjunção de substantivos simples.
    //
    // " and/or " é a mesma disjunção com outra grafia: no conjunto que o filtro
    // descreve, "A e/ou B" e "A ou B" são o mesmo conjunto. O separador mais
    // longo vem primeiro, senão o " or " de dentro de "and/or" cortaria a frase
    // em "artifact and/" e "enchantment". (21/08/2026)
    if let Some(separator) = [" and/or ", " or "].into_iter().find(|s| rest.contains(s)) {
        let alts = parse_disjunction(rest, separator)?;
        return Ok(FilterPhrase { filter: combine(Filter::Or(alts), extra), owner });
    }

    // "all artifacts and enchantments" — o "e" liga dois conjuntos, e acertar
    // os dois é acertar a união. Ao contrário do " or ", a falha aqui volta
    // para o caminho normal em vez de reprovar: " and " também emenda oração
    // ("target creature and put a counter on it"), e o motivo útil de recusa é
    // o do sintagma inteiro, não o da parcela.
    if rest.contains(" and ") {
        if let Some(alts) = parse_conjunction(rest) {
            return Ok(FilterPhrase { filter: combine(Filter::Or(alts), extra), owner });
        }
    }

    // `parse_noun_group` exige substantivo, e por bom motivo — um "another"
    // sozinho fora de contexto não descreve conjunto nenhum. Mas duas classes
    // de chamador legítimo chegam aqui SEM substantivo porque ele já foi
    // consumido antes: "search library for a nonland card" (busca.rs corta
    // " card" e manda só o adjetivo) e "destroy target token"/"sacrifice a
    // token" (aqui mesmo, "target "/artigo já saíram e "token" É o
    // substantivo, só que ele também está em `adjective_filter` e o laço lê
    // adjetivo primeiro). Os dois têm a MESMA garantia que já justifica
    // `parse_adjectives_only` dentro de `parse_disjunction`: o tipo já está
    // resolvido em outro lugar, então aceitar só o adjetivo não é adivinhar
    // sujeito — é ler direito o que sobrou. (28/08/2026)
    // Tentativa de aceitar sintagma sem substantivo aqui (repondo `Any`, como
    // `amount::parse_card_filter` já faz por fora) foi revertida: mudar o
    // resultado de `parse_filter_phrase`/`parse_selector_phrase` é mudar o
    // resultado de TODO chamador, e `trigger::whenever_you_cast` é um deles —
    // ele tentava "a historic" antes de `trigger::casts_spell` e sempre
    // falhava, deixando o reconhecedor mais específico (com o léxico próprio
    // de "historic" em `trigger.rs`) assumir a frase. Aceitar aqui fazia
    // `whenever_you_cast` vencer primeiro com um filtro equivalente mas
    // *diferente* do que `casts_spell` produzia, quebrando
    // `trigger::lexico_tests::magica_historica` — teste de um arquivo que
    // não é meu nesta rodada. Ver `ficou_de_fora` no relatório: o pedido
    // certo é um fallback só dentro de `parse_object_phrase` (ou um sinal
    // que `trigger.rs` possa checar), não aqui, que é ponto único para
    // dúzias de chamadores fora deste arquivo. (28/08/2026)
    let base = parse_noun_group(rest)?;
    Ok(FilterPhrase { filter: combine(base, extra), owner })
}

/// "artifact, enchantment, or creature with flying" (Broken Wings), "... with
/// power 4 or greater" (Make Your Move): o qualificador depois da última
/// parcela vale SÓ para ela.
///
/// A leitura que o resto de `parse_filter_phrase` faz (qualificador sobre a
/// união inteira) exigiria que artefato e encantamento voassem ou tivessem
/// poder, e o alvo deixaria de alcançá-los — a carta destruiria só criaturas,
/// que não é o que está impresso. Por isso vale só quando o qualificador é de
/// criatura (palavra-chave, poder, resistência), a última parcela é criatura e
/// as anteriores são tipos que nunca têm essa característica. "Creature or
/// planeswalker with mana value 3 or less" (Bloodchief's Thirst) fica de fora:
/// valor de mana é de TODA carta, e aí o qualificador é mesmo compartilhado.
/// (12/10/2026, achado pelo portão do tradutor do Forge)
fn creature_qualifier_on_last_alternative(head: &str, qualifier: &Filter) -> Option<Filter> {
    if !matches!(
        qualifier,
        Filter::HasKeyword(_)
            | Filter::PowerAtLeast(_)
            | Filter::PowerAtMost(_)
            | Filter::ToughnessAtLeast(_)
            | Filter::ToughnessAtMost(_)
    ) {
        return None;
    }
    let mut alts = if head.contains(", ") {
        parse_comma_list(head)?
    } else {
        head.split(" or ")
            .map(|part| parse_noun_group(part.trim()).ok())
            .collect::<Option<Vec<_>>>()?
    };
    if alts.len() < 2 {
        return None;
    }
    let last = alts.pop()?;
    let is_creature = match &last {
        Filter::HasType(CardType::Creature) => true,
        Filter::And(parts) => parts.contains(&Filter::HasType(CardType::Creature)),
        _ => false,
    };
    let earlier_cannot_have_it = alts.iter().all(|alt| {
        matches!(
            alt,
            Filter::HasType(
                CardType::Artifact
                    | CardType::Enchantment
                    | CardType::Land
                    | CardType::Planeswalker
                    | CardType::Battle
            )
        )
    });
    if !is_creature || !earlier_cannot_have_it {
        return None;
    }
    alts.push(Filter::And(vec![last, qualifier.clone()]));
    Some(Filter::Or(alts))
}

/// "another creature or artifact" (Acolyte of Aclazotz), "another artifact or
/// land" (Slagdrill Scrapper): o "another"/"other" da PRIMEIRA parcela vale
/// para a lista inteira. Sem repô-lo nas demais, "artifact" sozinho aceitava a
/// própria fonte (Slagdrill Scrapper é artefato) e o custo "sacrifice another"
/// deixava de excluí-la. Parcela que já traz o seu próprio "another"/"other"
/// fica como está, e a que repete o artigo ("another creature or AN
/// enchantment") também: o artigo abre um sintagma novo, e a leitura de que o
/// "another" o alcança é discutível — fica o que o compilador sempre fez.
/// (12/10/2026, achado pelo portão do tradutor do Forge)
///
/// "tapped"/"untapped" seguem a mesma leitura: "for each tapped artifact,
/// creature, and land you control" (Toil to Renown) conta os TRÊS tipos virados;
/// com o adjetivo só no artefato, terreno e criatura desvirados também contavam.
fn distribute_other(parts: Vec<&str>) -> Vec<String> {
    const SEM_HERANCA: [&str; 7] = ["another ", "other ", "tapped ", "untapped ", "a ", "an ", "the "];
    let lead = parts
        .first()
        .and_then(|first| ["another ", "other ", "tapped ", "untapped "].into_iter().find(|w| first.starts_with(w)));
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| match lead {
            Some(word) if i > 0 && !SEM_HERANCA.iter().any(|w| part.starts_with(w)) => format!("{word}{part}"),
            _ => (*part).to_string(),
        })
        .collect()
}

/// Parcelas de uma disjunção, com o substantivo compartilhado reposto.
///
/// "attacking or blocking creature": o substantivo é dito uma vez só, no fim, e
/// vale para as duas parcelas. Reposto na parcela que ficou só com adjetivo, o
/// "ou" volta a descrever conjunto; sem ele "attacking" sozinho não descreve
/// nada e a frase inteira cai.
fn parse_disjunction(rest: &str, separator: &str) -> Parsed<Vec<Filter>> {
    let parts = distribute_other(rest.split(separator).map(str::trim).collect());
    let shared_noun = parts.last().map(String::as_str).and_then(head_noun);
    let mut alts = Vec::new();
    for part in &parts {
        match parse_noun_group(part) {
            Ok(f) => alts.push(f),
            Err(err) => match shared_noun {
                Some(noun) => alts.push(parse_noun_group(&format!("{part} {noun}"))?),
                // "creature that's black or red", "... that's attacking or
                // blocking": o substantivo não está NEM no fim desta parcela
                // NEM no fim da última — ele já foi dado por fora, na cabeça
                // da oração relativa que chama `parse_filter_phrase` de novo
                // (ver o `Filter::And` que junta cabeça e cauda). Sem este
                // último recurso, uma disjunção só de adjetivo (nenhuma
                // parcela tem substantivo, então `shared_noun` nunca acha
                // nada) cai inteira em `parse_noun_group`, que exige
                // substantivo mesmo quando o de fora já resolve o tipo.
                None => match parse_adjectives_only(part) {
                    Some(f) => alts.push(f),
                    None => return Err(err),
                },
            },
        }
    }
    Ok(alts)
}

/// Parcela feita só de adjetivo, sem substantivo nenhum — "black", "attacking".
///
/// Só serve como ÚLTIMO recurso dentro de [`parse_disjunction`]: a função
/// principal ([`parse_noun_group`]) continua exigindo substantivo em qualquer
/// outro caminho, porque um "another" sozinho fora de disjunção não descreve
/// conjunto nenhum. Aqui a garantia vem de quem chama — o tipo já está
/// resolvido em outro lugar do filtro (a cabeça da oração relativa, ou o
/// `Filter::And` que envolve o resultado).
fn parse_adjectives_only(phrase: &str) -> Option<Filter> {
    let mut parts: Vec<Filter> = Vec::new();
    for word in phrase.split_whitespace() {
        if matches!(word, "a" | "an" | "the" | "all" | "each") {
            continue;
        }
        parts.push(adjective_filter(word)?);
    }
    match parts.len() {
        0 => None,
        1 => parts.pop(),
        _ => Some(Filter::And(parts)),
    }
}

/// Sufixo "other than X", quando X é a própria fonte ou o que ela encanta.
///
/// "~" depois de "other than" é exatamente `Filter::IsOther` — a mesma
/// exclusão de "another creature", só que o oráculo a escreve depois do
/// substantivo quando o antecedente precisa ser dito por extenso. "enchanted
/// creature"/"equipped creature" é outro antecedente: excluir especificamente
/// o hospedeiro desta fonte não é "outro objeto qualquer", é "não o objeto que
/// bate com `AttachedHost`" — e `Filter::Not` já expressa isso sem Filter novo
/// nenhum, porque só existe UM hospedeiro por fonte.
fn strip_other_than(phrase: &str) -> (&str, Option<Filter>) {
    if let Some(head) = phrase.strip_suffix(" other than ~") {
        return (head.trim(), Some(Filter::IsOther));
    }
    for suffix in [" other than enchanted creature", " other than equipped creature"] {
        if let Some(head) = phrase.strip_suffix(suffix) {
            return (head.trim(), Some(Filter::Not(Box::new(Filter::AttachedHost))));
        }
    }
    (phrase, None)
}

/// Separa o sufixo que diz de quem o permanente é DONO — outra relação que
/// "control", e por isso outro sufixo e outro filtro.
///
/// "you own or control" (Telim'Tor's Edict, texto real, 29/08/2026) é as DUAS
/// relações ao mesmo tempo, ditas juntas porque o efeito quer valer tanto se
/// você perdeu o controle de algo seu quanto se você controla algo alheio —
/// e por isso vira `Or`, não um sufixo novo de posse pura. `ControlledBy` é o
/// mesmo `Filter` que testa dono, só que por `view.controller()`; nenhum
/// vocabulário novo, só a combinação que faltava no léxico.
fn strip_ownership(phrase: &str) -> (&str, Option<Filter>) {
    if let Some(head) = phrase.strip_suffix(" you own or control") {
        return (
            head.trim(),
            Some(Filter::Or(vec![
                Filter::OwnedBy(PlayerRef::You),
                Filter::ControlledBy(PlayerRef::You),
            ])),
        );
    }
    for (suffix, who) in [
        (" you own", PlayerRef::You),
        (" an opponent owns", PlayerRef::Opponents),
        (" your opponents own", PlayerRef::Opponents),
    ] {
        if let Some(head) = phrase.strip_suffix(suffix) {
            return (head.trim(), Some(Filter::OwnedBy(who)));
        }
    }
    (phrase, None)
}

/// Sufixo "target player controls" / "target opponent controls": diferente de
/// `strip_owner`, o dono não é um `PlayerRef` fixo — é um jogador que a
/// própria habilidade escolhe como alvo. Por isso devolve só o CONJUNTO de
/// quem pode ser escolhido (`Each`/`Opponents`), e quem chama é responsável
/// por empurrar o alvo de verdade em `Targets` e usar o índice devolvido, não
/// este `PlayerRef` diretamente.
fn strip_targeted_owner(phrase: &str) -> Option<(&str, PlayerRef)> {
    for (suffix, who) in
        [(" target player controls", PlayerRef::Each), (" target opponent controls", PlayerRef::Opponents)]
    {
        if let Some(head) = phrase.strip_suffix(suffix) {
            return Some((head.trim(), who));
        }
    }
    None
}

/// Separa o sufixo que diz de quem é o permanente.
fn strip_owner(phrase: &str) -> (&str, Option<PlayerRef>) {
    for (suffix, who) in [
        (" you control", PlayerRef::You),
        (" you don't control", PlayerRef::Opponents),
        (" an opponent controls", PlayerRef::Opponents),
        (" your opponents control", PlayerRef::Opponents),
        // "creatures defending player controls" (Torrent Elemental, Fiend
        // Binder...): o mesmo `PlayerRef::TriggerPlayer` que
        // `effect_player::SUBJECTS` já usa quando "defending player" abre a
        // frase (CR 506.4d) — aqui ele fecha um sintagma de dono em vez de
        // abrir uma oração, mas o jogador que resolve é o mesmo, e fora de
        // gatilho de ataque o motor já sabe devolver conjunto vazio.
        (" defending player controls", PlayerRef::TriggerPlayer),
    ] {
        if let Some(head) = phrase.strip_suffix(suffix) {
            return (head.trim(), Some(who));
        }
    }
    // "they control" / "that player controls": mesmo sufixo de posse, dono
    // por PRONOME em vez de palavra fixa — "destroy target artifact that
    // player controls" (Rustmouth Ogre, Sunder Shaman, Caustic Wasps...) e
    // "it deals 1 damage to each creature that player controls" (Shockmaw
    // Dragon, Balefire Dragon) são a MESMA posse de "an opponent controls",
    // só que o dono foi dito na cláusula do gatilho, não aqui. Só resolve
    // quando `push_player_count_antecedent` já ligou um antecedente de
    // jogador ÚNICO (ver o comentário lá) — sem ele a frase segue para o
    // caminho normal e reprova pelo motivo de sempre, nunca inventa dono.
    // (30/08/2026)
    for suffix in [" they control", " that player controls"] {
        if let Some(head) = phrase.strip_suffix(suffix) {
            if let Some(who) = player_count_antecedent() {
                return (head.trim(), Some(who));
            }
        }
    }
    (phrase, None)
}

/// Parcelas de "X and Y", ou `None` se alguma não for sintagma.
///
/// O substantivo compartilhado vale aqui pelo mesmo motivo que vale no " or ":
/// "other snow and zombie creatures you control" diz o substantivo uma vez só,
/// no fim. Sem repô-lo, "other snow" não descreve conjunto nenhum e a frase
/// inteira caía com o motivo absurdo `substantivo 'and'`. (21/08/2026)
///
/// Continua sendo `Option`: falha aqui volta para o caminho normal, porque
/// " and " também emenda oração ("target creature and put a counter on it") e
/// nesses casos o motivo útil é o do sintagma inteiro.
fn parse_conjunction(rest: &str) -> Option<Vec<Filter>> {
    let alts = parse_disjunction(rest, " and ").ok()?;
    (alts.len() >= 2).then_some(alts)
}

/// "nonartifact, nonblack creature" — adjetivos coordenados por vírgula, sem
/// "and"/"or" nenhum entre eles, com o substantivo dito uma vez só no fim.
///
/// A guarda contra "and"/"or" é o que separa isto de enumeração de verdade:
/// o oráculo sempre escreve o conectivo antes da última parcela quando quer
/// "ou" ("creature, planeswalker, or battle") ou "e"; vírgula sem conectivo
/// nenhum nunca é lista de alternativas, é adjetivo — e todas as parcelas
/// menos a última têm de ser SÓ adjetivo, porque uma enumeração de
/// substantivos de verdade (rara, mas existe) não deve ser lida como "e".
fn parse_comma_adjectives(rest: &str) -> Option<Filter> {
    if rest.contains(" and ") || rest.contains(" or ") {
        return None;
    }
    let parts: Vec<&str> = rest.split(',').map(str::trim).collect();
    let (last, heads) = parts.split_last()?;
    if heads.is_empty() {
        return None;
    }
    let mut all: Vec<Filter> = Vec::new();
    for head in heads {
        all.push(parse_adjectives_only(head)?);
    }
    all.push(parse_noun_group(last).ok()?);
    Some(Filter::And(all))
}

/// Parcelas de uma enumeração com vírgula, ou `None` se alguma não for sintagma.
fn parse_comma_list(rest: &str) -> Option<Vec<Filter>> {
    let mut alts = Vec::new();
    let parts = rest.split(',').map(|raw| {
        let part = raw.trim();
        // A última parcela da enumeração vem com o conectivo colado: "artifacts,
        // creatures, and enchantments". Só "or " era removido, então "and
        // enchantments" caía como sintagma e a lista inteira ia junto — o motivo
        // reportado virava o absurdo `substantivo 'creature,'`. (21/08/2026)
        ["and/or ", "and ", "or "].iter().find_map(|c| part.strip_prefix(c)).unwrap_or(part)
    });
    for part in distribute_other(parts.collect()) {
        alts.push(parse_noun_group(&part).ok()?);
    }
    (alts.len() >= 2).then_some(alts)
}

fn combine(base: Filter, extra: Vec<Filter>) -> Filter {
    if extra.is_empty() {
        return base;
    }
    let mut all = vec![base];
    all.extend(extra);
    Filter::And(all)
}

/// Qualificador de " with " / " without ".
///
/// Público na família porque a mesma cauda aparece no sintagma da MÁGICA
/// conjurada ("whenever you cast a spell with mana value 4 or greater"), e lá
/// quem monta o filtro é `compile::trigger` — o vocabulário de qualificador é
/// um só e não pode ter duas cópias livres para divergir. (21/08/2026)
pub(super) fn parse_with_qualifier(tail: &str) -> Parsed<Filter> {
    let t = tail.trim();
    for &rule in registry::QUALIFIER_RULES {
        if let Some(found) = rule(t) {
            return found;
        }
    }
    Err(Unsupported::new(format!("qualificador '{t}'")))
}

/// "with flying"
pub(super) fn qualifier_keyword(tail: &str) -> Option<Parsed<Filter>> {
    parse_keyword(tail).map(|k| Ok(Filter::HasKeyword(k)))
}

/// "with power 2 or less", "with toughness 3 or greater"
pub(super) fn qualifier_power_or_toughness(tail: &str) -> Option<Parsed<Filter>> {
    for (prefix, build) in [
        ("power ", &Filter::PowerAtMost as &dyn Fn(i32) -> Filter),
        ("toughness ", &Filter::ToughnessAtMost),
    ] {
        if let Some(rest) = tail.strip_prefix(prefix) {
            if let Some(n) = rest.strip_suffix(" or less").and_then(parse_word_number) {
                return Some(Ok(build(n)));
            }
            if let Some(n) = rest.strip_suffix(" or greater").and_then(parse_word_number) {
                return Some(Ok(match prefix {
                    "power " => Filter::PowerAtLeast(n),
                    _ => Filter::ToughnessAtLeast(n),
                }));
            }
        }
    }
    None
}

/// "with mana value 3 or less", "with mana value 4 or greater", "with mana value 2"
pub(super) fn qualifier_mana_value(tail: &str) -> Option<Parsed<Filter>> {
    let rest = tail.strip_prefix("mana value ")?;
    let (body, build): (&str, fn(u32) -> Filter) =
        if let Some(body) = rest.strip_suffix(" or less") {
            (body, Filter::ManaValueAtMost)
        } else if let Some(body) = rest.strip_suffix(" or greater") {
            (body, Filter::ManaValueAtLeast)
        } else {
            (rest, Filter::ManaValueExactly)
        };
    // "mana value x" não é número conhecido em tempo de compilação: devolver
    // `None` deixa o motivo genérico reportar o texto inteiro.
    let n = parse_word_number(body)?;
    Some(match u32::try_from(n) {
        Ok(n) => Ok(build(n)),
        Err(_) => Err(Unsupported::new(format!("qualificador '{tail}'"))),
    })
}

/// "with a +1/+1 counter on it", e a mesma checagem com o sujeito no plural:
/// "creatures you control with +1/+1 counters on them have trample" (Emil,
/// Vastlands Roamer, Training Regimen, Sphere Grid — texto real, 28/08/2026).
/// `Filter::HasCounter` testa PRESENÇA, não contagem — "um" e "vários" batem
/// no mesmo filtro, e a concordância singular/plural do oráculo era a única
/// coisa que faltava no léxico, não vocabulário de IR novo.
///
/// "with a counter on it" / "with counters on them" (Hunter of Eyeblights,
/// Razorfin Abolisher, Cathedral Acolyte — texto real, 29/08/2026): o oráculo
/// não diz QUAL marcador, e a tradução fiel de "qualquer marcador" é a
/// disjunção de todo tipo que o motor sabe contar (CR 122.3 não distingue tipo
/// de marcador para este idioma). `Filter::Or` é IR que já existe, não
/// vocabulário novo. Fica de fora só `CounterKind::Named` — marcador de nome
/// livre ("oil", "wish"...) que `compile::counters` gera; enumerar aquele
/// léxico aqui exigiria importar de um arquivo fora desta família nesta
/// rodada, e nenhuma carta vista até agora tem APENAS um marcador nomeado
/// como único jeito de casar "a counter on it".
pub(super) fn qualifier_counter(tail: &str) -> Option<Parsed<Filter>> {
    if matches!(tail, "a counter on it" | "counters on them") {
        return Some(Ok(Filter::Or(vec![
            Filter::HasCounter(CounterKind::PlusOnePlusOne),
            Filter::HasCounter(CounterKind::MinusOneMinusOne),
            Filter::HasCounter(CounterKind::Loyalty),
            Filter::HasCounter(CounterKind::Charge),
            Filter::HasCounter(CounterKind::Stun),
            Filter::HasCounter(CounterKind::Shield),
        ])));
    }
    let kind = match tail {
        "a +1/+1 counter on it" | "+1/+1 counters on them" => CounterKind::PlusOnePlusOne,
        "a -1/-1 counter on it" | "-1/-1 counters on them" => CounterKind::MinusOneMinusOne,
        "a shield counter on it" | "shield counters on them" => CounterKind::Shield,
        "a stun counter on it" | "stun counters on them" => CounterKind::Stun,
        _ => return None,
    };
    Some(Ok(Filter::HasCounter(kind)))
}

/// Adjetivos + substantivo. "another nontoken artifact creature".
fn parse_noun_group(phrase: &str) -> Parsed<Filter> {
    let mut parts: Vec<Filter> = Vec::new();
    let words: Vec<&str> = phrase.split_whitespace().collect();
    if words.is_empty() {
        return Err(Unsupported::new("sintagma vazio"));
    }
    let mut nouns: Vec<Filter> = Vec::new();
    for word in &words {
        // Artigo não filtra nada; "a creature you control" é o mesmo conjunto
        // que "creature you control".
        //
        // "all" e "each" entram na mesma linha porque na posição de SUJEITO
        // eles também não restringem: o conjunto de "all Slivers have defender"
        // é o mesmo de "Slivers", e "each creature you control with a +1/+1
        // counter on it" é o mesmo de "creature you control com o
        // qualificador". Quem precisa da diferença entre "um" e "todos" é a
        // posição de OBJETO, e lá `parse_object_phrase` já corta os prefixos
        // "each "/"all " antes de chegar aqui — por isso reconhecê-los como
        // determinante não faz "destroy all creatures" virar alvo único.
        // (24/08/2026)
        if matches!(*word, "a" | "an" | "the" | "all" | "each") {
            continue;
        }
        if let Some(f) = adjective_filter(word) {
            parts.push(f);
            continue;
        }
        match noun_filter(word) {
            Some(f) => nouns.push(f),
            None => return Err(Unsupported::new(format!("substantivo '{word}'"))),
        }
    }
    if nouns.is_empty() {
        // "token" sozinho ("destroy target token", "sacrifice a token") é o
        // único caso em que a MESMA palavra é o substantivo inteiro da frase
        // E está em `adjective_filter` (para "token creature", onde ela
        // qualifica outro substantivo) — o laço acima sempre classifica pelo
        // adjetivo primeiro, então a frase que termina nela sem mais nada
        // sobra sem substantivo mesmo descrevendo um conjunto perfeitamente
        // claro. Restrito à ÚLTIMA palavra e a exatamente "token" (não um
        // fallback geral para qualquer adjetivo): outra palavra dual não
        // existe no léxico hoje, e generalizar isto mudaria o resultado de
        // `parse_selector_phrase`/`parse_filter_phrase` para dúzias de
        // chamadores fora deste arquivo — ver o comentário revertido logo
        // acima, em `parse_filter_phrase`, sobre o efeito colateral em
        // `trigger::whenever_you_cast`. (28/08/2026)
        if words.last() == Some(&"token") {
            if let Some(pos) = parts.iter().position(|f| *f == Filter::Token) {
                parts.remove(pos);
            }
            nouns.push(Filter::Token);
        } else {
            return Err(Unsupported::new(format!("sintagma '{}'", trim_for_reason(phrase))));
        }
    }
    parts.extend(nouns);
    Ok(if parts.len() == 1 {
        parts.pop().unwrap_or(Filter::Any)
    } else {
        Filter::And(parts)
    })
}

/// Última palavra do sintagma, se ela for substantivo conhecido.
fn head_noun(phrase: &str) -> Option<&str> {
    let last = phrase.split_whitespace().next_back()?;
    noun_filter(last).map(|_| last)
}

fn adjective_filter(word: &str) -> Option<Filter> {
    let f = match word {
        "another" | "other" => Filter::IsOther,
        "attacking" => Filter::Attacking,
        "blocking" => Filter::Blocking,
        "blocked" => Filter::Blocked,
        "unblocked" => Filter::Unblocked,
        "tapped" => Filter::Tapped,
        "untapped" => Filter::Untapped,
        "token" => Filter::Token,
        "nontoken" => Filter::NonToken,
        "legendary" => Filter::HasSupertype(Supertype::Legendary),
        "basic" => Filter::HasSupertype(Supertype::Basic),
        "snow" => Filter::HasSupertype(Supertype::Snow),
        // CR 702.x não define "histórico" como palavra-chave: é abreviação de
        // "artefato, lendário ou Saga" (CR 205.4b, lembrete impresso nas
        // próprias cartas). Escrever a disjunção aqui é o que evita um
        // `Filter::Historic` que o motor teria de aprender a testar.
        "historic" => Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasSupertype(Supertype::Legendary),
            Filter::HasSubtype("Saga".to_string()),
        ]),
        "colorless" => Filter::Colorless,
        "multicolored" => Filter::Multicolored,
        // "monocolored" (Sultai Charm, Vanishing Verse, Emergent Ultimatum...)
        // não tem contador de cor no IR — mas não precisa: uma cor é
        // exatamente "não incolor e não multicolor" (CR 202.2), e os dois já
        // são `Filter` executado pelo motor. Nenhum vocabulário novo, só a
        // palavra que faltava no léxico. (28/08/2026)
        "monocolored" => Filter::And(vec![
            Filter::Not(Box::new(Filter::Colorless)),
            Filter::Not(Box::new(Filter::Multicolored)),
        ]),
        "nonland" => Filter::Not(Box::new(Filter::HasType(CardType::Land))),
        "noncreature" => Filter::Not(Box::new(Filter::HasType(CardType::Creature))),
        "nonartifact" => Filter::Not(Box::new(Filter::HasType(CardType::Artifact))),
        // "nonenchantment permanent" (Extinguish All Hope, Skybind, Coeurl...),
        // "noninstant"/"nonsorcery" (Yet Another Aether Vortex) e "nonbattle"
        // (Invasion of Tolvada): os mesmos cinco tipos de carta que já tinham
        // negação, só faltavam os que a amostra de 28/08/2026 não tinha visto
        // ainda. `CardType` não ganhou variante nova — é o mesmo `HasType`
        // negado que as três linhas de cima já usam.
        "nonenchantment" => Filter::Not(Box::new(Filter::HasType(CardType::Enchantment))),
        "noninstant" => Filter::Not(Box::new(Filter::HasType(CardType::Instant))),
        "nonsorcery" => Filter::Not(Box::new(Filter::HasType(CardType::Sorcery))),
        "nonbattle" => Filter::Not(Box::new(Filter::HasType(CardType::Battle))),
        "nonbasic" => Filter::Not(Box::new(Filter::HasSupertype(Supertype::Basic))),
        "nonlegendary" => Filter::Not(Box::new(Filter::HasSupertype(Supertype::Legendary))),
        _ => {
            // "nonblack", "non-Human": a negação vale tanto para cor quanto para
            // subtipo, e o hífen é opcional no oráculo.
            if let Some(rest) = word.strip_prefix("non") {
                let rest = rest.strip_prefix('-').unwrap_or(rest);
                if let Some(color) = color_by_name(rest) {
                    return Some(Filter::Not(Box::new(Filter::HasColor(color))));
                }
                if let Some(sub) = subtype_of(rest) {
                    return Some(Filter::Not(Box::new(Filter::HasSubtype(sub))));
                }
            }
            return color_by_name(word).map(Filter::HasColor);
        }
    };
    Some(f)
}

/// Os seis tipos que a CR 110.1 chama de permanente: o que "permanent card"
/// significa FORA do campo. No campo `Filter::Any` basta (todo objeto ali já é
/// permanente); no cemitério e na biblioteca há instantâneo e feitiço, e `Any`
/// os deixaria entrar.
pub(super) fn permanent_card_filter() -> Filter {
    Filter::Or(vec![
        Filter::HasType(CardType::Creature),
        Filter::HasType(CardType::Artifact),
        Filter::HasType(CardType::Enchantment),
        Filter::HasType(CardType::Land),
        Filter::HasType(CardType::Planeswalker),
        Filter::HasType(CardType::Battle),
    ])
}

/// A cabeça de sintagma de carta fora do campo termina em "permanent card(s)"
/// ("permanent card", "mercenary permanent card")? Então o filtro precisa
/// somar [`permanent_card_filter`].
pub(super) fn is_permanent_card_head(head: &str) -> bool {
    let head = head.trim();
    ["permanent card", "permanent cards"].iter().any(|n| head == *n || head.ends_with(&format!(" {n}")))
}

fn noun_filter(word: &str) -> Option<Filter> {
    let singular = match word {
        "sorceries" => "sorcery",
        other => other.strip_suffix('s').unwrap_or(other),
    };
    let f = match singular {
        "permanent" => Filter::Any,
        // Fora do campo de batalha o oráculo diz "card" onde no campo diria o
        // tipo, e é lá que tipo de mágica aparece: "target instant or sorcery
        // card in your graveyard". Aqui é só léxico — quem escolhe a zona é
        // quem monta o seletor, não o substantivo.
        "card" => Filter::Any,
        "instant" => Filter::HasType(CardType::Instant),
        "sorcery" => Filter::HasType(CardType::Sorcery),
        "creature" => Filter::HasType(CardType::Creature),
        "artifact" => Filter::HasType(CardType::Artifact),
        "enchantment" => Filter::HasType(CardType::Enchantment),
        "land" => Filter::HasType(CardType::Land),
        "planeswalker" => Filter::HasType(CardType::Planeswalker),
        "battle" => Filter::HasType(CardType::Battle),
        "token" => Filter::Token,
        _ => return subtype_of(word).map(Filter::HasSubtype),
    };
    Some(f)
}

/// Palavra do texto -> subtipo com a grafia do `type_line`, se for subtipo.
///
/// Subtipo é classe, não caso a caso: são centenas e o conjunto cresce a cada
/// coleção. O que fecha o vocabulário é a lista, não a posição sintática —
/// aceitar palavra livre aqui daria `HasSubtype("Card")` para "creature card",
/// um filtro que nunca casa e uma carta jogável que não faz nada.
pub(super) fn subtype_of(word: &str) -> Option<String> {
    let w = word.trim();
    if SUBTYPES.contains(&w) {
        return Some(capitalize(w));
    }
    for (plural, singular) in IRREGULAR_PLURALS {
        if w == *plural {
            return Some(capitalize(singular));
        }
    }
    for suffix in ["es", "s"] {
        if let Some(base) = w.strip_suffix(suffix) {
            if SUBTYPES.contains(&base) {
                return Some(capitalize(base));
            }
        }
    }
    None
}

/// Plural que a regra do `s`/`es` não alcança. O resto sai dela.
const IRREGULAR_PLURALS: &[(&str, &str)] = &[
    ("elves", "elf"),
    ("dwarves", "dwarf"),
    ("wolves", "wolf"),
    // "werewolves" não sai da regra do `wolves` porque a busca é pela palavra
    // inteira: sem esta linha, "other Wolves and Werewolves you control"
    // derrubava a conjunção e a carta inteira ia junto.
    ("werewolves", "werewolf"),
    ("thieves", "thief"),
    ("leeches", "leech"),
    ("allies", "ally"),
    ("fungi", "fungus"),
    ("efreeti", "efreet"),
    ("mice", "mouse"),
    ("djinni", "djinn"),
    // "ox" já está em `SUBTYPES`; o plural em inglês não segue `-s`/`-es`.
    ("oxen", "ox"),
];

/// Subtipos vistos em pelo menos oito cartas do catálogo, menos as palavras que
/// também são inglês comum ("time", "class", "elder") e menos nome de
/// planeswalker: nessas o ganho é nulo e o risco de casar um sintagma que não é
/// alvo é real.
///
/// "alicorn", "aurochs", "citizen", "detective", "doctor", "fractal", "locus",
/// "mount", "nephilim", "saproling", "spawn", "town" (subtipo de terreno,
/// "Land — Town") , "villain" e "zubera" entraram em 28/08/2026: confirmados
/// contra `type_line_text` do bulk (cada um aparece em pelo menos uma carta
/// impressa com este exato subtipo) antes de entrar aqui — subtipo inventado
/// vira `Filter::HasSubtype` que nunca casa, e a carta compilaria fazendo
/// menos do que promete.
///
/// "hero" entrou pelo mesmo crivo, na mesma data: o contraponto de "villain"
/// no mesmo conjunto Marvel (`type_line_text` confirma "Legendary Creature —
/// Human Hero" e afins), e sem ele "Heroes you control get +2/+2" e "each
/// other Hero you control" caíam com o motivo `substantivo 'hero'` — a
/// palavra sendo tratada como se fosse o sujeito da frase.
const SUBTYPES: &[&str] = &[
    "advisor", "aetherborn", "alicorn", "alien", "ally", "angel", "antelope", "ape", "arcane",
    "archer", "archon",
    "artificer", "assassin", "assembly-worker", "astartes", "atog", "attraction", "aura",
    "aurochs", "avatar", "azra", "badger", "barbarian", "bard", "basilisk", "bat", "bear",
    "beast",
    "berserker", "bird", "boar", "camel", "cat", "cave", "centaur", "chimera", "citizen",
    "cleric", "clown", "clue", "construct", "contraption", "crab", "crocodile", "curse",
    "cyborg", "cyclops", "dauthi", "demon", "desert", "detective", "devil", "dinosaur",
    "djinn", "doctor", "dog", "dragon",
    "drake", "drone", "druid", "dryad", "dwarf", "efreet", "eldrazi", "elemental", "elephant",
    "elf", "elk", "equipment", "eye", "faerie", "fish", "food", "forest", "fox", "fractal",
    "frog",
    "fungus", "gargoyle", "gate", "giant", "gnome", "goat", "goblin", "god", "golem", "gorgon",
    "gremlin", "griffin", "hag", "halfling", "harpy", "hellion", "hero", "hippogriff", "homarid",
    "homunculus", "horror", "horse", "human", "hydra", "illusion", "imp", "insect", "island",
    "jackal", "jellyfish", "juggernaut", "kavu", "kirin", "kithkin", "klingon", "knight",
    "kobold", "kor", "kraken", "kree", "leech", "leviathan", "lhurgoyf", "licid", "lizard",
    "locus", "manticore", "mercenary", "merfolk", "metathran", "minotaur", "mole", "monk",
    "monkey",
    "moonfolk", "mount", "mountain", "mouse", "mutant", "myr", "necron", "nephilim",
    "nightmare", "nightstalker",
    "ninja", "nomad", "nymph", "octopus", "ogre", "ooze", "orc", "otter", "ouphe", "ox",
    "peasant", "pegasus", "pest", "phoenix", "phyrexian", "pilot", "pirate", "plains", "plant",
    "praetor", "rabbit", "raccoon", "ranger", "rat", "rebel", "rhino", "rigger", "robot",
    "rogue", "saga", "salamander", "samurai", "saproling", "satyr", "scarecrow", "scorpion",
    "scout",
    "serpent", "shade", "shaman", "shapeshifter", "shark", "shrine", "siren", "skeleton",
    "slith", "sliver", "sloth", "slug", "snake", "soldier", "soltari", "sorcerer", "spacecraft",
    "spawn", "specter", "spellshaper", "sphinx", "spider", "spike", "spirit", "squid",
    "squirrel",
    "swamp", "symbiote", "thopter", "thrull", "tiefling", "town", "treefolk", "troll", "turtle",
    "tyranid", "unicorn", "vampire", "vedalken", "vehicle", "villain", "wall", "warlock",
    "warrior",
    "weird", "werewolf", "whale", "wizard", "wolf", "wolverine", "worm", "wraith", "wurm",
    "yeti", "zombie", "zubera",
];

/// Zona padrão dos seletores criados aqui. Existe só para deixar explícito que
/// nada neste compilador olha para cemitério ainda.
#[allow(dead_code)]
const DEFAULT_ZONE: ZoneScope = ZoneScope::Battlefield;

#[cfg(test)]
mod anafora_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;
    use mtg_core::card::TriggerCondition;
    use mtg_core::ir::{Effect, Keyword};

    fn card(name: &str, type_line: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some(type_line.to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// "card" retoma qualquer antecedente independente do substantivo da
    /// descricao — os demais continuam exigindo a palavra presente.
    #[test]
    fn that_card_retoma_qualquer_antecedente() {
        assert!(matches_antecedent("that card", "permanent"));
        assert!(matches_antecedent("that card", "creature "));
        assert!(matches_antecedent("that creature", "creature "));
        assert!(!matches_antecedent("that creature", "land "));
        // substantivo desconhecido continua reprovando, mesmo com antecedente
        // presente: o bypass e so para a palavra "card", nao para qualquer
        // substantivo fora do lexico.
        assert!(!matches_antecedent("that sandwich", "creature "));
    }

    /// "When enchanted creature dies, return that card to its owner's hand."
    /// (Demonic Vigor, Squee's Embrace) — o antecedente do gatilho para
    /// "enchanted creature dies" e so "permanent" (`Filter::AttachedHost` nao
    /// tem substantivo em `trigger::describe_filter`), e antes desta regra
    /// "that card" exigia a palavra "card" ali dentro e nunca casava, mesmo a
    /// criatura que morreu sendo o antecedente certo — a dupla reprovava com
    /// o motivo `objeto 'that card'`.
    #[test]
    fn that_card_aponta_para_a_criatura_encantada_que_morreu() {
        let c = card(
            "Demonic Vigor",
            "Enchantment \u{2014} Aura",
            "{1}{B}",
            "Enchant creature\nEnchanted creature gets +1/+1.\nWhen enchanted creature dies, return that card to its owner's hand.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "{:?}", out.reason);
        let (_, ability) = out
            .def
            .triggered()
            .find(|(_, a)| matches!(a.trigger, TriggerCondition::Dies(_)))
            .expect("gatilho de morte");
        // O IR aponta para o OBJETO QUE MORREU (`TriggerObject`), nao para a
        // fonte (a aura): e a criatura encantada quem volta para a mao do
        // dono, e o motor resolve isso mesmo depois dela ja ter mudado de
        // zona (CR 603.6e — a habilidade usa as ultimas informacoes
        // conhecidas do objeto).
        assert_eq!(ability.effect, Effect::ReturnToHand { target: ObjRef::TriggerObject });
    }

    /// "Untap all creatures you control. They gain hexproof and
    /// indestructible until end of turn." (Join Shields, Flying Crane
    /// Technique) — "they" tinha de retomar o MESMO grupo que "all creatures
    /// you control" descreveu na frase anterior; sem antecedente para plural
    /// nenhum, a segunda frase reprovava com o motivo `objeto 'they'` mesmo a
    /// primeira tendo compilado certo.
    #[test]
    fn they_retoma_o_grupo_que_all_devolveu() {
        let c = card(
            "Join Shields",
            "Instant",
            "{2}{W}",
            "Untap all creatures you control. They gain hexproof and indestructible until end of turn.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        let Effect::Untap { target: ObjRef::All(untap_sel) } = &steps[0] else {
            panic!("primeiro passo deveria ser Untap sobre um grupo: {:?}", steps[0]);
        };
        let Effect::GrantKeywords { target: ObjRef::All(grant_sel), keywords, .. } = &steps[1] else {
            panic!("segundo passo deveria ser GrantKeywords sobre um grupo: {:?}", steps[1]);
        };
        // "they" retomou o MESMO conjunto que "all creatures you control"
        // descreveu — não um grupo parecido, o mesmo seletor.
        assert_eq!(untap_sel, grant_sel);
        assert_eq!(keywords, &vec![Keyword::Hexproof, Keyword::Indestructible]);
    }

    /// Sem grupo nenhum antes, "they" continua sem antecedente — não vira
    /// "cada oponente" nem qualquer outra suposição.
    #[test]
    fn they_sem_grupo_anterior_continua_reprovando() {
        let c = card("Fake They", "Instant", "{1}{U}", "They gain flying until end of turn.");
        let out = compile_card(&c, 0);
        assert!(!out.playable, "sem antecedente, 'they' nao devia compilar");
    }

    /// "Put a +1/+1 counter on each creature you control. Those creatures
    /// gain vigilance until end of turn." (Felidar Retreat, Spider-Man, Miles
    /// Morales) — "those creatures" tinha de retomar o MESMO grupo que "each
    /// creature you control" descreveu, igual a "they"/"them", só que com o
    /// substantivo checado.
    #[test]
    fn those_x_retoma_o_grupo_com_substantivo_certo() {
        let c = card(
            "Fake Those Creatures",
            "Sorcery",
            "{2}{G}",
            "Put a +1/+1 counter on each creature you control. Those creatures gain vigilance until end of turn.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        let Effect::AddCounters { target: ObjRef::All(counter_sel), .. } = &steps[0] else {
            panic!("primeiro passo deveria ser AddCounters sobre um grupo: {:?}", steps[0]);
        };
        let Effect::GrantKeywords { target: ObjRef::All(grant_sel), keywords, .. } = &steps[1] else {
            panic!("segundo passo deveria ser GrantKeywords sobre um grupo: {:?}", steps[1]);
        };
        assert_eq!(counter_sel, grant_sel);
        assert_eq!(keywords, &vec![Keyword::Vigilance]);
    }

    /// "those artifacts" não pode retomar um grupo de CRIATURAS só porque foi
    /// o único grupo desta habilidade — é exatamente a checagem que falta em
    /// "they"/"them" (sem substantivo para checar) e que o demonstrativo com
    /// substantivo precisa ter, ou "those X" apontaria para o tipo errado
    /// sempre que o texto mistura dois grupos na mesma habilidade.
    #[test]
    fn those_x_com_substantivo_errado_nao_retoma() {
        let c = card(
            "Fake Those Wrong Noun",
            "Sorcery",
            "{2}{G}",
            "Put a +1/+1 counter on each creature you control. Those artifacts gain vigilance until end of turn.",
        );
        let out = compile_card(&c, 0);
        assert!(!out.playable, "substantivo errado nao devia achar antecedente");
    }

    /// O antecedente guardado é o SELETOR, não a lista de objetos — então
    /// retomá-lo depois de um efeito que muda controle acha conjunto vazio.
    ///
    /// Texto de Broadcast Takeover, que compilava jogável e jogava errado até
    /// 29/08/2026: depois da primeira frase quem controla os artefatos é você,
    /// e "artefatos que seus oponentes controlam" não casa mais nenhum — as
    /// duas frases seguintes resolviam contra nada, em silêncio. Falhar aqui é
    /// o resultado certo (`grupo_sobrevive_a_frase_seguinte`, em `targets.rs`).
    #[test]
    fn grupo_por_controlador_nao_e_retomado_depois_de_mudar_controle() {
        let c = card(
            "Fake Broadcast Takeover",
            "Sorcery",
            "{3}{R}",
            "Gain control of all artifacts your opponents control until end of turn. \
             Untap them. They gain haste until end of turn.",
        );
        let out = compile_card(&c, 0);
        assert!(!out.playable, "grupo por controlador nao sobrevive a mudanca de controle");
    }

    /// O contraponto do teste acima: grupo que NÃO depende de controlador
    /// continua sendo retomado. Texto de Mob Rule — "all creatures with power
    /// 4 or greater" não deixa de casar porque você passou a controlá-las.
    #[test]
    fn grupo_sem_dono_e_retomado_mesmo_depois_de_mudar_controle() {
        let c = card(
            "Fake Mob Rule",
            "Sorcery",
            "{5}{R}",
            "Gain control of all creatures with power 4 or greater until end of turn. \
             Untap those creatures. They gain haste until end of turn.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "{:?}", out.reason);
    }

    /// `Targets::in_trigger_body` é o sinal que falta para "that player" sem
    /// alvo escolhido retomar o jogador do disparo — quem liga o sinal é
    /// `trigger.rs` (fora dos arquivos desta rodada), então o teste chama o
    /// mecanismo direto, como `trigger.rs` chamaria antes de compilar o
    /// corpo. Ver o comentário de `parse_player_phrase` sobre "that player".
    #[test]
    fn that_player_sem_alvo_retoma_o_jogador_do_disparo_quando_sinalizado() {
        let mut t = Targets::default();
        t.mark_trigger_body();
        let who = parse_player_phrase("that player", &mut t).expect("nao deveria reprovar");
        assert_eq!(who, Some(PlayerRef::TriggerPlayer));
    }

    /// Sem o sinal (o caso de hoje, para mágica/habilidade ativada — nunca
    /// para gatilho, que `trigger.rs` ainda não liga), "that player" sem alvo
    /// continua sem antecedente. É o que impede "That player discards a
    /// card." (mágica solta) de compilar fazendo nada em partida —
    /// `aquele_jogador_sem_antecedente_nao_vira_voce`, em `tests.rs`, prova
    /// isso pelo caminho de carta inteira; este prova o mecanismo isolado.
    #[test]
    fn that_player_sem_alvo_e_sem_sinal_continua_sem_antecedente() {
        let mut t = Targets::default();
        let who = parse_player_phrase("that player", &mut t).expect("nao deveria reprovar");
        assert_eq!(who, None);
    }

    /// Alvo escolhido nesta habilidade vence o sinal de disparo — os dois
    /// nunca deviam competir no oráculo de verdade (uma habilidade não
    /// escolhe alvo de jogador E fala do disparo ao mesmo tempo), mas se
    /// algum dia competirem, o alvo explícito é a leitura mais específica.
    #[test]
    fn that_player_com_alvo_escolhido_vence_o_sinal_de_disparo() {
        let mut t = Targets::default();
        t.mark_trigger_body();
        t.player(PlayerRef::Opponents, "target opponent").expect("nao deveria reprovar");
        let who = parse_player_phrase("that player", &mut t).expect("nao deveria reprovar");
        assert_eq!(who, Some(PlayerRef::Target(0)));
    }
}

#[cfg(test)]
mod posse_e_disjuncao_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn filtro(phrase: &str) -> Filter {
        parse_filter_phrase(phrase).expect("sintagma não reconhecido").filter
    }

    /// "you own" é posse, "you control" é controle, e o IR os separa porque a
    /// partida os separa (CR 108.3): roubar o controle de uma criatura não muda
    /// quem é o dono dela. `owner_scope` seria a resposta errada — em zona
    /// compartilhada ele testa o CONTROLADOR (CR 108.4).
    #[test]
    fn posse_nao_e_controle() {
        let parsed = parse_filter_phrase("creature you own").expect("sintagma");
        assert_eq!(parsed.owner, None, "posse não pode virar `owner_scope`");
        assert_eq!(
            parsed.filter,
            Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::OwnedBy(PlayerRef::You),
            ])
        );

        let controle = parse_filter_phrase("creature you control").expect("sintagma");
        assert_eq!(controle.owner, Some(PlayerRef::You));
        assert_eq!(controle.filter, Filter::HasType(CardType::Creature));
    }

    /// O substantivo dito uma vez só no fim vale para as duas parcelas do "e",
    /// e "werewolves" não sai da regra do `-s`/`-es`. Faltando qualquer um dos
    /// dois, a conjunção caía inteira e o motivo virava `substantivo 'and'`.
    #[test]
    fn conjuncao_repoe_o_substantivo_compartilhado() {
        assert_eq!(
            filtro("other snow and zombie creatures"),
            Filter::Or(vec![
                Filter::And(vec![Filter::IsOther, Filter::HasSupertype(Supertype::Snow), Filter::HasType(CardType::Creature)]),
                // "other" da primeira parcela vale para a lista toda: um
                // Zumbi da própria fonte também fica de fora.
                Filter::And(vec![Filter::IsOther, Filter::HasSubtype("Zombie".to_string()), Filter::HasType(CardType::Creature)]),
            ])
        );
        assert_eq!(
            filtro("wolves and werewolves"),
            Filter::Or(vec![
                Filter::HasSubtype("Wolf".to_string()),
                Filter::HasSubtype("Werewolf".to_string()),
            ])
        );
    }

    /// "A e/ou B" e "A ou B" descrevem o MESMO conjunto — a diferença é de
    /// quantas parcelas o efeito pode escolher, e isso mora no efeito, não aqui.
    #[test]
    fn e_ou_e_disjuncao() {
        assert_eq!(
            filtro("artifact and/or enchantment"),
            Filter::Or(vec![
                Filter::HasType(CardType::Artifact),
                Filter::HasType(CardType::Enchantment),
            ])
        );
    }

    /// O conectivo cola na última parcela da enumeração. Antes de 21/08/2026 só
    /// "or " era removido, e "and enchantments" derrubava a lista inteira.
    #[test]
    fn conectivo_colado_na_ultima_parcela() {
        let esperado = Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Creature),
            Filter::HasType(CardType::Enchantment),
        ]);
        assert_eq!(filtro("artifacts, creatures, and enchantments"), esperado);
        assert_eq!(filtro("artifacts, creatures, and/or enchantments"), esperado);
        assert_eq!(filtro("artifacts, creatures, or enchantments"), esperado);
    }

    /// Subtipos que faltavam em `SUBTYPES` (28/08/2026), cada um confirmado
    /// contra `type_line_text` do bulk antes de entrar na lista — ver o
    /// comentário da constante. Sem eles cada palavra derrubava a carta
    /// inteira com o motivo genérico `substantivo '<palavra>'`, mesmo em
    /// frases de resto trivial ("Other Villains you control get +2/+2").
    #[test]
    fn subtipos_novos_reconhecem_singular_e_plural() {
        for (singular, plural, subtype) in [
            ("villain", "villains", "Villain"),
            ("hero", "heroes", "Hero"),
            ("mount", "mounts", "Mount"),
            ("saproling", "saprolings", "Saproling"),
            ("detective", "detectives", "Detective"),
            ("citizen", "citizens", "Citizen"),
            ("doctor", "doctors", "Doctor"),
            ("fractal", "fractals", "Fractal"),
            ("locus", "locuses", "Locus"),
            ("nephilim", "nephilim", "Nephilim"),
            ("alicorn", "alicorns", "Alicorn"),
            ("spawn", "spawns", "Spawn"),
            ("town", "towns", "Town"),
            ("zubera", "zuberas", "Zubera"),
        ] {
            assert_eq!(
                filtro(singular),
                Filter::HasSubtype(subtype.to_string()),
                "singular '{singular}' não bateu"
            );
            assert_eq!(
                filtro(plural),
                Filter::HasSubtype(subtype.to_string()),
                "plural '{plural}' não bateu"
            );
        }
        // "aurochs" já é plural em inglês (como "sheep"); "oxen" é o plural
        // irregular do "ox" que já existia na lista.
        assert_eq!(filtro("aurochs"), Filter::HasSubtype("Aurochs".to_string()));
        assert_eq!(filtro("oxen"), Filter::HasSubtype("Ox".to_string()));
        // "Eldrazi Spawn creature" é os DOIS subtipos ao mesmo tempo (CR
        // 205.3b não junta as duas palavras num subtipo só) — cada palavra
        // vira o seu próprio `HasSubtype`, combinados por `And` como
        // qualquer sequência de adjetivos.
        assert_eq!(
            filtro("eldrazi spawn creature"),
            Filter::And(vec![
                Filter::HasSubtype("Eldrazi".to_string()),
                Filter::HasSubtype("Spawn".to_string()),
                Filter::HasType(CardType::Creature),
            ])
        );
    }
}

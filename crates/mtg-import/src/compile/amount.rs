//! Família **quantidade**: tudo que o texto diz em número.
//!
//! São funções puras de `&str` para número ou `Value`, sem tabela de
//! reconhecedores: a lista de formas é pequena e fechada. Capacidade nova aqui
//! é uma linha nova dentro da função certa — nunca uma cópia dela em outro
//! módulo, senão "two" passa a valer 2 num efeito e 1 em outro.

use mtg_core::card::{Ability, StaticAbility, StaticMod};
use mtg_core::ir::{Condition, Duration, Filter, ObjRef, PlayerRef, Selector, Value, ZoneScope};

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::selector::{
    parse_filter_phrase, parse_selector_phrase, player_count_antecedent, resolve_trigger_anaphora,
    split_genitive,
};

/// "3" / "two" / "x" / "the number of creatures you control" na posição de
/// quantidade de um efeito.
pub(super) fn parse_amount(text: &str) -> Parsed<Value> {
    let t = text.trim();
    // "draw an additional card" / "draw two additional cards": "additional" diz
    // que a quantidade SOMA a algo que já ia acontecer (a compra do turno,
    // Sylvan Library) — não muda o NÚMERO em si. "a"/"an" e "two" já valem 1 e
    // 2 sozinhos; descartar o adjetivo aqui é o que evita "an additional"
    // inteiro reprovar por não bater com nenhuma forma de número conhecida.
    let t = t.strip_suffix(" additional").unwrap_or(t);
    if t == "x" {
        return Ok(Value::X);
    }
    if let Some(n) = parse_word_number(t) {
        return Ok(Value::Const(n));
    }
    parse_dynamic_amount(t).ok_or_else(|| Unsupported::new(format!("quantidade '{t}'")))?
}

/// Quantidade que só se sabe na resolução. `None` quer dizer "não é desta
/// forma"; `Some(Err)` quer dizer "é uma contagem, mas de um conjunto que o
/// seletor não descreve" — e aí a carta reprova em vez de contar outra coisa.
fn parse_dynamic_amount(t: &str) -> Option<Parsed<Value>> {
    // "X, where X is the number of creatures in your party" (Oath of Jace,
    // Cerebral Download): a carta define a variável e a lê na MESMA frase, e o
    // "X" que o resto do texto usa é exatamente essa contagem — nunca o X pago
    // no lançamento (CR 107.3h), porque aqui a cláusula "where x is" já amarra
    // o valor. Entra ANTES de "plus" porque a contagem que ela define pode ela
    // mesma somar dois conjuntos ("X is the number of Forests you control plus
    // the number of Mountains you control"), e cortar por "plus" primeiro
    // fatiaria a cláusula "where x is" ao meio.
    if let Some(rest) = t.strip_prefix("x, where x is ") {
        return Some(parse_amount(rest));
    }
    // "1 plus the number of lands you control" e "the number of Forests you
    // control plus the number of Treefolk you control": soma de duas parcelas
    // que já são quantidade cada uma. Vem antes de tudo porque "plus" separa a
    // frase inteira, e qualquer outro reconhecedor leria só a primeira metade.
    if let Some((head, tail)) = t.split_once(" plus ") {
        return Some(sum_of(head, tail));
    }
    // "the number of cards in your hand minus 4" (Ivory Tower, Black Vise, The
    // Archimandrite) e "three minus X" (Slumbering Trudge): a mesma soma de
    // duas parcelas de `sum_of`, com o sinal invertido — `Value::Sub` já existe
    // no IR, faltava só o vocabulário. Vem na MESMA posição de "plus", pelo
    // mesmo motivo: cortar a frase inteira antes de qualquer prefixo genérico
    // ("the number of ", mais abaixo) tentar consumi-la primeiro e sobrar
    // "cards in your hand minus 4" para o analisador de zona, que não sabe de
    // subtração e reprova com o motivo errado (substantivo 'in'). (29/08/2026)
    if let Some((head, tail)) = t.split_once(" minus ") {
        return Some(difference_of(head, tail));
    }
    if let Some(rest) = t.strip_prefix("twice ") {
        let inner = parse_amount(rest);
        return Some(inner.map(|v| Value::Mul(Box::new(Value::Const(2)), Box::new(v))));
    }
    // "two times x, where x is..." — a mesma multiplicação de "twice ", só
    // escrita por extenso com o multiplicador antes de "times". Generaliza em
    // vez de crescer uma lista de sinônimos porque o oráculo varia o número
    // livremente ("three times", "four times"...) e o texto que a carta usa é
    // sempre <número> + "times" + quantidade. (28/08/2026)
    if let Some((num_word, rest)) = t.split_once(" times ") {
        if let Some(n) = parse_word_number(num_word) {
            let inner = parse_amount(rest);
            return Some(inner.map(|v| Value::Mul(Box::new(Value::Const(n)), Box::new(v))));
        }
    }
    if t == "your life total" {
        return Some(Ok(Value::LifeOf(PlayerRef::You)));
    }
    if let Some(found) = characteristic_of(t) {
        return Some(Ok(found));
    }
    if let Some(found) = that_quantity(t) {
        return Some(found);
    }
    // "equal to" é conectivo, não quantidade: quem escreve "damage equal to the
    // number of X" quer o mesmo valor de quem escreve "the number of X". "the
    // total number of" é o mesmo conectivo por extenso — Multani e os dois
    // Werewolf de Ancient Hunger/Lore somam TODAS as mãos, e a soma já é o
    // comportamento de `count_of`/`CardsInHandOf` para zona sem dono restrito
    // (a mesma conta de "cards in all hands"); "total" não muda o conjunto,
    // só enfatiza que ele atravessa jogadores. (28/08/2026)
    let counted = t
        .strip_prefix("the number of ")
        .or_else(|| t.strip_prefix("equal to the number of "))
        .or_else(|| t.strip_prefix("the total number of "))?;
    Some(count_of(counted))
}

/// "that many" / "that much" / "the life lost this way" / "the damage dealt
/// this way": o número que o PASSO ANTERIOR desta mesma resolução produziu
/// (CR 608.2h) — nunca recalculado, sempre o [`Value::ChosenNumber`] que
/// `engine/resolve.rs::note_produced` gravou.
///
/// As duas últimas formas são a MESMA referência de "that many", só com o
/// substantivo escrito por extenso em vez do pronome: "each opponent loses 1
/// life. You gain life equal to the life lost this way" (Subversion, Kokusho,
/// Exsanguinate...) amarra o ganho de vida ao que a frase anterior JÁ perdeu,
/// não a uma recontagem — e recontar seria errado quando o valor perdido é ele
/// mesmo dinâmico (`Malakir Bloodwitch`: "loses life equal to the number of
/// Vampires you control"). "the EXCESS damage dealt this way" fica de fora de
/// propósito: excesso é dano menos a resistência de quem o recebeu, uma conta
/// que `ChosenNumber` não faz — ele só devolve o que foi produzido, não uma
/// diferença. (28/08/2026)
///
/// Só é reconhecido quando [`allow_chosen_number`] já ligou o sinal para a
/// frase atual — ver o comentário dele. Sem o sinal, `None`: a chamadora cai
/// no motivo genérico `quantidade 'that many'`, o MESMO texto que já reprovava
/// antes desta função existir, porque a forma sem passo anterior (gatilho que
/// fala do próprio evento, "whenever you gain life, put that many counters")
/// não tem de onde tirar o número — quem produziu foi o EVENTO que disparou o
/// gatilho, não um passo desta resolução, e o motor não guarda isso em lugar
/// nenhum que `Value` alcance hoje.
///
/// "that many cards"/"that many card" chegam com o substantivo colado quando a
/// frase é recursiva por dentro de [`sum_of`] ("draw that many cards plus
/// one", Heartwarming Redemption): `parse_card_count` só descasca " cards" da
/// PONTA da frase inteira, e aqui a frase inteira é "that many cards plus
/// one", não "that many cards". Descascar de novo aqui, no ponto que os dois
/// caminhos atravessam, evita fazer o mesmo descascamento em cada chamadora.
///
/// "as many cards as they discarded this way" (Forget): a MESMA referência de
/// "the ... dealt this way" — o sufixo "this way" já é, neste arquivo, o sinal
/// de "o que o passo anterior produziu" — só com "as many ... as" no lugar de
/// "the" na frente. Casa por FORMATO ("as many " no início, " this way" no
/// fim), não por lista de verbos: o produzido é o mesmo valor não importa se a
/// carta descartou, moeu ou sacrificou, e o meio da frase ("as they discarded",
/// "as was milled") nunca muda o `Value` que sai daqui. (28/08/2026)
/// A forma "this way" (com o passo produtor escrito por extenso) só pode ser
/// [`Value::ChosenNumber`]: ela nomeia explicitamente algo que já aconteceu
/// NESTA resolução ("descartou desta forma", "foi causado desta forma"), e a
/// única fonte que essa referência conhece é `note_produced`. As formas
/// "that many"/"that much" sem "this way" são ambíguas — o mesmo texto serve
/// para "aquela quantidade que a frase anterior produziu" (Heartwarming
/// Redemption) e para "a magnitude do evento que disparou este gatilho"
/// (Boros Reckoner: "Whenever ~ is dealt damage, it deals that much damage to
/// any target" — sem frase anterior nenhuma produzindo nada). Por isso, só
/// para as formas bare, `chosen_number_available` vence quando os dois sinais
/// estão ligados (o passo produtor, quando existe, é mais específico e mais
/// próximo do texto que o pronome que a evento do disparo) e
/// `trigger_amount_available` é o fallback.
fn that_quantity(t: &str) -> Option<Parsed<Value>> {
    if matches!(t, "the life lost this way" | "the damage dealt this way")
        || (t.starts_with("as many ") && t.ends_with(" this way"))
    {
        return chosen_number_available().then_some(Ok(Value::ChosenNumber));
    }
    let bare = t.strip_suffix(" cards").or_else(|| t.strip_suffix(" card")).unwrap_or(t);
    if !matches!(bare, "that many" | "that much") {
        return None;
    }
    if chosen_number_available() {
        return Some(Ok(Value::ChosenNumber));
    }
    trigger_amount_available().then_some(Ok(Value::TriggerAmount))
}

// ---------------------------------------------------------------------------
// Sinal de "há passo anterior produtor" — ver `that_quantity`.
// ---------------------------------------------------------------------------

thread_local! {
    /// Verdadeiro só enquanto a frase que está sendo compilada É a segunda (ou
    /// além) de uma sequência cujo passo anterior já é um dos que
    /// `engine/resolve.rs::note_produced` cobre (comprar, descartar, moer,
    /// sacrificar, causar dano, ganhar/perder vida, criar ficha, pôr
    /// marcador). Quem liga é `effect::parse_effect_block`/`effect::then_sequence`,
    /// os dois pontos do compilador que montam uma sequência de frases da
    /// MESMA habilidade — nunca o disparo de um gatilho, que é outra
    /// resolução e não tem "passo anterior" nenhum aqui.
    static CHOSEN_NUMBER_SOURCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// RAII do sinal acima: liga na criação, e ao sair de escopo restaura o valor
/// de ANTES (não desliga direto) — frase composta pode aninhar duas sequências
/// ("A, then B. C, then that many D" não existe no oráculo, mas o guarda
/// aninhando certo custa uma linha e evita depender de isso nunca acontecer).
/// Espelha `TriggerAntecedent` em `selector.rs`, o mesmo padrão para o
/// pronome de gatilho.
pub(super) struct ChosenNumberSource(bool);

impl Drop for ChosenNumberSource {
    fn drop(&mut self) {
        CHOSEN_NUMBER_SOURCE.with(|cell| cell.set(self.0));
    }
}

pub(super) fn allow_chosen_number() -> ChosenNumberSource {
    let previous = CHOSEN_NUMBER_SOURCE.with(|cell| cell.replace(true));
    ChosenNumberSource(previous)
}

fn chosen_number_available() -> bool {
    CHOSEN_NUMBER_SOURCE.with(|cell| cell.get())
}

// ---------------------------------------------------------------------------
// Sinal de "o corpo deste gatilho tem magnitude de evento" — ver `that_quantity`.
// ---------------------------------------------------------------------------

thread_local! {
    /// Verdadeiro só enquanto a frase que está sendo compilada vive dentro do
    /// corpo de um gatilho cuja `TriggerCondition` grava a magnitude do evento
    /// em `TriggerContext::amount` (dano, marcador, vida — ver
    /// `trigger::trigger_carries_magnitude`). Quem liga é `trigger::parse_triggered`,
    /// antes de compilar o corpo; uma mágica solta, ou o corpo de um gatilho
    /// que não carrega magnitude, nunca vê este sinal ligado.
    static TRIGGER_AMOUNT_SOURCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// RAII do sinal acima — mesmo padrão de [`ChosenNumberSource`]/`TriggerAntecedent`
/// (`selector.rs`): liga na criação, restaura o valor de ANTES ao sair de
/// escopo (não desliga incondicionalmente, para gatilho aninhado dentro de
/// outro corpo não vazar o desligamento para fora).
pub(super) struct TriggerAmountSource(bool);

impl Drop for TriggerAmountSource {
    fn drop(&mut self) {
        TRIGGER_AMOUNT_SOURCE.with(|cell| cell.set(self.0));
    }
}

pub(super) fn allow_trigger_amount() -> TriggerAmountSource {
    let previous = TRIGGER_AMOUNT_SOURCE.with(|cell| cell.replace(true));
    TriggerAmountSource(previous)
}

fn trigger_amount_available() -> bool {
    TRIGGER_AMOUNT_SOURCE.with(|cell| cell.get())
}

/// "its power", "that creature's toughness", "~'s mana value" — característica
/// de um objeto que a frase já citou (CR 107.3, o "X" de valor característico).
///
/// O motor já sabe ler as três: `query::eval_value` resolve `Value::PowerOf`,
/// `ToughnessOf` e `ManaValueOf` sobre qualquer `ObjRef`. O que faltava era o
/// vocabulário — e, principalmente, **de quem** a característica é: recalcular
/// não é opção, o `ObjRef` tem de apontar para o objeto certo.
///
/// Só duas fontes de antecedente são alcançáveis daqui: a própria fonte ("~'s
/// power") e o objeto do gatilho ("whenever another creature you control
/// enters, you gain life equal to its toughness"). O terceiro caso do oráculo —
/// o ALVO escolhido na frase anterior ("destroy target artifact. you gain life
/// equal to its mana value") — precisa da lista de alvos, que não chega a este
/// arquivo; ele continua reprovando, e o ponto de costura está no relatório.
/// (24/08/2026)
fn characteristic_of(t: &str) -> Option<Value> {
    let (head, role) = split_genitive(t)?;
    let build: fn(ObjRef) -> Value = match role {
        "power" => Value::PowerOf,
        "toughness" => Value::ToughnessOf,
        "mana value" => Value::ManaValueOf,
        _ => return None,
    };
    let obj = match head {
        "~" => ObjRef::SelfObject,
        other => resolve_trigger_anaphora(other)?,
    };
    Some(build(obj))
}

/// "charge counters on ~", "oil counters on it", "page counters on that
/// creature" — quantas fichas de um tipo um objeto carrega (CR 122).
///
/// O léxico de tipo de marcador é o MESMO de `counters::counter_kind`, de
/// propósito: um marcador que a mesa não sabe colocar (ver a lista fechada lá)
/// também não pode ser contado aqui, porque contar algo que o motor nunca
/// aplicou seria mentir sobre o estado do jogo antes mesmo do bônus entrar em
/// jogo. `None` quer dizer "não é este sintagma" — nunca "marcador
/// desconhecido"; quem decide isso é `counters::counter_kind`.
fn counters_on(t: &str) -> Option<Value> {
    let (kind_word, target) =
        t.split_once(" counters on ").or_else(|| t.split_once(" counter on "))?;
    let kind = super::counters::counter_kind(kind_word)?;
    let obj = match target {
        "~" => ObjRef::SelfObject,
        other => resolve_trigger_anaphora(other)?,
    };
    Some(Value::CountersOn(obj, kind))
}

/// "target opponent **for each creature card in your graveyard**" (Lotleth
/// Giant), "target tapped creature **for each card you've drawn this turn**"
/// (Niko Aris): o texto real escreve a cláusula de contagem DEPOIS da vítima,
/// não depois do número — CR 608.2 continua mandando calcular na resolução,
/// só que a gramática inglesa prende a cláusula ao objeto, não ao valor.
///
/// Quem chama (`effect::damage`, e qualquer família futura que capture uma
/// vítima/objeto como sufixo de frase) recebe o texto SEM a cláusula e o
/// [`Value`] do conjunto contado; multiplicar pelo número já lido na frente é
/// responsabilidade de quem chama, porque a base varia por família (1 fixo em
/// "deals damage to X for each Y", N explícito em "put N counters on X for
/// each Y").
///
/// `None` quando não há " for each " no texto, ou quando o sintagma depois
/// dela não é um conjunto que [`count_of`] sabe contar — neste último caso a
/// chamadora NÃO deve prosseguir como se a cláusula não existisse (perderia a
/// multiplicação em silêncio); ela recusa a frase inteira.
pub(super) fn strip_trailing_for_each(text: &str) -> Option<(&str, Parsed<Value>)> {
    let (head, set) = text.split_once(" for each ")?;
    Some((head.trim_end(), count_of(set)))
}

/// "target creature, **where x is the number of Mountains you control**"
/// (Chain Reaction, Scourge of Valkas, Galvanic Bombardment): a mesma
/// gramática de [`parse_dynamic_amount`]'s "x, where x is ..." — a carta
/// define X na MESMA frase — só que aqui a cláusula gruda no fim da VÍTIMA
/// que a família de dano capturou como sufixo, não no valor. `victim` sai sem
/// a cláusula; o valor de X sai por conta de quem chama (`parse_amount` no
/// texto da cláusula), porque só ela sabe se o "x" da frente era mesmo
/// [`Value::X`] sozinho (a única forma que uma cláusula "where x is" tem como
/// substituir sem ambiguidade — "2 plus x, where x is..." teria dois "x"
/// candidatos e nenhuma gramática aqui decide qual).
///
/// `None` quando não há ", where x is " no texto — a chamadora segue com a
/// vítima como está.
pub(super) fn strip_trailing_where_x_is(text: &str) -> Option<(&str, &str)> {
    let (head, phrase) = text.split_once(", where x is ")?;
    Some((head.trim_end(), phrase))
}

/// "X" solto no texto: palavra "x" inteira (não o "x" de "max" nem de "+x/+x"
/// colado em sinal, que é uma palavra só para o recorte por não-alfanumérico).
fn has_loose_x(piece: &str) -> bool {
    piece.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "x")
}

/// "deals X damage to any target and you gain X life, where X is the number of
/// creatures you control" (Harsh Sustenance, Camaraderie, Champion of Dusk...):
/// UMA cláusula "where X is" define o X de VÁRIAS orações do período.
///
/// Quem corta o período em orações (`and_sequence`, o despachante de jogador, a
/// cadeia de vítimas do dano) compila cada uma sozinha, e só a última carrega o
/// "where X is": as anteriores liam `Value::X`, o X PAGO, que numa carta sem
/// `{X}` no custo vale zero. A carta compilava e o dano/compra/perda ficava em 0
/// sem aviso. Reescreve cada "x damage/life/cards" da cabeça para a forma "…
/// equal to <quantidade>" que os reconhecedores de quantidade já leem, e tira a
/// cláusula; daí cada oração se basta.
///
/// `Ok(None)` quando só UMA oração cita o X (o caminho de sempre cobre) ou não há
/// "where X is". `Err` quando mais de uma oração cita o X e a reescrita não
/// alcança todas ("+X/+0 … e -0/-X …" de Gloom Ripper) ou a definição tem " and "
/// / " to " por dentro (o corte posterior a partiria): reprovar é a resposta
/// honesta, o IR errado compilaria com o X pago.
pub(super) fn bind_shared_x(s: &str) -> Parsed<Option<String>> {
    let Some((head, phrase)) = s.split_once(", where x is ") else {
        return Ok(None);
    };
    let pieces = head.split(" and ").flat_map(|p| p.split(", ")).filter(|p| has_loose_x(p)).count();
    if pieces < 2 {
        return Ok(None);
    }
    let reason = || Unsupported::new(format!("X compartilhado entre orações '{}'", super::text::trim_for_reason(phrase)));
    if phrase.contains(" and ") || phrase.contains(" to ") {
        return Err(reason());
    }
    let equal = format!("equal to {phrase}");
    // O espaço na frente faz o recorte casar só palavra inteira ("max life" não).
    let padded = format!(" {head} ");
    let rewritten = padded
        .replace(" x damage ", &format!(" damage {equal} "))
        .replace(" x life ", &format!(" life {equal} "))
        .replace(" x cards ", &format!(" cards {equal} "))
        .replace(" x card ", &format!(" card {equal} "));
    let rewritten = rewritten.trim().to_string();
    if has_loose_x(&rewritten) {
        return Err(reason());
    }
    Ok(Some(rewritten))
}

fn sum_of(head: &str, tail: &str) -> Parsed<Value> {
    let a = parse_amount(head)?;
    let b = parse_amount(tail)?;
    Ok(Value::Add(Box::new(a), Box::new(b)))
}

/// A metade subtrativa de [`sum_of`]. As duas parcelas continuam
/// independentes: se qualquer lado não for uma quantidade que o IR expressa
/// (ex.: "its toughness" sem antecedente), a subtração inteira reprova — nunca
/// aproxima descartando o lado que falhou.
fn difference_of(head: &str, tail: &str) -> Parsed<Value> {
    let a = parse_amount(head)?;
    let b = parse_amount(tail)?;
    Ok(Value::Sub(Box::new(a), Box::new(b)))
}

/// "cards in your hand", "creatures you control", "creature cards in your
/// graveyard", "creatures on the battlefield".
fn count_of(phrase: &str) -> Parsed<Value> {
    // Apóstrofo tipográfico do oráculo normalizado uma vez só: sem isto,
    // "in each opponent's graveyard" casaria em metade das coleções e falharia
    // na outra metade, pela grafia do apóstrofo e por mais nada.
    let normalized = phrase.replace('\u{2019}', "'");
    let phrase = normalized.as_str();
    // "charge counters on ~" / "oil counters on it": marcador, não objeto —
    // vem ANTES do resto porque "counters on X" nunca é sintagma de zona nem
    // de seletor, e cairia no motivo genérico de substantivo se chegasse lá.
    // O motor já lê `Value::CountersOn` (camada 7c soma o bônus); faltava só
    // o vocabulário. (28/08/2026)
    if let Some(found) = counters_on(phrase) {
        return Ok(found);
    }
    // Zona escrita no fim do sintagma. Sem separá-la aqui, "graveyard" chegaria
    // ao analisador de substantivo e viraria filtro de subtipo — um conjunto
    // que nunca casa, e uma carta jogável que conta sempre zero.
    //
    // Antes de 24/08/2026 só o cemitério tinha entrada aqui, e mão e biblioteca
    // caíam no analisador de substantivo com o motivo absurdo `substantivo
    // 'in'`. O motor sempre soube contar nas três: `query::zones_in_scope`
    // resolve `ZoneScope::Hand` e `Library` do mesmo jeito que `Graveyard`, e
    // `owner_scope` em zona privada testa o DONO (CR 108.4).
    for (suffix, zone, owner) in ZONE_SUFFIXES {
        let Some(head) = phrase.strip_suffix(suffix) else { continue };
        let filter = parse_card_filter(head)?;
        // "the number of cards in your hand" tem valor próprio no IR e é o que
        // o motor já emitia; manter as duas formas produzindo IR diferente para
        // o MESMO conjunto seria abrir espaço para elas divergirem.
        if *zone == ZoneScope::Hand && filter == Filter::Any {
            if let Some(who) = owner {
                return Ok(Value::CardsInHandOf(who.clone()));
            }
        }
        return Ok(Value::Count(Selector {
            zone: *zone,
            filter,
            owner_scope: owner.clone(),
            max: None,
        }));
    }
    // "in their hand"/"in their graveyard"/"in their library": a MESMA família
    // acima, dono por PRONOME em vez de "your"/"an opponent's" fixo — "the
    // number of cards in their hand minus 4" (Viseling). `ZONE_SUFFIXES` é
    // tabela estática porque o dono de cada entrada é uma constante; aqui o
    // dono só existe em tempo de compilação via `player_count_antecedent`
    // (`selector.rs`, ligado por `trigger::parse_triggered` para o corpo
    // inteiro, ou por `effect_player::parse_player_sentence` para o sujeito
    // desta frase), e por isso fica fora da tabela, não dentro dela. Sem
    // antecedente ligado a frase não casa — cai para o resto de `count_of`,
    // que reprova pelo motivo de sempre, nunca inventa dono. (30/08/2026)
    for (suffix, zone) in
        [(" in their hand", ZoneScope::Hand), (" in their graveyard", ZoneScope::Graveyard), (" in their library", ZoneScope::Library)]
    {
        let Some(head) = phrase.strip_suffix(suffix) else { continue };
        let Some(who) = player_count_antecedent() else { continue };
        let filter = parse_card_filter(head)?;
        if zone == ZoneScope::Hand && filter == Filter::Any {
            return Ok(Value::CardsInHandOf(who));
        }
        return Ok(Value::Count(Selector { zone, filter, owner_scope: Some(who), max: None }));
    }
    // "on the battlefield" é a zona padrão do seletor e não restringe dono:
    // dizê-lo ou calar equivale, e o sintagma que sobra é o mesmo.
    let phrase = phrase.strip_suffix(" on the battlefield").unwrap_or(phrase);
    parse_selector_phrase(phrase).map(Value::Count)
}

/// Sufixo de zona -> zona e dono. Ordem importa só entre sufixos em que um é
/// cauda do outro; fora disso a lista é um léxico e cresce por linha.
const ZONE_SUFFIXES: &[(&str, ZoneScope, Option<PlayerRef>)] = &[
    (" in your graveyard", ZoneScope::Graveyard, Some(PlayerRef::You)),
    (" in all graveyards", ZoneScope::Graveyard, None),
    (" in each graveyard", ZoneScope::Graveyard, None),
    (" in each player's graveyard", ZoneScope::Graveyard, None),
    (" in an opponent's graveyard", ZoneScope::Graveyard, Some(PlayerRef::Opponents)),
    (" in each opponent's graveyard", ZoneScope::Graveyard, Some(PlayerRef::Opponents)),
    (" in your opponents' graveyards", ZoneScope::Graveyard, Some(PlayerRef::Opponents)),
    (" in your hand", ZoneScope::Hand, Some(PlayerRef::You)),
    (" in all hands", ZoneScope::Hand, None),
    // Mesmo conjunto de "in all hands" — Multani e os dois Werewolf de
    // Ancient Hunger/Lore escrevem por extenso ("all players' hands"), e o
    // dono `None` já soma toda mesa do mesmo jeito.
    (" in all players' hands", ZoneScope::Hand, None),
    (" in each player's hand", ZoneScope::Hand, None),
    (" in your library", ZoneScope::Library, Some(PlayerRef::You)),
    (" in all libraries", ZoneScope::Library, None),
    (" in each player's library", ZoneScope::Library, None),
    (" in exile", ZoneScope::Exile, None),
];

/// "creature cards" -> criatura; "cards" -> qualquer.
///
/// O substantivo "card" não filtra nada sozinho e não é subtipo. Deixá-lo
/// chegar ao analisador de sintagma daria `HasSubtype("Card")`, filtro que
/// nunca casa — por isso ele é exigido e descartado aqui.
pub(super) fn parse_card_filter(phrase: &str) -> Parsed<Filter> {
    let p = phrase.trim();
    if matches!(p, "card" | "cards") {
        return Ok(Filter::Any);
    }
    let head = p
        .strip_suffix(" cards")
        .or_else(|| p.strip_suffix(" card"))
        .ok_or_else(|| Unsupported::new(format!("sintagma de carta '{p}'")))?;
    if let Ok(found) = parse_filter_phrase(head) {
        return Ok(found.filter);
    }
    // Sintagma só de adjetivo — "historic cards", "nonland cards". Tirado o
    // substantivo "card", o que sobra não descreve conjunto sozinho e
    // `parse_noun_group` reprova de propósito: é essa reprovação que faz
    // "attacking or blocking creature" repor o substantivo compartilhado. Aqui
    // o substantivo existe, foi só descartado acima, então repô-lo é o
    // conserto certo — e "card" é `Filter::Any`, então nada é acrescentado ao
    // conjunto. (24/08/2026)
    parse_filter_phrase(&format!("{head} card")).map(|f| f.filter)
}

/// "a card" / "two cards" / "x cards" / "a card for each creature you control"
pub(super) fn parse_card_count(text: &str) -> Parsed<Value> {
    let t = text.trim().trim_end_matches(" at random").trim();
    // "X cards, where X is the number of Bobbleheads you control" (Draw X
    // cards.../Mill X cards...): a MESMA construção de `parse_dynamic_amount`
    // para "x, where x is", só com o substantivo colado ao "x" em vez de
    // sozinho — porque aqui quem chama já sabe que o efeito é de carta e quer
    // a contagem, não o valor cru. Vem antes de tudo porque a vírgula corta a
    // frase em duas cláusulas que nenhum outro ramo abaixo separa; se a
    // cabeça não for exatamente "x"/"x cards"/"x card", a frase tem outra
    // coisa no meio (ex.: "x cards and you lose x life, where x is...") e
    // aceitar só a cabeça compraria a carta e perderia o resto em silêncio —
    // por isso reprova, em vez de cair no `parse_amount` genérico de baixo.
    // (28/08/2026)
    if let Some((head, count_phrase)) = t.split_once(", where x is ") {
        let bare = head.strip_suffix(" cards").or_else(|| head.strip_suffix(" card")).unwrap_or(head);
        if bare == "x" {
            return parse_amount(count_phrase);
        }
        return Err(Unsupported::new(format!("quantidade '{t}'")));
    }
    // "discard your hand" (CR 701.8) não diz número: a quantidade é o tamanho
    // da mão no momento da resolução, que é exatamente `CardsInHandOf`. Fixar
    // um número aqui descartaria cartas a menos — ou a mais — dependendo do
    // turno. (24/08/2026)
    //
    // "discard all the cards in your hand" é a MESMA instrução por extenso —
    // Tolarian Winds, Decaying Time Loop, Heartwarming Redemption e toda a
    // família "descarte a mão, então compre aquela quantidade" usam esta
    // forma, não a curta. Duas frases, um valor só: `CardsInHandOf` já é
    // recalculado na hora do descarte (resolve.rs), então "all the cards"
    // não precisa de contagem própria — é a mesma garantia da forma curta.
    // (24/08/2026)
    if matches!(t, "your hand" | "all the cards in your hand") {
        return Ok(Value::CardsInHandOf(PlayerRef::You));
    }
    // "for each" multiplica a compra pelo tamanho de um conjunto; com o número
    // da frente sendo 1, a compra É o tamanho do conjunto, que é a única forma
    // que o IR expressa sem multiplicação implícita.
    if let Some((head, set)) = t.split_once(" for each ") {
        if parse_card_count(head)? != Value::Const(1) {
            return Err(Unsupported::new(format!("quantidade '{t}'")));
        }
        return count_of(set);
    }
    if let Some((head, counted)) = t.split_once(" equal to ") {
        if !matches!(head, "cards" | "card") {
            return Err(Unsupported::new(format!("quantidade '{t}'")));
        }
        return parse_amount(counted);
    }
    let head = t.strip_suffix(" cards").or_else(|| t.strip_suffix(" card")).unwrap_or(t);
    parse_amount(head)
}

/// "two creatures" -> (2, "creatures"); "a creature" -> (1, "creature").
pub(super) fn split_count(phrase: &str) -> (u8, &str) {
    match phrase.split_once(' ') {
        Some((head, rest)) => match parse_word_number(head).and_then(|n| u8::try_from(n).ok()) {
            Some(n) => (n, rest),
            None => (1, phrase),
        },
        None => (1, phrase),
    }
}

/// "+1/+1 until end of turn" -> (1, 1); "-2/-0" -> (-2, 0).
fn parse_pt_bonus(text: &str) -> Option<(i32, i32)> {
    let token = text.split_whitespace().next()?;
    let (p, t) = token.split_once('/')?;
    Some((signed(p)?, signed(t)?))
}

/// Igual a `parse_pt_bonus`, mas exige que o bônus seja a frase inteira.
///
/// "Nonartifact creatures get +2/+2 **as long as they all share a color**" tem
/// uma condição que o parser não lê; aceitar o +2/+2 sozinho seria imprimir uma
/// carta mais forte que a de verdade.
pub(super) fn parse_whole_pt_bonus(text: &str) -> Option<(i32, i32)> {
    let t = text.trim();
    if t.split_whitespace().count() != 1 {
        return None;
    }
    parse_pt_bonus(t)
}

/// Sinal isolado de um bônus de P/T em X: "+x" e "-x" apontam para a
/// magnitude escolhida em algum lugar da frase; "+0"/"-0" não têm X nenhum e
/// valem zero (Rookie Mistake tem os dois lados assim: "+0/+2").
#[derive(Clone, Copy)]
enum PtSign {
    Plus,
    Minus,
    Zero,
}

fn parse_pt_sign(tok: &str) -> Option<PtSign> {
    match tok {
        "+x" => Some(PtSign::Plus),
        "-x" => Some(PtSign::Minus),
        "+0" | "-0" => Some(PtSign::Zero),
        _ => None,
    }
}

fn signed_pt_value(sign: PtSign, magnitude: &Value) -> Value {
    match sign {
        PtSign::Zero => Value::Const(0),
        PtSign::Plus => magnitude.clone(),
        PtSign::Minus => Value::Neg(Box::new(magnitude.clone())),
    }
}

/// Igual a `parse_whole_pt_bonus`, mas para o lado simbólico: "+x/+x",
/// "+x/-x", "+0/+x" — sempre a frase inteira, pelo mesmo motivo do numérico.
fn parse_symbolic_pt_bonus(text: &str) -> Option<(PtSign, PtSign)> {
    let t = text.trim();
    if t.split_whitespace().count() != 1 {
        return None;
    }
    let (p, q) = t.split_once('/')?;
    Some((parse_pt_sign(p)?, parse_pt_sign(q)?))
}

/// "+3/+3 until end of turn" -> `(Const(3), Const(3), EndOfTurn)`.
/// "+x/+x until end of turn, where x is the number of creatures you control"
/// -> `(Count(...), Count(...), EndOfTurn)`.
/// "+x/+0 until end of turn" (sem "where") -> `(X, Const(0), EndOfTurn)`: sem
/// cláusula local o "x" só pode ser o X pago no lançamento (CR 107.3h) — é o
/// único X que uma frase sem "where x is" tem como citar.
///
/// `None` = a frase não tem esta forma (nem duração, nem bônus reconhecível).
/// `Some(Err(_))` = tem a forma, mas a cláusula "where x is" descreve uma
/// contagem que o IR não expressa — reprovar aqui é o comportamento certo:
/// devolver `None` deixaria outro reconhecedor ler a mesma frase pela metade.
pub(super) fn parse_pt_bonus_with_duration(text: &str) -> Option<Parsed<(Value, Value, Duration)>> {
    let (head, magnitude_phrase) = match text.split_once(" until end of turn, where x is ") {
        Some((head, mag)) => (head, Some(mag)),
        None => (text.strip_suffix(" until end of turn")?, None),
    };
    if let Some((p, q)) = parse_whole_pt_bonus(head) {
        return Some(Ok((Value::Const(p), Value::Const(q), Duration::EndOfTurn)));
    }
    let (sign_p, sign_q) = parse_symbolic_pt_bonus(head)?;
    let magnitude = match magnitude_phrase {
        Some(phrase) => match parse_amount(phrase) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        },
        None => Value::X,
    };
    Some(Ok((
        signed_pt_value(sign_p, &magnitude),
        signed_pt_value(sign_q, &magnitude),
        Duration::EndOfTurn,
    )))
}

// ---------------------------------------------------------------------------
// P/T característico (CR 208.2) — a linha de `*`
// ---------------------------------------------------------------------------

/// Números de P/T impressos na carta. `None` no lado que a carta imprime como
/// `*`: ali não existe número até o texto dizer de onde ele vem.
#[derive(Clone, Copy, Default)]
pub(super) struct PrintedPt {
    power: Option<i32>,
    toughness: Option<i32>,
}

impl PrintedPt {
    pub(super) fn read(power: Option<&str>, toughness: Option<&str>) -> PrintedPt {
        PrintedPt { power: fixed_number(power), toughness: fixed_number(toughness) }
    }
}

fn fixed_number(text: Option<&str>) -> Option<i32> {
    text.and_then(|t| t.trim().parse::<i32>().ok())
}

/// `*`, `1+*`, `*+1` — poder ou resistência que a carta não imprime como
/// número. `*²`, `∞` e `?` ficam de fora: não são soma de dígitos, e nenhuma
/// habilidade característica do catálogo os define.
pub(super) fn is_variable_pt(text: &str) -> bool {
    let t = text.trim();
    t.contains('*') && t.chars().all(|c| c == '*' || c == '+' || c.is_ascii_digit())
}

pub(super) fn defines_characteristic_pt(ability: &Ability) -> bool {
    matches!(ability, Ability::Static(s) if matches!(s.modification, StaticMod::CharacteristicPT(_, _)))
}

/// "~'s power and toughness are each equal to the number of creatures you
/// control" — a habilidade que dá valor ao `*` da linha de P/T (CR 208.2).
///
/// Ela não é efeito nem gatilho: é característica, e por isso é reconhecida
/// antes do desvio entre mágica e permanente. `None` quer dizer "não é esta
/// frase"; `Err` quer dizer que é ela e a contagem não cabe no IR — e aí a
/// carta fica de fora, porque um `*` sem definição entraria como 0/0 e morreria
/// na primeira checagem de estado.
pub(super) fn characteristic_pt(
    lower: &str,
    original: &str,
    printed: PrintedPt,
) -> Parsed<Option<Ability>> {
    let Some(rest) = lower.strip_prefix("~'s ").or_else(|| lower.strip_prefix("~\u{2019}s "))
    else {
        return Ok(None);
    };
    let sides = if let Some(a) = rest.strip_prefix("power and toughness are each equal to ") {
        both_sides(a)
    } else if let Some(a) = rest.strip_prefix("power is equal to ") {
        power_side(a, printed)
    } else if let Some(a) = rest.strip_prefix("toughness is equal to ") {
        toughness_side(a, printed)
    } else {
        return Ok(None);
    };
    let (power, toughness) = sides?;
    Ok(Some(Ability::Static(StaticAbility {
        condition: Condition::Always,
        // A camada 7a lê esta habilidade do próprio objeto e ignora `affects`
        // (CR 604.3): a característica é intrínseca, não um efeito que alcança
        // outros permanentes. O seletor está aqui só porque o tipo exige um.
        affects: Selector::battlefield(Filter::IsSelf),
        modification: StaticMod::CharacteristicPT(power, toughness),
        text: original.to_string(),
    })))
}

fn both_sides(amount: &str) -> Parsed<(Value, Value)> {
    let v = parse_amount(amount)?;
    Ok((v.clone(), v))
}

fn power_side(amount: &str, printed: PrintedPt) -> Parsed<(Value, Value)> {
    // "…and its toughness is equal to that number plus 1": a resistência é a
    // MESMA contagem somada de um, não uma contagem própria. Lida como duas
    // contagens independentes, um Tarmogoyf com o cemitério mudando entre as
    // duas leituras teria resistência incoerente com o poder.
    if let Some((head, plus)) = amount.split_once(" and its toughness is equal to that number plus ")
    {
        let v = parse_amount(head)?;
        let n = parse_word_number(plus)
            .ok_or_else(|| Unsupported::new(format!("quantidade '{plus}'")))?;
        return Ok((v.clone(), Value::Add(Box::new(v), Box::new(Value::Const(n)))));
    }
    let v = parse_amount(amount)?;
    let toughness = printed
        .toughness
        .ok_or_else(|| Unsupported::new("resistência sem número impresso nem definição"))?;
    Ok((v, Value::Const(toughness)))
}

fn toughness_side(amount: &str, printed: PrintedPt) -> Parsed<(Value, Value)> {
    let v = parse_amount(amount)?;
    let power = printed
        .power
        .ok_or_else(|| Unsupported::new("poder sem número impresso nem definição"))?;
    Ok((Value::Const(power), v))
}

pub(super) fn signed(text: &str) -> Option<i32> {
    let t = text.trim();
    let (sign, digits) = match t.strip_prefix('+') {
        Some(d) => (1, d),
        None => match t.strip_prefix('-') {
            Some(d) => (-1, d),
            None => (1, t),
        },
    };
    digits.parse::<i32>().ok().map(|n| n * sign)
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

/// Ficam aqui, e não em `super::tests`, pelo mesmo motivo que os de `effect`:
/// com várias sessões editando o compilador ao mesmo tempo, duas anexando no
/// fim do mesmo `tests.rs` de 80 KB é conflito garantido. (24/08/2026)
#[cfg(test)]
mod quantidade_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::types::CardType;

    fn valor(text: &str) -> Value {
        parse_amount(text).expect("quantidade não reconhecida")
    }

    /// Mão, biblioteca e cemitério são a MESMA construção para o motor
    /// (`query::zones_in_scope`), e antes de 24/08/2026 só o cemitério tinha
    /// entrada no léxico: "cards in your library" caía no analisador de
    /// substantivo e reprovava com o motivo absurdo `substantivo 'in'`.
    #[test]
    fn contagem_por_zona_cobre_mao_biblioteca_e_cemiterio() {
        assert_eq!(
            valor("the number of cards in your library"),
            Value::Count(Selector {
                zone: ZoneScope::Library,
                filter: Filter::Any,
                owner_scope: Some(PlayerRef::You),
                max: None,
            })
        );
        assert_eq!(
            valor("the number of creature cards in your graveyard"),
            Value::Count(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::HasType(CardType::Creature),
                owner_scope: Some(PlayerRef::You),
                max: None,
            })
        );
    }

    /// A mão continua com valor próprio no IR: duas construções para o mesmo
    /// conjunto ficariam livres para divergir, e é o `CardsInHandOf` que o
    /// motor já emitia.
    #[test]
    fn mao_sem_filtro_continua_sendo_cards_in_hand_of() {
        assert_eq!(valor("the number of cards in your hand"), Value::CardsInHandOf(PlayerRef::You));
        assert_eq!(parse_card_count("your hand").expect("mão"), Value::CardsInHandOf(PlayerRef::You));
    }

    /// "its power" sem antecedente não é aproximável: sem saber de quem é o
    /// poder, qualquer `ObjRef` é chute. Reprovar é a resposta certa.
    #[test]
    fn caracteristica_sem_antecedente_reprova() {
        assert!(parse_amount("its power").is_err());
        assert!(parse_amount("that creature's toughness").is_err());
    }

    /// Com o antecedente do gatilho ligado, "its toughness" e "that creature's
    /// toughness" apontam para o MESMO objeto — o do evento. É o que faz
    /// "whenever another creature you control enters, you gain life equal to
    /// its toughness" ler a criatura que entrou, e não a fonte.
    #[test]
    fn caracteristica_com_antecedente_de_gatilho() {
        let _guard = super::super::selector::push_trigger_antecedent("creature permanent".into());
        assert_eq!(valor("its toughness"), Value::ToughnessOf(ObjRef::TriggerObject));
        assert_eq!(valor("that creature's toughness"), Value::ToughnessOf(ObjRef::TriggerObject));
        assert_eq!(valor("its power"), Value::PowerOf(ObjRef::TriggerObject));
        assert_eq!(valor("its mana value"), Value::ManaValueOf(ObjRef::TriggerObject));
        // "~'s power" não depende de antecedente nenhum: a fonte é ela mesma.
        assert_eq!(valor("~'s power"), Value::PowerOf(ObjRef::SelfObject));
    }

    /// "historic" e outros adjetivos sozinhos passam a descrever conjunto de
    /// CARTA porque o substantivo "card" foi descartado uma linha acima — não
    /// porque `parse_noun_group` tenha afrouxado (ele não pode: é a reprovação
    /// dele que repõe o substantivo compartilhado de "attacking or blocking
    /// creature").
    #[test]
    fn sintagma_de_carta_so_com_adjetivo() {
        assert_eq!(
            parse_card_filter("historic cards").expect("sintagma"),
            Filter::And(vec![
                Filter::Or(vec![
                    Filter::HasType(CardType::Artifact),
                    Filter::HasSupertype(mtg_core::types::Supertype::Legendary),
                    Filter::HasSubtype("Saga".to_string()),
                ]),
                Filter::Any,
            ])
        );
    }

    /// "that many"/"that much" (CR 608.2h): SEM o sinal de `allow_chosen_number`
    /// ligado, `parse_amount` recusa com o MESMO motivo genérico de antes desta
    /// rodada — "whenever you gain life, put that many counters" não tem passo
    /// anterior nesta resolução de onde tirar o número (o número está no
    /// EVENTO que disparou o gatilho, que o motor não expõe como `Value`
    /// hoje), e aceitar em silêncio compraria/ganharia zero sem avisar.
    #[test]
    fn that_many_sem_sinal_continua_reprovando() {
        let erro = parse_amount("that many").unwrap_err();
        assert_eq!(erro.reason, "quantidade 'that many'");
        assert!(parse_amount("that much").is_err());
    }

    /// Com o sinal ligado (o que `effect::parse_effect_block`/`then_sequence`
    /// fazem depois de uma frase produtora), as duas formas — e a forma com o
    /// substantivo colado que `sum_of` produz recursivamente ("that many
    /// cards plus one", Heartwarming Redemption) — viram `ChosenNumber`.
    #[test]
    fn that_many_com_sinal_vira_chosen_number() {
        let _guard = allow_chosen_number();
        assert_eq!(valor("that many"), Value::ChosenNumber);
        assert_eq!(valor("that much"), Value::ChosenNumber);
        assert_eq!(valor("that many cards"), Value::ChosenNumber);
        assert_eq!(
            valor("that many cards plus one"),
            Value::Add(Box::new(Value::ChosenNumber), Box::new(Value::Const(1)))
        );
    }

    /// "as many cards as they discarded this way" (Forget: "Target player
    /// discards two cards, then draws as many cards as they discarded this
    /// way."): a mesma referência de "the ... dealt this way", generalizada
    /// pelo FORMATO da frase ("as many " + " this way"), não por um verbo
    /// específico — o texto real usa "discarded", mas a mesma forma serve para
    /// "milled"/"exiled"/qualquer passo produtor anterior.
    #[test]
    fn as_many_x_as_y_this_way_vira_chosen_number_so_com_sinal_ligado() {
        assert!(parse_amount("as many cards as they discarded this way").is_err());
        let _guard = allow_chosen_number();
        assert_eq!(valor("as many cards as they discarded this way"), Value::ChosenNumber);
    }

    /// "as many times as you choose" (Dance with Calamity, Lim-Dûl's Vault):
    /// não termina em " this way" — é o contador de REPETIÇÃO de um loop, algo
    /// que este arquivo não resolve e que não pode ser confundido com a
    /// referência ao passo anterior só por começar com "as many ".
    #[test]
    fn as_many_sem_this_way_nao_e_comigo() {
        let _guard = allow_chosen_number();
        assert!(parse_amount("as many times as you choose").is_err());
    }

    /// O sinal é um RAII de pilha, não uma trava: sair do escopo restaura o
    /// valor de ANTES, não desliga incondicionalmente — do jeito que
    /// `TriggerAntecedent` já funciona em `selector.rs` para o pronome de
    /// gatilho. Sem isto, uma frase produtora aninhada dentro de outra
    /// deixaria o sinal ligado por engano depois de sair do escopo interno.
    #[test]
    fn sinal_restaura_o_valor_de_fora_ao_sair_do_escopo() {
        let _fora = allow_chosen_number();
        assert!(chosen_number_available());
        {
            let _dentro = allow_chosen_number();
            assert!(chosen_number_available());
        }
        assert!(chosen_number_available(), "saiu do escopo interno, o de fora continua ligado");
    }

    /// "X, where X is <contagem>" (Oath of Jace: "scry X, where X is the
    /// number of planeswalkers you control"): a carta define a variável e a lê
    /// na MESMA frase, e o valor é exatamente essa contagem — nunca o X pago no
    /// lançamento (CR 107.3h), porque a cláusula "where x is" já amarra o
    /// valor ali mesmo. (28/08/2026)
    #[test]
    fn x_definido_na_propria_frase_vira_a_contagem_que_o_define() {
        assert_eq!(
            valor("x, where x is the number of planeswalkers you control"),
            Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::HasType(CardType::Planeswalker),
                owner_scope: Some(PlayerRef::You),
                max: None,
            })
        );
    }

    /// A frase composta de Corpse Augur ("x cards and you lose x life, where x
    /// is...") continua reprovando: ela não COMEÇA com "x, where x is " — tem
    /// "cards and you lose x life" pelo meio, sinal de duas cláusulas que este
    /// arquivo não separa (isso é trabalho de `effect`/`effect_player`).
    /// Aceitar só a metade da frente aqui compraria a carta e perderia a perda
    /// de vida em silêncio, exatamente o erro que a regra de ouro proíbe.
    /// (28/08/2026)
    #[test]
    fn x_onde_x_nao_rouba_frase_composta_com_and() {
        let erro = parse_amount(
            "x cards and you lose x life, where x is the number of creature cards in target player's graveyard",
        )
        .unwrap_err();
        assert!(erro.reason.starts_with("quantidade '"), "motivo inesperado: {}", erro.reason);
    }

    /// "the life lost this way" / "the damage dealt this way" (Subversion,
    /// Kokusho, Creeping Bloodsucker): a MESMA referência de "that many", só
    /// com o substantivo escrito por extenso — "each opponent loses 1 life.
    /// You gain life equal to the life lost this way" amarra o ganho ao que a
    /// frase anterior JÁ perdeu, e isso importa quando o valor perdido é
    /// dinâmico (Malakir Bloodwitch perde vida igual ao número de Vampiros).
    /// Sem o sinal de passo anterior, continua reprovando pelo MESMO motivo
    /// genérico de antes — não existe caminho silencioso. (28/08/2026)
    #[test]
    fn vida_ou_dano_desta_vez_vira_chosen_number_so_com_sinal_ligado() {
        assert!(parse_amount("the life lost this way").is_err());
        assert!(parse_amount("the damage dealt this way").is_err());
        let _guard = allow_chosen_number();
        assert_eq!(valor("the life lost this way"), Value::ChosenNumber);
        assert_eq!(valor("the damage dealt this way"), Value::ChosenNumber);
    }

    /// "the EXCESS damage dealt this way" (Razor Rings, Overwhelming Victory)
    /// fica de fora de propósito: excesso é dano menos a resistência de quem o
    /// recebeu, uma diferença que `ChosenNumber` não calcula — ele só devolve
    /// o que foi produzido, não uma subtração. Casar por igualdade exata, não
    /// por sufixo, é o que impede esta frase de roubar aquela.
    #[test]
    fn dano_em_excesso_nao_e_a_mesma_frase_de_dano_desta_vez() {
        let _guard = allow_chosen_number();
        assert!(parse_amount("the excess damage dealt this way").is_err());
    }

    /// "draw an additional card" (Avaricious Dragon, Grafted Skullcap,
    /// Overbeing of Myth) e "draw two additional cards" (Sylvan Library):
    /// "additional" diz que a quantidade SOMA a algo que já ia acontecer — a
    /// compra do turno — e não muda o NÚMERO. "a"/"an" e "two" já valem 1 e 2
    /// sozinhos; só faltava descartar o adjetivo antes de ler a palavra.
    /// (28/08/2026)
    #[test]
    fn additional_nao_muda_o_numero_que_ele_acompanha() {
        assert_eq!(parse_card_count("an additional card").expect("uma carta"), Value::Const(1));
        assert_eq!(parse_card_count("two additional cards").expect("duas cartas"), Value::Const(2));
    }

    /// "an additional card and remove two hour counters from ~" (Midnight
    /// Oil) continua reprovando: "additional" não está na PONTA da frase — tem
    /// "and remove two hour counters..." depois —, sinal da mesma frase
    /// composta com "and" que `amount` não separa. Só descartar o sufixo exato
    /// evita que este texto pareça "an additional" e vire 1 por engano,
    /// perdendo a remoção dos marcadores em silêncio.
    #[test]
    fn additional_no_meio_da_frase_composta_continua_reprovando() {
        assert!(parse_card_count("an additional card and remove two hour counters from ~").is_err());
    }

    /// "the number of charge counters on ~" (Grindclock, Barrin's Codex,
    /// Font of Progress): o motor já lia `Value::CountersOn` para o bônus de
    /// P/T por marcador; faltava o vocabulário para uma habilidade CONTAR o
    /// mesmo marcador. "on it" retoma o objeto do gatilho, do mesmo jeito que
    /// `characteristic_of` já faz para "its power". (28/08/2026)
    #[test]
    fn contagem_de_marcador_sobre_objeto() {
        assert_eq!(
            valor("the number of charge counters on ~"),
            Value::CountersOn(ObjRef::SelfObject, mtg_core::types::CounterKind::Charge)
        );
        assert_eq!(
            valor("the number of oil counters on ~"),
            Value::CountersOn(
                ObjRef::SelfObject,
                mtg_core::types::CounterKind::Named("oil".to_string())
            )
        );
        let _guard = super::super::selector::push_trigger_antecedent("creature permanent".into());
        assert_eq!(
            valor("the number of charge counters on it"),
            Value::CountersOn(ObjRef::TriggerObject, mtg_core::types::CounterKind::Charge)
        );
    }

    /// "the number of shield counters on ~" fica de fora de propósito: marcador
    /// de escudo (CR 122.1c) concede a habilidade só por existir no
    /// permanente, e `counters::counter_kind` não o reconhece porque a camada
    /// 7c não lê marcador nenhum ao montar características — contar um
    /// marcador que o motor não aplica seria destacar um número que não
    /// corresponde a nada em jogo.
    #[test]
    fn marcador_que_o_motor_nao_aplica_continua_reprovando() {
        assert!(parse_amount("the number of shield counters on ~").is_err());
    }

    /// "Draw X cards, where X is the number of Bobbleheads you control." e
    /// "Target player mills X cards, where X is the number of lands you
    /// control.": a MESMA construção de "x, where x is" que `parse_amount` já
    /// tratava, só com "cards" colado ao "x" — porque quem chama aqui já quer
    /// uma contagem de carta, não um valor cru. (28/08/2026)
    #[test]
    fn x_cards_onde_x_e_definido_na_mesma_frase() {
        assert_eq!(
            parse_card_count("x cards, where x is the number of lands you control")
                .expect("x cards definido"),
            Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::HasType(CardType::Land),
                owner_scope: Some(PlayerRef::You),
                max: None,
            })
        );
    }

    /// "x cards and you lose x life, where x is..." não começa com "x cards"
    /// isolado — tem "and you lose x life" pelo meio, sinal de uma segunda
    /// cláusula que usa o MESMO X. Aceitar só a cabeça compraria a carta e
    /// perderia a perda de vida em silêncio; por isso a cabeça precisa ser
    /// EXATAMENTE "x"/"x cards"/"x card" para não roubar a frase composta.
    #[test]
    fn x_cards_com_clausula_composta_continua_reprovando() {
        let erro = parse_card_count(
            "x cards and you lose x life, where x is the number of creatures you control",
        )
        .unwrap_err();
        assert!(erro.reason.starts_with("quantidade '"), "motivo inesperado: {}", erro.reason);
    }

    /// "two times x" (Ashaya's Bond e cartas semelhantes que multiplicam um X
    /// já definido em outro lugar da frase pelo cast, CR 107.3h): generaliza
    /// "twice " para qualquer número por extenso, em vez de crescer uma lista
    /// de sinônimos fixos. (28/08/2026)
    #[test]
    fn numero_por_extenso_vezes_quantidade() {
        assert_eq!(valor("two times x"), Value::Mul(Box::new(Value::Const(2)), Box::new(Value::X)));
        assert_eq!(
            valor("three times the number of lands you control"),
            Value::Mul(
                Box::new(Value::Const(3)),
                Box::new(Value::Count(Selector {
                    zone: ZoneScope::Battlefield,
                    filter: Filter::HasType(CardType::Land),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                }))
            )
        );
    }

    /// "many times x" não é numeral por extenso reconhecido — `parse_word_number`
    /// recusa "many", e a frase precisa continuar reprovando pelo motivo
    /// genérico, não virar `Value::X` sozinho (perderia o multiplicador).
    #[test]
    fn numero_por_extenso_desconhecido_nao_vira_multiplicador() {
        assert!(parse_amount("many times x").is_err());
    }

    /// "the number of cards in your hand minus 4" (Ivory Tower, Black Vise,
    /// Iron Maiden, The Archimandrite): a mesma soma de `sum_of`, sinal
    /// invertido. Antes desta regra a frase inteira caía no prefixo "the
    /// number of " e sobrava "cards in your hand minus 4" para `count_of`, que
    /// reprovava com o motivo errado (substantivo 'in') porque nenhum sufixo
    /// de zona termina em "minus 4". (29/08/2026)
    #[test]
    fn subtracao_de_duas_parcelas() {
        assert_eq!(
            valor("the number of cards in your hand minus 4"),
            Value::Sub(
                Box::new(Value::CardsInHandOf(PlayerRef::You)),
                Box::new(Value::Const(4))
            )
        );
    }

    /// "three minus X" (Slumbering Trudge: "...equal to three minus X"): a
    /// ordem inversa da anterior — a constante vem primeiro, o X depois — e
    /// `difference_of` não presume qual lado é qual, só chama `parse_amount`
    /// nos dois. (29/08/2026)
    #[test]
    fn subtracao_com_constante_a_esquerda_e_x_a_direita() {
        assert_eq!(
            valor("three minus x"),
            Value::Sub(Box::new(Value::Const(3)), Box::new(Value::X))
        );
    }

    /// Um dos dois lados sem quantidade reconhecida ("its toughness" sem
    /// antecedente de gatilho, Blood Lust: "...where X is its toughness minus
    /// 1") reprova a subtração INTEIRA — nunca vira "minus 1" sozinho, que
    /// seria outra carta.
    #[test]
    fn subtracao_com_lado_sem_quantidade_reprova_inteira() {
        let erro = parse_amount("its toughness minus 1").unwrap_err();
        assert_eq!(erro.reason, "quantidade 'its toughness'");
    }

    /// "the total number of cards in all players' hands" (Multani,
    /// Maro-Sorcerer; Werewolf of Ancient Hunger): "total" é o mesmo
    /// conectivo de "the number of", só enfatizando que a soma atravessa a
    /// mesa inteira — e "in all players' hands" já cai no MESMO conjunto sem
    /// dono de "in all hands", que o motor já soma jogador por jogador
    /// (`query::eval_value` sobre `Value::Count` com `owner_scope: None`).
    /// (28/08/2026)
    #[test]
    fn total_de_cartas_em_todas_as_maos() {
        assert_eq!(
            valor("the total number of cards in all players' hands"),
            Value::Count(Selector {
                zone: ZoneScope::Hand,
                filter: Filter::Any,
                owner_scope: None,
                max: None,
            })
        );
    }
}

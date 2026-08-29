//! Família **marcador**: o léxico de tipos de marcador e o efeito de tirar.
//!
//! O léxico é uma lista fechada, e isso é a regra de fidelidade deste arquivo,
//! não conservadorismo. Marcador de palavra-chave (CR 122.1d) concede a
//! habilidade só por estar no permanente, e o motor não lê marcador nenhum ao
//! montar características: uma criatura que "entra com um marcador de
//! indestrutível" entraria destrutível e morreria no primeiro `Destroy`.
//! Marcador de escudo e marcador de finalidade têm a mesma armadilha do lado do
//! dano. Por isso o que passa aqui é só o que o motor sabe executar
//! (`+1/+1`, `-1/-1` nas camadas; `stun` no desvirar) mais os marcadores de
//! contabilidade pura, que em Magic também não fazem nada sozinhos.

use mtg_core::ir::{Cost, Effect, ObjRef, Value};
use mtg_core::types::CounterKind;

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::amount::parse_amount;
use super::selector::parse_object_phrase;
use super::targets::Targets;
use super::text::trim_for_reason;

/// Marcadores de contabilidade: existem para serem contados por uma habilidade
/// escrita na própria carta, e não mudam regra nenhuma por conta própria. Se a
/// habilidade que os conta não compilar, a carta continua fora de qualquer
/// forma — o marcador sozinho nunca mente.
///
/// 23 nomes entraram em 28/08/2026, achados varrendo o catálogo por
/// "‹número› ‹palavra› counter(s)" nas cartas ainda não jogáveis: `acorn`,
/// `blaze`, `blight`, `bounty`, `coin`, `collection`, `component`, `corpse`,
/// `devotion`, `egg`, `eon`, `everything`, `feather`, `film`, `hatchling`,
/// `hit`, `infection`, `memory`, `plague`, `plan`, `point`, `slime`, `wish`.
/// Todos verificados um a um contra o texto real: cada um só é lido por
/// habilidade escrita na MESMA carta (ou por outra que o conta pelo nome), sem
/// regra intrínseca por trás. Ficaram de fora do lote, de propósito, os que
/// carregam regra própria e mentiriam se caíssem aqui — `energy`/`poison`/`rad`/
/// `experience` são contadores de JOGADOR, que `CounterKind`/`ObjRef` nem
/// enxergam; `shield`/`indestructible`/`flying`/`deathtouch`/`lifelink`/
/// `menace`/`reach`/`vigilance`/`hexproof`/`trample` são marcador-de-palavra-
/// chave (CR 122.1d), a mesma armadilha do parágrafo acima; `finality` some com
/// o permanente em vez de destruí-lo (replacement de morte, não contabilidade);
/// `level` dirige a escada Level Up, outro subsistema; `defense` é o total de
/// vida de Battle, com SBA própria.
///
/// Segundo lote, mais 39 nomes, na mesma varredura e no mesmo dia: `art`,
/// `arrow`, `blessing`, `bribery`, `chip`, `chorus`, `currency`, `descent`,
/// `despair`, `filibuster`, `foreshadow`, `glyph`, `harmony`, `hole`, `hunger`,
/// `impostor`, `ingenuity`, `influence`, `invitation`, `matrix`, `nest`,
/// `night`, `palliation`, `petal`, `pin`, `plot`, `rejection`, `ribbon`,
/// `saurian`, `shred`, `skewer`, `soot`, `stash`, `strife`, `taste`, `tower`,
/// `trap`, `treasure`, `winch`. Mesma verificação um a um, e o lote também
/// achou DOIS candidatos que pareciam bookkeeping e não são — a mesma armadilha
/// do parágrafo acima, só que menos óbvia porque o texto-lembrete não repete a
/// palavra "counter" do jeito que `shield`/`flying` repetem: `hone` (Sting,
/// Bilbo's Sword — "Each hone counter on an Equipment grants +1/+0 to equipped
/// creature" é regra intrínseca do marcador, não texto de outra habilidade da
/// carta; nenhuma camada lê `hone`) e `manabond` (Wrath of Sod — o marcador por
/// si só tira as habilidades da criatura e a transforma em terreno, de novo sem
/// nenhuma linha do motor que leia esse nome). Os dois ficaram de fora.
///
/// Terceiro lote, mais 3 nomes, 28/08/2026: `ember` (Smoldering Egg — a
/// própria carta lê a contagem para decidir quando transformar; nenhuma regra
/// do marcador em si), `fire` (War Balloon — idem, o marcador só alimenta uma
/// condição escrita na carta) e `petrification` (Xathrid Gorgon — o marcador
/// marca a criatura afetada, mas quem concede defensor/artefato incolor é a
/// FRASE que põe o marcador, não o marcador). Nenhum dos três muda uma carta
/// de `Unsupported` para jogável sozinho — as três cartas têm outro bloqueio
/// depois deste (contagem de mana gasta, mudança condicional de tipo,
/// travar habilidade ativada) que este arquivo não cobre — mas cada um foi
/// verificado contra o texto real antes de entrar, pela mesma regra do resto
/// da lista: só entra o que é contado por habilidade escrita na PRÓPRIA
/// carta, nunca marcador com regra intrínseca.
///
/// Quarto lote, mais 50 nomes, 29/08/2026: achados varrendo o catálogo por
/// "‹número/artigo› ‹palavra› counter(s)" nas cartas ainda não jogáveis —
/// `awakening`, `bait`, `book`, `carrion`, `conqueror`, `corruption`,
/// `crystal`, `cube`, `curse`, `day`, `death`, `discovery`, `dread`, `duty`,
/// `enlightened`, `flame`, `hope`, `ingredient`, `intervention`, `judgment`,
/// `kick`, `landmark`, `loot`, `luck`, `magnet`, `mannequin`, `midway`,
/// `milk`, `music`, `odor`, `paralyzation`, `phyresis`, `prey`, `promotion`,
/// `pupa`, `rebuilding`, `refine`, `resonance`, `revival`, `silver`, `sleep`,
/// `slumber`, `stroopwafel`, `story`, `supply`, `takeover`, `traffic`,
/// `velocity`, `void`, `vow`. Mesma verificação um a um contra o texto real:
/// cada um só é lido por uma cláusula escrita na MESMA carta ("for as long as
/// it has a ‹X› counter on it", "remove a ‹X› counter", "if it has three or
/// more ‹X› counters"), nunca por regra intrínseca do próprio marcador.
///
/// A varredura também achou candidatos que PARECEM bookkeeping e não são —
/// a mesma armadilha dos lotes anteriores, encontrada de novo:
/// - `contract` (Miss Highwater) e `token` (The Tokenator, "you get two token
///   counters") marcam o JOGADOR, não o permanente — a mesma exceção de
///   `energy`/`poison`/`experience` no topo deste comentário; `CounterKind`/
///   `ObjRef` só enxergam marcador de OBJETO.
/// - `ticket` (Ticket Turbotubes, "{TK}") é o mesmo caso de `token`: contador
///   de jogador com símbolo próprio, não marcador de permanente.
/// - `haste` (Owen Grady, Evy, Fang Keeper — "a reach, menace, trample, or
///   haste counter", "a flying counter", "a deathtouch counter") é marcador
///   de PALAVRA-CHAVE (CR 122.1d): concede a habilidade só por existir no
///   permanente, a mesma armadilha de `shield`/`flying`/`deathtouch` já
///   excluída — confirmado pelo teste `vizinhos_de_palavra_chave_continuam_
///   recusados` mais abaixo, que agora cobre `haste` também.
/// - `primeval` (Muraganda Eldrazi, "A creature with a primeval counter loses
///   all abilities and can't gain abilities") tem regra própria explicada em
///   texto-lembrete, não uma cláusula da carta que a concede — o próprio
///   card não tem NENHUMA outra frase que leia esse marcador; é o marcador
///   em si que muda a regra, a mesma armadilha de `shield`.
/// - `shadow` (Lyna, Minas Morgul) já estava excluído desde o segundo lote —
///   confirmado de novo: nenhuma das duas cartas escreve "for as long as it
///   has a shadow counter" com a habilidade Shadow por extenso, então
///   conceder a habilidade continua sendo regra intrínseca do marcador.
const BOOKKEEPING: [&str; 179] = [
    "acorn",
    "age",
    "aim",
    "arrow",
    "arrowhead",
    "art",
    "awakening",
    "bait",
    "blaze",
    "blessing",
    "blight",
    "blood",
    "book",
    "bounty",
    "bribery",
    "brick",
    "cage",
    "carrion",
    "chip",
    "chorus",
    "coin",
    "collection",
    "component",
    "conqueror",
    "corpse",
    "corruption",
    "credit",
    "crystal",
    "cube",
    "currency",
    "curse",
    "day",
    "death",
    "delay",
    "depletion",
    "descent",
    "despair",
    "devotion",
    "discovery",
    "divinity",
    "doom",
    "dread",
    "dream",
    "duty",
    "echo",
    "egg",
    "elixir",
    "ember",
    "enlightened",
    "eon",
    "everything",
    "eyeball",
    "fade",
    "fate",
    "feather",
    "feeding",
    "filibuster",
    "film",
    "fire",
    "flame",
    "flood",
    "foreshadow",
    "fungus",
    "fuse",
    "gem",
    "glyph",
    "gold",
    "growth",
    "harmony",
    "hatchling",
    "healing",
    "hit",
    "hole",
    "hoofprint",
    "hope",
    "hour",
    "hourglass",
    "hunger",
    "ice",
    "impostor",
    "incubation",
    "infection",
    "influence",
    "ingenuity",
    "ingredient",
    "intervention",
    "invitation",
    "isolation",
    "javelin",
    "judgment",
    "ki",
    "kick",
    "landmark",
    "loot",
    // Marcador de sabedoria de Saga (CR 714): o motor não implementa a
    // habilidade de capítulo (o gatilho "I —"/"II —" com algarismo romano),
    // então nenhuma Saga de verdade fica jogável por causa disto sozinho —
    // mas cartas QUE FALAM de marcador de sabedoria sem SER uma Saga (Garnet,
    // Princess of Alexandria) continuam podendo contá-lo como qualquer outro.
    "lore",
    "luck",
    "magnet",
    "mannequin",
    "matrix",
    "memory",
    "midway",
    "milk",
    "mine",
    "mining",
    "mire",
    "music",
    "muster",
    "nest",
    "net",
    "night",
    "odor",
    "oil",
    "omen",
    "ore",
    "page",
    "pain",
    "palliation",
    "paralyzation",
    "pause",
    "petal",
    "petrification",
    "phyresis",
    "pin",
    "plague",
    "plan",
    "plot",
    "point",
    "polyp",
    "pressure",
    "prey",
    "promotion",
    "pupa",
    "quest",
    "rebuilding",
    "refine",
    "rejection",
    "resonance",
    "revival",
    "ribbon",
    "rope",
    "rust",
    "saurian",
    "scream",
    "shell",
    "shred",
    "silver",
    "skewer",
    "sleep",
    "sleight",
    "slime",
    "slumber",
    "soot",
    "soul",
    "spore",
    "stash",
    "storage",
    "story",
    "strife",
    "stroopwafel",
    "study",
    "supply",
    "takeover",
    "task",
    "taste",
    "tide",
    "time",
    "tower",
    "traffic",
    "trap",
    "treasure",
    "velocity",
    "verse",
    "void",
    "vortex",
    "vow",
    "wage",
    "winch",
    "wind",
    "wish",
];

/// Nome do marcador tal como o oráculo escreve, já em minúsculas.
pub(super) fn counter_kind(word: &str) -> Option<CounterKind> {
    let kind = match word {
        "+1/+1" => CounterKind::PlusOnePlusOne,
        "-1/-1" => CounterKind::MinusOneMinusOne,
        "charge" => CounterKind::Charge,
        "loyalty" => CounterKind::Loyalty,
        "stun" => CounterKind::Stun,
        other if BOOKKEEPING.contains(&other) => CounterKind::Named(other.to_string()),
        _ => return None,
    };
    Some(kind)
}

/// "remove a +1/+1 counter from ~" / "remove two charge counters from ~"
///
/// Só o efeito. A mesma frase na posição de custo ("Remove a charge counter:
/// ...") já foi separada pelo despachante de habilidade ativada e chega em
/// [`super::cost`], não aqui.
pub(super) fn remove_counters(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("remove ") else {
        return Ok(None);
    };
    let Some((count_part, where_part)) = split_counter_phrase(rest, " from ") else {
        return Ok(None);
    };
    let (count_word, kind_word) = count_part
        .rsplit_once(' ')
        .ok_or_else(|| Unsupported::new(format!("marcador '{}'", trim_for_reason(count_part))))?;
    let kind = counter_kind(kind_word)
        .ok_or_else(|| Unsupported::new(format!("marcador '{kind_word}'")))?;
    // O alvo entra ANTES da quantidade porque "remove all" precisa saber DE
    // QUEM ela está falando: ver `removed_count`.
    let target = parse_object_phrase(where_part, t)?;
    let count = removed_count(count_word, &target, &kind)?;
    Ok(Some(Effect::RemoveCounters { target, kind, count }))
}

/// "remove all counters from X" (Vampire Hexmage, Blitz Leech, Suncleanser,
/// ...) — SEM tipo de marcador, ao contrário de [`remove_counters`]: tira TODO
/// marcador de TODO tipo que X carrega de uma vez, não uma quantidade de um
/// tipo só.
///
/// Mesma fatoração de [`all_counter_kinds`] ([`double_all_counters`],
/// [`put_its_counters_on`]): um `RemoveCounters` por marcador do léxico
/// fechado, cada um tirando exatamente o que o objeto carrega daquele tipo
/// (`Value::CountersOn`). O marcador ausente tira 0 — `change_counters`
/// (`engine/resolve.rs`) já devolve cedo em `delta == 0`, sem gravar evento —,
/// então escrever "todo marcador possível" de uma vez é seguro mesmo para o
/// objeto que só carrega um tipo.
///
/// "on each <conjunto>" pede o mesmo cuidado de [`double_all_counters`]:
/// `Value::CountersOn` soma o campo INTEIRO quando o alvo é um conjunto, e
/// tirar essa soma de CADA objeto tiraria mais do que cada um tem — por isso o
/// ramo de conjunto embrulha em `Effect::ForEach`, que reavalia por objeto.
///
/// **Entra na tabela ANTES de [`remove_counters`]**: aquela função também
/// aceita "remove all ... from X" — mas para um tipo NOMEADO ("remove all
/// pain counters from ..."). Sem tipo nenhum, ela tenta separar "all" em
/// quantidade e tipo (`rsplit_once(' ')` sobre uma palavra só), falha, e
/// devolve `Err(Unsupported("marcador 'all'"))` — que para a busca ali mesmo.
pub(super) fn remove_all_counters(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(tail) = s.strip_prefix("remove all counters from ") else {
        return Ok(None);
    };
    let target = parse_object_phrase(tail, t)?;
    let kinds = all_counter_kinds();
    let effect = match target {
        ObjRef::All(selector) => Effect::ForEach {
            over: selector,
            do_: Box::new(Effect::Sequence(
                kinds.into_iter().map(|kind| remove_one(ObjRef::Selected, kind)).collect(),
            )),
        },
        single => {
            Effect::Sequence(kinds.into_iter().map(|kind| remove_one(single.clone(), kind)).collect())
        }
    };
    Ok(Some(effect))
}

/// Um `RemoveCounters` que tira exatamente o que o alvo carrega — a metade
/// simétrica de [`double_one`], usada por [`remove_all_counters`].
fn remove_one(target: ObjRef, kind: CounterKind) -> Effect {
    Effect::RemoveCounters { count: Value::CountersOn(target.clone(), kind.clone()), target, kind }
}

/// "remove a +1/+1 counter" (fixo) ou "remove all pain counters" (tudo o que
/// tem).
///
/// A segunda forma não escreve número nenhum — a quantidade É o que o alvo
/// carrega, lido na hora (`Value::CountersOn`, o mesmo valor que
/// `engine/query::eval_value` já resolve para o bônus de P/T por marcador em
/// `static_ability::pt_bonus_per_counter`). Só fecha quando `target` é UM
/// objeto: `engine/resolve.rs::Effect::RemoveCounters` calcula a quantidade
/// UMA VEZ e aplica o mesmo número a cada objeto do alvo, então "remove all
/// rust counters from all permanents" com `ObjRef::All` somaria o marcador do
/// campo inteiro e tiraria essa soma de CADA permanente — mais do que ele tem.
/// Reprovar aqui é o comportamento certo; a carta continua fora, não errada.
fn removed_count(count_word: &str, target: &ObjRef, kind: &CounterKind) -> Parsed<Value> {
    if count_word == "all" {
        return match target {
            ObjRef::All(_) => {
                Err(Unsupported::new("quantidade 'all' com alvo de mais de um objeto"))
            }
            single => Ok(Value::CountersOn(single.clone(), kind.clone())),
        };
    }
    parse_amount(count_word)
}

/// Parte "N tipo" da parte que vem depois de "counter(s) `sep`".
pub(super) fn split_counter_phrase<'a>(rest: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let plural = format!(" counters{sep}");
    let singular = format!(" counter{sep}");
    rest.split_once(plural.as_str()).or_else(|| rest.split_once(singular.as_str()))
}

/// "remove a +1/+1 counter from ~", "remove four charge counters from ~" —
/// parcela de CUSTO de ativação (CR 118.2) que remove marcador contável do
/// PRÓPRIO permanente. `super::cost::remove_plus_one_counter` só reconhecia
/// +1/+1; as outras famílias de marcador de contagem (carga, óleo, javelina,
/// ...) caíam na parcela desconhecida e derrubavam o custo inteiro. Medido em
/// 24/08/2026: 117 cartas travadas nesta forma de custo no catálogo, das quais
/// esta função cobre a fatia de contagem FIXA.
///
/// Só a forma FIXA. "remove any number of storage counters" e "remove x
/// storage counters" pedem custo variável que `Cost::RemoveCounters(u8, _)`
/// não representa — `parse_word_number` já devolve `None` para "any number of"
/// e "x", então a recusa é automática, não uma checagem à parte.
///
/// LIGADA em 28/08/2026 por [`remove_counters_cost_rule`], logo abaixo: a
/// assinatura de `CostRule` (`compile/registry.rs`) é `Parsed<Cost>`, não
/// `Cost`, e por isso quem entra na tabela é o wrapper, não esta função
/// direto. Ligar por aqui, e não editando `compile/cost.rs`, é o que mantém a
/// regra inteira (léxico + wrapper + registro) dentro dos dois arquivos desta
/// sessão — `cost.rs` continua sem uma linha tocada.
pub(super) fn remove_counters_cost(s: &str) -> Option<Cost> {
    let rest = s.strip_prefix("remove ")?;
    let (count_part, where_part) = split_counter_phrase(rest, " from ~")?;
    if !where_part.is_empty() {
        return None;
    }
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counter_kind(kind_word)?;
    let n = parse_word_number(count_word)?;
    let n = u8::try_from(n).ok()?;
    Some(Cost::RemoveCounters(n, kind))
}

/// Wrapper com a assinatura de `CostRule` — só ele entra em `COST_RULES`.
/// `remove_counters_cost` nunca erra (o `?` que falha vira "não é comigo"), e
/// por isso o `Ok` aqui é incondicional: não há forma desta parcela casar e
/// ainda assim faltar IR.
pub(super) fn remove_counters_cost_rule(s: &str) -> Option<Parsed<Cost>> {
    remove_counters_cost(s).map(Ok)
}

/// Todo marcador que o motor sabe aplicar, nesta ordem fixa — o mesmo léxico
/// de [`counter_kind`], só GERADO em vez de LIDO. Existe unicamente para
/// [`double_all_counters`]: "double the number of EACH KIND of counter" não
/// nomeia um marcador, pede para dobrar QUALQUER um que o objeto já carregue,
/// ao mesmo tempo — e a única forma de escrever isso sem vocabulário novo no
/// IR é gerar um `AddCounters` por marcador do léxico fechado.
fn all_counter_kinds() -> Vec<CounterKind> {
    let mut kinds = vec![
        CounterKind::PlusOnePlusOne,
        CounterKind::MinusOneMinusOne,
        CounterKind::Charge,
        CounterKind::Loyalty,
        CounterKind::Stun,
    ];
    kinds.extend(BOOKKEEPING.iter().map(|w| CounterKind::Named((*w).to_string())));
    kinds
}

/// Um `AddCounters` que conta A SI MESMO — a dobra de [`double_counters`],
/// fatorada para ser repetida uma vez por marcador em [`double_all_counters`].
fn double_one(target: ObjRef, kind: CounterKind) -> Effect {
    Effect::AddCounters { count: Value::CountersOn(target.clone(), kind.clone()), target, kind }
}

/// "double the number of each kind of counter on X" (Vorel of the Hull Clade,
/// Gilder Bairn, Ferrafor, Deepglow Skate, Arcade Cabinet, ...) — a MESMA
/// regra de [`double_counters`] sem nomear qual marcador, então ela dobra
/// TODOS os que o objeto já carrega ao mesmo tempo (CR 122.5 não distingue
/// tipo de marcador).
///
/// Nenhum vocabulário novo: em vez de um `AddCounters`, gera um `Sequence` com
/// um `AddCounters` por marcador de [`all_counter_kinds`]. O marcador que o
/// objeto não carrega dobra de 0 para 0 — `change_counters`
/// (`engine/resolve.rs`) devolve cedo em `delta == 0` sem gravar evento nenhum
/// nem tocar o log de partida — e é esse retorno cedo que torna seguro
/// escrever "todo marcador possível" de uma vez, mesmo os que a carta nunca
/// vai carregar.
///
/// **Vem antes de [`double_counters`] na tabela de propósito**: sem isso, o
/// prefixo genérico "double the number of " casaria primeiro, "each kind of"
/// cairia na posição de NOME de marcador, `counter_kind("each kind of")`
/// devolveria `None`, e a carta reprovaria com o motivo errado (marcador
/// desconhecido) em vez de compilar.
///
/// O que fica de fora, de propósito: "double the number of each kind of
/// counter YOU HAVE" (Aetheric Amplifier) fala de marcador de JOGADOR
/// (energia, veneno, ...), que `CounterKind`/`ObjRef` nem enxergam — a mesma
/// nota de [`BOOKKEEPING`] no topo do arquivo.
pub(super) fn double_all_counters(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("double the number of each kind of counter") else {
        return Ok(None);
    };
    let Some(tail) = rest.strip_prefix(" on ") else {
        return Ok(None);
    };
    let target = parse_object_phrase(tail, t)?;
    let kinds = all_counter_kinds();
    let effect = match target {
        ObjRef::All(selector) => Effect::ForEach {
            over: selector,
            do_: Box::new(Effect::Sequence(
                kinds.into_iter().map(|kind| double_one(ObjRef::Selected, kind)).collect(),
            )),
        },
        single => {
            Effect::Sequence(kinds.into_iter().map(|kind| double_one(single.clone(), kind)).collect())
        }
    };
    Ok(Some(effect))
}

/// "double the number of +1/+1 counters on X" (Kalonian Hydra, Primordial
/// Hydra, Tanazir Quandrix, ...) — a mesma contagem que o motor já sabe fazer
/// (`Value::CountersOn`), colocada de novo no PRÓPRIO objeto que ela conta. A
/// tradução vem direto da regra de dobrar contagem: "coloque uma quantidade
/// igual à que já há" É dobrar, sem precisar de vocabulário novo no IR.
///
/// "on each <conjunto>" é o caso perigoso, e o único que exige cuidado:
/// `Effect::AddCounters` avalia `count` UMA VEZ e aplica o mesmo número a
/// TODO objeto do alvo (`engine/resolve.rs`, a mesma conta que
/// `removed_count` já evita do lado de remover) — uma criatura com 5
/// marcadores dobraria para 10, mas uma vizinha com 1 marcador também
/// ganharia 5, não 1. Por isso este ramo nunca aponta `AddCounters`
/// direto para um conjunto: ele embrulha em `Effect::ForEach`, que
/// reavalia o corpo por objeto (`ctx.selected` muda a cada volta —
/// `engine/resolve.rs::for_each_ids`) — cada criatura dobra a PRÓPRIA
/// contagem.
pub(super) fn double_counters(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("double the number of ") else {
        return Ok(None);
    };
    let (kind_word, tail) = split_counter_phrase(rest, " on ")
        .ok_or_else(|| Unsupported::new(format!("marcador '{}'", trim_for_reason(rest))))?;
    let kind =
        counter_kind(kind_word).ok_or_else(|| Unsupported::new(format!("marcador '{kind_word}'")))?;
    let target = parse_object_phrase(tail, t)?;
    let effect = match target {
        ObjRef::All(selector) => Effect::ForEach {
            over: selector,
            do_: Box::new(Effect::AddCounters {
                target: ObjRef::Selected,
                kind: kind.clone(),
                count: Value::CountersOn(ObjRef::Selected, kind),
            }),
        },
        single => Effect::AddCounters {
            count: Value::CountersOn(single.clone(), kind.clone()),
            target: single,
            kind,
        },
    };
    Ok(Some(effect))
}

/// "put its counters on X" (Star Pupil, Spiteful Squad, Dockworker Drone) — a
/// palavra-chave Modular (CR 702.42) escrita por extenso: uma criatura entra
/// com marcadores e, quando morre, os transfere para outro alvo.
///
/// "its" refere-se ao PRÓPRIO permanente que acabou de morrer. `ObjRef::SelfObject`
/// continua válido depois da morte porque `query::eval_value` lê o retrato de
/// última existência (`last`) quando o objeto já saiu do campo — a mesma
/// leitura que já resolve "X cards, where X is its power" para uma criatura
/// morta; nenhuma linha do motor precisa mudar para uma segunda contagem.
///
/// A frase não nomeia o tipo de marcador — "counters" no plural genérico —
/// então vira um `AddCounters` por marcador do léxico fechado
/// ([`all_counter_kinds`], a mesma fatoração de [`double_all_counters`]), cada
/// um contando o PRÓPRIO objeto morto. Não precisa de um `RemoveCounters`
/// companheiro: o marcador já deixou de existir no objeto quando ele mudou de
/// zona (CR 121.5) — removê-lo de novo seria remover do que já é zero.
///
/// **Entra na tabela ANTES de `effect_object::counter_placement`**: aquela
/// função também começa em "put " e, ao tentar separar "its" em número e tipo
/// (`rsplit_once(' ')` sobre um sintagma de uma palavra só), devolve
/// `Err(Unsupported("marcador 'its'"))` — um erro, que para a busca ali mesmo
/// (contrato de `registry`) antes desta função nunca ser tentada. Mais
/// específico primeiro é a mesma regra que já rege a tabela inteira.
pub(super) fn put_its_counters_on(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(tail) = s.strip_prefix("put its counters on ") else {
        return Ok(None);
    };
    let target = parse_object_phrase(tail, t)?;
    let effect = Effect::Sequence(
        all_counter_kinds()
            .into_iter()
            .map(|kind| Effect::AddCounters {
                target: target.clone(),
                count: Value::CountersOn(ObjRef::SelfObject, kind.clone()),
                kind,
            })
            .collect(),
    );
    Ok(Some(effect))
}

#[cfg(test)]
mod put_its_counters_on_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn efeito(s: &str) -> Option<Effect> {
        let mut t = Targets::default();
        put_its_counters_on(s, &mut t).expect("não deveria reprovar")
    }

    /// Star Pupil / Spiteful Squad / Dockworker Drone: o alvo escolhido
    /// recebe um `AddCounters` por marcador do léxico fechado, cada um
    /// contando o PRÓPRIO objeto morto (`SelfObject`, não o alvo) — é essa
    /// leitura que carrega a quantidade certa sem precisar de vocabulário
    /// novo.
    #[test]
    fn transfere_todo_marcador_do_lexico_para_o_alvo() {
        let out = efeito("put its counters on target creature you control");
        let Some(Effect::Sequence(steps)) = out else {
            panic!("esperava Sequence, veio {out:?}");
        };
        assert_eq!(steps.len(), 5 + BOOKKEEPING.len());
        let tem_mais_um_mais_um = steps.iter().any(|e| {
            matches!(
                e,
                Effect::AddCounters {
                    target: ObjRef::Target(0),
                    kind: CounterKind::PlusOnePlusOne,
                    count: Value::CountersOn(ObjRef::SelfObject, CounterKind::PlusOnePlusOne),
                }
            )
        });
        assert!(tem_mais_um_mais_um, "faltou o marcador +1/+1 na sequência: {steps:?}");
    }

    /// Frase que não começa com "put its counters on" não é desta regra.
    #[test]
    fn frase_diferente_nao_e_comigo() {
        assert_eq!(efeito("put a +1/+1 counter on target creature"), None);
    }
}

#[cfg(test)]
mod remove_counters_cost_tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// Forma dominante da família de óleo: Bladed Ambassador, Rustvine
    /// Cultivator — custo de UM marcador nomeado.
    #[test]
    fn um_marcador_nomeado_passa() {
        assert_eq!(
            remove_counters_cost("remove an oil counter from ~"),
            Some(Cost::RemoveCounters(1, CounterKind::Named("oil".to_string())))
        );
    }

    /// Vat of Rebirth: contagem por extenso maior que um.
    #[test]
    fn contagem_por_extenso_passa() {
        assert_eq!(
            remove_counters_cost("remove four oil counters from ~"),
            Some(Cost::RemoveCounters(4, CounterKind::Named("oil".to_string())))
        );
    }

    /// +1/+1 continua funcionando por esta função — não é regressão, é o
    /// mesmo caso que `remove_plus_one_counter` já cobria.
    #[test]
    fn mais_um_mais_um_passa() {
        assert_eq!(
            remove_counters_cost("remove a +1/+1 counter from ~"),
            Some(Cost::RemoveCounters(1, CounterKind::PlusOnePlusOne))
        );
    }

    /// Fountain of Cho / Mage-Ring Network: contagem variável. Sem `Value` no
    /// `Cost::RemoveCounters`, aceitar daria custo errado sem o motor
    /// reclamar — por isso a recusa, não um valor arbitrário.
    #[test]
    fn quantidade_variavel_e_recusada() {
        assert_eq!(remove_counters_cost("remove any number of storage counters from ~"), None);
        assert_eq!(remove_counters_cost("remove x storage counters from ~"), None);
    }

    /// Power Conduit / Fain: o alvo não é o PRÓPRIO permanente ("~"), é
    /// escolhido entre outros. Fora do escopo desta função — o custo pede
    /// alvo, que `Cost::RemoveCounters` não carrega.
    #[test]
    fn alvo_que_nao_e_o_proprio_e_recusado() {
        assert_eq!(remove_counters_cost("remove a counter from a permanent you control"), None);
        assert_eq!(remove_counters_cost("remove a counter from a creature you control"), None);
    }

    /// Marcador fora do léxico fechado de `counter_kind`: continua caindo.
    #[test]
    fn marcador_desconhecido_e_recusado() {
        assert_eq!(remove_counters_cost("remove a shield counter from ~"), None);
    }

    /// O wrapper que entra em `COST_RULES` (`remove_counters_cost_rule`) não
    /// pode mudar o resultado da função crua — só encaixar a assinatura.
    #[test]
    fn wrapper_da_tabela_devolve_o_mesmo_custo() {
        assert_eq!(
            remove_counters_cost_rule("remove a mining counter from ~"),
            Some(Ok(Cost::RemoveCounters(1, CounterKind::Named("mining".to_string()))))
        );
        assert_eq!(remove_counters_cost_rule("sacrifice ~"), None);
    }

    /// Peter Parker's Camera: "film" entrou no léxico em 28/08/2026 —
    /// confirma que o custo de remover um marcador nomeado do lote novo passa
    /// pela MESMA função, sem regra extra.
    #[test]
    fn marcador_do_lote_novo_tambem_paga_custo() {
        assert_eq!(
            remove_counters_cost("remove a film counter from ~"),
            Some(Cost::RemoveCounters(1, CounterKind::Named("film".to_string())))
        );
    }
}

#[cfg(test)]
mod remove_counters_cost_integration_tests {
    // A carta inteira, não só a função crua: prova que o fio chega da tabela
    // (`registry::COST_RULES`) até `Ability::Activated`, com o custo e o
    // efeito que o oráculo imprime.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use super::super::compile_card;
    use crate::scryfall::ScryfallCard;
    use mtg_core::card::{Ability, ReplacementEvent};

    fn artefato(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}".to_string()),
            type_line: Some("Artifact".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("rare".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Gemstone Mine, na forma de artefato: "mining" já estava no léxico, mas
    /// o custo de remover o marcador para pagar a habilidade só compila desde
    /// que `remove_counters_cost_rule` entrou em `COST_RULES` — antes disso a
    /// parcela "remove a mining counter from ~" derrubava a habilidade
    /// inteira, e a carta ficava presa em "sem efeito reconhecido" por causa
    /// de um CUSTO, não de um efeito.
    #[test]
    fn custo_de_remover_marcador_nomeado_compila_a_habilidade() {
        let c = artefato(
            "Mining Relic",
            "This artifact enters with three mining counters on it.\n\
             {T}, Remove a mining counter from this artifact: Add one mana of any color.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        // Habilidade de MANA, não ativada comum: `parse_mana_ability` vem antes
        // de `parse_activated` em `ABILITY_RULES` de propósito. Compilar "Add
        // one mana of any color" como ativada mudaria a regra em partida — ela
        // deixaria de resolver na hora e passaria a poder ser respondida — e
        // esconderia a fonte de mana de `engine/cast.rs::collect_sources`, que
        // é o que faz o bot virar o artefato.
        let mana = out.def.abilities.iter().find_map(|a| match a {
            Ability::Mana(a) => Some(a),
            _ => None,
        });
        let mana = mana.expect("esperava habilidade de mana");
        assert_eq!(
            mana.cost,
            Cost::Composite(vec![
                Cost::Tap,
                Cost::RemoveCounters(1, CounterKind::Named("mining".to_string())),
            ])
        );
    }

    /// "wish" é um dos 23 nomes novos do léxico: sem ele nem o `enters with`
    /// nem o custo de remoção compilavam, e a carta reprovava duas vezes pelo
    /// mesmo motivo — vocabulário fechado, não falta de reconhecedor.
    #[test]
    fn marcador_do_lote_novo_entra_e_paga_o_custo() {
        let c = artefato(
            "Wishing Trinket",
            "This artifact enters with three wish counters on it.\n\
             {1}, {T}, Remove a wish counter from this artifact: Draw a card.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let entra = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Replacement(r)
                    if r.event
                        == ReplacementEvent::EntersWithCounters(
                            CounterKind::Named("wish".to_string()),
                            Value::Const(3)
                        )
            )
        });
        assert!(entra, "faltou a substituição de entrada: {:?}", out.def.abilities);
        let paga = out.def.abilities.iter().any(|a| match a {
            Ability::Activated(a) => matches!(
                &a.cost,
                Cost::Composite(parts)
                    if parts.contains(&Cost::RemoveCounters(
                        1,
                        CounterKind::Named("wish".to_string())
                    ))
            ) && matches!(a.effect, Effect::DrawCards { .. }),
            _ => false,
        });
        assert!(paga, "faltou a habilidade ativada com o custo certo: {:?}", out.def.abilities);
    }
}

#[cfg(test)]
mod remove_counters_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Filter, Selector};

    fn efeito(par: &str) -> Option<Effect> {
        let mut t = Targets::default();
        remove_counters(par, &mut t).expect("não deveria reprovar")
    }

    /// A forma fixa de sempre continua igual — não é regressão, é a base
    /// sobre a qual `removed_count` decide "fixo ou tudo o que tem".
    #[test]
    fn quantidade_fixa_continua_igual() {
        let mut t = Targets::default();
        let out = remove_counters("remove a +1/+1 counter from target creature", &mut t)
            .expect("não deveria reprovar");
        assert_eq!(
            out,
            Some(Effect::RemoveCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::Const(1),
            })
        );
    }

    /// Ammit Eternal: "remove all -1/-1 counters from it" — o motivo real
    /// gravado no catálogo antes desta regra era `quantidade 'all'`, porque
    /// `parse_amount` não lê "all" (não é número nenhum, é "o que tiver").
    /// A quantidade certa é `CountersOn` do PRÓPRIO alvo, lida na resolução —
    /// nunca um número fixo, porque não há um: a contagem muda de partida
    /// para partida.
    #[test]
    fn remove_all_no_proprio_permanente_conta_o_que_ele_tem() {
        assert_eq!(
            efeito("remove all -1/-1 counters from ~"),
            Some(Effect::RemoveCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::MinusOneMinusOne,
                count: Value::CountersOn(ObjRef::SelfObject, CounterKind::MinusOneMinusOne),
            })
        );
    }

    /// "remove all pain counters from target creature": o alvo é ESCOLHIDO,
    /// mas ainda é UM objeto só — `Value::CountersOn(Target(0), ..)` lê o
    /// marcador do MESMO creature que `target` aponta, porque os dois vêm da
    /// mesma resolução de `parse_object_phrase` e nunca divergem.
    #[test]
    fn remove_all_em_alvo_escolhido_conta_o_alvo() {
        assert_eq!(
            efeito("remove all pain counters from target creature"),
            Some(Effect::RemoveCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::Named("pain".to_string()),
                count: Value::CountersOn(ObjRef::Target(0), CounterKind::Named("pain".to_string())),
            })
        );
    }

    /// "remove all fate counters from all permanents" (Oblivion Stone): o
    /// alvo é um CONJUNTO, e `Value::CountersOn(All(..), ..)` somaria o
    /// marcador do campo inteiro — a mesma soma tirada de CADA permanente
    /// tiraria mais do que cada um tem. Reprova, não aproxima.
    #[test]
    fn remove_all_em_conjunto_reprova_em_vez_de_somar() {
        let mut t = Targets::default();
        let erro = remove_counters("remove all fate counters from all permanents", &mut t)
            .expect_err("alvo de mais de um objeto não pode virar CountersOn somado");
        assert_eq!(erro.reason, "quantidade 'all' com alvo de mais de um objeto");
    }

    /// "remove all counters from it" — SEM tipo de marcador — continua de fora
    /// PARA ESTA FUNÇÃO: `CounterKind` só sabe UM tipo por vez, e um
    /// `RemoveCounters` só não carrega "todo marcador, de qualquer tipo".
    ///
    /// Isto NÃO é mais a última palavra sobre a frase (correção de
    /// 28/08/2026): `remove_all_counters`, registrada ANTES de
    /// `remove_counters` em `OBJECT_RULES`, intercepta exatamente esta forma e
    /// vira uma `Sequence` de um `RemoveCounters` por marcador do léxico
    /// fechado — é assim que Aether Snap e Blitz Leech compilam hoje. O que
    /// este teste prova é mais estreito, e continua verdadeiro: chamada
    /// SOZINHA, sem passar pela tabela, `remove_counters` nunca soube fazer
    /// isso e nunca vai saber — não é sua responsabilidade.
    #[test]
    fn remove_all_sem_tipo_de_marcador_continua_fora_desta_funcao() {
        let mut t = Targets::default();
        assert!(remove_counters("remove all counters from it", &mut t).is_err());
    }

    /// Confere que o seletor por trás de `Target(0)` é mesmo "target
    /// creature" — não um acidente de índice.
    #[test]
    fn alvo_escolhido_e_mesmo_criatura() {
        use mtg_core::ir::TargetKind;
        let mut t = Targets::default();
        remove_counters("remove all pain counters from target creature", &mut t)
            .expect("não deveria reprovar");
        assert_eq!(t.specs.len(), 1);
        let mut esperado = Selector::battlefield(Filter::HasType(mtg_core::types::CardType::Creature));
        esperado.max = Some(1);
        assert_eq!(t.specs[0].kind, TargetKind::Object(esperado));
    }
}

#[cfg(test)]
mod remove_all_counters_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Filter, PlayerRef, Selector};
    use mtg_core::types::CardType;

    fn efeito(s: &str) -> Option<Effect> {
        let mut t = Targets::default();
        remove_all_counters(s, &mut t).expect("não deveria reprovar")
    }

    /// Vampire Hexmage: alvo escolhido, SEM tipo de marcador nomeado. O
    /// efeito tem de ser uma `Sequence` com um `RemoveCounters` por marcador
    /// do léxico fechado — nunca um `RemoveCounters` só, que só sabe UM tipo.
    #[test]
    fn tira_todo_marcador_do_lexico_do_alvo_escolhido() {
        let out = efeito("remove all counters from target permanent");
        let Some(Effect::Sequence(steps)) = out else {
            panic!("esperava Sequence, veio {out:?}");
        };
        assert_eq!(steps.len(), 5 + BOOKKEEPING.len());
        let tem_mais_um_mais_um = steps.iter().any(|e| {
            matches!(
                e,
                Effect::RemoveCounters {
                    target: ObjRef::Target(0),
                    kind: CounterKind::PlusOnePlusOne,
                    count: Value::CountersOn(ObjRef::Target(0), CounterKind::PlusOnePlusOne),
                }
            )
        });
        assert!(tem_mais_um_mais_um, "faltou o marcador +1/+1 na sequência: {steps:?}");
    }

    /// Blitz Leech: "that creature" — a anáfora do alvo escolhido na frase
    /// ANTERIOR da mesma habilidade, não um "target" novo. Prova que esta
    /// função não presume "target", só delega a `parse_object_phrase` como
    /// `remove_counters` já faz.
    #[test]
    fn resolve_anafora_da_frase_anterior() {
        let mut t = Targets::default();
        t.object(Selector::battlefield(Filter::Any), "target creature")
            .expect("não deveria reprovar");
        let out = remove_all_counters("remove all counters from that creature", &mut t)
            .expect("não deveria reprovar");
        assert!(
            matches!(
                out,
                Some(Effect::Sequence(ref steps))
                    if steps.iter().any(|e| matches!(
                        e,
                        Effect::RemoveCounters { target: ObjRef::Target(0), .. }
                    ))
            ),
            "esperava Sequence apontando para o alvo já escolhido: {out:?}"
        );
    }

    /// "remove all rust counters from all permanents" (Oblivion Stone) NÃO é
    /// desta regra — o tipo está nomeado ("rust"), e quem cobre isso é
    /// `remove_counters`. Esta função só existe para a forma SEM tipo.
    #[test]
    fn tipo_nomeado_nao_e_comigo() {
        assert_eq!(efeito("remove all rust counters from target creature"), None);
    }

    /// Um conjunto ("each creature you control") pede `ForEach`: sem ele,
    /// `Value::CountersOn` somaria o marcador do CONJUNTO inteiro e tiraria
    /// essa soma de cada membro — mais do que cada um tem.
    #[test]
    fn conjunto_tira_de_cada_membro_via_for_each() {
        let out = efeito("remove all counters from each creature you control");
        let Some(Effect::ForEach { over, do_ }) = out else {
            panic!("esperava ForEach, veio {out:?}");
        };
        assert_eq!(
            over,
            Selector {
                zone: mtg_core::ir::ZoneScope::Battlefield,
                filter: Filter::HasType(CardType::Creature),
                owner_scope: Some(PlayerRef::You),
                max: None,
            }
        );
        let Effect::Sequence(steps) = *do_ else {
            panic!("esperava Sequence dentro do ForEach, veio {do_:?}");
        };
        assert_eq!(steps.len(), 5 + BOOKKEEPING.len());
        for step in &steps {
            let Effect::RemoveCounters { target, .. } = step else {
                panic!("passo que não é RemoveCounters: {step:?}");
            };
            assert_eq!(*target, ObjRef::Selected);
        }
    }

    /// Frase que não começa com "remove all counters from" não é desta
    /// regra.
    #[test]
    fn frase_diferente_nao_e_comigo() {
        assert_eq!(efeito("destroy target creature"), None);
    }
}

#[cfg(test)]
mod double_counters_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Filter, PlayerRef, Selector};
    use mtg_core::types::CardType;

    fn efeito(s: &str) -> Option<Effect> {
        let mut t = Targets::default();
        double_counters(s, &mut t).expect("não deveria reprovar")
    }

    /// Primordial Hydra: alvo é a própria fonte. `count` e `target` apontam
    /// para o MESMO `ObjRef` — reler a contagem atual e somá-la de volta é o
    /// que dobra, sem precisar de um `Effect` novo no IR.
    #[test]
    fn dobra_em_si_mesma() {
        assert_eq!(
            efeito("double the number of +1/+1 counters on ~"),
            Some(Effect::AddCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::PlusOnePlusOne,
                count: Value::CountersOn(ObjRef::SelfObject, CounterKind::PlusOnePlusOne),
            })
        );
    }

    /// Tanazir Quandrix: o alvo é ESCOLHIDO. `Target(0)` entra tanto no
    /// campo `target` quanto no `count` — dobra a contagem do alvo, não da
    /// fonte.
    #[test]
    fn dobra_em_alvo_escolhido() {
        let mut t = Targets::default();
        let out = double_counters("double the number of +1/+1 counters on target creature you control", &mut t)
            .expect("não deveria reprovar");
        assert_eq!(
            out,
            Some(Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::CountersOn(ObjRef::Target(0), CounterKind::PlusOnePlusOne),
            })
        );
        assert_eq!(t.specs.len(), 1);
    }

    /// Hydra's Growth: o alvo é o que a Aura encanta, não a própria Aura.
    #[test]
    fn dobra_em_criatura_encantada() {
        assert_eq!(
            efeito("double the number of +1/+1 counters on enchanted creature"),
            Some(Effect::AddCounters {
                target: ObjRef::Attached,
                kind: CounterKind::PlusOnePlusOne,
                count: Value::CountersOn(ObjRef::Attached, CounterKind::PlusOnePlusOne),
            })
        );
    }

    /// Kalonian Hydra: "each creature you control" é um CONJUNTO, e
    /// `Effect::AddCounters` sozinho avaliaria a contagem UMA vez e somaria o
    /// mesmo número em toda criatura — errado assim que duas criaturas têm
    /// contagens diferentes. Só `Effect::ForEach` reavalia por objeto.
    #[test]
    fn dobra_em_cada_criatura_do_conjunto_via_for_each() {
        assert_eq!(
            efeito("double the number of +1/+1 counters on each creature you control"),
            Some(Effect::ForEach {
                over: Selector {
                    zone: mtg_core::ir::ZoneScope::Battlefield,
                    filter: Filter::HasType(CardType::Creature),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                },
                do_: Box::new(Effect::AddCounters {
                    target: ObjRef::Selected,
                    kind: CounterKind::PlusOnePlusOne,
                    count: Value::CountersOn(ObjRef::Selected, CounterKind::PlusOnePlusOne),
                }),
            })
        );
    }

    /// Marcador de escudo é marcador-de-palavra-chave (a mesma armadilha do
    /// topo do arquivo): `counter_kind` o recusa de propósito, e dobrar um
    /// marcador que o motor nunca aplicou seria dobrar um número que não
    /// corresponde a nada em jogo.
    #[test]
    fn marcador_que_o_motor_nao_aplica_continua_reprovando() {
        assert!(double_counters("double the number of shield counters on ~", &mut Targets::default())
            .is_err());
    }

    /// Frase que não começa com "double the number of" não é desta regra —
    /// `Ok(None)`, não erro, para o despachante seguir tentando as outras.
    #[test]
    fn frase_diferente_nao_e_comigo() {
        assert_eq!(efeito("destroy target creature"), None);
    }
}

#[cfg(test)]
mod double_all_counters_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Filter, PlayerRef, Selector};
    use mtg_core::types::CardType;

    fn efeito(s: &str) -> Option<Effect> {
        let mut t = Targets::default();
        double_all_counters(s, &mut t).expect("não deveria reprovar")
    }

    /// Gilder Bairn: "target permanent" é UM objeto só. O efeito tem de ser
    /// um `Sequence` com um `AddCounters` por marcador do léxico fechado —
    /// não só +1/+1 — porque a carta não diz QUAL marcador dobra.
    #[test]
    fn gilder_bairn_dobra_todo_marcador_do_alvo_escolhido() {
        let out = efeito("double the number of each kind of counter on target permanent");
        let Some(Effect::Sequence(steps)) = out else {
            panic!("esperava Sequence, veio {out:?}");
        };
        // +1/+1, -1/-1, carga, lealdade e atordoamento são os cinco marcadores
        // fixos; os 87 de contabilidade completam a lista — nenhum a menos,
        // senão uma carta que só carrega um marcador de contabilidade (ex.:
        // "oil") nunca dobraria o dele.
        assert_eq!(steps.len(), 5 + super::BOOKKEEPING.len());
        let tem_mais_um_mais_um = steps.iter().any(|e| {
            matches!(
                e,
                Effect::AddCounters { target: ObjRef::Target(0), kind: CounterKind::PlusOnePlusOne, .. }
            )
        });
        assert!(tem_mais_um_mais_um, "faltou o marcador +1/+1 na sequência: {steps:?}");
        let tem_oleo = steps.iter().any(|e| {
            matches!(
                e,
                Effect::AddCounters {
                    target: ObjRef::Target(0),
                    kind: CounterKind::Named(n),
                    ..
                } if n == "oil"
            )
        });
        assert!(tem_oleo, "faltou o marcador de óleo na sequência: {steps:?}");
    }

    /// Cada passo da sequência conta A SI MESMO (`count` e `target` com o
    /// MESMO `ObjRef`) — a mesma dobra de `double_counters`, só repetida por
    /// marcador. Sem isto o passo de +1/+1 dobraria contando -1/-1, ou coisa
    /// parecida.
    #[test]
    fn cada_passo_conta_o_proprio_marcador() {
        let out = efeito("double the number of each kind of counter on ~");
        let Some(Effect::Sequence(steps)) = out else {
            panic!("esperava Sequence, veio {out:?}");
        };
        for step in &steps {
            let Effect::AddCounters { target, kind, count } = step else {
                panic!("passo que não é AddCounters: {step:?}");
            };
            assert_eq!(*count, Value::CountersOn(target.clone(), kind.clone()));
            assert_eq!(*target, ObjRef::SelfObject);
        }
    }

    /// Ultimate Spider-Man: "each Spider and legendary creature you control"
    /// é um CONJUNTO, e cada passo da sequência tem de rodar dentro de UM
    /// `ForEach` — a mesma armadilha de soma que `double_counters` já evita
    /// para um marcador só, agora com 92 marcadores ao mesmo tempo.
    #[test]
    fn conjunto_dobra_cada_membro_via_for_each() {
        let out = efeito("double the number of each kind of counter on each creature you control");
        let Some(Effect::ForEach { over, do_ }) = out else {
            panic!("esperava ForEach, veio {out:?}");
        };
        assert_eq!(
            over,
            Selector {
                zone: mtg_core::ir::ZoneScope::Battlefield,
                filter: Filter::HasType(CardType::Creature),
                owner_scope: Some(PlayerRef::You),
                max: None,
            }
        );
        let Effect::Sequence(steps) = *do_ else {
            panic!("esperava Sequence dentro do ForEach, veio {do_:?}");
        };
        assert_eq!(steps.len(), 5 + super::BOOKKEEPING.len());
        for step in &steps {
            let Effect::AddCounters { target, .. } = step else {
                panic!("passo que não é AddCounters: {step:?}");
            };
            assert_eq!(*target, ObjRef::Selected);
        }
    }

    /// "double the number of each kind of counter YOU HAVE" (Aetheric
    /// Amplifier) fala de marcador de JOGADOR (energia, veneno, ...), que
    /// `CounterKind`/`ObjRef` nem enxergam. `Ok(None)` — não erro — porque a
    /// frase não é desta forma, é a irmã de jogador que nenhuma regra de
    /// objeto cobre.
    #[test]
    fn marcador_de_jogador_nao_e_comigo() {
        assert_eq!(efeito("double the number of each kind of counter you have"), None);
    }

    /// A forma NOMEADA continua sendo a outra regra: "double the number of
    /// +1/+1 counters on ~" não fala de "each kind", e não pode virar uma
    /// sequência de 92 passos por engano.
    #[test]
    fn forma_nomeada_nao_e_comigo() {
        assert_eq!(efeito("double the number of +1/+1 counters on ~"), None);
    }

    /// Frase que não começa com "double the number of each kind of counter"
    /// não é desta regra.
    #[test]
    fn frase_diferente_nao_e_comigo() {
        assert_eq!(efeito("destroy target creature"), None);
    }
}

#[cfg(test)]
mod segundo_lote_bookkeeping_tests {
    // A carta INTEIRA, não só `counter_kind`: prova que o nome novo do léxico
    // chega até `Ability::Triggered`/`Ability::Activated`, e não só que
    // `counter_kind("foreshadow")` devolve `Some`.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use super::super::compile_card;
    use crate::scryfall::ScryfallCard;
    use mtg_core::card::{Ability, TriggerCondition};
    use mtg_core::ir::Effect;

    fn encantamento(name: &str, mana_cost: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana_cost.to_string()),
            type_line: Some("Enchantment".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("uncommon".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Ominous Seas: "foreshadow" entrou no léxico neste lote, e é o ÚNICO
    /// obstáculo da carta inteira — sem ele ela reprovava com `marcador
    /// 'foreshadow'` antes mesmo de tentar o resto dos dois parágrafos
    /// seguintes (o custo de remover oito marcadores, já genérico desde a
    /// rodada passada, e Cycling, palavra-chave comum). Compilar até
    /// `Ability::Triggered`/`Ability::Activated` prova que o nome novo
    /// atravessa tanto o EFEITO de pôr marcador quanto o CUSTO de removê-lo —
    /// não é vocabulário novo em nenhum dos dois, era só a palavra que faltava
    /// na lista fechada.
    #[test]
    fn ominous_seas_poe_e_remove_o_marcador_novo() {
        let c = encantamento(
            "Ominous Seas",
            "{1}{U}",
            "Whenever you draw a card, put a foreshadow counter on this enchantment.\n\
             Remove eight foreshadow counters from this enchantment: Create an 8/8 blue \
             Kraken creature token.\n\
             Cycling {2} ({2}, Discard this card: Draw a card.)",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let gatilho = out.def.abilities.iter().find_map(|a| match a {
            Ability::Triggered(t) if matches!(t.trigger, TriggerCondition::CardDrawn(_)) => Some(t),
            _ => None,
        });
        let gatilho = gatilho.expect("esperava gatilho de compra");
        let poe_o_marcador = matches!(
            &gatilho.effect,
            Effect::AddCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::Named(n),
                count: Value::Const(1),
            } if n == "foreshadow"
        );
        assert!(poe_o_marcador, "faltou pôr o marcador novo: {:?}", gatilho.effect);

        let ativada = out.def.abilities.iter().find_map(|a| match a {
            Ability::Activated(a) => Some(a),
            _ => None,
        });
        let ativada = ativada.expect("esperava habilidade ativada");
        assert_eq!(ativada.cost, Cost::RemoveCounters(8, CounterKind::Named("foreshadow".to_string())));
        let cria_o_kraken = matches!(
            &ativada.effect,
            Effect::CreateToken { count: Value::Const(1), .. }
        );
        assert!(cria_o_kraken, "faltou criar a ficha: {:?}", ativada.effect);
    }
}

#[cfg(test)]
mod terceiro_lote_bookkeeping_tests {
    // Os três nomes deste lote — diferente de `foreshadow` no lote anterior —
    // não são o ÚNICO obstáculo das suas cartas reais: Smoldering Egg trava
    // depois em "the amount of mana spent to cast that spell" (contagem que
    // `amount.rs` não expressa), War Balloon trava em "as long as ~ has three
    // or more counters, it's an artifact creature" (mudança condicional de
    // tipo, fora de `counters.rs`/`amount.rs`) e Xathrid Gorgon trava em
    // "gains defender and becomes a colorless artifact... activated abilities
    // can't be activated" (vocabulário de estática que este arquivo não
    // produz). Por isso os testes abaixo isolam só a FRASE que este arquivo
    // toca — provando que o marcador em si chega a `Ability::Triggered`/
    // `Ability::Activated`/`spell_effect` — em vez de compilar a carta real
    // inteira, que continuaria `Unsupported` por um motivo que não é este.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use super::super::compile_card;
    use crate::scryfall::ScryfallCard;
    use mtg_core::card::Ability;
    use mtg_core::ir::Effect;

    fn artefato(name: &str, mana_cost: &str, type_line: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana_cost.to_string()),
            type_line: Some(type_line.to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("uncommon".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// War Balloon, só a primeira frase ("{1}: Put a fire counter on this
    /// Vehicle."): prova que "fire" atravessa custo de mana + `AddCounters`
    /// pelo caminho normal de habilidade ativada — a cláusula condicional que
    /// transforma o Vehicle em criatura fica de fora de propósito (nota do
    /// módulo).
    #[test]
    fn fire_chega_ate_o_addcounters() {
        let c = artefato("Fire Isolate", "{1}", "Artifact", "{1}: Put a fire counter on this artifact.");
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let ativada = out
            .def
            .abilities
            .iter()
            .find_map(|a| match a { Ability::Activated(a) => Some(a), _ => None })
            .expect("esperava habilidade ativada");
        assert!(matches!(
            &ativada.effect,
            Effect::AddCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::Named(n),
                count: Value::Const(1),
            } if n == "fire"
        ));
    }

    /// Smoldering Egg, só a cláusula de marcador ("Whenever you cast an
    /// instant or sorcery spell, put an ember counter on this creature."),
    /// sem o "equal to the amount of mana spent to cast that spell" que
    /// continua fora do IR — a mesma separação de `fire_chega_ate_o_addcounters`.
    #[test]
    fn ember_chega_ate_o_addcounters() {
        let c = ScryfallCard {
            power: Some("0".to_string()),
            toughness: Some("2".to_string()),
            ..artefato(
                "Ember Isolate",
                "{1}{R}",
                "Creature — Dragon Egg",
                "Whenever you cast an instant or sorcery spell, put an ember counter on this creature.",
            )
        };
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let gatilho = out
            .def
            .abilities
            .iter()
            .find_map(|a| match a { Ability::Triggered(t) => Some(t), _ => None })
            .expect("esperava gatilho de conjuração");
        assert!(matches!(
            &gatilho.effect,
            Effect::AddCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::Named(n),
                count: Value::Const(1),
            } if n == "ember"
        ));
    }

    /// Xathrid Gorgon, só o efeito que põe o marcador ("Put a petrification
    /// counter on target creature."): os ganhos de defensor/artefato incolor
    /// e o travamento de habilidade ativada que vêm na sequência ficam de
    /// fora — vocabulário de `effect_object`/`static_ability`, não deste
    /// arquivo.
    #[test]
    fn petrification_chega_ate_o_addcounters() {
        let c = artefato(
            "Petrification Isolate",
            "{2}{B}",
            "Instant",
            "Put a petrification counter on target creature.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        assert!(matches!(
            &out.def.spell_effect,
            Some(Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::Named(n),
                count: Value::Const(1),
            }) if n == "petrification"
        ));
    }

    /// O terceiro lote não afrouxa a fronteira: nomes de marcador-de-palavra-
    /// chave continuam de fora, incluindo os vizinhos alfabéticos dos três
    /// nomes novos (`finality` fica logo perto de `fire` na ordem de leitura
    /// do arquivo, embora não do array).
    #[test]
    fn vizinhos_de_palavra_chave_continuam_recusados() {
        assert_eq!(counter_kind("shadow"), None);
        assert_eq!(counter_kind("finality"), None);
        assert_eq!(counter_kind("hone"), None);
    }
}

#[cfg(test)]
mod quarto_lote_bookkeeping_tests {
    // A carta INTEIRA, não só `counter_kind`: a mesma disciplina dos lotes
    // anteriores — provar que o nome novo chega até `Ability::Triggered`/
    // `Ability::Static`, não só que a palavra está na lista.
    //
    // As duas cartas reais que motivaram este lote (Chance Encounter e
    // Weatherlight Compleated) continuam `Unsupported` por OUTRO motivo que
    // este arquivo não cobre — "whenever you win a coin flip" (gatilho de
    // moeda, `trigger.rs`) e "it's a Phyrexian creature in addition to its
    // other types" sem bônus de P/T que o acompanhe (`static_ability.rs`),
    // respectivamente. Por isso os testes abaixo isolam só a FRASE de
    // marcador com um gatilho/estática que JÁ compila hoje — a mesma
    // separação que `terceiro_lote_bookkeeping_tests` já usa para
    // `fire`/`ember`/`petrification`.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use super::super::compile_card;
    use crate::scryfall::ScryfallCard;
    use mtg_core::card::{Ability, StaticMod};
    use mtg_core::ir::{Cmp, Condition, Keyword, Value};

    fn encantamento(name: &str, mana_cost: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana_cost.to_string()),
            type_line: Some("Enchantment".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("uncommon".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// "luck" entrou no quarto lote: o gatilho põe o marcador e a estática lê
    /// a contagem contra dez, as duas cláusulas escritas na PRÓPRIA carta —
    /// exatamente a regra que separa bookkeeping de marcador com regra
    /// intrínseca.
    #[test]
    fn luck_poe_e_e_lido_pela_condicao_estatica() {
        let c = encantamento(
            "Luck Isolate",
            "{2}{W}",
            "Whenever you gain life, put a luck counter on this enchantment.\n\
             As long as this enchantment has ten or more luck counters on it, it has hexproof.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let poe_o_marcador = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Triggered(t)
                    if matches!(
                        &t.effect,
                        Effect::AddCounters {
                            target: ObjRef::SelfObject,
                            kind: CounterKind::Named(n),
                            count: Value::Const(1),
                        } if n == "luck"
                    )
            )
        });
        assert!(poe_o_marcador, "faltou pôr o marcador novo: {:?}", out.def.abilities);
        let condicao = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Static(s)
                    if matches!(s.modification, StaticMod::GrantKeywords(ref k) if k == &[Keyword::Hexproof])
                        && matches!(
                            &s.condition,
                            Condition::Compare(
                                Value::CountersOn(ObjRef::SelfObject, CounterKind::Named(n)),
                                Cmp::Ge,
                                Value::Const(10),
                            ) if n == "luck"
                        )
            )
        });
        assert!(condicao, "faltou a condição estática lendo o marcador: {:?}", out.def.abilities);
    }

    /// "phyresis" (Weatherlight Compleated), isolada pela mesma separação:
    /// a contagem alimenta uma condição de característica de verdade
    /// (`counter_condition`, `static_ability.rs`), não só um `AddCounters`
    /// solto.
    #[test]
    fn phyresis_alimenta_condicao_estatica() {
        let c = encantamento(
            "Phyresis Isolate",
            "{4}{U}",
            "Whenever a creature you control dies, put a phyresis counter on this enchantment.\n\
             As long as this enchantment has four or more phyresis counters on it, it has flying.",
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let condicao = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Static(s)
                    if matches!(s.modification, StaticMod::GrantKeywords(ref k) if k == &[Keyword::Flying])
                        && matches!(
                            &s.condition,
                            Condition::Compare(
                                Value::CountersOn(ObjRef::SelfObject, CounterKind::Named(n)),
                                Cmp::Ge,
                                Value::Const(4),
                            ) if n == "phyresis"
                        )
            )
        });
        assert!(condicao, "faltou a condição estática lendo o marcador: {:?}", out.def.abilities);
    }

    /// `contract`/`token`/`ticket` marcam o JOGADOR, não o objeto — a mesma
    /// fronteira de `energy`/`poison`/`experience` do topo do arquivo.
    /// `haste` é marcador de palavra-chave (a mesma armadilha de
    /// `shield`/`flying`), e `primeval` tem regra intrínseca explicada em
    /// texto-lembrete sem cláusula própria na carta. Nenhum dos cinco entrou
    /// no quarto lote.
    #[test]
    fn candidatos_do_quarto_lote_que_nao_sao_bookkeeping_continuam_fora() {
        assert_eq!(counter_kind("contract"), None);
        assert_eq!(counter_kind("token"), None);
        assert_eq!(counter_kind("ticket"), None);
        assert_eq!(counter_kind("haste"), None);
        assert_eq!(counter_kind("primeval"), None);
    }
}

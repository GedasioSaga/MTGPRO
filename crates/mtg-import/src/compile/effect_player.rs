//! Família **efeito com sujeito jogador**: comprar, ganhar vida, descartar,
//! moer, sacrificar.
//!
//! O despachante resolve o sujeito uma vez só e entrega a cada reconhecedor o
//! `PlayerRef` já pronto e o que sobrou da frase. Imperativo sem sujeito
//! ("Draw a card.") fala com o controlador, e é por isso que a lista de
//! reconhecedores aceita tanto "draws " quanto "draw ".
//!
//! Efeito novo = uma função aqui + uma linha em `PLAYER_RULES`.

use mtg_core::ir::{
    ColorPool, Condition, Effect, Filter, ObjRef, PlayerRef, RevealDest, Selector, Value,
    ZoneScope,
};

use crate::parse::{parse_mana_cost, Parsed, Unsupported};

use super::amount::{parse_amount, parse_card_count, parse_card_filter, split_count};
use super::effect;
use super::registry;
use super::search::search_noun_phrase;
use super::selector::{
    parse_filter_phrase, parse_player_phrase, parse_selector_phrase, push_player_count_antecedent,
};
use super::targets::Targets;
use super::text::trim_for_reason;

/// Sujeitos de jogador reconhecidos na ABERTURA de uma frase.
///
/// Promovido a constante de módulo (22/08/2026) porque [`split_player_clauses`]
/// também precisa da lista: é ela quem distingue "cláusula que reabre sujeito"
/// ("... and you gain 2 life") de "cláusula que continua o mesmo sujeito"
/// ("... and loses 2 life"). Duas cópias divergiriam cedo ou tarde.
///
/// Lista fechada e em fatia, não em array de tamanho fixo: sujeito novo é uma
/// linha, e o tamanho escrito à mão só servia para quebrar a compilação de
/// quem acrescentasse um.
///
/// As formas anáforicas ("that player", "its controller") só resolvem quando
/// uma frase anterior já escolheu o antecedente; sem ele `parse_player_phrase`
/// devolve `None`, o laço segue para o próximo sujeito e a frase acaba
/// reprovando — que é o certo, porque pronome sem antecedente não aponta
/// para jogador nenhum.
const SUBJECTS: &[&str] = &[
    "you ",
    "target player ",
    "target opponent ",
    "each opponent ",
    "each player ",
    // "cada OUTRO jogador" (Grave Pact, Shattergang Brothers, Syphon Mind):
    // `mtg-core` não modela equipe (CR 800.4e não existe no motor — ver
    // `state.rs::opponents`, que devolve todo mundo menos o controlador), e
    // por isso o conjunto que esta frase pede É EXATAMENTE `Opponents`. Vem
    // depois de "each opponent "/"each player " porque nenhuma delas é
    // prefixo dela — a ordem entre as três não muda o resultado, só fica
    // perto das primas para o próximo leitor achar.
    "each other player ",
    "~'s controller ",
    "that player ",
    "its controller ",
    "its owner ",
    "that creature's controller ",
    // "defending player" nomeia o jogador do EVENTO de ataque (CR 506.4d),
    // não um alvo nem um genitivo — por isso fica fora de
    // `parse_player_phrase`, que só resolve as duas famílias, e vira
    // `PlayerRef::TriggerPlayer` direto aqui. Fora de gatilho de ataque o
    // motor resolve a variante para lista vazia (`query.rs`), então uma
    // carta que use a frase fora desse contexto só perde o efeito — não
    // troca de alvo por engano.
    "defending player ",
];

/// Verbos que abrem cláusula de efeito de jogador SEM reabrir o sujeito —
/// quase sempre o mesmo prefixo que a função correspondente em `PLAYER_RULES`
/// aceita sozinha. Existe só para achar fronteira de cláusula numa lista
/// encadeada ("descarta duas cartas, mói uma, e perde 1 de vida"); quem
/// reconhece o efeito em si continua sendo `registry::PLAYER_RULES` — com UMA
/// exceção: "create"/"creates" é fronteira de cláusula desta família, mas o
/// reconhecedor é de outra (`effect_object::create_token`, via o atalho em
/// `parse_player_sentence`). Ver o comentário junto da entrada abaixo.
const CLAUSE_VERBS: &[&str] = &[
    "draws ",
    "draw ",
    "gains ",
    "gain ",
    "loses ",
    "lose ",
    "discards ",
    "discard ",
    "mills ",
    "mill ",
    "scries ",
    "scry ",
    "surveils ",
    "surveil ",
    "sacrifices ",
    "sacrifice ",
    // "you lose 1 life and create a Treasure token" (Namazu Trader, Ramirez
    // DePietro): o verbo em si não é desta família — quem reconhece
    // `create ...` é `effect_object::create_token` —, mas a fronteira de
    // cláusula É. Sem esta entrada `classify_clause` reprovava a lista
    // INTEIRA (a exigência de que todas as partes classifiquem é
    // tudo-ou-nada), e "lose 1 life and create a token" nunca chegava a
    // separar as duas orações. Ver o `match` em `parse_player_sentence` para
    // onde "create ..." de fato resolve.
    "creates ",
    "create ",
];

/// Uma cláusula dentro de uma lista de efeitos do mesmo período.
enum Clause<'a> {
    /// Continua o sujeito da cláusula anterior — verbo novo, sujeito velho.
    SameSubject(&'a str),
    /// Reabre o sujeito por extenso — frase independente completa.
    NewSubject(&'a str),
}

/// A oração abre com verbo de jogador na TERCEIRA pessoa ("loses 2 life",
/// "draws a card"): sinal de que o sujeito foi dito antes e ficou calado.
/// Imperativo nunca termina em "s", então quem corta uma frase por " and "
/// sem checar isto trata a oração como "você" e erra o jogador.
pub(super) fn inherits_player_subject(clause: &str) -> bool {
    CLAUSE_VERBS.iter().any(|v| v.ends_with("s ") && clause.starts_with(v))
}

/// `None` quando o texto não abre nem com verbo de continuação nem com sujeito
/// novo — ou seja, não é fronteira de cláusula nenhuma, e quem chamou deve
/// tratar a frase inteira como uma coisa só.
fn classify_clause(part: &str) -> Option<Clause<'_>> {
    if CLAUSE_VERBS.iter().any(|v| part.starts_with(v)) {
        return Some(Clause::SameSubject(part));
    }
    if SUBJECTS.iter().any(|s| part.starts_with(s)) {
        return Some(Clause::NewSubject(part));
    }
    None
}

/// Quebra o que sobrou depois do sujeito em cláusulas encadeadas do mesmo
/// período — "discards two cards, mills a card, and loses 1 life" (Mind
/// Drain) ou "loses 2 life and you gain 2 life" (drenagem de vida, sujeito
/// novo no meio da frase).
///
/// `None` quando não há fronteira válida — inclusive quando não há fronteira
/// NENHUMA, porque aí a frase é de uma cláusula só e segue pelo caminho normal
/// de `PLAYER_RULES` direto. A exigência de que TODAS as partes classifiquem
/// (via `collect` num `Option`) é o que evita falso positivo: "sacrifice a
/// creature, artifact, or enchantment" também tem vírgula, mas "artifact" não
/// abre cláusula nenhuma, então a lista inteira é rejeitada e o filtro sobra
/// inteiro para `parse_filter_phrase` resolver do jeito de sempre.
fn split_player_clauses(rest: &str) -> Option<Vec<Clause<'_>>> {
    let mut parts: Vec<&str> = if rest.contains(", ") {
        rest.split(", ").collect()
    } else {
        let (head, tail) = rest.split_once(" and ")?;
        vec![head, tail]
    };
    if parts.len() < 2 {
        return None;
    }
    // O último item da lista carrega o conectivo colado: "A, B, and C" e "A,
    // then B" viram só "and C" / "then B" no último pedaço do `split`.
    if let Some(last) = parts.last_mut() {
        *last = last.strip_prefix("and ").or_else(|| last.strip_prefix("then ")).unwrap_or(last);
    }
    parts.into_iter().map(classify_clause).collect()
}

/// "you gain X life and draw X cards, where X is the number of creatures you
/// control" (Camaraderie) — o oráculo define a variável UMA VEZ no fim do
/// período e cada cláusula anterior a lê, não uma por cláusula.
/// `parse_amount`/`parse_card_count` (`amount.rs`) já sabem ler "X, where X
/// is ..." e "X cards, where X is ..." sozinhos, mas só quando a frase
/// INTEIRA é feita de "X life"/"X cards" — aqui "X life" é só um PEDAÇO,
/// colado a outra cláusula por "and". Em vez de duplicar a gramática de
/// quantidade aqui, reescreve cada pedaço para a forma "equal to
/// <quantidade>" que os dois reconhecedores já entendem, e deixa o resto do
/// despachante (`split_player_clauses` + `PLAYER_RULES`) seguir do jeito de
/// sempre — cada cláusula reavalia a MESMA quantidade, o que é fiel porque
/// nenhum efeito desta família muda o conjunto que ela conta antes do
/// próximo ler (ganhar vida ou comprar carta não altera "creatures you
/// control").
///
/// `None` quando a frase não tem a marca ", where x is " ou quando, tendo a
/// marca, nenhuma das duas formas conhecidas aparece na cabeça — sinal de que
/// é uma construção que este reconhecedor não cobre (`~ deals X damage...`,
/// por exemplo, é `effect::damage`, não esta família), e mexer sem achar
/// "x life"/"x cards" perderia a cláusula de fora em silêncio.
fn expand_shared_x(s: &str) -> Option<String> {
    let (head, amount_phrase) = s.split_once(", where x is ")?;
    if !head.contains("x life") && !head.contains("x cards") && !head.contains("x card ") {
        return None;
    }
    // "x cards" antes de "x card ": a segunda forma é PREFIXO de substring da
    // primeira ("x card" cabe dentro de "x cards"), e trocá-la primeiro
    // deixaria um "s" órfão colado no fim da frase reescrita.
    let rewritten = head
        .replace("x cards", &format!("cards equal to {amount_phrase}"))
        .replace("x card ", &format!("card equal to {amount_phrase} "))
        .replace("x life", &format!("life equal to {amount_phrase}"));
    Some(rewritten)
}

/// Subconjunto de regras seguro para [`parse_compound_subject`]: nenhuma
/// destas funções toca `Targets`, então repetir a mesma regra para os dois
/// lados do "and" nunca desloca índice de alvo de ninguém. Fica de fora
/// `search::search_library` e `effect_object::gain_control` — os dois usam
/// `t` para alvo de objeto, e duas buscas/dois controles no mesmo período
/// empurrariam alvo duas vezes sem que este reconhecedor tenha como saber se
/// é isso que o texto quer — e fica de fora `effect_object::create_token`,
/// que sempre atribui a ficha a "você": aplicá-lo ao segundo jogador criaria
/// a ficha do lado errado.
const COMPOUND_SAFE_RULES: &[registry::PlayerRule] = &[
    draw, gain_life, lose_life, discard, mill, scry, surveil, sacrifice, add_mana,
    shuffle_library, extra_turn, win_game, lose_game,
];

/// Resolve um sintagma de jogador ISOLADO — a frase inteira, sem verbo
/// depois — para [`parse_compound_subject`]. Cobre os mesmos dois casos que
/// não passam por `parse_player_phrase` no laço de `SUBJECTS` abaixo
/// (`defending player`, `each other player`); o resto cai no reconhecedor
/// geral de sintagma de jogador.
fn resolve_lone_subject(phrase: &str, t: &mut Targets) -> Parsed<Option<PlayerRef>> {
    match phrase {
        "defending player" => Ok(Some(PlayerRef::TriggerPlayer)),
        "each other player" => Ok(Some(PlayerRef::Opponents)),
        _ => parse_player_phrase(phrase, t),
    }
}

/// "you and target opponent each draw a card" (Farsight Adept, Secret
/// Rendezvous) — sujeito composto por DOIS jogadores que sofrem o MESMO
/// efeito, um de cada vez. Diferente de [`split_player_clauses`], que junta
/// VERBOS diferentes do MESMO sujeito: aqui o sujeito é que dobra e o verbo é
/// um só, repetido para cada lado.
///
/// `None` quando qualquer parte não resolve — sujeito que não é jogador
/// (`target permanent`, no "you and target permanent you control each gain
/// protection"), ou verbo fora de [`COMPOUND_SAFE_RULES`] — e a frase segue
/// para o caminho normal, que já reprovava sozinho: isto nunca piora um
/// resultado, só melhora o que a checagem extra alcança.
fn parse_compound_subject(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some((heads, verb_phrase)) = s.split_once(" each ") else {
        return Ok(None);
    };
    let Some((first, second)) = heads.split_once(" and ") else {
        return Ok(None);
    };
    let Some(a) = resolve_lone_subject(first.trim(), t)? else {
        return Ok(None);
    };
    let Some(b) = resolve_lone_subject(second.trim(), t)? else {
        return Ok(None);
    };
    for &rule in COMPOUND_SAFE_RULES {
        if let Some(effect_a) = rule(a.clone(), verb_phrase, t)? {
            let Some(effect_b) = rule(b.clone(), verb_phrase, t)? else {
                return Ok(None);
            };
            return Ok(Some(Effect::Sequence(vec![effect_a, effect_b])));
        }
    }
    Ok(None)
}

/// Frases cujo sujeito é jogador: "you draw a card", "each opponent loses 2 life".
pub(super) fn parse_player_sentence(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let rewritten = expand_shared_x(s);
    let s = rewritten.as_deref().unwrap_or(s);
    // "you may have target opponent discard a card" (Ebon Dragon, Nath of the
    // Gilt-Leaf): depois que `effect::optional` descasca o "you may ", sobra
    // "have target opponent discard a card" — o "have" é a construção causativa
    // do inglês ("você faz com que X aconteça"), não um segundo sujeito nem um
    // verbo próprio. Quem decide já foi capturado pelo `May` de fora; tirar o
    // "have" daqui é só destrinchar a mesma frase que "target opponent discard
    // a card" sozinha já reconhece.
    let s = s.strip_prefix("have ").unwrap_or(s);
    // Sujeito composto ("you and target opponent each ...") precisa ser
    // tentado ANTES do laço de `SUBJECTS`: "you " sozinho já é prefixo de
    // "you and target opponent each draw a card", e o laço abaixo consumiria
    // só o "you" deixando "and target opponent each draw a card" como resto —
    // que nenhum verbo de `PLAYER_RULES` reconhece.
    if let Some(effect) = parse_compound_subject(s, t)? {
        return Ok(Some(effect));
    }
    let mut found: Option<(PlayerRef, &str)> = None;
    for &subject in SUBJECTS {
        if let Some(rest) = s.strip_prefix(subject) {
            let who = if subject == "defending player " {
                PlayerRef::TriggerPlayer
            } else if subject == "each other player " {
                // CR 800.4e (equipe) não existe no motor — `state.rs::opponents`
                // devolve todo mundo menos o controlador, que é EXATAMENTE o
                // conjunto que "each other player" nomeia numa mesa sem equipe.
                // Por isso o mapeamento é direto, sem passar por
                // `parse_player_phrase`: aquela função resolve sintagma de
                // jogador em geral, e "each other player" não é um deles — é
                // "each opponent" dito de outro jeito (Grave Pact, Shattergang
                // Brothers, Syphon Mind).
                PlayerRef::Opponents
            } else {
                match parse_player_phrase(subject.trim(), t)? {
                    Some(p) => p,
                    None => continue,
                }
            };
            found = Some((who, rest.trim()));
            break;
        }
    }
    // Imperativo sem sujeito ("Draw a card.") fala com o controlador.
    let (player, rest) = match found {
        Some(x) => x,
        None => (PlayerRef::You, s),
    };

    // A lista de cláusulas encadeadas vem ANTES do reconhecedor de frase única
    // de propósito: "discards two cards, mills a card, and loses 1 life"
    // (Mind Drain) tem o texto inteiro entregue a `discard`, que come até o
    // fim procurando a quantidade e reprova com o motivo enganoso
    // "quantidade" — a frase real são três cláusulas, não um número esquisito.
    // Tentando a lista primeiro, `discard` só vê a fatia que é dela.
    if let Some(clauses) = split_player_clauses(rest) {
        let mut effects = Vec::with_capacity(clauses.len());
        for clause in clauses {
            let effect = match clause {
                // Mesmo sujeito: cada cláusula passa pela MESMA tabela de
                // regras que a frase inteira usaria sozinha, só que vendo
                // apenas o seu pedaço.
                Clause::SameSubject(text) => {
                    // Mesmo sinal de dono do laço de baixo (comentário lá) —
                    // aqui a cláusula reaproveita o SUJEITO já resolvido da
                    // frase inteira, então o antecedente é o mesmo.
                    let _count_antecedent = push_player_count_antecedent(&player);
                    let mut matched = None;
                    for &rule in registry::PLAYER_RULES {
                        if let Some(effect) = rule(player.clone(), text, t)? {
                            matched = Some(effect);
                            break;
                        }
                    }
                    match matched {
                        Some(effect) => effect,
                        // Toda entrada de `CLAUSE_VERBS` tem uma função
                        // correspondente em `PLAYER_RULES` — EXCETO
                        // "create"/"creates", que é fronteira de cláusula
                        // desta família mas reconhecedor de outra
                        // (`effect_object::create_token`). Só é seguro
                        // reaproveitar o dispatcher inteiro
                        // (`effect::parse_sentence`) quando o sujeito É
                        // "você": `create_token` sempre atribui a ficha a
                        // "você" (CR não muda isso por texto nenhum, é o
                        // comportamento fixo da função), e aqui o texto já
                        // GARANTE que o sujeito É "você" — sujeito diferente
                        // faria a ficha do oponente nascer do seu lado, e
                        // fica de fora. Qualquer OUTRO verbo sem `matched`
                        // seria a lista e a tabela terem divergido de
                        // verdade; melhor reprovar a carta inteira do que
                        // arriscar meia lista.
                        None if player == PlayerRef::You && text.starts_with("create") => {
                            match effect::parse_sentence(text, t) {
                                Ok(effect) => effect,
                                Err(_) => return Ok(None),
                            }
                        }
                        None => return Ok(None),
                    }
                }
                // Sujeito novo: a cláusula é uma frase de jogador completa,
                // então recompila do zero por `parse_player_sentence` — é o
                // único jeito de dar ao sujeito NOVO a mesma resolução
                // (`~'s controller`, `each opponent`, etc.) que o primeiro
                // teve.
                Clause::NewSubject(text) => match parse_player_sentence(text, t)? {
                    Some(effect) => effect,
                    None => return Ok(None),
                },
            };
            effects.push(effect);
        }
        return Ok(Some(Effect::Sequence(effects)));
    }

    // O clone existe porque `PlayerRef::ControllerOf` carrega um `Box`: cada
    // reconhecedor recebe o sujeito por valor para poder embuti-lo no `Effect`,
    // e o próximo da fila precisa do sujeito intacto.
    //
    // "target player loses 1 life for each tapped artifact **they** control"
    // (Burden of Greed) e "target opponent loses life equal to the number of
    // creatures **they** control" (Villainous Wrath): o SUJEITO desta frase é
    // exatamente o antecedente que "they"/"their" retomam dentro dela — liga
    // SEMPRE, mesmo quando `player` é um conjunto (`Each`/`Opponents`), porque
    // aí `push_player_count_antecedent` desliga o sinal de propósito (ver o
    // comentário lá) e isso PRECISA sombrear um antecedente de gatilho mais
    // externo: "each opponent loses 1 life for each creature they control"
    // dentro de "when ~ enters, ..." não pode herdar `TriggerPlayer` de fora
    // só porque este sujeito não resolve sozinho. (30/08/2026)
    let _count_antecedent = push_player_count_antecedent(&player);
    for &rule in registry::PLAYER_RULES {
        if let Some(effect) = rule(player.clone(), rest, t)? {
            return Ok(Some(effect));
        }
    }
    Ok(None)
}

pub(super) fn draw(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["draws ", "draw "] {
        if let Some(count_text) = rest.strip_prefix(verb) {
            let count = parse_card_count(count_text)?;
            return Ok(Some(Effect::DrawCards { count, player }));
        }
    }
    Ok(None)
}

pub(super) fn gain_life(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["gains ", "gain "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            if let Some(amount) = parse_life_amount(rest) {
                return Ok(Some(Effect::GainLife { amount: amount?, player }));
            }
        }
    }
    Ok(None)
}

pub(super) fn lose_life(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["loses ", "lose "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            if let Some(amount) = parse_life_amount(rest) {
                return Ok(Some(Effect::LoseLife { amount: amount?, player }));
            }
        }
    }
    Ok(None)
}

/// Quantidade de vida escrita depois do verbo, nas três formas que o oráculo
/// usa: "2 life", "life equal to <quantidade>" e "N life for each <conjunto>".
///
/// `None` quer dizer "não é frase de vida", e é o que mantém "gain control of
/// target creature" seguindo para o próximo reconhecedor — ela entra aqui pelo
/// mesmo verbo "gain ". `Some(Err)` quer dizer que é frase de vida e a
/// quantidade não cabe no IR, e aí a carta reprova em vez de ganhar outro
/// número.
fn parse_life_amount(rest: &str) -> Option<Parsed<Value>> {
    if let Some(counted) = rest.strip_prefix("life equal to ") {
        return Some(parse_amount(counted));
    }
    if let Some((each, set)) = rest.split_once(" life for each ") {
        return Some(life_for_each(each, set));
    }
    let n = rest.strip_suffix(" life")?;
    Some(parse_amount(n))
}

/// "2 life for each artifact you control" — o número da frente multiplica o
/// tamanho do conjunto.
///
/// A contagem sai de `parse_amount` pelo prefixo canônico "the number of ":
/// quem conta conjunto é `amount`, e reescrever a contagem aqui daria duas
/// gramáticas para o mesmo sintagma — é assim que "creatures you control" passa
/// a valer uma coisa na vida e outra na compra.
fn life_for_each(each: &str, set: &str) -> Parsed<Value> {
    let count = parse_amount(&format!("the number of {set}"))?;
    match parse_amount(each)? {
        Value::Const(1) => Ok(count),
        other => Ok(Value::Mul(Box::new(other), Box::new(count))),
    }
}

/// "Add {R}{R}." e "Add one mana of any color." — mana que vai para a reserva
/// do jogador na resolução.
///
/// Habilidade de mana ("{T}: Add {G}") **não** passa por aqui:
/// `parse_mana_ability` vem antes em `ABILITY_RULES` e a captura como
/// `Ability::Mana`, que é a única forma que o motor enxerga como fonte para
/// pagar custo. O que sobra para este reconhecedor é mana de mágica ("Seismic
/// Spike") e de habilidade disparada ("When this creature enters, add one mana
/// of any color").
///
/// As formas aceitas são um subconjunto exato das que `parse_mana_production`
/// aceita, e isso é de propósito: forma que só este lado lesse viraria
/// habilidade ativada com mana na pilha mesmo quando a de mana daria conta.
///
/// Fica de fora "add two mana of any one color": `AddManaAnyColor` escolhe a cor
/// de cada mana separadamente, e as duas do texto são obrigatoriamente da mesma.
pub(super) fn add_mana(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    // "target player adds one mana of any color" (Color Pie): sujeito por
    // extenso conjuga o verbo na terceira pessoa, e só a forma imperativa
    // ("add ...", falando com "você") era aceita. Sem este ramo a frase
    // reprovava com o motivo genérico `frase 'target player adds ...'` mesmo
    // com o sujeito já resolvido — o despachante nunca chegava a testar o
    // verbo porque nenhum prefixo casava.
    let Some(what) = rest.strip_prefix("add ").or_else(|| rest.strip_prefix("adds ")) else {
        return Ok(None);
    };
    let what = what.trim();
    if what == "one mana of any color" {
        return Ok(Some(Effect::AddManaAnyColor { count: Value::c(1), player }));
    }
    // "Add two mana in any combination of colors." (Manamorphose, Cosmic
    // Crucible, Wizard's Rockets com X): a MESMA regra CR 106.9 de "one mana
    // of any color" acima — cada mana da soma escolhe cor por conta própria —,
    // só que "in any combination" é como o oráculo escreve isto quando são
    // DUAS OU MAIS. Não confundir com "N mana of any UMA cor" (mesma cor para
    // todas): aquela forma continua de fora pelo motivo já documentado no
    // topo da função — `AddManaAnyColor` não tem como amarrar as N escolhas a
    // uma cor só.
    if let Some(count_text) = what.strip_suffix(" mana in any combination of colors") {
        return Ok(Some(Effect::AddManaAnyColor { count: parse_amount(count_text)?, player }));
    }
    if let Some(effect) = restricted_pool_mana(what, &player) {
        return Ok(Some(effect));
    }
    // Erro aqui é "não é esta frase", não reprovação: "add {r} for each goblin
    // on the battlefield" tem símbolo no começo e contagem no fim, e o IR ainda
    // não tem símbolo com quantidade — deixar a carta de fora é o certo.
    let Ok(cost) = parse_mana_cost(what) else {
        return Ok(None);
    };
    if cost.symbols.is_empty() {
        return Ok(None);
    }
    Ok(Some(Effect::AddMana { symbols: cost.symbols, player }))
}

/// "Add one mana of any color that a land you control could produce." e "Add
/// one mana of any color among legendary creatures and planeswalkers you
/// control." — cardápio de [`ColorPool`] em vez das cinco cores.
///
/// Fellwar Stone, Exotic Orchard, Reflecting Pool, Star Compass, Mox Amber: no
/// oráculo estas são habilidades DE MANA (CR 605.1a) — mas `ManaProduction`
/// ainda não tem a variante restrita para carregar o cardápio (item de peso
/// 22 do plano desta rodada, fora deste escopo: exige mexer no solucionador
/// de mana que as ~8.500 cartas jogáveis usam). `parse_mana_ability`
/// (`activated.rs`) já reprova essas frases e a habilidade cai para
/// `parse_activated`, que normalmente recusaria por CR 605.1a (mana sem alvo
/// não pode ir para a pilha) — a exceção que deixa passar está lá, ao lado
/// desta função, e a compila como ativada comum. Pior regra (usa a pilha, o
/// bot não soma como fonte para pagar custo) mas ainda produz o mana certo
/// quando o jogador ativa — melhor que a carta não fazer nada.
///
/// `None` para a forma anafórica — "that land could produce" (Benthic
/// Explorers), "the sacrificed land could produce" (Squandered Resources) —
/// que aponta para um objeto ESPECÍFICO escolhido no custo de ativação, não
/// para um conjunto do tabuleiro. `parse_pool_selector` já recusa essas por
/// não terem dono explícito na frase; compilar "that land" como "qualquer
/// terreno de qualquer lado da mesa" daria cor a mais do que a carta produz.
fn restricted_pool_mana(what: &str, player: &PlayerRef) -> Option<Effect> {
    for prefix in ["one mana of any color ", "one mana of any type "] {
        let Some(tail) = what.strip_prefix(prefix) else { continue };
        let pool = if let Some(phrase) = tail.strip_suffix(" could produce") {
            let phrase = phrase.strip_prefix("that ")?;
            ColorPool::CouldProduce(parse_pool_selector(phrase)?)
        } else if let Some(phrase) = tail.strip_prefix("among ") {
            ColorPool::ColorsOf(parse_pool_selector(phrase)?)
        } else {
            continue;
        };
        return Some(Effect::AddManaRestricted { count: Value::c(1), player: player.clone(), pool });
    }
    None
}

/// Seletor do cardápio: campo de batalha por padrão ("a land you control"),
/// cemitério quando a frase termina em "in your graveyard" ("legendary
/// creature cards in your graveyard", The Grey Havens).
///
/// Exige DONO explícito (`owner_scope` preenchido) de propósito — ver o motivo
/// em [`restricted_pool_mana`]. Toda carta do catálogo com cardápio de verdade
/// diz "you control"/"an opponent controls"/"in your graveyard"; quem não diz
/// é a forma anafórica que este seletor precisa recusar.
fn parse_pool_selector(phrase: &str) -> Option<Selector> {
    let selector = match phrase.strip_suffix(" in your graveyard") {
        Some(head) => Selector {
            zone: ZoneScope::Graveyard,
            filter: parse_filter_phrase(head).ok()?.filter,
            owner_scope: Some(PlayerRef::You),
            max: None,
        },
        None => parse_selector_phrase(phrase).ok()?,
    };
    selector.owner_scope.is_some().then_some(selector)
}

pub(super) fn discard(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["discards ", "discard "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            // "that player discards that card" (Duress, Thoughtseize,
            // Inquisition of Kozilek e a família Thoughtseize): "that card" é
            // o objeto que a frase ANTERIOR desta mesma habilidade guardou em
            // `ctx.remembered` via `choose_from_revealed_hand` — a escolha é
            // de QUEM CONTROLA o efeito, nunca de quem descarta (CR 701.8
            // sozinho deixaria o DONO da mão escolher, o oposto do que a carta
            // pede). Vem antes de `parse_card_count`, que não sabe ler "that"
            // e reprovaria com o motivo enganoso `quantidade 'that card'`.
            if rest == "that card" {
                return Ok(Some(Effect::DiscardObject { target: ObjRef::Remembered(0) }));
            }
            let random = rest.ends_with("at random");
            if let Ok(count) = parse_card_count(rest) {
                return Ok(Some(Effect::Discard { count, player, filter: Filter::Any, random }));
            }
            // "discard a creature card", "discard two nonland cards": o
            // substantivo antes de "card(s)" é FILTRO, não ruído sobrando —
            // e é exatamente por isso que `parse_card_count` reprova (ela só
            // sabe ler número, nunca adjetivo). O par (conta, filtro) é o
            // mesmo que `sacrifice`, duas funções abaixo, já usa para
            // permanente; `parse_card_filter` é quem sabe descascar
            // "card"/"cards" de um sintagma de CARTA em vez de permanente.
            let sem_aleatorio = rest.trim_end_matches("at random").trim();
            let (n, phrase) = split_count(sem_aleatorio);
            let filter = parse_card_filter(phrase)?;
            return Ok(Some(Effect::Discard {
                count: Value::Const(i32::from(n)),
                player,
                filter,
                random,
            }));
        }
    }
    Ok(None)
}

pub(super) fn mill(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["mills ", "mill "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            let count = parse_card_count(rest)?;
            return Ok(Some(Effect::Mill { count, player }));
        }
    }
    Ok(None)
}

pub(super) fn scry(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    // "scries" é a conjugação de terceira pessoa quando o sujeito foi dito
    // por extenso ("each opponent scries 1"); o oráculo mais comum é
    // imperativo ("scry 1"), então a forma sem "-s" vem primeiro.
    for verb in ["scry ", "scries "] {
        if let Some(n) = rest.strip_prefix(verb) {
            return Ok(Some(Effect::Scry { count: parse_amount(n)?, player }));
        }
    }
    Ok(None)
}

pub(super) fn surveil(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["surveil ", "surveils "] {
        if let Some(n) = rest.strip_prefix(verb) {
            return Ok(Some(Effect::Surveil { count: parse_amount(n)?, player }));
        }
    }
    Ok(None)
}

pub(super) fn sacrifice(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["sacrifices ", "sacrifice "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            // "sacrifice all creatures you control" (Death Pit Offering, Yukora):
            // TODAS, não uma. Sem o ramo, "all" caía em `split_count` como
            // quantidade ausente e a carta sacrificava uma criatura só. O
            // conjunto é o dos permanentes que "você controla" — por isso só
            // vale com sujeito "você" e com o dono dito na frase.
            if let Some(phrase) = rest.strip_prefix("all ") {
                let selector = parse_selector_phrase(phrase)?;
                if player != PlayerRef::You || selector.owner_scope != Some(PlayerRef::You) {
                    return Err(Unsupported::new(format!("sacrificar todos '{}'", trim_for_reason(phrase))));
                }
                return Ok(Some(Effect::SacrificeObject { target: ObjRef::All(selector) }));
            }
            let (count, phrase) = split_sacrifice_count(rest);
            let filter = parse_filter_phrase(phrase)?;
            return Ok(Some(Effect::Sacrifice { player, count, filter: filter.filter }));
        }
    }
    Ok(None)
}

/// Como [`split_count`], mas também aceita "X" (CR 107.3h) — "sacrifice X
/// creatures" (Eliminate the Competition, Death Cloud, Meathook Massacre II):
/// o oráculo usa a mesma letra do custo de lançamento, e `split_count` só lê
/// número por extenso ou algarismo, então devolvia `(1, "x creatures")` e
/// `parse_filter_phrase` reprovava com `substantivo 'x'` — "x" não é adjetivo
/// nem substantivo, é quantidade. `Effect::Sacrifice.count` já é `Value`, não
/// `u8`, então a variante variável cabe sem mudar o IR.
fn split_sacrifice_count(phrase: &str) -> (Value, &str) {
    if let Some(rest) = phrase.strip_prefix("x ") {
        return (Value::X, rest);
    }
    let (n, rest) = split_count(phrase);
    (Value::Const(i32::from(n)), rest)
}

/// "Shuffle your library." (Soothsaying, Madblind Mountain) e "target player
/// shuffles their library" — `Effect::ShuffleLibrary` já existe no IR e o
/// motor já o executa (`engine/resolve.rs`); só faltava o reconhecedor
/// avulso, porque a única fonte anterior era [`super::search::search_library`],
/// que só o produz como CAUDA de uma busca ("search ..., then shuffle").
/// Frase solta como esta nunca passava por lá.
///
/// Não aceita objeto além de "library": "shuffle your hand and graveyard into
/// your library" (Restore Balance) e "shuffle ~ into its owner's library"
/// embaralham OUTRA coisa para dentro da biblioteca, não a biblioteca em si, e
/// o IR não tem efeito para isso — cair no `None` genérico é o certo.
pub(super) fn shuffle_library(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["shuffles ", "shuffle "] {
        let Some(tail) = rest.strip_prefix(verb) else { continue };
        if tail == "your library" || tail == "their library" {
            return Ok(Some(Effect::ShuffleLibrary { player }));
        }
    }
    Ok(None)
}

/// "Target opponent reveals their hand." (Duress, Thoughtseize, Mind Rot's
/// família de discard-por-escolha) e "you reveal your hand" (mais rara, mesmo
/// verbo com sujeito "você"). CR 701.16: revelar não move nada de zona nem
/// escolhe nada por si — só torna a mão pública —, e é por isso que
/// `Effect::Reveal` carrega apenas o seletor, sem contagem nem filtro: a mão
/// inteira é sempre o conjunto revelado nesta forma (a forma "reveal a number
/// of cards from their hand equal to X" é outra frase, com outra contagem, e
/// fica de fora — o texto real do catálogo não fala de card nenhum "a mais"
/// aqui).
pub(super) fn reveal_hand(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if !matches!(rest, "reveals their hand" | "reveal their hand" | "reveals your hand" | "reveal your hand")
    {
        return Ok(None);
    }
    let selector = Selector { zone: ZoneScope::Hand, filter: Filter::Any, owner_scope: Some(player), max: None };
    Ok(Some(Effect::Reveal { source: selector }))
}

/// "Reveal the top card of your library." / "Reveal the top four cards of
/// your library." — abre a família mais frequente de "reveal the top" do
/// catálogo (Mulch, Dark Confidant, Merfolk Wayfinder, Wrenn and Seven...).
/// Fecha com [`sort_revealed`] logo abaixo, que lê a segunda frase do mesmo
/// período.
///
/// Aceita "reveal"/"reveals" e "your"/"their" nas quatro combinações, do
/// mesmo jeito que [`reveal_hand`] acima: a carta nunca escreve pronome que
/// não bate com o sujeito, então as quatro formas juntas não abrem porta
/// para ler frase que a carta não tem — só evitam repetir a função quatro
/// vezes.
pub(super) fn reveal_top_of_library(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(tail) =
        ["reveals the top ", "reveal the top "].iter().find_map(|v| rest.strip_prefix(v))
    else {
        return Ok(None);
    };
    if tail == "card of your library" || tail == "card of their library" {
        return Ok(Some(Effect::RevealTopOfLibrary { count: Value::Const(1), player }));
    }
    let Some(count_text) = tail
        .strip_suffix(" cards of your library")
        .or_else(|| tail.strip_suffix(" cards of their library"))
    else {
        return Ok(None);
    };
    let count = parse_amount(count_text)?;
    Ok(Some(Effect::RevealTopOfLibrary { count, player }))
}

/// "Look at the top card of your library." / "Look at the top three cards of
/// target player's library." — a família "olhar o topo", separada de
/// [`reveal_top_of_library`] (acima) porque CR 701.16 trata "look at" e
/// "reveal" como coisas diferentes: olhar não torna a carta informação
/// pública, revelar torna. A DIFERENÇA só importa quando algum efeito reage a
/// "foi revelado" como evento — e nenhum do catálogo reage (não há gatilho
/// "whenever a card is revealed" implementado; `Effect::Reveal` documenta que
/// o motor já trata toda zona como informação completa, revelada ou não).
/// Sem esse consumidor, o comportamento de jogo de "olhar N" e "revelar N" é
/// IDÊNTICO neste motor — nenhum move carta, os dois só leem o topo e guardam
/// os ids em `ctx.remembered` —, e por isso este reconhecedor emite o MESMO
/// `Effect::RevealTopOfLibrary`.
///
/// Só fecha quando NADA mais vem na mesma frase: qualquer cláusula depois
/// ("then put them back in any order", "you may reveal a \<filtro\> card from
/// among them...") pede ESCOLHER dentro do lote olhado, e o IR não tem efeito
/// para "escolher até um do lote e mandar o resto para outro lugar" — só
/// `Effect::SortRevealed`, que reparte o lote INTEIRO por filtro (todo
/// casado vai para `matched`), não deixa o jogador escolher QUANTOS mover.
/// Usá-lo aqui trocaria "você pode escolher um" por "todos os que baterem
/// vão automaticamente", que é outra carta. Fica documentado no relatório
/// desta rodada como pedido de IR (`ChooseFromRevealed` com `max` de
/// cartas escolhidas), fora do escopo dos três arquivos desta família.
///
/// A biblioteca olhada pode ser de outro jogador ("target player's library",
/// "target opponent's library", "each opponent's library"): quem resolve o
/// possessivo é [`parse_player_phrase`], a MESMA função que já resolve
/// "target player"/"target opponent" na posição de sujeito — reaproveitada
/// aqui na posição de dono de zona, registrando alvo quando precisa
/// (`Targets::player`). "your"/"their" continuam batendo com o sujeito já
/// resolvido pelo despachante, do mesmo jeito que `reveal_top_of_library`
/// acima faz, sem average de concordância extra: o oráculo nunca escreve
/// pronome que não bata com o sujeito.
pub(super) fn look_at_top_of_library(player: PlayerRef, rest: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(tail) =
        ["look at the top ", "looks at the top "].iter().find_map(|v| rest.strip_prefix(v))
    else {
        return Ok(None);
    };
    let (count, owner_text) = match tail.strip_prefix("card of ") {
        Some(o) => (Value::Const(1), o),
        None => {
            let Some((n, o)) = tail.split_once(" cards of ") else { return Ok(None) };
            (parse_amount(n)?, o)
        }
    };
    let Some(owner) = look_library_owner(owner_text, player, t)? else { return Ok(None) };
    Ok(Some(Effect::RevealTopOfLibrary { count, player: owner }))
}

/// De quem é a biblioteca em "look at the top N cards of \<isto\>" — usado só
/// por [`look_at_top_of_library`], acima. "your"/"their" ecoam o sujeito já
/// resolvido pelo despachante (o mesmo convênio de `reveal_top_of_library`);
/// qualquer outra forma é um possessivo de jogador ("target player's",
/// "each opponent's", "that player's") que `parse_player_phrase` já sabe ler
/// — só falta cortar o "'s library" antes de entregar a ela.
fn look_library_owner(text: &str, player: PlayerRef, t: &mut Targets) -> Parsed<Option<PlayerRef>> {
    match text {
        "your library" | "their library" => Ok(Some(player)),
        _ => match text.strip_suffix("'s library") {
            Some(head) => parse_player_phrase(head, t),
            None => Ok(None),
        },
    }
}

/// "If it's a \<tipo\> card, you may reveal it and put it into your hand." —
/// a segunda frase de "Look at the top card of your library." em Domri Rade
/// (+1), Dryad Greenseeker, Frost Augur e Narset Transcendent (+1) — texto
/// real, 29/08/2026.
///
/// Chamada por [`super::effect::if_then`] ANTES do caminho genérico de
/// condição (`static_ability::parse_condition`), e por um motivo que não dá
/// para consertar depois: "it" aqui é o objeto que a frase ANTERIOR desta
/// MESMA habilidade acabou de olhar — `ObjRef::Remembered(0)`, gravado por
/// `Effect::RevealTopOfLibrary` em `engine/resolve.rs::reveal_top_of_library`
/// — e não o sujeito da própria habilidade estática (`~`/"enchanted
/// creature") que `parse_condition` resolveria para QUALQUER "it's" depois de
/// normalizar a contração. As duas leituras produzem `Condition::Matches`
/// com o MESMO tipo, e nenhuma delas falha em compilar — a diferença é
/// silenciosa: pelo caminho genérico a carta compilaria perguntando se a
/// PRÓPRIA FONTE é do tipo certo, não a carta olhada, e essa é exatamente a
/// classe de erro que este projeto não pode cometer duas vezes. Por isso este
/// reconhecedor tem de vir ANTES e nunca como recuperação de um `Err`.
///
/// Sem uma `RevealTopOfLibrary` antes na mesma `Sequence` (nenhuma carta real
/// escreve esta frase fora dessa família), `ObjRef::Remembered(0)` não aponta
/// para objeto nenhum — `engine/query.rs::resolve_objects` devolve lista
/// vazia — e `Condition::Matches` nunca casa: inofensivo, nunca a mágica
/// errada.
///
/// O sintagma de tipo reaproveita [`search_noun_phrase`], o MESMO léxico que
/// `search::search_library` já usa para "search your library for a \<tipo\>
/// card" — é o mesmo vocabulário de tipo de carta, só aplicado a uma carta
/// olhada em vez de procurada (ver o comentário dela sobre esta reutilização).
///
/// Só fecha na forma exata "you may reveal it and put it into your hand".
/// Variantes reais do catálogo ficam de fora de propósito, cada uma por uma
/// peça de IR que falta:
///   - "...put it onto the battlefield" (Bison Whistle) — destino diferente,
///     mesma ideia, mas nenhuma carta desta amostra fecha sozinha nesta forma
///     sem a cláusula "otherwise" que vem depois.
///   - "If you don't put the card into your hand, you may put it into your
///     graveyard" (Archghoul of Thraben, Sarinth Steelseeker, Territory
///     Culler, Traveling Botanist...) — pede mover `Remembered(0)` para o
///     cemitério, e o único efeito genérico de cemitério por `ObjRef`
///     (`Effect::DiscardObject`) exige a carta estar na MÃO
///     (`engine/turn.rs::discard_card`); moída para fora da biblioteca ele
///     não faz nada, em silêncio.
///   - "...you may put it on the bottom of your library" como ramo NEGADO
///     ("if you don't...") — `Effect::PutOnBottomOfLibrary` até existe, mas
///     o IR não tem `Condition` para "a ação opcional anterior NÃO
///     aconteceu" (só a ação em si, via `Effect::May`), então a segunda
///     frase não tem como saber se a primeira foi aceita.
///
/// Cada uma dessas fica reportada com o motivo de sempre (`Ok(None)` aqui,
/// frase cai no genérico) em vez de aproximar — pedido de IR para quem tiver
/// escopo em `ir.rs`/`engine/resolve.rs`, fora dos três arquivos desta rodada.
pub(super) fn reveal_top_card_if_type(rest: &str) -> Parsed<Option<Effect>> {
    const ACTION: &str = ", you may reveal it and put it into your hand";
    let Some(rest) = rest.strip_prefix("it's ") else { return Ok(None) };
    let Some(type_phrase) = rest.strip_suffix(ACTION) else { return Ok(None) };
    let filter = match search_noun_phrase(type_phrase) {
        Ok(f) => f,
        // "não é comigo" continua sendo o motivo da frase inteira: um
        // sintagma de tipo que `search_noun_phrase` não reconhece não vira
        // `Err` aqui — quem chamou (`if_then`) ainda tenta o caminho
        // genérico, que pode ter outra leitura para o mesmo texto.
        Err(_) => return Ok(None),
    };
    let cond = Condition::Matches(ObjRef::Remembered(0), filter);
    let then_do = Effect::May {
        do_: Box::new(Effect::ReturnToHand { target: ObjRef::Remembered(0) }),
        prompt: "reveal it and put it into your hand".to_string(),
    };
    Ok(Some(Effect::Conditional { cond, then_do: Box::new(then_do), else_do: None }))
}

/// "Put all land cards revealed this way into your hand and the rest into
/// your graveyard." / "... and the rest on the bottom of your library in
/// any order." — fecha a família aberta por [`reveal_top_of_library`], acima.
///
/// Opera sobre o lote que a frase ANTERIOR do mesmo período acabou de revelar
/// (`Effect::SortRevealed` lê `ctx.remembered` na resolução, não um seletor de
/// zona — ver o comentário do próprio `Effect`), e por isso não confere
/// antecedente nenhum aqui: ao contrário de [`choose_from_revealed_hand`],
/// que precisa saber QUEM foi revelado para montar o seletor, aqui o
/// vínculo é inteiramente do motor. Uma carta que usasse esta frase sem
/// `RevealTopOfLibrary` antes simplesmente reverteria um lote vazio — o
/// mesmo "nada a repartir" que `choose_from_zone` já trata sem cair a
/// partida.
///
/// Só `PlayerRef::You` fecha: o catálogo inteiro escreve "sua mão"/"seu
/// cemitério" para o jogador que revelou, nunca a zona de outro jogador —
/// não há carta real que revele DO seu topo e entregue a mão a um oponente.
pub(super) fn sort_revealed(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if player != PlayerRef::You {
        return Ok(None);
    }
    let Some(tail) = rest.strip_prefix("put all ") else { return Ok(None) };
    let Some((filter_phrase, tail)) = tail.split_once(" cards revealed this way ") else {
        return Ok(None);
    };
    let Some((matched_text, rest_text)) = tail.split_once(" and the rest ") else {
        return Ok(None);
    };
    // As duas metades do período usam o MESMO vocabulário de destino — só o
    // lado casado nunca escreve "on the bottom" (nenhuma carta do catálogo
    // manda o lote que CASOU para o fundo da biblioteca e só "o resto" para
    // outro lugar) —, então uma função só cobre as duas posições.
    let Some(matched) = parse_reveal_dest_phrase(matched_text) else { return Ok(None) };
    let Some(rest_dest) = parse_reveal_dest_phrase(rest_text) else { return Ok(None) };
    let filter = parse_filter_phrase(filter_phrase)?.filter;
    Ok(Some(Effect::SortRevealed { matches: filter, matched, rest: rest_dest }))
}

/// Onde uma metade do lote revelado vai parar, nas quatro formas fechadas que
/// o catálogo usa: mão, cemitério (dos dois lados — The Fourteenth Doctor
/// manda o lote CASADO para o cemitério e o resto para o fundo, o inverso do
/// resto da família), ou embaixo da biblioteca, distinguindo ordem aleatória
/// (The Fourteenth Doctor, Sunbird's Invocation) de ordem à escolha (o resto
/// da família). Ver o comentário de `RevealDest::BottomOfLibrary`.
fn parse_reveal_dest_phrase(text: &str) -> Option<RevealDest> {
    match text {
        "into your hand" => Some(RevealDest::Hand),
        "into your graveyard" => Some(RevealDest::Graveyard),
        "on the bottom of your library in any order" => {
            Some(RevealDest::BottomOfLibrary { random: false })
        }
        "on the bottom of your library in a random order" => {
            Some(RevealDest::BottomOfLibrary { random: true })
        }
        _ => None,
    }
}

/// "Reveal cards from the top of your library until you reveal a \<filtro\>
/// card." — abre a forma de "reveal the top" cuja contagem NÃO é fixa (essa é
/// [`reveal_top_of_library`], acima): quantas cartas saem da biblioteca
/// depende de achar o filtro, não de um número impresso. Fecha com
/// [`put_last_revealed`], logo abaixo, que lê a segunda frase do mesmo
/// período.
///
/// Só a forma singular ("a"/"an \<filtro\> card") produz `RevealUntil`: a
/// segunda frase desta família nunca reafirma o filtro por extenso, só diz
/// "that card" — e `Effect::SortLastRevealed` (ver o comentário em `ir.rs`)
/// só sabe qual carta é "essa" quando a parada foi de UMA carta. "reveal
/// cards ... until you reveal two/three/X \<filtro\> cards" é outra forma, de
/// contagem maior, cuja segunda frase reafirma o filtro no plural ("those
/// \<filtro\> cards") — este reconhecedor não fecha essa forma de propósito,
/// em vez de arriscar meia partilha.
pub(super) fn reveal_until(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let tail = [
        "reveals cards from the top of your library until you reveal ",
        "reveal cards from the top of your library until you reveal ",
        "reveals cards from the top of their library until you reveal ",
        "reveal cards from the top of their library until you reveal ",
    ]
    .iter()
    .find_map(|v| rest.strip_prefix(v));
    let Some(tail) = tail else { return Ok(None) };
    let (n, phrase) = split_count(tail);
    if n != 1 {
        return Ok(None);
    }
    let filter = parse_card_filter(phrase)?;
    Ok(Some(Effect::RevealUntil { filter, count: Value::Const(1), player }))
}

/// "Put that card into \<matched\> and the rest \<rest\>." — fecha o período
/// aberto por [`reveal_until`], acima. "That card" não reafirma o filtro —
/// quem decidiu qual carta é "essa" já foi a resolução de `RevealUntil`
/// (`Effect::SortLastRevealed`, ver o comentário em `ir.rs`), e por isso este
/// reconhecedor não precisa ler filtro nenhum, só os dois destinos.
///
/// Só `PlayerRef::You` fecha, pelo mesmo motivo de [`sort_revealed`]: o
/// catálogo inteiro desta forma fala de "sua" biblioteca.
pub(super) fn put_last_revealed(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if player != PlayerRef::You {
        return Ok(None);
    }
    let Some(tail) = rest.strip_prefix("put that card ") else { return Ok(None) };
    let Some((matched_text, rest_text)) = tail.split_once(" and ") else { return Ok(None) };
    let Some(matched) = parse_matched_reveal_dest(matched_text) else { return Ok(None) };
    let Some(rest_dest) = parse_last_rest_dest(rest_text) else { return Ok(None) };
    Ok(Some(Effect::SortLastRevealed { matched, rest: rest_dest }))
}

/// Onde a carta que casou o filtro de `reveal_until` vai parar. Só três
/// formas — o catálogo desta frase nunca manda "essa carta" para o cemitério
/// nem para baixo da biblioteca, só mão ou campo (virado ou não).
fn parse_matched_reveal_dest(text: &str) -> Option<RevealDest> {
    match text {
        "into your hand" => Some(RevealDest::Hand),
        "onto the battlefield" => Some(RevealDest::Battlefield { tapped: false }),
        "onto the battlefield tapped" => Some(RevealDest::Battlefield { tapped: true }),
        _ => None,
    }
}

/// Onde o resto do lote revelado (tudo que NÃO casou) vai parar. Aceita as
/// duas formas com "the rest" (mesmo vocabulário de [`parse_reveal_dest_phrase`],
/// acima) e mais duas que só aparecem nesta frase singular: "exile all other
/// cards revealed this way" (Sacred Guide, Aesthetic Consultation) e "all
/// other cards revealed this way into your graveyard" (Hermit Druid) — as
/// duas nomeiam o MESMO conjunto ("all other" = "the rest", já que só uma
/// carta casou), só com sintaxe diferente da forma "the rest ...".
fn parse_last_rest_dest(text: &str) -> Option<RevealDest> {
    match text {
        "the rest on the bottom of your library in any order" => {
            Some(RevealDest::BottomOfLibrary { random: false })
        }
        "the rest on the bottom of your library in a random order" => {
            Some(RevealDest::BottomOfLibrary { random: true })
        }
        "the rest into your graveyard" | "all other cards revealed this way into your graveyard" => {
            Some(RevealDest::Graveyard)
        }
        "exile all other cards revealed this way" => Some(RevealDest::Exile),
        _ => None,
    }
}

/// "You choose a nonland card from it." (Duress e a família Thoughtseize),
/// sozinha ou seguida de "and exile that card"/"and exile it" no MESMO
/// período (Castigate, Night Terrors quando o exílio está na mesma frase).
///
/// "it" só tem antecedente quando uma frase ANTERIOR desta habilidade nomeou
/// um jogador-alvo — a mão que "target opponent reveals their hand" acabou de
/// revelar (CR 701.16b: a escolha e a revelação falam do mesmo jogador,
/// sempre). Sem esse antecedente (`t.last_player()`), "it" não aponta para
/// mão nenhuma e a frase segue reprovando pelo motivo de sempre — não é
/// aproximado para "sua própria mão", que seria outra carta.
///
/// Só `PlayerRef::You` escolhe: o catálogo inteiro escreve esta forma como
/// "you choose", nunca com outro sujeito — Thoughtseize não deixa o dono da
/// mão escolher o que ele mesmo descarta.
pub(super) fn choose_from_revealed_hand(
    player: PlayerRef,
    rest: &str,
    t: &mut Targets,
) -> Parsed<Option<Effect>> {
    if player != PlayerRef::You {
        return Ok(None);
    }
    let Some(phrase) = rest.strip_prefix("choose ") else { return Ok(None) };
    let Some((filter_phrase, tail)) = phrase.split_once(" from it") else { return Ok(None) };
    let Some(owner_idx) = t.last_player() else { return Ok(None) };
    // "a nonland card" -> ("a", "nonland card"): o artigo/número na frente do
    // substantivo é ruído aqui, exatamente como em `discard` (só UM cartão é
    // escolhido sempre, então a contagem em si não carrega informação nova).
    let (_, noun_phrase) = split_count(filter_phrase);
    let filter = parse_card_filter(noun_phrase)?;
    // `max: None` de propósito: limitar o SELETOR a 1 candidato escolheria
    // arbitrariamente o primeiro card por id, e não deixaria `chooser`
    // escolher de verdade entre todos os que casam o filtro. Quem restringe a
    // UM é `ask_select` na resolução (`engine/resolve.rs::choose_from_zone`),
    // depois de ver a lista inteira.
    let selector = Selector {
        zone: ZoneScope::Hand,
        filter,
        owner_scope: Some(PlayerRef::Target(owner_idx)),
        max: None,
    };
    let choose = Effect::ChooseFromZone { source: selector, chooser: PlayerRef::You };
    match tail.trim() {
        "" => Ok(Some(choose)),
        // "You choose a nonland card from it and exile that card." (Castigate,
        // Duress-com-exílio): o exílio está na MESMA frase, então não precisa
        // do elo entre sentenças que `discard`/`that card` usa — o `Sequence`
        // de dois passos já basta, com `ObjRef::Remembered(0)` apontando para
        // a escolha que acabou de ser empurrada.
        "and exile that card" | "and exile it" => Ok(Some(Effect::Sequence(vec![
            choose,
            Effect::Exile { target: ObjRef::Remembered(0), until_source_leaves: false },
        ]))),
        _ => Ok(None),
    }
}

/// "Take an extra turn after this one." (Time Warp, Temporal Manipulation,
/// Nexus of Fate) e "target player takes two extra turns after this one."
/// (Time Stretch) — CR 500.7. `Effect::ExtraTurn` já existe no IR e o motor já
/// o executa empilhando o jogador em `state.extra_turns`
/// (`engine/resolve.rs`), mas nenhum reconhecedor o produzia ainda.
///
/// "after this one" é ruído fixo: toda carta do oráculo com este efeito o
/// escreve do mesmo jeito, e ele não muda o comportamento — CR 500.7 já é
/// sempre um turno inserido logo depois do atual. "Duas" vira uma `Sequence`
/// de dois `ExtraTurn`: o motor empilha cada chamada separadamente, e repetir
/// o efeito duas vezes é exatamente essa pilha.
pub(super) fn extra_turn(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["takes ", "take "] {
        let Some(tail) = rest.strip_prefix(verb) else { continue };
        let Some(tail) = tail.strip_suffix(" after this one") else { continue };
        let count = match tail {
            "an extra turn" => 1,
            "two extra turns" => 2,
            _ => continue,
        };
        let mut turns: Vec<Effect> =
            (0..count).map(|_| Effect::ExtraTurn { player: player.clone() }).collect();
        return Ok(Some(if count == 1 { turns.remove(0) } else { Effect::Sequence(turns) }));
    }
    Ok(None)
}

pub(super) fn win_game(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if rest != "wins the game" && rest != "win the game" {
        return Ok(None);
    }
    Ok(Some(Effect::WinGame { player }))
}

pub(super) fn lose_game(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if rest != "loses the game" && rest != "lose the game" {
        return Ok(None);
    }
    Ok(Some(Effect::LoseGame { player }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    //! `parse_player_sentence` é a porta da frente da família inteira — os
    //! testes entram por ela, não pelos reconhecedores, pela mesma razão de
    //! `compile::tests`: o que tem de continuar valendo é a frase, não o
    //! caminho interno que a reconhece.
    use super::*;

    fn efeito(s: &str) -> Effect {
        let mut t = Targets::default();
        parse_player_sentence(s, &mut t)
            .expect("frase reprovou")
            .unwrap_or_else(|| panic!("frase não virou efeito: {s}"))
    }

    /// "defending player discards a card" — recorte de Shrieking Specter
    /// (`data/catalog.db`, `unsupported_reason` era literalmente esta frase
    /// antes da entrada em `SUBJECTS`). O sujeito precisa virar
    /// `PlayerRef::TriggerPlayer`, não `Opponents`: numa mesa de quatro,
    /// `Opponents` cobraria dos três, e só um deles é quem defendeu o ataque.
    #[test]
    fn jogador_defensor_vira_trigger_player() {
        assert_eq!(
            efeito("defending player discards a card"),
            Effect::Discard {
                count: Value::Const(1),
                player: PlayerRef::TriggerPlayer,
                filter: Filter::Any,
                random: false,
            }
        );
    }

    /// Mesmo sujeito, outro verbo da família — recorte de Silent Skimmer.
    /// Prova que a entrada em `SUBJECTS` alimenta `PLAYER_RULES` inteiro, não
    /// só o reconhecedor testado acima.
    #[test]
    fn jogador_defensor_perde_vida() {
        assert_eq!(
            efeito("defending player loses 2 life"),
            Effect::LoseLife { amount: Value::Const(2), player: PlayerRef::TriggerPlayer }
        );
    }

    /// Recorte de Thraximundar: sacrifício com contagem e filtro, para provar
    /// que o sujeito novo não colide com o resto da frase.
    #[test]
    fn jogador_defensor_sacrifica_com_filtro() {
        assert_eq!(
            efeito("defending player sacrifices a creature of their choice"),
            Effect::Sacrifice {
                player: PlayerRef::TriggerPlayer,
                count: Value::Const(1),
                filter: Filter::HasType(mtg_core::types::CardType::Creature),
            }
        );
    }

    /// Recorte de Run Afoul e Clip Wings: "of their choice" também aparece no
    /// MEIO do sintagma, com um qualificador depois dela ("with flying") — não
    /// só no fim, que era o único caso que `parse_filter_phrase` já cortava.
    /// Antes de 24/08/2026 a frase inteira reprovava com o motivo absurdo
    /// `substantivo 'of'`.
    #[test]
    fn escolha_no_meio_do_sintagma_com_qualificador_depois() {
        assert_eq!(
            efeito("defending player sacrifices a creature of their choice with flying"),
            Effect::Sacrifice {
                player: PlayerRef::TriggerPlayer,
                count: Value::Const(1),
                filter: Filter::And(vec![
                    Filter::HasType(mtg_core::types::CardType::Creature),
                    Filter::HasKeyword(mtg_core::ir::Keyword::Flying),
                ]),
            }
        );
    }

    /// Recorte de Mind Drain: três cláusulas do MESMO sujeito, cada uma com
    /// verbo próprio ("discards", "mills", "loses"). Antes de
    /// `split_player_clauses` a frase inteira ia parar em `parse_card_count`
    /// e reprovava com o motivo enganoso `quantidade 'two cards, mills a
    /// card, and loses 1 life'` — o texto real não é um número esquisito, são
    /// três frases.
    #[test]
    fn lista_de_clausulas_do_mesmo_sujeito() {
        assert_eq!(
            efeito("target opponent discards two cards, mills a card, and loses 1 life"),
            Effect::Sequence(vec![
                Effect::Discard {
                    count: Value::Const(2),
                    player: PlayerRef::Target(0),
                    filter: Filter::Any,
                    random: false,
                },
                Effect::Mill { count: Value::Const(1), player: PlayerRef::Target(0) },
                Effect::LoseLife { amount: Value::Const(1), player: PlayerRef::Target(0) },
            ])
        );
    }

    /// Recorte de Vampire's Kiss: a segunda cláusula reabre o sujeito por
    /// extenso ("and you gain 2 life") em vez de continuar o da primeira. As
    /// duas cláusulas apontam para jogadores DIFERENTES — misturar os dois
    /// sob o mesmo `PlayerRef` faria você perder a vida do oponente, ou o
    /// oponente ganhar a que era sua.
    #[test]
    fn segunda_clausula_reabre_o_sujeito() {
        assert_eq!(
            efeito("target player loses 2 life and you gain 2 life"),
            Effect::Sequence(vec![
                Effect::LoseLife { amount: Value::Const(2), player: PlayerRef::Target(0) },
                Effect::GainLife { amount: Value::Const(2), player: PlayerRef::You },
            ])
        );
    }

    /// Recorte de Bullseye, Death Dealer: "discard a nonland card" — o
    /// adjetivo antes de "card" é filtro, não ruído. Antes desta regra
    /// `parse_card_count` reprovava com `quantidade 'a nonland'` porque só
    /// sabe ler número.
    ///
    /// O filtro sai como `And([Not(Land), Any])`, não `Not(Land)` puro:
    /// `parse_filter_phrase` sempre casa adjetivo com substantivo, e sem
    /// substantivo escrito o substantivo é `Any` — equivalente a `Not(Land)`
    /// sozinho (`Any` sempre casa), só que é a mesma forma que qualquer outro
    /// adjetivo sem substantivo produziria. Testar a forma real, não uma
    /// simplificação que `parse_card_filter` não faz.
    #[test]
    fn descarte_filtrado_por_tipo() {
        assert_eq!(
            efeito("discard a nonland card"),
            Effect::Discard {
                count: Value::Const(1),
                player: PlayerRef::You,
                filter: Filter::And(vec![
                    Filter::Not(Box::new(Filter::HasType(mtg_core::types::CardType::Land))),
                    Filter::Any,
                ]),
                random: false,
            }
        );
    }

    /// Negativo: "sacrifice a creature, artifact, or enchantment" tem
    /// vírgula, mas nem "artifact" nem "or enchantment" abrem cláusula de
    /// jogador nenhuma — a vírgula ali é do FILTRO. `split_player_clauses`
    /// precisa recusar a lista inteira, senão o filtro chegaria pela metade
    /// em `sacrifice` e a carta aceitaria sacrificar coisa que o texto não
    /// pede.
    #[test]
    fn virgula_de_filtro_nao_vira_fronteira_de_clausula() {
        assert!(split_player_clauses("sacrifice a creature, artifact, or enchantment").is_none());
    }

    /// Recorte de Grave Pact e Shattergang Brothers: "each other player" é o
    /// mesmo conjunto de "each opponent" numa mesa sem equipe (CR 800.4e não
    /// existe no motor), mas antes desta regra `parse_player_phrase` não
    /// reconhecia o sintagma, `who` nunca era resolvido, e a frase inteira
    /// reprovava com o motivo `frase 'each other player sacrifices a
    /// creature'`.
    #[test]
    fn cada_outro_jogador_e_opponents() {
        assert_eq!(
            efeito("each other player sacrifices a creature"),
            Effect::Sacrifice {
                player: PlayerRef::Opponents,
                count: Value::Const(1),
                filter: Filter::HasType(mtg_core::types::CardType::Creature),
            }
        );
    }

    /// Recorte de Syphon Mind: mesmo sujeito, outro verbo da família, para
    /// provar que o mapeamento em `SUBJECTS` alimenta `PLAYER_RULES` inteiro
    /// e não um reconhecedor só.
    #[test]
    fn cada_outro_jogador_descarta() {
        assert_eq!(
            efeito("each other player discards a card"),
            Effect::Discard {
                count: Value::Const(1),
                player: PlayerRef::Opponents,
                filter: Filter::Any,
                random: false,
            }
        );
    }

    /// Recorte de Ebon Dragon e Brutal Nightstalker: "you may have target
    /// opponent discard a card" — `effect::optional` descasca o "you may " e
    /// entrega "have target opponent discard a card" para cá. Antes desta
    /// regra o "have" sobrava na frente do sujeito, nenhum item de `SUBJECTS`
    /// casava, e a frase reprovava com o motivo `frase 'have target opponent
    /// discard a card'`.
    #[test]
    fn ter_alguem_fazendo_descarta_prefixo_have() {
        assert_eq!(
            efeito("have target opponent discard a card"),
            Effect::Discard {
                count: Value::Const(1),
                player: PlayerRef::Target(0),
                filter: Filter::Any,
                random: false,
            }
        );
    }

    /// Recorte de Ob Nixilis, the Fallen: o mesmo "have" causativo na frente
    /// de "target player", não só de "target opponent" — prova que o strip
    /// acontece ANTES do laço de sujeitos, não é um caso hardcoded para um
    /// sujeito só.
    #[test]
    fn ter_alguem_fazendo_perde_vida_prefixo_have() {
        assert_eq!(
            efeito("have target player lose 3 life"),
            Effect::LoseLife { amount: Value::Const(3), player: PlayerRef::Target(0) }
        );
    }

    /// Recorte de Camaraderie: "you gain X life and draw X cards, where X is
    /// the number of creatures you control" — a MESMA quantidade em duas
    /// cláusulas do mesmo sujeito. Antes de `expand_shared_x` a frase inteira
    /// reprovava com o motivo `frase 'you gain x life and draw x cards'`
    /// porque nem `parse_life_amount` nem `parse_card_count` viam "X life"/"X
    /// cards" como a frase INTEIRA — cada um via só a metade colada a si.
    #[test]
    fn valor_compartilhado_x_ganha_vida_e_compra() {
        let esperado = parse_amount("the number of creatures you control").expect("quantidade");
        assert_eq!(
            efeito("you gain x life and draw x cards, where x is the number of creatures you control"),
            Effect::Sequence(vec![
                Effect::GainLife { amount: esperado.clone(), player: PlayerRef::You },
                Effect::DrawCards { count: esperado, player: PlayerRef::You },
            ])
        );
    }

    /// Recorte de Lich Lord of Unx: "target player loses X life and mills X
    /// cards, where X is the number of Zombies you control" — mesmo mecanismo
    /// de `valor_compartilhado_x_ganha_vida_e_compra`, com sujeito ALVO (não
    /// `you`) e SEM vírgula antes do "and", para provar que a extração não
    /// depende de onde a vírgula da lista de cláusulas cai.
    #[test]
    fn valor_compartilhado_x_com_sujeito_alvo() {
        let esperado = parse_amount("the number of zombies you control").expect("quantidade");
        assert_eq!(
            efeito(
                "target player loses x life and mills x cards, where x is the number of zombies you control"
            ),
            Effect::Sequence(vec![
                Effect::LoseLife { amount: esperado.clone(), player: PlayerRef::Target(0) },
                Effect::Mill { count: esperado, player: PlayerRef::Target(0) },
            ])
        );
    }

    /// Recorte de Blight Pile: a forma de UMA cláusula só ("each opponent
    /// loses X life, where X is ...") também precisa passar por
    /// `expand_shared_x`, não só a composta — `parse_life_amount` sozinho
    /// nunca viu esta forma porque ela nunca termina a frase em " life" (tem
    /// a cláusula "where" colada depois da vírgula).
    #[test]
    fn valor_compartilhado_x_uma_clausula_so() {
        let esperado =
            parse_amount("the number of creatures with defender you control").expect("quantidade");
        assert_eq!(
            efeito("each opponent loses x life, where x is the number of creatures with defender you control"),
            Effect::LoseLife { amount: esperado, player: PlayerRef::Opponents }
        );
    }

    /// Negativo: `expand_shared_x` só reescreve quando encontra "x life"/"x
    /// cards"/"x card " na cabeça — "~ deals x damage, where x is ..." é
    /// `effect::damage`, não esta família, e a marca ", where x is " sozinha
    /// não basta para acionar a reescrita.
    #[test]
    fn marca_where_sem_x_life_ou_x_cards_nao_reescreve() {
        assert!(expand_shared_x("~ deals x damage, where x is the number of creatures you control")
            .is_none());
    }

    /// Negativo: "and" no MEIO de uma quantidade ("Zombies and Vampires you
    /// control") não é fronteira — o que vem depois não começa com sujeito
    /// nem com verbo da família. Sem esta recusa a quantidade quebraria ao
    /// meio e a carta contaria só metade do conjunto.
    #[test]
    fn and_dentro_de_quantidade_nao_vira_fronteira() {
        assert!(split_player_clauses(
            "gain life equal to the number of Zombies and Vampires you control"
        )
        .is_none());
    }

    /// Recorte de Manamorphose e Cosmic Crucible: "add two mana in any
    /// combination of colors" — mesma semântica de "one mana of any color"
    /// (CR 106.9, cada mana escolhe cor por conta própria), só que com N > 1.
    #[test]
    fn duas_manas_em_qualquer_combinacao_de_cores() {
        assert_eq!(
            efeito("add two mana in any combination of colors"),
            Effect::AddManaAnyColor { count: Value::Const(2), player: PlayerRef::You }
        );
    }

    /// Recorte de Wizard's Rockets: a mesma forma com "X" no lugar do número
    /// fixo — `parse_amount("x")` já devolve `Value::X` sozinho, então não
    /// precisa de tratamento à parte.
    #[test]
    fn x_manas_em_qualquer_combinacao_de_cores() {
        assert_eq!(
            efeito("add x mana in any combination of colors"),
            Effect::AddManaAnyColor { count: Value::X, player: PlayerRef::You }
        );
    }

    /// Negativo: "in any combination of {U}, {B}, and/or {R}" (Relic of
    /// Sauron, Vivi Ornitier) é um cardápio FECHADO de cores, não as cinco.
    /// Se este reconhecedor casasse pelo prefixo "mana in any combination of"
    /// sozinho, a carta produziria mana de QUALQUER cor — mais liberdade do
    /// que o texto dá. `strip_suffix(" ... colors")` exige a palavra "colors"
    /// exata no fim, e um cardápio fechado nunca termina assim.
    /// Recorte de Soothsaying: "Shuffle your library." solta, sem sujeito.
    #[test]
    fn embaralhar_a_propria_biblioteca() {
        assert_eq!(efeito("shuffle your library"), Effect::ShuffleLibrary { player: PlayerRef::You });
    }

    /// Negativo: Restore Balance embaralha a MÃO e o CEMITÉRIO para dentro da
    /// biblioteca — não é a biblioteca sozinha, e o IR não tem efeito para
    /// isto. `shuffle_library` precisa recusar, não aproximar para "só
    /// embaralhe a biblioteca".
    #[test]
    fn embaralhar_outra_coisa_para_dentro_da_biblioteca_nao_e_a_mesma_frase() {
        let mut t = Targets::default();
        assert_eq!(
            shuffle_library(PlayerRef::You, "shuffle your hand and graveyard into your library", &mut t)
                .unwrap(),
            None
        );
    }

    /// Recorte de Time Warp: "Target player takes an extra turn after this one."
    #[test]
    fn alvo_toma_um_turno_extra() {
        assert_eq!(
            efeito("target player takes an extra turn after this one"),
            Effect::ExtraTurn { player: PlayerRef::Target(0) }
        );
    }

    /// Recorte de Temporal Manipulation: forma imperativa, sem sujeito escrito.
    #[test]
    fn voce_toma_um_turno_extra_imperativo() {
        assert_eq!(
            efeito("take an extra turn after this one"),
            Effect::ExtraTurn { player: PlayerRef::You }
        );
    }

    /// Recorte de Time Stretch: "takes TWO extra turns" vira dois `ExtraTurn`
    /// em sequência — o motor empilha cada chamada separadamente
    /// (`state.extra_turns`), e repetir o efeito é exatamente essa pilha.
    #[test]
    fn alvo_toma_dois_turnos_extras() {
        assert_eq!(
            efeito("target player takes two extra turns after this one"),
            Effect::Sequence(vec![
                Effect::ExtraTurn { player: PlayerRef::Target(0) },
                Effect::ExtraTurn { player: PlayerRef::Target(0) },
            ])
        );
    }

    /// Negativo: "takes three extra turns" não existe em carta nenhuma
    /// impressa, e a contagem fechada em 1/2 é de propósito — aproximar um
    /// número não escrito na tabela seria inventar carta.
    #[test]
    fn tres_turnos_extras_nao_reconhecido() {
        let mut t = Targets::default();
        assert_eq!(
            extra_turn(PlayerRef::You, "take three extra turns after this one", &mut t).unwrap(),
            None
        );
    }

    /// Recorte de Farsight Adept e Secret Rendezvous: sujeito composto, o
    /// segundo é um alvo de verdade e precisa entrar na lista de alvos.
    #[test]
    fn sujeito_composto_voce_e_oponente_alvo_compram() {
        let mut t = Targets::default();
        assert_eq!(
            parse_player_sentence("you and target opponent each draw a card", &mut t).unwrap(),
            Some(Effect::Sequence(vec![
                Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You },
                Effect::DrawCards { count: Value::Const(1), player: PlayerRef::Target(0) },
            ]))
        );
        assert_eq!(t.specs.len(), 1, "o segundo sujeito é ALVO — só ele entra na lista");
    }

    /// Recorte de Secret Rendezvous: mesma forma, quantidade maior que um.
    #[test]
    fn sujeito_composto_com_quantidade() {
        assert_eq!(
            efeito("you and target opponent each draw three cards"),
            Effect::Sequence(vec![
                Effect::DrawCards { count: Value::Const(3), player: PlayerRef::You },
                Effect::DrawCards { count: Value::Const(3), player: PlayerRef::Target(0) },
            ])
        );
    }

    /// Recorte de Infernal Offering: mesma forma, outro verbo da família
    /// (`sacrifice`), para provar que `COMPOUND_SAFE_RULES` não é um atalho
    /// hardcoded para `draw` sozinho.
    #[test]
    fn sujeito_composto_sacrifica() {
        assert_eq!(
            efeito("you and target opponent each sacrifice a creature"),
            Effect::Sequence(vec![
                Effect::Sacrifice {
                    player: PlayerRef::You,
                    count: Value::Const(1),
                    filter: Filter::HasType(mtg_core::types::CardType::Creature),
                },
                Effect::Sacrifice {
                    player: PlayerRef::Target(0),
                    count: Value::Const(1),
                    filter: Filter::HasType(mtg_core::types::CardType::Creature),
                },
            ])
        );
    }

    /// Negativo: "you and target permanent you control each gain protection"
    /// (Guardian Archon) — o segundo sujeito não é jogador nenhum, é um
    /// permanente. `resolve_lone_subject` tem de recusar em vez de inventar um
    /// jogador que o texto não nomeia.
    #[test]
    fn sujeito_composto_com_permanente_nao_e_dois_jogadores() {
        let mut t = Targets::default();
        assert_eq!(
            parse_compound_subject(
                "you and target permanent you control each gain protection from the chosen player",
                &mut t
            )
            .unwrap(),
            None
        );
    }

    /// Negativo: "you and target opponent each create a Treasure token"
    /// (Thran Spider) — `create_token` está de propósito FORA de
    /// `COMPOUND_SAFE_RULES` porque sempre atribui a ficha a "você"; aplicado
    /// ao segundo jogador criaria a ficha do lado errado. A frase deve
    /// continuar reprovando, não compilar torto.
    #[test]
    fn sujeito_composto_com_verbo_fora_da_lista_segura_nao_compila() {
        let mut t = Targets::default();
        assert_eq!(
            parse_compound_subject("you and target opponent each create a treasure token", &mut t)
                .unwrap(),
            None
        );
    }

    /// Recorte de Namazu Trader: "você" perde vida e cria uma ficha na mesma
    /// oração — o verbo "create" não é desta família (é
    /// `effect_object::create_token`), mas a cláusula precisa achar a
    /// fronteira mesmo assim. Confere só a forma (`Sequence` de dois passos,
    /// o segundo sendo `CreateToken` de "você") em vez do `TokenSpec` inteiro
    /// — o corpo da ficha é teste de `effect_object`, não desta família.
    #[test]
    fn clausula_de_criar_ficha_reaproveita_o_despachante_inteiro() {
        let mut t = Targets::default();
        let effect = parse_player_sentence("you lose 1 life and create a treasure token", &mut t)
            .unwrap()
            .unwrap_or_else(|| panic!("frase nao virou efeito"));
        match effect {
            Effect::Sequence(steps) if steps.len() == 2 => {
                assert_eq!(
                    steps[0],
                    Effect::LoseLife { amount: Value::Const(1), player: PlayerRef::You }
                );
                match &steps[1] {
                    Effect::CreateToken { controller, count, .. } => {
                        assert_eq!(*controller, PlayerRef::You);
                        assert_eq!(*count, Value::Const(1));
                    }
                    other => panic!("esperava CreateToken, veio {other:?}"),
                }
            }
            other => panic!("esperava Sequence de dois passos, veio {other:?}"),
        }
    }

    /// Negativo: o mesmo texto com sujeito "target opponent" não pode cair no
    /// mesmo atalho — `create_token` sempre atribui a ficha a "você", e
    /// aplicá-la ao oponente criaria a ficha do lado errado. Melhor a carta
    /// inteira continuar reprovando.
    #[test]
    fn clausula_de_criar_ficha_com_sujeito_diferente_de_voce_nao_compila() {
        let mut t = Targets::default();
        assert_eq!(
            parse_player_sentence("target opponent loses 1 life and creates a treasure token", &mut t)
                .unwrap(),
            None
        );
    }

    #[test]
    fn combinacao_de_cores_fechada_nao_vira_cinco_cores() {
        assert_eq!(add_mana(PlayerRef::You, "add two mana in any combination of {u}, {b}, and/or {r}", &mut Targets::default()).unwrap(), None);
    }

    /// Recorte de Eliminate the Competition: "sacrifice X creatures" como
    /// CUSTO adicional é reconhecido por `cost::additional_cast_cost`, mas o
    /// mesmo sintagma aparece como EFEITO em Death Cloud e Meathook Massacre
    /// II ("each player sacrifices X creatures of their choice"). Antes de
    /// `split_sacrifice_count`, "x creatures" inteiro ia parar em
    /// `parse_filter_phrase` e reprovava com `substantivo 'x'`.
    #[test]
    fn sacrifica_quantidade_variavel_x() {
        assert_eq!(
            efeito("each player sacrifices x creatures of their choice"),
            Effect::Sacrifice {
                player: PlayerRef::Each,
                count: Value::X,
                filter: Filter::HasType(mtg_core::types::CardType::Creature),
            }
        );
    }

    /// Recorte de Death Cloud: a MESMA quantidade X aparece em duas cláusulas
    /// do mesmo período ("discards X cards... sacrifices X creatures...");
    /// prova que `split_sacrifice_count` não atropela a leitura de X que
    /// `parse_card_count` já fazia sozinha na cláusula anterior.
    #[test]
    fn sacrifica_x_terrenos_apos_outra_clausula_com_x() {
        assert_eq!(
            efeito("loses x life, sacrifices x lands of their choice"),
            Effect::Sequence(vec![
                Effect::LoseLife { amount: Value::X, player: PlayerRef::You },
                Effect::Sacrifice {
                    player: PlayerRef::You,
                    count: Value::X,
                    filter: Filter::HasType(mtg_core::types::CardType::Land),
                },
            ])
        );
    }

    /// Negativo: número por extenso continua funcionando depois da mudança —
    /// `split_sacrifice_count` cai para `split_count` quando não há "x "
    /// na frente.
    #[test]
    fn sacrifica_quantidade_fixa_continua_funcionando() {
        assert_eq!(
            efeito("sacrifice two creatures"),
            Effect::Sacrifice {
                player: PlayerRef::You,
                count: Value::Const(2),
                filter: Filter::HasType(mtg_core::types::CardType::Creature),
            }
        );
    }

    /// Recorte de Color Pie: "target player adds one mana of any color" — o
    /// sujeito por extenso conjuga "adds", não "add", e antes desta forma a
    /// frase reprovava com o motivo genérico `frase 'target player adds ...'`
    /// mesmo com "target player" já resolvido pelo laço de `SUBJECTS`.
    #[test]
    fn sujeito_por_extenso_adiciona_mana_com_verbo_conjugado() {
        let mut t = Targets::default();
        assert_eq!(
            parse_player_sentence("target player adds one mana of any color", &mut t).unwrap(),
            Some(Effect::AddManaAnyColor { count: Value::c(1), player: PlayerRef::Target(0) })
        );
    }

    /// Recorte de Duress: "Target opponent reveals their hand. You choose a
    /// nonland card from it. That player discards that card." — três frases
    /// SEPARADAS por ponto, compiladas isoladas (como `parse_effect_block` de
    /// verdade faz) com o MESMO `Targets` passando de uma para a outra. Prova
    /// que "it" (a mão) e "that player" (quem revelou) e "that card" (a
    /// escolha) resolvem para o jogador/objeto certo ao longo da cadeia, sem
    /// que nenhuma das três funções conheça as outras duas.
    #[test]
    fn duress_revela_escolhe_e_descarta_em_tres_frases() {
        let mut t = Targets::default();
        let s1 = parse_player_sentence("target opponent reveals their hand", &mut t)
            .unwrap()
            .unwrap_or_else(|| panic!("primeira frase não compilou"));
        assert_eq!(
            s1,
            Effect::Reveal {
                source: Selector {
                    zone: ZoneScope::Hand,
                    filter: Filter::Any,
                    owner_scope: Some(PlayerRef::Target(0)),
                    max: None,
                }
            }
        );

        let s2 = parse_player_sentence("you choose a nonland card from it", &mut t)
            .unwrap()
            .unwrap_or_else(|| panic!("segunda frase não compilou"));
        assert_eq!(
            s2,
            Effect::ChooseFromZone {
                source: Selector {
                    zone: ZoneScope::Hand,
                    filter: Filter::And(vec![
                        Filter::Not(Box::new(Filter::HasType(mtg_core::types::CardType::Land))),
                        Filter::Any,
                    ]),
                    owner_scope: Some(PlayerRef::Target(0)),
                    max: None,
                },
                chooser: PlayerRef::You,
            }
        );

        let s3 = parse_player_sentence("that player discards that card", &mut t)
            .unwrap()
            .unwrap_or_else(|| panic!("terceira frase não compilou"));
        assert_eq!(s3, Effect::DiscardObject { target: ObjRef::Remembered(0) });
    }

    /// Recorte de Castigate: "You choose a nonland card from it and exile
    /// that card." — o exílio está na MESMA frase que a escolha, então não
    /// precisa do elo entre sentenças que `duress_...` testa acima; um
    /// `Sequence` de dois passos já basta.
    #[test]
    fn castigate_escolhe_e_exila_na_mesma_frase() {
        let mut t = Targets::default();
        parse_player_sentence("target opponent reveals their hand", &mut t).unwrap();
        let effect =
            parse_player_sentence("you choose a nonland card from it and exile that card", &mut t)
                .unwrap()
                .unwrap_or_else(|| panic!("frase não compilou"));
        match effect {
            Effect::Sequence(steps) if steps.len() == 2 => {
                assert!(matches!(steps[0], Effect::ChooseFromZone { .. }));
                assert_eq!(
                    steps[1],
                    Effect::Exile { target: ObjRef::Remembered(0), until_source_leaves: false }
                );
            }
            other => panic!("esperava Sequence de dois passos, veio {other:?}"),
        }
    }

    /// Negativo: "it" não retoma mão nenhuma sem um jogador-alvo nomeado
    /// antes. Sem `reveals their hand` (ou qualquer outra frase que empurre
    /// um alvo de jogador) na frente, `t.last_player()` é `None` e a frase
    /// tem de continuar reprovando — não vira "sua própria mão" por
    /// adivinhação.
    #[test]
    fn escolher_da_mao_sem_jogador_revelado_antes_nao_compila() {
        let mut t = Targets::default();
        assert_eq!(
            choose_from_revealed_hand(PlayerRef::You, "choose a nonland card from it", &mut t)
                .unwrap(),
            None
        );
    }

    /// Negativo: "reveals a number of cards from their hand equal to X"
    /// (Bala Ged Thief, Mire's Toll) não é "a mão inteira" — é um SUBCONJUNTO
    /// contado, uma frase diferente que este reconhecedor não cobre (fica
    /// reportado em `ficou_de_fora`). Aceitar aqui trocaria a carta por outra
    /// mais forte (Duress sempre revela a mão inteira).
    #[test]
    fn revelar_numero_de_cartas_nao_e_a_mao_inteira() {
        let mut t = Targets::default();
        assert_eq!(
            reveal_hand(
                PlayerRef::Opponents,
                "reveals a number of cards from their hand equal to the number of allies you control",
                &mut t
            )
            .unwrap(),
            None
        );
    }

    /// Recorte de Mulch: "Reveal the top four cards of your library. Put all
    /// land cards revealed this way into your hand and the rest into your
    /// graveyard." — duas frases SEPARADAS por ponto, do mesmo jeito que
    /// `duress_revela_escolhe_e_descarta_em_tres_frases` testa a família de
    /// Duress: cada uma compila sozinha, e o elo entre elas (`ctx.remembered`)
    /// é assunto da resolução, não da compilação.
    #[test]
    fn mulch_revela_quatro_e_reparte_terrenos() {
        let mut t = Targets::default();
        let s1 = parse_player_sentence("reveal the top four cards of your library", &mut t)
            .unwrap()
            .unwrap_or_else(|| panic!("primeira frase não compilou"));
        assert_eq!(s1, Effect::RevealTopOfLibrary { count: Value::Const(4), player: PlayerRef::You });

        let s2 = parse_player_sentence(
            "put all land cards revealed this way into your hand and the rest into your graveyard",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("segunda frase não compilou"));
        assert_eq!(
            s2,
            Effect::SortRevealed {
                matches: Filter::HasType(mtg_core::types::CardType::Land),
                matched: RevealDest::Hand,
                rest: RevealDest::Graveyard,
            }
        );
    }

    /// Recorte de Merfolk Wayfinder: o "resto" pode ir para o fundo da
    /// biblioteca em vez do cemitério, com "in any order" — a outra forma
    /// fechada que o catálogo usa. Prova que `parse_reveal_dest_phrase`
    /// distingue as duas sem precisar de reconhecedor à parte.
    #[test]
    fn merfolk_wayfinder_reparte_ilhas_para_o_fundo() {
        let mut t = Targets::default();
        parse_player_sentence("reveal the top three cards of your library", &mut t).unwrap();
        let effect = parse_player_sentence(
            "put all island cards revealed this way into your hand and the rest on the bottom of your library in any order",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::SortRevealed {
                matches: Filter::HasSubtype("Island".to_string()),
                matched: RevealDest::Hand,
                rest: RevealDest::BottomOfLibrary { random: false },
            }
        );
    }

    /// Recorte de The Fourteenth Doctor: o lote CASADO vai para o cemitério
    /// (não a mão) e o resto para o fundo EM ORDEM ALEATÓRIA — o inverso da
    /// forma mais comum, e a prova de que `matched`/`rest` não são
    /// hard-coded para "mão"/"cemitério" fixos.
    ///
    /// Só a segunda frase da carta entra aqui: a primeira ("reveal the top
    /// fourteen cards of your library") continua fora de propósito —
    /// "fourteen" não está no léxico de número por extenso de `parse.rs`
    /// (`parse_word_number` para em "thirteen", pula para "twenty"), arquivo
    /// fora desta rodada — e por isso a carta real permanece `Unsupported`
    /// pelo motivo `quantidade 'fourteen'` (ver `ficou_de_fora` do relatório).
    /// A frase de repartição, porém, é a MESMA independente do número que a
    /// precede, e é só ela que este teste verifica.
    #[test]
    fn fourteenth_doctor_manda_o_casado_pro_cemiterio_e_o_resto_embaralhado() {
        let mut t = Targets::default();
        let effect = parse_player_sentence(
            "put all doctor cards revealed this way into your graveyard and the rest on the bottom of your library in a random order",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::SortRevealed {
                matches: Filter::HasSubtype("Doctor".to_string()),
                matched: RevealDest::Graveyard,
                rest: RevealDest::BottomOfLibrary { random: true },
            }
        );
    }

    /// Recorte de Dark Confidant/Sorin, Grim Nemesis: singular, sem "cards" —
    /// forma diferente da contada, testada à parte porque o corte de sufixo é
    /// outro ramo da função.
    #[test]
    fn revelar_carta_unica_do_topo() {
        let mut t = Targets::default();
        assert_eq!(
            parse_player_sentence("reveal the top card of your library", &mut t).unwrap(),
            Some(Effect::RevealTopOfLibrary { count: Value::Const(1), player: PlayerRef::You })
        );
    }

    /// Recorte de Green Sun's Twilight: "reveal the top X plus one cards of
    /// your library" — a quantidade dinâmica de `amount::parse_amount`
    /// (soma de duas parcelas) já cobre isto de graça, sem vocabulário novo
    /// aqui; o teste prova que a composição realmente fecha.
    #[test]
    fn revelar_quantidade_x_mais_um() {
        let mut t = Targets::default();
        assert_eq!(
            parse_player_sentence("reveal the top x plus one cards of your library", &mut t)
                .unwrap(),
            Some(Effect::RevealTopOfLibrary {
                count: Value::Add(Box::new(Value::X), Box::new(Value::Const(1))),
                player: PlayerRef::You,
            })
        );
    }

    /// Recorte de Brutal Deceiver ("{1}: Look at the top card of your
    /// library."): "olhar" sem cláusula nenhuma depois vira o MESMO
    /// `Effect::RevealTopOfLibrary` que "reveal the top card" já usa — ver o
    /// comentário de `look_at_top_of_library` para o porquê de os dois verbos
    /// caírem no mesmo IR neste motor.
    #[test]
    fn olhar_carta_unica_do_topo() {
        assert_eq!(
            efeito("look at the top card of your library"),
            Effect::RevealTopOfLibrary { count: Value::Const(1), player: PlayerRef::You }
        );
    }

    /// Recorte de Orcish Spy ("{T}: Look at the top three cards of target
    /// player's library."): a biblioteca olhada é de um ALVO, não do
    /// controlador — `look_at_top_of_library` precisa registrar o alvo
    /// (`Targets::player`) e usar `PlayerRef::Target(0)` no efeito, não
    /// `PlayerRef::You`.
    #[test]
    fn olhar_topo_de_biblioteca_alheia_registra_alvo() {
        let mut t = Targets::default();
        let effect = parse_player_sentence("look at the top three cards of target player's library", &mut t)
            .unwrap()
            .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::RevealTopOfLibrary { count: Value::Const(3), player: PlayerRef::Target(0) }
        );
        assert_eq!(t.specs.len(), 1, "a busca pelo dono da biblioteca tem de abrir um alvo");
    }

    /// Recorte de Rootwater Mystic, mesma família mas com "target opponent's
    /// library" em vez de "target player's" — prova que o recorte do
    /// possessivo ("'s library") entrega o texto certo para
    /// `parse_player_phrase` também na forma restrita a oponente.
    #[test]
    fn olhar_topo_de_biblioteca_de_oponente_alvo() {
        let mut t = Targets::default();
        let effect =
            parse_player_sentence("look at the top card of target opponent's library", &mut t)
                .unwrap()
                .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::RevealTopOfLibrary { count: Value::Const(1), player: PlayerRef::Target(0) }
        );
    }

    /// Negativo — recorte de Ponder ("Look at the top three cards of your
    /// library, then put them back in any order."): qualquer cláusula depois
    /// do sintagma pede escolher DENTRO do lote olhado, e
    /// `look_at_top_of_library` não tenta aproximar — ver o comentário da
    /// função para o pedido de IR que falta. Sem este teste, um recorte
    /// futuro do léxico de contagem poderia começar a "engolir" a vírgula e
    /// fingir que a carta compila.
    #[test]
    fn olhar_com_clausula_depois_nao_fecha() {
        let mut t = Targets::default();
        assert_eq!(
            look_at_top_of_library(
                PlayerRef::You,
                "look at the top three cards of your library, then put them back in any order",
                &mut t
            )
            .unwrap(),
            None
        );
    }

    /// Negativo: sujeito diferente de "você" não fecha `sort_revealed` — o
    /// catálogo nunca manda o lote revelado para a zona de OUTRO jogador, e
    /// aceitar aqui inventaria semântica que nenhuma carta pede.
    #[test]
    fn repartir_revelado_so_fecha_para_voce() {
        let mut t = Targets::default();
        assert_eq!(
            sort_revealed(
                PlayerRef::Opponents,
                "put all land cards revealed this way into your hand and the rest into your graveyard",
                &mut t
            )
            .unwrap(),
            None
        );
    }

    /// Negativo: frase de "put" que não é desta família (nenhum "revealed
    /// this way") não deve ser roubada por `sort_revealed` — ela precisa
    /// continuar disponível para o reconhecedor de objeto que a entende de
    /// verdade (`effect_object`, fora deste arquivo).
    #[test]
    fn repartir_revelado_nao_rouba_put_generico() {
        let mut t = Targets::default();
        assert_eq!(
            sort_revealed(PlayerRef::You, "put target creature card from your hand onto the battlefield", &mut t)
                .unwrap(),
            None
        );
    }

    /// Recorte de Clifftop Lookout: "reveal cards from the top of your
    /// library until you reveal a land card. Put that card onto the
    /// battlefield tapped and the rest on the bottom of your library in a
    /// random order." — duas frases separadas por ponto, do mesmo jeito que
    /// `mulch_revela_quatro_e_reparte_terrenos` testa a família de contagem
    /// fixa: cada uma compila sozinha, e o elo entre elas (`ctx.chosen_number`
    /// + `ctx.remembered`) é assunto da resolução, não da compilação.
    #[test]
    fn clifftop_lookout_revela_ate_achar_terreno_e_poe_virado() {
        let mut t = Targets::default();
        let s1 = parse_player_sentence(
            "reveal cards from the top of your library until you reveal a land card",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("primeira frase não compilou"));
        assert_eq!(
            s1,
            Effect::RevealUntil {
                filter: Filter::HasType(mtg_core::types::CardType::Land),
                count: Value::Const(1),
                player: PlayerRef::You,
            }
        );

        let s2 = parse_player_sentence(
            "put that card onto the battlefield tapped and the rest on the bottom of your library in a random order",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("segunda frase não compilou"));
        assert_eq!(
            s2,
            Effect::SortLastRevealed {
                matched: RevealDest::Battlefield { tapped: true },
                rest: RevealDest::BottomOfLibrary { random: true },
            }
        );
    }

    /// Recorte de Sacred Guide: o resto do lote pode ser exilado em vez de ir
    /// para a mão/cemitério/fundo — a forma "exile all other cards revealed
    /// this way" que só aparece nesta frase singular.
    #[test]
    fn sacred_guide_exila_o_resto() {
        let mut t = Targets::default();
        let effect = parse_player_sentence(
            "put that card into your hand and exile all other cards revealed this way",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::SortLastRevealed { matched: RevealDest::Hand, rest: RevealDest::Exile }
        );
    }

    /// Recorte de Hermit Druid: "Put that card into your hand and all other
    /// cards revealed this way into your graveyard." — a MESMA ideia de "o
    /// resto" ("all other cards revealed this way"), só que com a sintaxe da
    /// forma plural em vez de "the rest ...". Prova que
    /// `parse_last_rest_dest` reconhece as duas nomeações do mesmo conjunto.
    #[test]
    fn hermit_druid_manda_o_resto_pro_cemiterio() {
        let mut t = Targets::default();
        let effect = parse_player_sentence(
            "put that card into your hand and all other cards revealed this way into your graveyard",
            &mut t,
        )
        .unwrap()
        .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::SortLastRevealed { matched: RevealDest::Hand, rest: RevealDest::Graveyard }
        );
    }

    /// Recorte de Vivien, Nature's Avenger: sujeito "você" imperativo, destino
    /// campo de batalha SEM "tapped" — prova que `parse_matched_reveal_dest`
    /// não exige a cláusula de virado.
    #[test]
    fn reveal_until_poe_no_campo_sem_virar() {
        let mut t = Targets::default();
        assert_eq!(
            parse_player_sentence("reveal cards from the top of your library until you reveal a creature card", &mut t)
                .unwrap(),
            Some(Effect::RevealUntil {
                filter: Filter::HasType(mtg_core::types::CardType::Creature),
                count: Value::Const(1),
                player: PlayerRef::You,
            })
        );
        let effect =
            parse_player_sentence("put that card onto the battlefield and the rest on the bottom of your library in a random order", &mut t)
                .unwrap()
                .unwrap_or_else(|| panic!("frase não compilou"));
        assert_eq!(
            effect,
            Effect::SortLastRevealed {
                matched: RevealDest::Battlefield { tapped: false },
                rest: RevealDest::BottomOfLibrary { random: true },
            }
        );
    }

    /// Negativo: "until you reveal two land cards" tem contagem 2, não 1 — a
    /// segunda frase desta família reafirmaria o filtro no plural ("those
    /// land cards"), que este reconhecedor não fecha (ver o comentário de
    /// `reveal_until`). Aceitar aqui e produzir `count: Const(1)` mentiria
    /// sobre quantas cartas a busca para.
    #[test]
    fn reveal_until_nao_aceita_contagem_maior_que_um() {
        let mut t = Targets::default();
        assert_eq!(
            reveal_until(
                PlayerRef::You,
                "reveal cards from the top of your library until you reveal two land cards",
                &mut t
            )
            .unwrap(),
            None
        );
    }

    /// Negativo: sujeito diferente de "você" não fecha `put_last_revealed` —
    /// mesma restrição de `sort_revealed`, e pelo mesmo motivo: o catálogo
    /// desta forma singular também só fala da PRÓPRIA biblioteca de quem
    /// revelou.
    #[test]
    fn put_last_revealed_so_fecha_para_voce() {
        let mut t = Targets::default();
        assert_eq!(
            put_last_revealed(
                PlayerRef::Opponents,
                "put that card into your hand and the rest into your graveyard",
                &mut t
            )
            .unwrap(),
            None
        );
    }
}

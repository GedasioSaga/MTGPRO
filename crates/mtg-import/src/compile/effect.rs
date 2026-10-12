//! Família **frase de efeito**: o despachante e as duas formas que não são nem
//! de jogador nem de objeto.
//!
//! Um bloco de efeito é uma ou mais frases separadas por ponto, e cada frase
//! tem de compilar inteira. Frase que não compila derruba o bloco: aceitar as
//! duas primeiras de três seria imprimir uma carta que faz menos do que a
//! impressa.
//!
//! Efeito novo entra em `SENTENCE_RULES` se a frase for de forma própria; se
//! for um verbo com sujeito jogador vá para [`super::effect_player`], e se for
//! um verbo sobre permanente ou mágica, para [`super::effect_object`].

use mtg_core::ir::{Condition, Duration, Effect, Filter, ModalOption, ObjRef, PlayerRef, Selector, Value};

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::amount::{allow_chosen_number, parse_amount};
use super::cost;
use super::effect_object;
use super::registry;
use super::selector::{parse_filter_phrase, parse_object_phrase, parse_player_phrase, split_genitive};
use super::targets::Targets;
use super::text::{capitalize, move_leading_until_end_of_turn, split_sentences, trim_for_reason};

/// Separador de modo. `compile_text` junta as linhas de bala no parágrafo do
/// cabeçalho preservando este caractere: é ele que diz onde um modo acaba e o
/// outro começa depois que a quebra de linha se perdeu.
pub(super) const MODE_BULLET: char = '\u{2022}';

/// "You may choose new targets for the copy." — CR 707.10c. `split_sentences`
/// já separou este período do "Copy target ..." que ele qualifica (os dois só
/// têm ". " entre si, sem vírgula), então pela hora que a frase chega ao
/// laço abaixo, `Effect::CopySpell` já foi empurrado em `effects` e não tem
/// mais como carregar o próprio qualificador. Em vez de uma regra de frase
/// nova (que teria de reconstruir a `CopySpell` anterior de fora, sem acesso
/// a ela), o laço trata este período como RIDER do anterior — o mesmo papel
/// que `then_sequence`/`optional` cumprem por vírgula, aqui por ponto.
const NEW_TARGETS_RIDER: &str = "you may choose new targets for the copy";

/// Um bloco pode ter várias frases; viram `Sequence` na ordem escrita.
pub(super) fn parse_effect_block(lower: &str, targets: &mut Targets) -> Parsed<Effect> {
    // O modal vem antes do fatiamento em frases porque um modo pode ter mais
    // de uma frase, e cortar por ponto misturaria a segunda frase de um modo
    // com a primeira do seguinte.
    if lower.contains(MODE_BULLET) {
        return parse_modal(lower);
    }
    let mut effects = Vec::new();
    for sentence in split_sentences(lower) {
        // Ver `NEW_TARGETS_RIDER`: não é frase própria, é qualificador da
        // `CopySpell` que acabou de entrar em `effects`. Sem uma cópia
        // anterior para marcar, a frase cai no motivo genérico como
        // qualquer outra desconhecida — não vira `Effect::Nothing` silencioso.
        if sentence == NEW_TARGETS_RIDER {
            if let Some(Effect::CopySpell { may_choose_new_targets, .. }) = effects.last_mut() {
                *may_choose_new_targets = true;
                continue;
            }
        }
        // "Otherwise, <efeito>." — rider do `Effect::Conditional` que a frase
        // ANTERIOR acabou de montar (`if_then`: "if you do"/"if you don't"/
        // "if <condição>"), do MESMO jeito que `NEW_TARGETS_RIDER` acima é
        // rider de `CopySpell`. `else_do` já existe em `Effect::Conditional`
        // desde sempre (`ir.rs`); só nunca tinha de onde vir quando o oráculo
        // escreve o ramo negativo como um PERÍODO separado por ponto, em vez
        // de dentro da mesma frase. Sem isto "if you do, X. Otherwise, Y."
        // reprovaria: nenhuma regra de `SENTENCE_RULES` reconhece um sujeito
        // começando em "otherwise".
        if let Some(tail) = sentence.strip_prefix(OTHERWISE_PREFIX) {
            if let Some(Effect::Conditional { else_do, .. }) = effects.last_mut() {
                if else_do.is_none() {
                    let mark = targets.specs.len();
                    match parse_sentence(tail, targets) {
                        Ok(effect) => {
                            *else_do = Some(Box::new(effect));
                            continue;
                        }
                        Err(_) => targets.specs.truncate(mark),
                        // Não compilou: cai para o caminho comum embaixo, que
                        // reprova a frase pelo motivo de sempre — nunca
                        // ignora a promessa do oráculo em silêncio.
                    }
                }
            }
        }
        // "that many"/"that much" da frase que vem só é o número que uma
        // frase ANTERIOR desta mesma habilidade produziu (Corrupt: "~ deals
        // damage equal to... You gain that much life."). O sinal liga só
        // quando já existe uma frase produtora antes desta — nunca na
        // primeira, que não tem "antes" nenhum. Ver `produces_chosen_number`
        // e `amount::allow_chosen_number`.
        let _chosen = effects.iter().any(produces_chosen_number).then(allow_chosen_number);
        // "if you do"/"if you don't" só encadeia com o PASSO IMEDIATAMENTE
        // ANTERIOR (CR 608.2b nunca deixa pular por cima de uma frase no
        // meio) — por isso `.last()`, ao contrário do `.any()` do sinal de
        // cima. Ver `produces_last_action_signal` e o comentário de
        // `if_then`.
        let _last_action =
            allow_last_action_signal(effects.last().is_some_and(produces_last_action_signal));
        effects.push(parse_sentence(&sentence, targets)?);
    }
    match effects.len() {
        0 => Err(Unsupported::new("efeito vazio")),
        1 => effects.pop().ok_or_else(|| Unsupported::new("efeito vazio")),
        _ => Ok(Effect::Sequence(effects)),
    }
}

/// Marca do ramo negativo de `if_then` quando ele chega como PERÍODO
/// separado — ver o rider acima, em [`parse_effect_block`].
const OTHERWISE_PREFIX: &str = "otherwise, ";

/// Bloco modal inteiro: o cabeçalho ("choose one —") seguido das linhas de
/// bala que `compile_text` juntou neste mesmo parágrafo.
///
/// Cada modo carrega os **seus** alvos em `ModalOption::targets`, e não os da
/// habilidade. É a diferença que faz "destrua alvo de artefato **ou** alvo de
/// encantamento" pedir um alvo só, o do modo escolhido — com uma lista única
/// por habilidade a mágica exigiria os dois e apontaria para o alvo errado. Por
/// isso o coletor de fora não entra aqui: quem numera é o modo, do zero.
///
/// Quando nenhum modo pede alvo o resultado continua sendo `Effect::Modal`, que
/// é o único que cabe em habilidade ativada ou disparada — `ModalTargeted`
/// depende de o modo ter sido escolhido no lançamento, e ação de habilidade não
/// carrega modo.
fn parse_modal(lower: &str) -> Parsed<Effect> {
    let mut parts = lower.split(MODE_BULLET);
    let head = parts.next().unwrap_or_default().trim();
    // "Choose one or both" é a única forma solta pelo `match` de baixo: a
    // contagem não é fixa, e por isso pede uma reescrita própria em vez de
    // mais um braço de `modal_choose`. Ver o comentário de
    // `parse_choose_one_or_both`.
    if is_choose_one_or_both(head) {
        return parse_choose_one_or_both(parts, head);
    }
    // Mesmo motivo do braço de cima, generalizado de dois modos para N. Ver o
    // comentário de `parse_choose_one_or_more`.
    if is_choose_one_or_more(head) {
        return parse_choose_one_or_more(parts, head);
    }
    let choose = modal_choose(head).ok_or_else(|| {
        Unsupported::text(format!("modal '{}'", trim_for_reason(head)), head)
    })?;
    let mut options: Vec<ModalOption> = Vec::new();
    for part in parts {
        let body = strip_mode_label(part.trim());
        if body.is_empty() {
            continue;
        }
        let mut targets = Targets::default();
        let effect = parse_effect_block(body, &mut targets)?;
        options.push(ModalOption { label: capitalize(body), targets: targets.specs, effect });
    }
    if options.len() < choose as usize {
        return Err(Unsupported::new("modal sem modos suficientes"));
    }
    if options.iter().any(|o| !o.targets.is_empty()) {
        return Ok(Effect::ModalTargeted { choose, options });
    }
    let plain = options.into_iter().map(|o| (o.label, o.effect)).collect();
    Ok(Effect::Modal { choose, options: plain })
}

/// Quantos modos o cabeçalho manda escolher. `None` em tudo que a contagem
/// fixa não expressa — "choose one or more", "choose up to one", "choose one
/// at random" —, porque aproximar a contagem trocaria a carta por outra
/// parecida. "choose one or both" tem `None` aqui pelo mesmo motivo, mas sai
/// tratado à parte em [`is_choose_one_or_both`] — ver o comentário de
/// [`parse_choose_one_or_both`] para o porquê de valer a reescrita e as outras
/// formas não.
fn modal_choose(head: &str) -> Option<u8> {
    match head.trim_end_matches(['\u{2014}', '-', ' ']).trim() {
        "choose one" => Some(1),
        "choose two" => Some(2),
        "choose three" => Some(3),
        _ => None,
    }
}

/// Cabeçalho exato "choose one or both", sem cauda. Cabeçalho com frase extra
/// depois ("... choose one or both. Each mode must target a different
/// player.", família Mikey & Mona) fica de fora de propósito: essa restrição
/// adicional (CR 601.2b, "cada modo tem de ter alvo diferente") não tem
/// representação no IR, e aceitar a carta sem ela deixaria o motor escolher o
/// MESMO jogador para os dois modos — legal para o motor, ilegal pela carta.
fn is_choose_one_or_both(head: &str) -> bool {
    head.trim_end_matches(['\u{2014}', '-', ' ']).trim() == "choose one or both"
}

/// "Choose one or both —" seguido de EXATAMENTE dois modos.
///
/// `Effect::Modal`/`Effect::ModalTargeted` guardam `choose: u8`, uma contagem
/// FIXA (CR 601.2b: o controlador escolhe sempre os mesmos `choose` modos) —
/// e "um ou os dois" não é uma contagem, são duas. `choose: 1` perderia a
/// opção de fazer os dois; `choose: 2` obrigaria os dois sempre. Nenhuma das
/// duas é aproximação aceitável, e por isso esta forma não é mais um braço de
/// [`modal_choose`].
///
/// A saída fiel reescreve a escolha em TRÊS opções mutuamente exclusivas e
/// exaustivas — "só o primeiro modo", "só o segundo" e "os dois, nessa ordem"
/// — e pede `choose: 1` dentre elas. As três juntas cobrem exatamente os
/// mesmos resultados que "um ou ambos" permite, nem mais nem menos: isto não é
/// aproximação, é a MESMA escolha, só escrita numa forma que a contagem fixa
/// do IR consegue carregar.
///
/// A opção "os dois" reaproveita o mecanismo que já junta duas FRASES dentro
/// de um modo só — `parse_effect_block` recebe um `&mut Targets` e cada frase
/// empurra nele, então rodar o segundo modo com o coletor do primeiro já
/// preenchido faz o índice dele continuar certo sem que este arquivo saiba
/// quantos alvos o primeiro consumiu. Nenhuma aritmética de posição escrita à
/// mão: quem conta continua sendo `Targets`, o único lugar que sabe contar
/// (mesma garantia com que `divide_damage` e `then_sequence` já contam com
/// ela). A checagem de `grew` é o cinto de segurança: se o segundo modo, ao
/// ver o alvo do primeiro já no coletor, resolvesse uma anáfora para ELE em
/// vez de criar o seu próprio (o que só aconteceria se o modo sozinho já não
/// compilasse — `effect_second` teria voltado `Err` antes de chegar aqui), o
/// número de alvos novos divergiria do modo isolado, e a carta cai em
/// `Unsupported` em vez de ficar com um alvo a menos em silêncio.
fn parse_choose_one_or_both<'a>(
    parts: impl Iterator<Item = &'a str>,
    head: &str,
) -> Parsed<Effect> {
    let bodies: Vec<&str> =
        parts.map(str::trim).map(strip_mode_label).filter(|b| !b.is_empty()).collect();
    let [first, second] = bodies.as_slice() else {
        return Err(Unsupported::text(format!("modal '{}'", trim_for_reason(head)), head));
    };

    let mut t_first = Targets::default();
    let effect_first = parse_effect_block(first, &mut t_first)?;
    let first_len = t_first.specs.len();

    let mut t_second = Targets::default();
    let effect_second = parse_effect_block(second, &mut t_second)?;

    // "Os dois": o segundo modo recompila com os alvos do primeiro já no
    // coletor — `push_spec` é a mesma API que qualquer reconhecedor de alvo
    // usa, então nenhum campo privado de `Targets` precisa ser tocado daqui.
    let mut t_both = Targets::default();
    for spec in &t_first.specs {
        t_both.push_spec(spec.clone())?;
    }
    let effect_second_in_both = parse_effect_block(second, &mut t_both)?;
    if t_both.specs.len() - first_len != t_second.specs.len() {
        return Err(Unsupported::text(
            format!("modal '{}': segundo modo depende do primeiro", trim_for_reason(head)),
            head,
        ));
    }

    let options = vec![
        ModalOption { label: capitalize(first), targets: t_first.specs, effect: effect_first.clone() },
        ModalOption { label: capitalize(second), targets: t_second.specs, effect: effect_second },
        ModalOption {
            label: format!("{} {}", capitalize(first), capitalize(second)),
            targets: t_both.specs,
            effect: Effect::Sequence(vec![effect_first, effect_second_in_both]),
        },
    ];
    if options.iter().any(|o| !o.targets.is_empty()) {
        return Ok(Effect::ModalTargeted { choose: 1, options });
    }
    let plain = options.into_iter().map(|o| (o.label, o.effect)).collect();
    Ok(Effect::Modal { choose: 1, options: plain })
}

/// Cabeçalho exato "choose one or more", sem cauda — mesma exigência de
/// [`is_choose_one_or_both`] e pelo mesmo motivo: "... choose one or more.
/// Each mode must target a different player." (Vindictive Lich, Balor) pede
/// uma restrição que o IR não expressa (CR 601.2b, "cada modo tem de ter alvo
/// diferente"), e aceitar a carta sem ela deixaria o motor repetir o MESMO
/// jogador em dois modos — legal para o motor, ilegal pela carta. Essas
/// continuam reprovando pelo motivo de sempre, sem chegar a
/// [`parse_choose_one_or_more`].
fn is_choose_one_or_more(head: &str) -> bool {
    head.trim_end_matches(['\u{2014}', '-', ' ']).trim() == "choose one or more"
}

/// Teto de modos para "choose one or more" — espelha [`MAX_DIVIDE_TARGETS`]:
/// a saída fiel enumera todo SUBCONJUNTO não vazio dos modos (2^n - 1 opções
/// sintéticas), e sem teto um cabeçalho com muitos modos viraria milhares de
/// opções em silêncio. O maior real do catálogo hoje é cinco (Final Act,
/// Casualties of War, Sublime Epiphany — 31 opções); seis cobre isso com
/// folga sem abrir a porta para uma explosão de verdade.
const MAX_CHOOSE_ONE_OR_MORE_MODES: usize = 6;

/// "Choose one or more —" seguido de N modos (Rankle's Prank, Kill! Maim!
/// Burn!, Final Act, Casualties of War, Sublime Epiphany — texto real,
/// 29/08/2026). Generaliza [`parse_choose_one_or_both`] de dois modos para N.
///
/// `Effect::Modal`/`Effect::ModalTargeted` guardam `choose: u8`, uma contagem
/// FIXA (CR 601.2b: o controlador sempre escolhe os mesmos `choose` modos) —
/// e "um ou mais" não é uma contagem, são `2^n - 1`. A saída fiel reescreve a
/// escolha em toda combinação não vazia dos modos — mutuamente exclusivas e
/// exaustivas — e pede `choose: 1` dentre elas, cada combinação resolvendo os
/// modos incluídos na ORDEM IMPRESSA (CR 601.2b), não na ordem em que os bits
/// da máscara caem.
///
/// Quando um modo pede alvo, cada combinação que o inclui precisa da sua
/// PRÓPRIA lista — o mesmo truque de `t_both` que `parse_choose_one_or_both`
/// faz para duas combinações, aqui repetido para `2^n - 1`: cada combinação
/// recompila os modos incluídos, em ordem, sobre um `Targets` que começa
/// vazio e acumula. `solo_target_counts` é o cinto de segurança generalizado
/// da checagem de `parse_choose_one_or_both` — se um modo, ao ver o alvo de
/// um modo anterior já no coletor, resolvesse uma anáfora para ELE em vez de
/// criar o seu próprio, o número de alvos novos divergiria do modo isolado, e
/// a combinação cai em `Unsupported` em vez de ficar com um alvo a menos em
/// silêncio.
fn parse_choose_one_or_more<'a>(parts: impl Iterator<Item = &'a str>, head: &str) -> Parsed<Effect> {
    let bodies: Vec<&str> =
        parts.map(str::trim).map(strip_mode_label).filter(|b| !b.is_empty()).collect();
    if bodies.len() < 2 || bodies.len() > MAX_CHOOSE_ONE_OR_MORE_MODES {
        return Err(Unsupported::text(format!("modal '{}'", trim_for_reason(head)), head));
    }
    // Cada modo, sozinho, pede quantos alvos? É a régua que toda combinação
    // confere contra si mesma logo abaixo.
    let mut solo_target_counts = Vec::with_capacity(bodies.len());
    for body in &bodies {
        let mut t = Targets::default();
        parse_effect_block(body, &mut t)?;
        solo_target_counts.push(t.specs.len());
    }
    let n = bodies.len();
    let mut options: Vec<ModalOption> = Vec::with_capacity((1usize << n) - 1);
    for mask in 1..(1usize << n) {
        let mut t = Targets::default();
        let mut label = String::new();
        let mut chosen: Vec<Effect> = Vec::new();
        for (i, body) in bodies.iter().enumerate() {
            if mask & (1 << i) == 0 {
                continue;
            }
            let before = t.specs.len();
            let effect = parse_effect_block(body, &mut t)?;
            if t.specs.len() - before != solo_target_counts[i] {
                return Err(Unsupported::text(
                    format!("modal '{}': um modo depende de outro", trim_for_reason(head)),
                    head,
                ));
            }
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(&capitalize(body));
            chosen.push(effect);
        }
        // A máscara nunca é zero (o laço começa em 1), então `chosen` sempre
        // tem ao menos um efeito — `swap_remove` em vez de `expect`/`unwrap`
        // porque o gate de clippy do projeto proíbe os dois em código de
        // produção.
        let effect = match chosen.len() {
            1 => chosen.swap_remove(0),
            _ => Effect::Sequence(chosen),
        };
        options.push(ModalOption { label, targets: t.specs, effect });
    }
    if options.iter().any(|o| !o.targets.is_empty()) {
        return Ok(Effect::ModalTargeted { choose: 1, options });
    }
    let plain = options.into_iter().map(|o| (o.label, o.effect)).collect();
    Ok(Effect::Modal { choose: 1, options: plain })
}

/// "cure wounds — you gain 2 life": o nome do modo é decorativo, da mesma
/// natureza da palavra de habilidade (CR 207.2c), e não vira IR. Só sai rótulo
/// curto e sem ponto final — travessão no meio de frase longa é pontuação do
/// efeito, e cortar ali comeria metade do modo.
fn strip_mode_label(body: &str) -> &str {
    let Some((label, rest)) = body.split_once(" \u{2014} ") else {
        return body;
    };
    if label.split_whitespace().count() <= 5 && !label.contains('.') {
        return rest.trim();
    }
    body
}

pub(super) fn parse_sentence(s: &str, t: &mut Targets) -> Parsed<Effect> {
    // Um "where X is" que define o X de várias orações precisa valer para todas
    // ANTES de qualquer corte em orações (ver `amount::bind_shared_x`); a frase
    // reescrita não tem mais o "where", então a recursão não repete.
    if let Some(rewritten) = super::amount::bind_shared_x(s)? {
        return parse_sentence(&rewritten, t);
    }
    // "Until end of turn, target creature gets +3/+3" abre pela duração; todo
    // reconhecedor de bônus abaixo só acha a duração no FIM da frase (ver
    // `split_duration`). Reescreve e recompila UMA vez — a string devolvida
    // nunca tem o mesmo prefixo de novo, então a recursão não repete.
    if let Some(rewritten) = move_leading_until_end_of_turn(s) {
        return parse_sentence(&rewritten, t);
    }
    // "a menos que você pague" envolve a frase INTEIRA e recompila o resto por
    // dentro, como `optional` e `then_sequence`; por isso é tentada antes da
    // tabela, pelo mesmo motivo que o modal é tentado antes do fatiamento em
    // frases. Vir depois não adiantaria: "sacrifice ~ unless you pay {2}" chega
    // ao reconhecedor de sacrifício inteira e "~ unless you pay {2}" vira
    // posição de sintagma, que é o motivo `substantivo '~'` com que a família
    // reprovava. Por isso `effect::unless_pays` é a PRIMEIRA linha de
    // `registry::SENTENCE_RULES`. (21/08/2026)
    //
    for &rule in registry::SENTENCE_RULES {
        if let Some(found) = rule(s, t)? {
            return Ok(found);
        }
    }
    Err(Unsupported::text(format!("frase '{}'", trim_for_reason(s)), s))
}

/// Marca de CR 118.5 dentro da frase. Com espaço dos dois lados de propósito:
/// "Unless any player pays {2}, ..." começa o período e tem escopo invertido —
/// o efeito vem DEPOIS —, e sem o espaço à esquerda ela entraria aqui e o
/// castigo e o preço trocariam de lugar.
const UNLESS: &str = " unless ";

/// Verbos de preço que [`super::cost::parse_cost`] já sabe ler com a mesma
/// grafia com que aparecem depois de "unless you".
const UNLESS_COST_VERBS: [&str; 3] = ["sacrifice ", "discard ", "exile "];

/// "Sacrifice ~ unless you pay {W}{W}", "sacrifice ~ unless you discard a card".
///
/// Só **"you"** paga. `Effect::UnlessPays` pergunta a cada jogador de `who` em
/// separado e roda `otherwise` uma vez por quem não pagou, mas `otherwise` não
/// tem como falar do pagador — só do controlador do efeito (ver o comentário do
/// próprio `Effect::UnlessPays`). Em "each opponent sacrifices a permanent
/// unless they pay {1}" o castigo recai sobre o pagador, e com `who` de vários
/// jogadores um oponente que não pagasse faria TODOS sacrificarem. Enquanto o
/// IR não tiver referência para "o jogador a quem se está perguntando", essas
/// formas ficam de fora — e ficam por `Ok(None)`, para o motivo reportado
/// continuar sendo o da frase e não um motivo novo que só troca o relatório.
///
/// Pelo mesmo `Ok(None)` passam "unless its controller pays": é a contramágica,
/// que [`super::effect_object::counter_spell`] já compila com fidelidade no
/// campo `unless_pays` de `Effect::CounterSpell`. Roubar a frase dela aqui
/// trocaria 54 cartas que funcionam por um IR que não anula nada.
pub(super) fn unless_pays(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    // Duas marcas na mesma frase não dizem qual castigo pende de qual preço.
    if s.matches(UNLESS).count() != 1 {
        return Ok(None);
    }
    let Some((main, tail)) = s.split_once(UNLESS) else {
        return Ok(None);
    };
    let Some(price) = tail.strip_prefix("you ") else {
        return Ok(None);
    };
    let Some(cost_text) = unless_cost_text(price) else {
        return Ok(None);
    };
    let main = main.trim();
    if main.is_empty() {
        return Ok(None);
    }
    // "Draw a card, then discard a card unless you pay {1}": a exceção pende só
    // da última oração, e envolver a frase toda faria a compra também virar
    // condicional — outra carta. Sem referência a "a oração anterior" no IR, a
    // forma inteira fica de fora.
    if main.contains(", then ") {
        return Ok(None);
    }
    // "Draw three cards. Then discard two cards unless you discard an artifact
    // card": aqui o "then" abre o período e só ordena o que as frases do bloco
    // já ordenam por estarem em `Sequence`. Ele não vira IR, e cortá-lo só aqui
    // dentro deixa quieto todo o resto do compilador.
    let main = main.strip_prefix("then ").unwrap_or(main).trim();
    // O preço antes do castigo: `parse_unless_cost` é a peneira que recusa {X}
    // e vida calculada, e é ela que impede a carta de entrar jogável cobrando
    // zero. Falhar aqui é `Err` de propósito — a frase É desta família, e o
    // que falta é o IR expressar o preço.
    let cost = cost::parse_unless_cost(cost_text)?;
    // Alvo empurrado por um castigo que não compilou ficaria na lista e
    // deslocaria o índice de todo mundo depois dele.
    let mark = t.specs.len();
    let otherwise = match parse_sentence(main, t) {
        Ok(effect) => effect,
        Err(_) => {
            t.specs.truncate(mark);
            return Ok(None);
        }
    };
    Ok(Some(Effect::UnlessPays {
        who: PlayerRef::You,
        cost,
        otherwise: Box::new(otherwise),
    }))
}

/// O que vem depois de "unless you", reescrito na grafia que
/// [`super::cost::parse_cost`] lê. `None` quer dizer "isto não é preço".
///
/// "Pay" é a única palavra que precisa de reescrita, e por um motivo só: o
/// custo de mana aparece como "pay {2}" e o léxico de custo espera "{2}", ao
/// passo que o de vida aparece como "pay 2 life" e o léxico espera essa frase
/// inteira. Fora "pay", a grafia do oráculo já coincide.
fn unless_cost_text(price: &str) -> Option<&str> {
    let Some(rest) = price.strip_prefix("pay ") else {
        return UNLESS_COST_VERBS.iter().any(|v| price.starts_with(v)).then_some(price);
    };
    if rest.starts_with('{') {
        return Some(rest);
    }
    // "pay 2 life" sim; "pay 1 life for each creature" e "pay life equal to its
    // mana value" não — as duas terminam noutra palavra e o valor delas o IR de
    // custo não carrega.
    if rest.ends_with(" life") {
        return Some(price);
    }
    None
}

/// "You may draw a card." A frase inteira é opcional, então este reconhecedor
/// vem antes de todos e recompila o resto por dentro.
pub(super) fn optional(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("you may ") else {
        return Ok(None);
    };
    let inner = parse_sentence(rest, t)?;
    Ok(Some(Effect::May { do_: Box::new(inner), prompt: rest.to_string() }))
}

/// "Draw a card, then discard a card." — duas orações numa frase só.
///
/// O separador de frase do oráculo é o ponto, mas ", then" também separa: a
/// segunda oração tem verbo próprio e sujeito elidido. Sem cortar aqui a frase
/// inteira chega ao reconhecedor de compra e "a card, then discard a card" vira
/// posição de quantidade — que era o motivo com que mais de cem cartas
/// reprovavam.
///
/// **Não corta quando a oração seguinte está na terceira pessoa.** "Target
/// player draws two cards, then discards two cards" tem sujeito único, dito uma
/// vez; solta, a segunda oração viraria imperativo e faria *você* descartar. O
/// verbo em `-s` é a marca do sujeito herdado, e imperativo nunca a tem — é o
/// teste mais barato que separa as duas famílias sem repetir o léxico de
/// sujeitos de [`super::effect_player`].
///
/// Devolve `Ok(None)` quando alguma oração não compila, para o caminho normal
/// ainda ter a sua vez: "search your library for a land, put it onto the
/// battlefield, then shuffle" é uma frase só para quem a reconhece inteira.
pub(super) fn then_sequence(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    if !s.contains(", then ") {
        return Ok(None);
    }
    let clauses: Vec<&str> = s.split(", then ").map(str::trim).collect();
    if clauses.iter().skip(1).any(|c| inherits_subject(c)) {
        return Ok(None);
    }
    // A frase toda ou nada: alvo empurrado por oração que compilou antes de uma
    // que falhou ficaria na lista e deslocaria o índice de todo mundo.
    let mark = t.specs.len();
    let mut effects = Vec::with_capacity(clauses.len());
    for clause in clauses {
        // Mesmo sinal de `parse_effect_block`, aqui para o par mais comum da
        // família: "discard N cards, then draw that many cards" (Cathartic
        // Pyre, Decaying Time Loop, Tolarian Winds...). Só liga depois que UMA
        // oração já produtora entrou em `effects` — a primeira nunca tem
        // sinal, porque "that many" nela não teria de onde vir.
        let _chosen = effects.iter().any(produces_chosen_number).then(allow_chosen_number);
        match parse_sentence(clause, t) {
            Ok(effect) => effects.push(effect),
            Err(_) => {
                t.specs.truncate(mark);
                return Ok(None);
            }
        }
    }
    Ok(Some(Effect::Sequence(effects)))
}

/// A oração começa com verbo de terceira pessoa, sinal de que o sujeito foi
/// dito na oração anterior.
fn inherits_subject(clause: &str) -> bool {
    clause.split_whitespace().next().is_some_and(|verb| verb.ends_with('s'))
}

/// "Untap target creature and gain control of it until end of turn.",
/// "Put a +1/+1 counter on target creature and untap it." — duas orações
/// ligadas por " and ", cada uma com VERBO PRÓPRIO, e não uma das outras duas
/// leituras que " and " também tem no oráculo:
///
/// - **nome dentro do mesmo sintagma** ("creature and artifact you control"):
///   isso é [`super::selector::parse_conjunction`] (união de filtro), e nunca
///   chega até aqui porque o lado sem verbo ("artifact you control" sozinho)
///   não é frase — falha em [`parse_sentence`] e a divisão é desfeita.
/// - **um verbo, dois alvos** ("destroy target creature and target land",
///   Spiteful Blow): o segundo lado ("target land") também não tem verbo,
///   falha do mesmo jeito, e a carta continua para quem tiver o vocabulário de
///   alvo composto — que não é este arquivo.
///
/// A peneira é literalmente "cada oração, sozinha, já é um efeito completo":
/// sintagma sem verbo nunca compila via [`parse_sentence`], então as duas
/// leituras erradas se descartam pelo mesmo motivo, sem duas regras.
///
/// **Não usa o teste de terceira pessoa de [`then_sequence`], que é amplo
/// demais aqui:** a oração seguinte costuma retomar por PRONOME ("it", "that
/// creature", "its controller"), e esses começam com palavra terminada em "s"
/// sem serem verbo — é [`super::selector::resolve_anaphora`] (via
/// `parse_object_phrase`/`parse_player_phrase`) quem decide se o pronome tem
/// antecedente. A exceção é o verbo de jogador na terceira pessoa ("target
/// player draws two cards and loses 2 life", Blood Pact): sujeito calado,
/// herdado da primeira oração. Cortada aqui, a segunda oração virava
/// imperativo e a perda de vida ia para QUEM CONJURA; a frase inteira é do
/// despachante de jogador, que sabe repetir o sujeito. (12/10/2026)
pub(super) fn and_sequence(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    if !s.contains(" and ") {
        return Ok(None);
    }
    let clauses: Vec<&str> = s.split(" and ").map(str::trim).collect();
    if clauses.len() < 2 {
        return Ok(None);
    }
    if clauses.iter().skip(1).any(|c| super::effect_player::inherits_player_subject(c)) {
        return Ok(None);
    }
    // A frase toda ou nada: alvo empurrado por uma oração que compilou antes de
    // uma que falhou ficaria na lista e deslocaria o índice de todo mundo
    // depois dele — mesmo cuidado de `then_sequence`.
    let mark = t.specs.len();
    let mut effects = Vec::with_capacity(clauses.len());
    for clause in &clauses {
        match parse_sentence(clause, t) {
            Ok(effect) => effects.push(effect),
            Err(_) => {
                t.specs.truncate(mark);
                return Ok(None);
            }
        }
    }
    // TRAVA A RECUSA (Grab the Reins: "you gain control of target creature and
    // it gains haste" sob "Until end of turn," no começo do período, que
    // `move_leading_until_end_of_turn` já moveu para o fim). A duração
    // compartilhada vale para as DUAS orações — controle e velocidade acabam
    // juntos —, mas depois do corte só a ÚLTIMA a carrega por escrito.
    // `gain_control` sozinho aceita a ausência de sufixo e devolve
    // `Duration::Permanent` em silêncio; se essa oração não for a última, a
    // carta ganharia controle PARA SEMPRE em vez de até o fim do turno — o
    // erro silencioso que a regra da capacidade proíbe. "Threaten" mostra que
    // a forma É segura quando o ganho de controle é a ÚLTIMA oração: ali a
    // duração compartilhada e a duração dela são a MESMA cláusula escrita, não
    // duas que o corte poderia separar.
    if s.ends_with(" until end of turn") {
        let last = effects.len() - 1;
        if effects[..last].iter().any(is_untimed_gain_control) {
            t.specs.truncate(mark);
            return Ok(None);
        }
    }
    Ok(Some(Effect::Sequence(effects)))
}

/// `Effect::GainControl` sem duração própria — o único efeito desta família
/// cujo reconhecedor aceita a ausência de "until end of turn" e devolve
/// `Duration::Permanent` por padrão em vez de reprovar (`effect_object::
/// gain_control`). Todo outro efeito que carrega duração (`ModifyPT`,
/// `GrantKeywords`) EXIGE o sufixo para sequer reconhecer a frase — sem ele a
/// oração falha em [`parse_sentence`] e `and_sequence` já desiste antes de
/// chegar a este ponto. Só o controle precisa da checagem explícita.
fn is_untimed_gain_control(effect: &Effect) -> bool {
    matches!(effect, Effect::GainControl { duration: Duration::Permanent, .. })
}

/// Famílias que `engine/resolve.rs::note_produced` grava em `ctx.chosen_number`
/// ao executar — espelha a lista do comentário dele exatamente. É o que decide
/// se "that many"/"that much" na frase SEGUINTE desta habilidade tem de onde
/// tirar o número: sem uma destas antes, o valor seria o de uma resolução que
/// nunca aconteceu (ou o lixo que sobrou de uma anterior), e a carta jogaria
/// errado sem avisar. Cresce junto com a lista de lá — nunca sozinha.
fn produces_chosen_number(effect: &Effect) -> bool {
    match effect {
        Effect::DealDamage { .. }
        | Effect::DealDamageToPlayer { .. }
        | Effect::GainLife { .. }
        | Effect::LoseLife { .. }
        | Effect::DrawCards { .. }
        | Effect::Discard { .. }
        | Effect::Mill { .. }
        | Effect::Sacrifice { .. }
        | Effect::SacrificeObject { .. }
        | Effect::CreateToken { .. }
        | Effect::CreateTokenCopy { .. }
        | Effect::AddCounters { .. }
        | Effect::RemoveCounters { .. } => true,
        Effect::Sequence(list) => list.iter().any(produces_chosen_number),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Sinal de "a frase anterior grava `ctx.last_action_happened`" — ver `if_then`.
// ---------------------------------------------------------------------------

thread_local! {
    /// Verdadeiro só enquanto a frase compilada é a que vem IMEDIATAMENTE
    /// depois de uma que `engine/resolve.rs` grava em
    /// `EvalCtx::last_action_happened` — o sinal que `if_then` precisa para
    /// saber se pode emitir `Condition::LastActionHappened` ("if you do"/"if
    /// you don't") sem mentir.
    ///
    /// Ao contrário de `CHOSEN_NUMBER_SOURCE` (que aceita QUALQUER frase
    /// anterior produtora, via `.any()`), este sinal só olha a ÚLTIMA: CR
    /// 608.2b nunca deixa "if you do" pular por cima de uma frase no meio
    /// para reler uma ação mais atrás. Por isso é ligado/desligado a cada
    /// iteração (`allow_last_action_signal` recebe o booleano pronto, nunca
    /// só `true`), e não com o padrão `.then(...)` que `allow_chosen_number`
    /// usa.
    static LAST_ACTION_SOURCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// RAII do sinal acima — mesmo padrão de `ChosenNumberSource`
/// (`amount.rs`)/`TriggerAntecedent` (`selector.rs`): liga na criação com o
/// valor pedido, e ao sair de escopo restaura o valor de ANTES.
struct LastActionSignal(bool);

impl Drop for LastActionSignal {
    fn drop(&mut self) {
        LAST_ACTION_SOURCE.with(|cell| cell.set(self.0));
    }
}

fn allow_last_action_signal(on: bool) -> LastActionSignal {
    let previous = LAST_ACTION_SOURCE.with(|cell| cell.replace(on));
    LastActionSignal(previous)
}

fn last_action_signal_available() -> bool {
    LAST_ACTION_SOURCE.with(|cell| cell.get())
}

/// Efeitos que `engine/resolve.rs` grava em `ctx.last_action_happened` ao
/// executar — a contraparte de [`produces_chosen_number`] para "if you
/// do"/"if you don't". Cresce junto com a lista de lá (`grep` por
/// `last_action_happened` em `engine/resolve.rs`), nunca sozinha.
fn produces_last_action_signal(effect: &Effect) -> bool {
    match effect {
        Effect::May { .. }
        | Effect::Sacrifice { .. }
        | Effect::SacrificeObject { .. }
        | Effect::Discard { .. }
        | Effect::DiscardObject { .. }
        | Effect::DrawCards { .. }
        | Effect::RemoveCounters { .. }
        | Effect::Exile { .. }
        | Effect::Tap { .. } => true,
        Effect::Sequence(list) => list.last().is_some_and(produces_last_action_signal),
        _ => false,
    }
}

/// "~ deals 3 damage to any target", "~ deals damage equal to its power to
/// target creature", "~ deals damage to any target equal to the number of cards
/// in your hand".
///
/// Não está em [`super::effect_player`] nem em [`super::effect_object`] porque
/// a vítima pode ser qualquer um dos dois — é a única frase assim.
///
/// "Target creature you control gets +1/+0 until end of turn. Then it deals
/// damage equal to its power to target creature you don't control." (Rabid
/// Gnaw, Bionic Blow) e "... Then this creature deals X damage to each
/// opponent ..." (Thundering Raiju), "... Then this creature deals damage
/// equal to its power to target opponent." (Caldera Pyremaw) — texto real,
/// 29/08/2026: a segunda frase de uma habilidade abre com "then" só para
/// ORDENAR (CR 608.2b não dá significado a "then" sozinho; o `Sequence` de
/// `parse_effect_block` já ordena as frases pela posição escrita). O corte é
/// feito AQUI, dentro da família, e não no topo de [`parse_sentence`]: um
/// corte geral ali derrubaria o teste de `ability.rs` que prova que "When ~
/// enters, draw a card. Then discard a card" não pode virar habilidade
/// solta pela metade — teste de OUTRO arquivo desta rodada, fora do escopo
/// desta mudança. Escopado à família de dano, "then discard a card" nunca
/// passa por aqui: nenhum reconhecedor abaixo casa "discard a card", e
/// `damage` devolve `Ok(None)` sem alterar o `s` que os despachantes de
/// jogador/objeto ainda vão tentar.
pub(super) fn damage(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let s = s.strip_prefix("then ").unwrap_or(s);
    if let Some(effect) = creature_source_damage(s, t)? {
        return Ok(Some(effect));
    }
    if let Some(effect) = that_creature_source_damage(s, t)? {
        return Ok(Some(effect));
    }
    if let Some(effect) = creature_damages_itself(s, t)? {
        return Ok(Some(effect));
    }
    if let Some(effect) = it_deals_damage(s, t)? {
        return Ok(Some(effect));
    }
    // "divided as you choose among" é sintaxe própria — nem vítima simples nem
    // composta serve para ela — e por isso é tentada antes de qualquer outro
    // corte de `rest`, pelo mesmo motivo que `creature_source_damage` vem
    // primeiro: ela também casa o mesmo prefixo de sujeito (`damage_source_prefix`),
    // e deixá-la cair no ramo genérico faria virar "damage equal to X to Y" com
    // "Y" sendo a frase inteira de contagem, que não é vítima nenhuma.
    if let Some(effect) = divide_damage(s, t)? {
        return Ok(Some(effect));
    }
    // "target player equal to the number of cards in that player's hand": o
    // alvo e a anáfora do valor são o MESMO jogador na MESMA frase — vem antes
    // do ramo genérico porque aquele lê o valor primeiro e criaria o alvo
    // tarde demais para "that player" apontar para ele.
    if let Some(effect) = damage_to_target_player_referencing_itself(s, t)? {
        return Ok(Some(effect));
    }
    let Some(rest) = damage_source_prefix(s, t) else {
        return Ok(None);
    };
    // "damage equal to X to Y": o valor vem antes da vítima e nenhum dos dois
    // tem delimitador próprio, então o corte é o primeiro " to " cujo lado
    // esquerdo é um valor conhecido.
    if let Some(tail) = rest.strip_prefix("damage equal to ") {
        let Some((amount, victim)) = split_value_then_victim(tail, t) else {
            return Ok(None);
        };
        return deal_to(amount, victim, t).map(Some);
    }
    // "damage to Y equal to X": aqui a vítima vem antes, e o último
    // " equal to " separa os dois sem ambiguidade.
    if let Some(tail) = rest.strip_prefix("damage to ") {
        let Some((victim, value_text)) = tail.rsplit_once(" equal to ") else {
            return Ok(None);
        };
        let Some(amount) = parse_damage_value(value_text, t) else {
            return Ok(None);
        };
        return deal_to(amount, victim, t).map(Some);
    }
    let Some((amount_text, victim_raw)) = rest.split_once(" damage to ") else {
        return Ok(None);
    };
    let mut amount = parse_amount(amount_text)?;
    // "it deals 1 damage to target opponent for each creature card in your
    // graveyard" (Lotleth Giant) e "... to target tapped creature for each
    // card you've drawn this turn" (Niko Aris): a cláusula de contagem gruda
    // na VÍTIMA, não no número — sem isto "target opponent for each creature
    // card in your graveyard" ia inteiro para `deal_to` como sintagma de
    // vítima, e o analisador de objeto/jogador reprova tentando ler "for
    // each..." como parte do alvo. Ver `amount::strip_trailing_for_each`.
    // (29/08/2026)
    let victim = if let Some((head, count)) = super::amount::strip_trailing_for_each(victim_raw) {
        let count = count?;
        amount = match amount {
            Value::Const(1) => count,
            other => Value::Mul(Box::new(other), Box::new(count)),
        };
        head
    } else if let Some((head, phrase)) = super::amount::strip_trailing_where_x_is(victim_raw) {
        // "Chain Reaction deals X damage to each creature, where X is the
        // number of creatures on the battlefield." (e Scourge of Valkas,
        // Galvanic Bombardment): mesma cláusula presa à vítima, desta vez
        // definindo X em vez de multiplicar. Só faz sentido substituir
        // quando o número da frente era EXATAMENTE "x" sozinho — "2 damage
        // ..., where x is ..." não teria X nenhum para substituir, e um "x"
        // composto ("x plus 1") teria mais de um candidato. (29/08/2026)
        if amount != Value::X {
            return Err(Unsupported::new(format!("quantidade '{amount_text}'")));
        }
        amount = parse_amount(phrase)?;
        head
    } else {
        victim_raw
    };
    deal_to(amount, victim, t).map(Some)
}

/// "If <condição>, <efeito>." (CR 608.2b) — a mesma leitura de condição que
/// `static_ability::parse_condition` já usa para restrição estática e de
/// ativação (`activated.rs::aplica_clausula`, "activate only if ..."), aqui
/// virando `Effect::Conditional`, que `engine/resolve.rs` já executa: avalia
/// `cond` no momento da RESOLUÇÃO e só então roda `then_do`. `else_do` fica
/// `None` aqui — quando o oráculo escreve o ramo negativo como PERÍODO
/// separado ("If X, Y. Otherwise, Z."), quem o preenche é o rider de
/// `Effect::Conditional` em [`parse_effect_block`], não este reconhecedor.
///
/// **"if you do, ..." / "if you don't, ..."** (CR 608.2b combinado com a ação
/// opcional/mandatória da frase ANTERIOR desta mesma `Sequence`) é tentada
/// ANTES do caminho genérico abaixo, e por um motivo que o caminho genérico
/// não resolve: `static_ability::parse_condition("you do")` não é condição de
/// ESTADO do jogo (nunca casaria "you control X" nem nenhum outro prefixo
/// dela) — é referência ao que a resolução ACABOU de fazer, que só
/// `Condition::LastActionHappened` sabe ler (`EvalCtx::last_action_happened`,
/// gravado por `engine/resolve.rs`). Por isso o texto exato "you do, "/"you
/// don't, " (vírgula colada, sem verbo entre "do"/"don't" e a vírgula) é
/// casado por prefixo, nunca por `parse_condition`: "if you don't control a
/// Human, ..." (Dire Tactics — texto real, 29/08/2026) tem verbo depois de
/// "don't" e não casa nenhum dos dois prefixos, caindo no caminho genérico
/// normalmente — é condição de jogo de verdade, não referência à ação
/// anterior, e as duas leituras nunca colidem.
///
/// Só compila quando [`last_action_signal_available`] está ligado — aceso por
/// [`parse_effect_block`] só quando a frase IMEDIATAMENTE anterior é uma das
/// que [`produces_last_action_signal`] reconhece. Sem o sinal, `Ok(None)`: a
/// carta continua reprovando pelo motivo de sempre, em vez de compilar uma
/// condição que leria `EvalCtx::last_action_happened == None` como `false`
/// por mentira do compilador — a diferença entre "nunca rodou nada aqui" e
/// "rodou e não aconteceu" tem de vir do motor, nunca de um IR que finge
/// saber. (29/08/2026)
///
/// A forma mais comum do catálogo chega depois de um "then" que abriu um
/// período novo: "When this creature enters, you gain 3 life. Then if you
/// control a permanent with an oil counter on it, draw a card." (Oil-Gorger
/// Troll), "... Then if you control three or more Deserts, create two 2/2
/// black Zombie creature tokens." (Hour of Promise) — texto real,
/// 29/08/2026. O "then" some aqui do mesmo jeito que em [`damage`] — cada
/// família corta o seu, e não no topo de [`parse_sentence`], pelo motivo
/// documentado lá: um corte geral quebraria o teste de `ability.rs` que prova
/// que "draw a card. Then discard a card" não pode virar habilidade solta
/// pela metade.
///
/// Sem vírgula a frase não é desta forma (`split_once` falha, `Ok(None)`), e
/// sem `parse_condition` reconhecer a condição a carta continua reprovando
/// pelo motivo de sempre — nunca vira `Condition::Always`, que tornaria o
/// efeito incondicional em silêncio.
///
/// `effect_player::reveal_top_card_if_type` é tentada ANTES do caminho
/// genérico abaixo, e não como recuperação de um `Err` dele — ver o
/// comentário dela para o porquê: "it" nesta família aponta para a carta que
/// a frase ANTERIOR olhou (`ObjRef::Remembered(0)`), nunca para o sujeito que
/// `parse_condition` resolveria para qualquer "it's" solto, e as duas leituras
/// COMPILAM sem erro — a diferença é silenciosa, não uma falha que o caminho
/// genérico acusaria. (29/08/2026)
pub(super) fn if_then(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let s = s.strip_prefix("then ").unwrap_or(s);
    let Some(rest) = s.strip_prefix("if ") else {
        return Ok(None);
    };
    if let Some(effect) = super::effect_player::reveal_top_card_if_type(rest)? {
        return Ok(Some(effect));
    }
    for (prefix, negate) in [("you do, ", false), ("you don't, ", true)] {
        let Some(effect_text) = rest.strip_prefix(prefix) else { continue };
        if !last_action_signal_available() {
            return Ok(None);
        }
        let mark = t.specs.len();
        let then_do = match parse_sentence(effect_text, t) {
            Ok(effect) => effect,
            Err(_) => {
                t.specs.truncate(mark);
                return Ok(None);
            }
        };
        let cond = if negate {
            Condition::Not(Box::new(Condition::LastActionHappened))
        } else {
            Condition::LastActionHappened
        };
        return Ok(Some(Effect::Conditional { cond, then_do: Box::new(then_do), else_do: None }));
    }
    let Some((cond_text, effect_text)) = rest.split_once(", ") else {
        return Ok(None);
    };
    let Some((condition, _)) = super::static_ability::parse_condition(cond_text) else {
        return Ok(None);
    };
    // Alvo empurrado por um efeito condicional que depois não compilasse
    // ficaria na lista e deslocaria o índice de todo mundo depois dele — mesmo
    // cuidado de `then_sequence`/`and_sequence`.
    let mark = t.specs.len();
    let then_do = match parse_sentence(effect_text, t) {
        Ok(effect) => effect,
        Err(_) => {
            t.specs.truncate(mark);
            return Ok(None);
        }
    };
    Ok(Some(Effect::Conditional { cond: condition, then_do: Box::new(then_do), else_do: None }))
}

/// O sujeito de uma frase de dano: "~ deals " é a fonte de sempre; "it deals "
/// é a MESMA frase com o sujeito retomado por pronome (Goblin Chainwhirler,
/// "when this creature enters, it deals 1 damage to each opponent...";
/// Skysovereign, Consul Flagship, "whenever ~ enters or attacks, it deals 3
/// damage to target creature..." — texto real, 28/08/2026); "have ~ deal "/
/// "have it deal " é a MESMA frase de novo, na forma causativa que o oráculo
/// usa dentro de "you may have ~ deal N damage..." (Cosi's Ravager, Lys Alana
/// Bowmaster; "have it deal": Laccolith Titan, Aether Charge, Snapping
/// Thragg — texto real, 28/08/2026). `optional` já cortou o "you may " antes
/// de `parse_sentence` chegar aqui; o que sobra é só a troca de "deals" por
/// "deal" depois do sujeito, e por isso reaproveita o mesmo corte de vítima
/// embaixo.
///
/// `it_deals_damage` (acima) já paga o preço de resolver o antecedente de "it"
/// para a forma "equal to its power", porque ali o valor da PRÓPRIA fonte
/// importa para o `Value`. Aqui embaixo — quantidade fixa ou quantidade que não
/// fala da fonte — a fonte não aparece em `Effect::DealDamage`/
/// `DealDamageToPlayer` de jeito nenhum (só quantidade e vítima), então
/// resolver "it" não serve para calcular nada: serve só para provar que "it"
/// TEM referência de verdade antes de aceitar a frase. Sem antecedente
/// (`parse_object_phrase` erra), a frase continua fora — não vira `~` por
/// adivinhação.
fn damage_source_prefix<'a>(s: &'a str, t: &mut Targets) -> Option<&'a str> {
    for prefix in ["~ deals ", "have ~ deal "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return Some(rest);
        }
    }
    let rest = ["it deals ", "have it deal "].into_iter().find_map(|p| s.strip_prefix(p))?;
    let mark = t.specs.len();
    match parse_object_phrase("it", t) {
        Ok(_) => Some(rest),
        Err(_) => {
            t.specs.truncate(mark);
            None
        }
    }
}

/// "target creature you control deals damage equal to its power to <vítima>"
/// (Bite Down, Fall of the Hammer, Rabid Bite...) — mesma família de
/// `damage()` acima, mas com a fonte do dano sendo o ALVO escolhido, não a
/// mágica: "its power" fala do sujeito da própria frase, e não de `~`.
///
/// Só "equal to its power" é reconhecido — é a única quantidade que o
/// catálogo usa com este sujeito, e nenhuma carta real pede número fixo aqui.
/// A vítima reaproveita [`deal_to`] inteira: "any target", jogador,
/// coleção contada ("each of two other target creatures") e a cadeia
/// composta ("each other creature and each opponent") já valem para esta
/// forma exatamente como valem para "~ deals ... to Y". (24/08/2026)
fn creature_source_damage(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(victim) =
        s.strip_prefix("target creature you control deals damage equal to its power to ")
    else {
        return Ok(None);
    };
    let mark = t.specs.len();
    let source = match parse_object_phrase("target creature you control", t) {
        Ok(obj) => obj,
        Err(_) => {
            t.specs.truncate(mark);
            return Ok(None);
        }
    };
    deal_to(Value::PowerOf(source), victim, t).map(Some)
}

/// "Put a +1/+1 counter on target creature you control. Then that creature
/// deals damage equal to its power to target creature you don't control."
/// (Hunter's Edge, Domri's Ambush, Colossal Collision, Felling Blow — texto
/// real, 29/08/2026): mesma família de [`creature_source_damage`], mas o
/// SUJEITO é anáfora de um alvo que uma frase ANTERIOR desta mesma habilidade
/// já colocou no coletor, não o sintagma "target creature you control"
/// escrito de novo — a contagem já subiu na frase de cima, e é o MESMO alvo
/// que causa o dano.
///
/// O texto sempre vem em DUAS frases separadas por ponto, a segunda abrindo
/// com "Then" (maiúsculo antes da normalização): `split_sentences` corta no
/// ponto, e a marca de ordem "then" chega aqui como o primeiro token, do
/// mesmo jeito que [`unless_pays`] já descarta um "then" líder na oração
/// principal. Descartado, porque o `Sequence` que `parse_effect_block` monta
/// já ordena as duas frases sozinho.
///
/// Só "that creature" entra — o mesmo vocabulário fechado que
/// [`parse_damage_value`] usa para "that card's power" via [`Targets::
/// last_object`] — e só quando o último alvo de objeto já coletado é
/// descrito como criatura: sem essa checagem um "that creature" sem
/// antecedente de criatura apontaria para um objeto sem poder de criatura
/// nenhum, e a carta jogaria dano fantasma.
fn that_creature_source_damage(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let s = s.strip_prefix("then ").unwrap_or(s);
    let Some(victim) = s.strip_prefix("that creature deals damage equal to its power to ") else {
        return Ok(None);
    };
    let Some((index, description)) = t.last_object() else {
        return Ok(None);
    };
    if !description.contains("creature") {
        return Ok(None);
    }
    deal_to(Value::PowerOf(ObjRef::Target(index)), victim, t).map(Some)
}

/// "target creature deals damage to itself equal to its power" (Repentance,
/// Justice Strike, Wrack with Madness, Inner Struggle, Kiku's Shadow, Kiku,
/// Night's Flower — texto real, 28/08/2026). Prima de `creature_source_damage`
/// acima, mas aqui fonte e vítima são o MESMO alvo — por isso não reaproveita
/// [`deal_to`], que existe para quando os dois podem divergir — e não tem "you
/// control": o catálogo escreve esta forma sem a restrição de controlador.
///
/// Só a frase EXATA entra, sem cauda depois: "Cut Propulsion" continua
/// reprovando de propósito, porque a segunda frase dela ("if that creature has
/// flying, it deals twice that much damage to itself instead") tem sujeito
/// "it" fora do vocabulário de `parse_sentence` — meia carta não compila.
fn creature_damages_itself(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    if s != "target creature deals damage to itself equal to its power" {
        return Ok(None);
    }
    let mark = t.specs.len();
    let target = match parse_object_phrase("target creature", t) {
        Ok(obj) => obj,
        Err(_) => {
            t.specs.truncate(mark);
            return Ok(None);
        }
    };
    Ok(Some(Effect::DealDamage { amount: Value::PowerOf(target.clone()), target }))
}

/// "it deals damage equal to its power to <vítima>" (Warstorm Surge, Juri,
/// Master of the Revue, Fiendlash, Stalking Vengeance — gatilho; Clear Shot,
/// Ambuscade, Huatli's Final Strike, Diplomatic Relations, Nature's Way,
/// Traitor's Roar, Deadshot — mágica com alvo de frase anterior; texto real,
/// 28/08/2026).
///
/// Mesma família de [`creature_source_damage`], mas aqui o SUJEITO é retomado
/// por pronome, não escrito por extenso — a resolução já existe em
/// `selector::resolve_anaphora`/`resolve_trigger_anaphora`, e
/// `parse_object_phrase("it", ..)` já a consulta: alvo de frase anterior da
/// MESMA habilidade tem precedência sobre o objeto do gatilho (mesma ordem de
/// leitura documentada em `resolve_anaphora`). É por isso que "Tap target
/// creature. It deals damage equal to its power to its controller." (Deadshot)
/// e "Whenever a creature you control enters, it deals damage equal to its
/// power to any target." (Warstorm Surge) resolvem "it" para coisas
/// diferentes sem este arquivo saber qual é qual — quem decide é `Targets` e o
/// antecedente de gatilho, não este reconhecedor.
///
/// Sem antecedente nenhum ligado a frase continua reprovando — é o caso de
/// habilidade ativada cujo custo sacrifica "this creature" (Ghitu Fire-Eater,
/// Aerie Ouphes, Flame Elemental, Heartfire Immolator: "{R}, Sacrifice this
/// creature: It deals damage..."): o custo já foi separado do corpo antes de
/// chegar aqui, e `activated.rs` (fora dos arquivos desta rodada) não liga
/// antecedente nenhum para "this creature". Aproximar para `SelfObject` sem
/// esse sinal seria adivinhar exatamente o que o antecedente existe para NÃO
/// adivinhar — outra fonte poderia "it" apontar para nada e a carta jogaria
/// dano fantasma.
fn it_deals_damage(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    // "have it deal damage equal to its power to X" é a mesma frase na forma
    // causativa de "you may have it deal ..." (Laccolith Titan, Laccolith Rig
    // — texto real, 28/08/2026), depois de `optional` cortar o "you may ".
    const PREFIXES: [&str; 2] =
        ["it deals damage equal to its power to ", "have it deal damage equal to its power to "];
    let Some(victim) = PREFIXES.iter().find_map(|p| s.strip_prefix(p)) else {
        return Ok(None);
    };
    let mark = t.specs.len();
    let source = match parse_object_phrase("it", t) {
        Ok(obj) => obj,
        Err(_) => {
            t.specs.truncate(mark);
            return Ok(None);
        }
    };
    deal_to(Value::PowerOf(source), victim, t).map(Some)
}

/// "~ deals damage to target player equal to the number of cards in that
/// player's hand" (Sudden Impact, Gaze of Adamaro, Storm Seeker, Trouble —
/// texto real, 28/08/2026).
///
/// O alvo e a anáfora do valor são o MESMO jogador dentro da MESMA frase — ao
/// contrário de "that card" (que retoma alvo de uma frase ANTERIOR, resolvido
/// por [`parse_damage_value`] via `Targets::last_object`), aqui não existe
/// frase anterior nenhuma para olhar: o jogador nasce nesta mesma sentença.
/// `deal_to` cria o alvo DEPOIS de o valor ser lido (ordem que
/// `split_value_then_victim`/o ramo "damage to Y equal to X" seguem), e nessa
/// ordem "that player" leria o jogador de uma frase anterior — ou nenhum. Por
/// isso este reconhecedor cria o alvo primeiro e monta o efeito direto, sem
/// passar por `deal_to`.
///
/// Só esta quantidade entra: "twice the number of white and/or blue
/// permanents they control" (Chaotic Backlash) precisa de vocabulário de DONO
/// em `parse_filter_phrase` (`selector.rs`, fora dos arquivos desta rodada) e
/// continua reprovando — reportado em `ficou_de_fora`.
///
/// "each player"/"each opponent equal to <algo que varia por jogador>"
/// (Acidic Soil, Typhoon, Treacherous Terrain, Price of Progress, Wing Storm,
/// Heartless Hidetsugu) NÃO é a mesma família, embora pareça: o motor calcula
/// `Value` UMA VEZ e aplica o mesmo número a todos os alvos do lote
/// (`engine/resolve.rs::Effect::DealDamageToPlayer` — `let n =
/// value_of(...)` antes do laço `for p in alvos`), então um valor que muda
/// por jogador ("the number of lands THEY control") sairia errado para todos
/// menos um. É lacuna do MOTOR, não do compilador — nenhuma reescrita de
/// texto aqui resolve, e por isso essas continuam `Unsupported` de propósito.
fn damage_to_target_player_referencing_itself(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("~ deals damage to target player equal to ") else {
        return Ok(None);
    };
    if rest != "the number of cards in that player's hand" {
        return Ok(None);
    }
    let player = t.player(PlayerRef::Each, "target player")?;
    Ok(Some(Effect::DealDamageToPlayer { amount: Value::CardsInHandOf(player.clone()), player }))
}

/// Teto de posições para "divided as you choose among N targets".
///
/// Espelha `effect_object::MAX_COUNTED_SLOTS`: o motor combina os alvos legais
/// de cada posição (`cast::target_combinations`), e sem teto um número lido
/// errado viraria combinatória gigante em silêncio. O maior valor real do
/// catálogo dentro deste teto é "up to five" (Iron Fist, Hero for Hire);
/// "up to eight" (Blaster Hulk) fica de fora por causa dele — sem perda, pois
/// essa carta já reprova antes por um custo dinâmico que este arquivo não
/// compila. (28/08/2026)
const MAX_DIVIDE_TARGETS: i32 = 6;

/// "~ deals N damage divided as you choose among <contagem> <alvo>." — CR
/// 601.2c9 deixa a CONTAGEM de alvos aberta ao lançamento quando o oráculo a
/// escreve por extenso ("one or two", "one, two, or three", "up to N"), e
/// `Effect::DivideDamage` já reparte o total só entre as posições de fato
/// escolhidas (CR 608.2, `resolve::divide_damage`). Uma faixa contada cabe
/// direto num único `TargetSpec` — a mesma peça que `effect_object` já usa
/// para "each of one or two targets" —, então a família toda vira `Ok(Some)`
/// sem precisar de vocabulário novo no IR.
///
/// Electrolyze, Arc Mage ("one or two targets"), Aerial Volley, Ignite
/// Disorder, Fire at Will, Deft Dismissal ("one, two, or three target ...")
/// são o texto real por trás desta forma (28/08/2026).
///
/// "any number of ..." fica de fora de propósito: não tem teto impresso
/// nenhum, e inventar um trocaria a mágica por outra mais fraca (teto baixo)
/// ou mais forte (teto alto) que a de verdade. Como a frase já foi reconhecida
/// até aqui — só a contagem escapou do vocabulário —, o retorno é `Err`, não
/// `Ok(None)`: sem isso o motivo relatado voltaria a ser a frase inteira,
/// escondendo que o texto ENTENDIDO é exatamente "divided as you choose
/// among", só a extensão de "any number" que falta no IR.
fn divide_damage(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    // "it deals" entra pelo mesmo motivo de `damage_source_prefix`: a fonte
    // não aparece em `Effect::DivideDamage` (só total e posições), então
    // resolver "it" aqui serve só para provar antecedente — Inferno Titan,
    // Gang of Devils, Mogg Mob (texto real, 28/08/2026: "whenever ~ enters or
    // attacks, it deals 3 damage divided as you choose among ...").
    let Some(rest) = damage_source_prefix(s, t) else {
        return Ok(None);
    };
    const MARKER: &str = " damage divided as you choose among ";
    let Some((amount_text, tail)) = rest.split_once(MARKER) else {
        return Ok(None);
    };
    let amount = parse_amount(amount_text)?;
    let tail = tail.trim();
    let Some((min, max, victim)) = split_divide_range(tail) else {
        return Err(Unsupported::text(
            format!("dano dividido entre '{}'", trim_for_reason(tail)),
            s,
        ));
    };
    let mark = t.specs.len();
    let refs = match divide_victims(victim, min, max, t) {
        Ok(refs) => refs,
        Err(what) => {
            t.specs.truncate(mark);
            return Err(what);
        }
    };
    let targets = target_indices(refs)?;
    Ok(Some(Effect::DivideDamage { total: amount, targets }))
}

/// Separa a faixa de contagem escrita por extenso do sintagma de alvo que vem
/// depois dela. `None` cobre "any number of ..." e qualquer sintaxe que não
/// seja uma das três formas fixas que o oráculo usa.
///
/// O corte usa o literal `" target"` porque ele sobra igual nas duas saídas:
/// em "... two targets" o resto é `"s"` (plural sem substantivo, CR 115.1); em
/// "... two target creatures" o resto é `" creatures"` (o sintagma de
/// permanente, para [`parse_filter_phrase`] ler). As duas formas dividem o
/// mesmo separador porque `"targets"` É `"target"` mais o `s` do plural.
fn split_divide_range(tail: &str) -> Option<(u8, u8, &str)> {
    let (count_phrase, after_target) = tail.split_once(" target")?;
    let (min, max) = if let Some(word) = count_phrase.strip_prefix("up to ") {
        (0, parse_word_number(word)?)
    } else {
        // "one or two" -> [1, 2]; "one, two, or three" -> [1, 2, 3]. O
        // primeiro e o último número da lista são o mínimo e o máximo — o meio
        // só confirma que a sequência é contígua, e o oráculo nunca pula um
        // número no meio de uma faixa escrita por extenso.
        let nums: Vec<i32> = count_phrase
            .split(',')
            .flat_map(|part| part.split(" or "))
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(parse_word_number)
            .collect::<Option<Vec<i32>>>()?;
        if nums.len() < 2 {
            return None;
        }
        (*nums.first()?, *nums.last()?)
    };
    if min < 0 || !(1..=MAX_DIVIDE_TARGETS).contains(&max) || min >= max {
        return None;
    }
    Some((u8::try_from(min).ok()?, u8::try_from(max).ok()?, after_target))
}

/// As posições de alvo da divisão, já no coletor.
///
/// Bare `"targets"` (sobra `"s"` de [`split_divide_range`]) é qualquer alvo
/// legal, o mesmo cardápio de `Targets::any_target`. Com substantivo depois
/// ("target creatures ...") o sintagma vai para [`parse_filter_phrase`], que
/// já entende "and/or" e qualificador — é o mesmo caminho de
/// `effect_object::counted_battlefield`, só que sem duplicar a função porque
/// ela é privada ao arquivo dela.
fn divide_victims(after_target: &str, min: u8, max: u8, t: &mut Targets) -> Parsed<Vec<ObjRef>> {
    if after_target.trim() == "s" {
        return t.any_targets_count(min, max, "targets");
    }
    let core = after_target.trim();
    let parsed = parse_filter_phrase(core)?;
    let mut selector = Selector::battlefield(parsed.filter);
    selector.owner_scope = parsed.owner;
    // Uma posição escolhe um objeto — mesma marca de
    // `effect_object::counted_battlefield`, ver o comentário de lá.
    selector.max = Some(1);
    t.objects_count(min, max, selector, core)
}

/// `ObjRef::Target` -> índice cru, para `Effect::DivideDamage::targets`.
///
/// `objects_count`/`any_targets_count` só devolvem `Target`, mas o tipo de
/// retorno delas é `ObjRef` genérico — outra variante ali seria bug de quem
/// escreveu a função coletora, não texto mal lido, e por isso vira `Err` em
/// vez de `unwrap`.
fn target_indices(refs: Vec<ObjRef>) -> Parsed<Vec<u8>> {
    refs.into_iter()
        .map(|r| match r {
            ObjRef::Target(i) => Ok(i),
            _ => Err(Unsupported::new("dano dividido: alvo sem posição de pilha")),
        })
        .collect()
}

/// A vítima de dano pode ser "any target", jogador ou permanente — e pode ser
/// mais de uma, ligada por " and ".
///
/// A vítima simples continua tendo a primeira e a última palavra: só quando ela
/// reprova é que [`compound_victim`] tenta ler a cadeia. Na ordem inversa,
/// sintagma que tem " and " por dentro sem ser conjunção de vítimas sairia
/// partido ao meio, e nenhum tipo pegaria isso.
///
/// Reprovando as duas, o erro reportado é o da **vítima simples**: é ele que o
/// relatório de cobertura agrega, e trocá-lo por um motivo novo mexeria no
/// relatório inteiro sem destravar carta nenhuma.
fn deal_to(amount: Value, victim: &str, t: &mut Targets) -> Parsed<Effect> {
    let victim = victim.trim();
    if victim == "any target" {
        let target = t.any_target(victim)?;
        return Ok(Effect::DealDamage { amount, target });
    }
    if let Some(player) = parse_player_phrase(victim, t)? {
        return Ok(Effect::DealDamageToPlayer { amount, player });
    }
    // "each of up to two target creatures": o "each of" só distribui — cada
    // alvo recebe a quantidade INTEIRA, que é o que um ramo por posição faz.
    // Posição não escolhida guarda `TargetChoice::EMPTY`, e `damage::to_object`
    // devolve `false` para objeto que não está no campo: o ramo extra não causa
    // dano, não marca vínculo com a vida e não entra no log.
    let counted = victim.strip_prefix("each of ").unwrap_or(victim);
    if let Some(refs) = effect_object::counted_battlefield(counted, t)? {
        return Ok(effect_object::one_per_position(refs, |target| Effect::DealDamage {
            amount: amount.clone(),
            target,
        }));
    }
    // "each of two targets", "each of up to three targets": "target" sem
    // substantivo depois é QUALQUER alvo legal (CR 115.1) — o mesmo cardápio
    // de "any target", só que contado. `counted_battlefield` não casa porque
    // não há sintagma de permanente para `parse_filter_phrase` ler.
    if let Some(refs) = effect_object::counted_any_target(counted, t)? {
        return Ok(effect_object::one_per_position(refs, |target| Effect::DealDamage {
            amount: amount.clone(),
            target,
        }));
    }
    let mark = t.specs.len();
    match parse_object_phrase(victim, t) {
        Ok(target) => Ok(Effect::DealDamage { amount, target }),
        Err(simple) => {
            // Alvo empurrado por sintagma que reprovou depois deslocaria o
            // índice de todos os outros — o mesmo cuidado de `then_sequence`.
            t.specs.truncate(mark);
            match compound_victim(&amount, victim, t) {
                Some(effect) => Ok(effect),
                None => {
                    t.specs.truncate(mark);
                    Err(simple)
                }
            }
        }
    }
}

/// Quem recebe uma parcela de dano. Espelha `DamageTarget` do motor, que é a
/// única união de objeto e jogador que existe do outro lado.
enum Victim {
    Object(ObjRef),
    Player(PlayerRef),
}

/// Um sintagma de vítima isolado. `None` quer dizer "não é vítima", e a lista
/// de alvos volta ao que era — sem isso um sintagma meio reconhecido deixaria
/// lixo no coletor e o índice de alvo do resto da carta andaria.
fn classify_victim(phrase: &str, t: &mut Targets) -> Option<Victim> {
    let phrase = phrase.trim();
    let mark = t.specs.len();
    if phrase == "any target" {
        return match t.any_target(phrase) {
            Ok(target) => Some(Victim::Object(target)),
            Err(_) => {
                t.specs.truncate(mark);
                None
            }
        };
    }
    if let Ok(Some(player)) = parse_player_phrase(phrase, t) {
        return Some(Victim::Player(player));
    }
    t.specs.truncate(mark);
    match parse_object_phrase(phrase, t) {
        Ok(target) => Some(Victim::Object(target)),
        Err(_) => {
            t.specs.truncate(mark);
            None
        }
    }
}

/// Cadeia ligada por " and " depois de "deals N damage to".
///
/// Três formas do oráculo caem aqui, e a diferença entre elas é só onde a
/// cadeia deixa de falar de vítima:
///
///   - **duas coleções** — "each creature and each player" (família
///     Pyroclasm/Earthquake), "each creature and each planeswalker"
///     (Star of Extinction);
///   - **vítima e oração** — "target creature and you gain 2 life" (família
///     Douse in Gloom): a segunda metade é frase de efeito inteira, com sujeito
///     próprio;
///   - **duas parcelas** — "target creature and 2 damage to target player or
///     planeswalker" (Lunge), onde a segunda metade repete o complemento e
///     elide o verbo.
///
/// Assim que uma parte deixa de ser vítima, as seguintes também não são lidas
/// como vítima. Voltar ao modo vítima depois de uma oração faria "…and you gain
/// 2 life and each player" compilar como se o dano também fosse ao jogador — o
/// oráculo não escreve isso, e aceitar a volta só abre caminho para ler uma
/// frase pela metade.
fn compound_victim(amount: &Value, victim: &str, t: &mut Targets) -> Option<Effect> {
    let parts: Vec<&str> = victim.split(" and ").map(str::trim).collect();
    if parts.len() < 2 {
        return None;
    }
    let mark = t.specs.len();
    let mut victims = vec![classify_victim(parts[0], t)?];
    let mut tail: Vec<Effect> = Vec::new();
    for part in &parts[1..] {
        if tail.is_empty() {
            if let Some(next) = classify_victim(part, t) {
                victims.push(next);
                continue;
            }
        }
        // "2 damage to target player": sem o verbo de volta a oração não é
        // frase nenhuma, e o reconhecedor de dano nunca a veria.
        let clause = if part.contains(" damage to ") || part.starts_with("damage equal to ") {
            format!("~ deals {part}")
        } else {
            (*part).to_string()
        };
        match parse_sentence(&clause, t) {
            Ok(effect) => tail.push(effect),
            Err(_) => {
                t.specs.truncate(mark);
                return None;
            }
        }
    }
    let mut steps = damage_steps(amount, victims);
    steps.append(&mut tail);
    match steps.len() {
        0 => None,
        1 => steps.pop(),
        _ => Some(Effect::Sequence(steps)),
    }
}

/// Transforma a lista de vítimas nos efeitos de dano que o IR expressa.
///
/// **Duas coleções de objetos do mesmo escopo viram um efeito só**, com os
/// filtros num `Filter::Or`. Isso não é economia de nó: `resolve` monta um lote
/// por `Effect::DealDamage` e `damage::deal` aplica o lote inteiro de uma vez,
/// então a coleção única é a única forma de o dano de "each creature and each
/// planeswalker" ser simultâneo (CR 120.10) — inclusive para o vínculo com a
/// vida, que CR 702.15b manda somar por lote.
///
/// **Objeto e jogador não têm variante de IR que caiba nos dois.** O funil de
/// dano do motor aceita o lote misto — `damage::DamageTarget` é união de objeto
/// e jogador —, mas nenhum `Effect` produz um: o par
/// `DealDamage`/`DealDamageToPlayer` é o mais perto que dá, e são dois lotes. Em
/// "each creature and each player" o que sobra de diferença é o vínculo com a
/// vida virar dois ganhos em vez de um; criatura morrer entre os dois lotes não
/// acontece, porque ação baseada em estado não roda dentro de uma resolução
/// (CR 704.3). Fechar isso pede `Effect::DealDamageToEach`, que é pedido de IR
/// e não cabe neste arquivo. (21/08/2026)
fn damage_steps(amount: &Value, victims: Vec<Victim>) -> Vec<Effect> {
    let mut objects: Vec<ObjRef> = Vec::new();
    let mut players: Vec<PlayerRef> = Vec::new();
    for victim in victims {
        match victim {
            Victim::Object(target) => objects.push(target),
            Victim::Player(player) => players.push(player),
        }
    }
    let mut steps = Vec::new();
    for target in merge_collections(objects) {
        steps.push(Effect::DealDamage { amount: amount.clone(), target });
    }
    for player in players {
        steps.push(Effect::DealDamageToPlayer { amount: amount.clone(), player });
    }
    steps
}

/// Junta as coleções `All` que o motor consegue varrer numa passada só. Zona e
/// escopo de dono precisam bater: "each creature and each artifact you control"
/// fala de dois conjuntos, não de um.
///
/// `max` presente marca sintagma de alvo contado, que nunca é coleção aberta —
/// juntar os dois apagaria o limite.
fn merge_collections(objects: Vec<ObjRef>) -> Vec<ObjRef> {
    let mut out: Vec<ObjRef> = Vec::new();
    for obj in objects {
        let ObjRef::All(selector) = &obj else {
            out.push(obj);
            continue;
        };
        let host = out.iter_mut().find_map(|prev| match prev {
            ObjRef::All(acc)
                if acc.zone == selector.zone
                    && acc.owner_scope == selector.owner_scope
                    && acc.max.is_none()
                    && selector.max.is_none() =>
            {
                Some(acc)
            }
            _ => None,
        });
        match host {
            Some(acc) => acc.filter = or_filter(acc.filter.clone(), selector.filter.clone()),
            None => out.push(obj),
        }
    }
    out
}

/// `Or` de dois filtros sem aninhar `Or` dentro de `Or`: três coleções na mesma
/// frase dão uma lista de três, não uma árvore de dois níveis.
fn or_filter(acc: Filter, next: Filter) -> Filter {
    match acc {
        Filter::Or(mut list) => {
            list.push(next);
            Filter::Or(list)
        }
        other => Filter::Or(vec![other, next]),
    }
}

fn split_value_then_victim<'a>(tail: &'a str, t: &Targets) -> Option<(Value, &'a str)> {
    let mut from = 0;
    while let Some(offset) = tail.get(from..)?.find(" to ") {
        let at = from + offset;
        if let Some(value) = parse_damage_value(tail.get(..at)?, t) {
            return Some((value, tail.get(at + " to ".len()..)?));
        }
        from = at + 1;
    }
    None
}

/// Quantidade de dano descrita por frase, não por número: "its power",
/// "the number of lands you control".
fn parse_damage_value(phrase: &str, t: &Targets) -> Option<Value> {
    let p = phrase.trim();
    match p {
        "its power" | "~'s power" => return Some(Value::PowerOf(ObjRef::SelfObject)),
        "its toughness" | "~'s toughness" => return Some(Value::ToughnessOf(ObjRef::SelfObject)),
        "the number of cards in your hand" => {
            return Some(Value::CardsInHandOf(PlayerRef::You))
        }
        "x" => return Some(Value::X),
        _ => {}
    }
    // "that card's power"/"that card's mana value": anáfora de um alvo já
    // coletado por uma frase ANTERIOR desta mesma habilidade (CR 601.2c) —
    // "Return target creature card from your graveyard to your hand. ~ deals
    // damage equal to that card's power to target creature." (Lie in Wait,
    // Pyretic Rebirth, Volcanic Vision, texto real, 28/08/2026).
    //
    // Só "that card" entra, e só quando a descrição do último alvo de objeto
    // contém a palavra "card" — as duas travas que existem hoje para esta
    // família (nenhuma outra carta do catálogo pede mais). Generalizar para
    // "that creature"/"that permanent" sem uma carta real para testar seria o
    // mesmo erro de aceitar frase pela metade: o vocabulário cresce quando o
    // texto pede, não antes.
    //
    // `t.last_object()` (não `resolve_anaphora` de `selector.rs`, que é
    // privada ao arquivo dela) só devolve `TargetKind::Object`/`ObjectOrPlayer`
    // — nunca `SpellOnStack` —, então "that spell" nunca cai aqui por engano
    // (Essence Backlash, que fala do feitiço contra-mágicado, continua
    // reprovando pelo motivo de sempre).
    if let Some(("that card", role)) = split_genitive(p) {
        let (index, description) = t.last_object()?;
        if !description.contains("card") {
            return None;
        }
        let target = ObjRef::Target(index);
        return match role {
            "power" => Some(Value::PowerOf(target)),
            "toughness" => Some(Value::ToughnessOf(target)),
            "mana value" => Some(Value::ManaValueOf(target)),
            _ => None,
        };
    }
    // Todo o resto do vocabulário de quantidade — contagem em campo, mão,
    // cemitério, biblioteca ou exílio; marcador sobre um objeto; soma de duas
    // parcelas; "twice"/"N times"; característica de OUTRO objeto via
    // antecedente de gatilho — já existe em `amount::parse_amount`, chamado
    // de seis arquivos diferentes. Antes desta linha esta função reescrevia
    // sozinha só a fatia "the number of <filtro de campo>" do mesmo léxico, e
    // toda quantidade de dano fora dessa forma reprovava mesmo quando o motor
    // já sabia lê-la — era o motivo de mais de 70 cartas na amostra de
    // "~ deals damage equal to the ..." (Time Bomb: "equal to the number of
    // time counters on it"; Unerring Sling, Corpse Lunge, Fling: quantidade
    // de custo adicional, que continuam reprovando porque o IR não tem
    // referência ao objeto sacrificado/exilado como custo — ver
    // `ficou_de_fora`). `.ok()` descarta o motivo específico de erro: quem
    // chama já trata `None` como "não é esta frase" e deixa outro
    // reconhecedor tentar, o mesmo contrato que esta função sempre teve.
    // (29/08/2026)
    parse_amount(p).ok()
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

/// Estes testes moram aqui, e não em `super::tests`, porque a rodada que os
/// escreveu tinha quatro sessões editando o compilador ao mesmo tempo em
/// arquivos disjuntos: duas delas anexando no fim do mesmo `tests.rs` de 80 KB
/// é conflito garantido para quem integra. A porta continua sendo a da frente —
/// `compile_card`, nunca um reconhecedor por dentro —, que é a regra que faz a
/// tabela de `super::registry` poder ser reordenada sem reescrever teste.
/// (21/08/2026)
#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, Filter, ObjRef, PlayerRef, Selector, Value};
    use mtg_core::types::CardType;

    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{1}{R}".to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Star of Extinction: duas coleções de objetos são **uma** varredura, para
    /// o motor montar um lote de dano só (CR 120.10).
    #[test]
    fn each_creature_and_each_planeswalker_is_one_batch() {
        let out = super::super::compile_card(
            &spell("Storm's Wrath", "Storm's Wrath deals 4 damage to each creature and each planeswalker."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let mut expected = Selector::battlefield(Filter::Or(vec![
            Filter::HasType(CardType::Creature),
            Filter::HasType(CardType::Planeswalker),
        ]));
        expected.owner_scope = None;
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::DealDamage { amount: Value::Const(4), target: ObjRef::All(expected) })
        );
    }

    /// Família Pyroclasm. Objeto e jogador não cabem no mesmo efeito de IR, e a
    /// sequência é a aproximação assumida — ver a nota de `damage_steps`.
    #[test]
    fn each_creature_and_each_player_is_a_sequence() {
        let out = super::super::compile_card(
            &spell("Rain of Embers", "Rain of Embers deals 1 damage to each creature and each player."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::DealDamage {
                    amount: Value::Const(1),
                    target: ObjRef::All(Selector::creatures()),
                },
                Effect::DealDamageToPlayer { amount: Value::Const(1), player: PlayerRef::Each },
            ]))
        );
    }

    /// Família Douse in Gloom: a segunda metade é frase inteira, com sujeito
    /// próprio, e não outra vítima.
    #[test]
    fn damage_then_life_gain_compiles_both_halves() {
        let out = super::super::compile_card(
            &spell("Douse in Gloom", "Douse in Gloom deals 2 damage to target creature and you gain 2 life."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(0) },
                Effect::GainLife { amount: Value::Const(2), player: PlayerRef::You },
            ]))
        );
        assert_eq!(out.def.spell_targets.len(), 1, "só a criatura é alvo");
    }

    /// Lunge: a segunda parcela elide o verbo e tem alvo **próprio**. O índice
    /// do segundo alvo é o que quebra se o coletor não for limpo direito.
    #[test]
    fn second_damage_clause_gets_its_own_target() {
        let out = super::super::compile_card(
            &spell(
                "Lunge",
                "Lunge deals 2 damage to target creature and 2 damage to target player or planeswalker.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(0) },
                Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(1) },
            ]))
        );
        assert_eq!(out.def.spell_targets.len(), 2);
    }

    /// Rabid Gnaw, texto real (29/08/2026): a segunda frase da mágica abre com
    /// "then", que só ordena — a fonte do dano é anáfora ("it") da mesma
    /// criatura bonificada na primeira frase, mas a vítima é um alvo PRÓPRIO,
    /// novo. Prova que `damage` reconhece a família "it deals damage equal to
    /// its power to" mesmo quando "then" abre o período.
    #[test]
    fn then_prefixed_damage_sentence_compiles() {
        let out = super::super::compile_card(
            &spell(
                "Rabid Gnaw",
                "Target creature you control gets +1/+0 until end of turn. Then it deals damage equal to its power to target creature you don't control.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert!(
            matches!(
                &steps[1],
                Effect::DealDamage {
                    amount: Value::PowerOf(ObjRef::Target(0)),
                    target: ObjRef::Target(1)
                }
            ),
            "{:?}",
            steps[1]
        );
        assert_eq!(out.def.spell_targets.len(), 2, "fonte e vítima são alvos distintos");
    }

    /// A cadeia de vítimas não pode virar desculpa para aceitar meia frase:
    /// "each creature and each player who controls a white creature" tem a
    /// segunda metade fora do vocabulário, e a carta continua reprovando com o
    /// motivo de sempre.
    #[test]
    fn unknown_half_still_rejects_the_card() {
        let out = super::super::compile_card(
            &spell(
                "Disorder",
                "Disorder deals 2 damage to each white creature and each player who controls a white creature.",
            ),
            0,
        );
        assert!(!out.playable, "meia frase não pode compilar: {:?}", out.def.spell_effect);
    }

    /// Furious Reprisal: "target" SEM substantivo depois de "each of" é
    /// QUALQUER alvo legal (CR 115.1), contado — não um sintagma de
    /// permanente. `counted_battlefield` não casa (não há núcleo para
    /// `parse_filter_phrase` ler); `counted_any_target` é quem produz.
    /// (24/08/2026)
    #[test]
    fn each_of_n_bare_targets_is_any_target_counted() {
        let out = super::super::compile_card(
            &spell("Furious Reprisal", "Furious Reprisal deals 2 damage to each of two targets."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].min, 2);
        assert_eq!(out.def.spell_targets[0].max, 2);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(0) },
                Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(1) },
            ]))
        );
    }

    /// Storm of Steel: "one or two targets" é a faixa `1..=2` sem substantivo
    /// — mesma leitura de "one or two target creatures", só que para "target"
    /// bare.
    #[test]
    fn each_of_one_or_two_bare_targets_reads_the_range() {
        let out = super::super::compile_card(
            &spell("Storm of Steel", "Storm of Steel deals 2 damage to each of one or two targets."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].min, 1);
        assert_eq!(out.def.spell_targets[0].max, 2);
    }

    /// Meteor Blast: "each of X targets" continua reprovando de propósito —
    /// `TargetSpec::max` é número fixo gravado no catálogo, e um X que só
    /// existe no lançamento não cabe nele (mesma exclusão de `split_counted`
    /// para "X target creatures"). Prova que o fallback novo não afrouxou essa
    /// fronteira.
    #[test]
    fn each_of_x_bare_targets_still_rejects() {
        let out = super::super::compile_card(
            &spell("Meteor Blast", "Meteor Blast deals 4 damage to each of X targets."),
            0,
        );
        assert!(!out.playable, "X não é contagem fixa: {:?}", out.def.spell_effect);
    }
}

/// Módulo separado do `tests` acima pelo mesmo motivo que aquele foi separado
/// de `super::tests`: nesta rodada há cinco sessões editando o compilador ao
/// mesmo tempo, e duas anexando no fim do mesmo módulo é conflito garantido
/// para quem integra. Juntar os dois é trabalho de uma linha para quem integrar
/// depois. (21/08/2026)
#[cfg(test)]
mod tests_unless_pays {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::card::Ability;
    use mtg_core::ir::{Cost, Effect, Filter, PlayerRef, Value};
    use mtg_core::mana::{Color, ManaSymbol};
    use mtg_core::types::CardType;

    use crate::compile::{compile_card, Compiled};
    use crate::scryfall::ScryfallCard;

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

    fn creature(name: &str, text: &str) -> ScryfallCard {
        let mut c = card(name, "Creature — Human Soldier", "{1}{W}", text);
        c.power = Some("2".to_string());
        c.toughness = Some("2".to_string());
        c
    }

    /// O efeito da unica habilidade disparada da carta.
    fn triggered_effect(out: &Compiled) -> &Effect {
        match out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))) {
            Some(Ability::Triggered(t)) => &t.effect,
            _ => panic!("carta sem habilidade disparada: {:?}", out.def.abilities),
        }
    }

    /// A forma dominante da familia (Spindrift Drake, Haazda Shield Mate):
    /// o castigo e sacrificar a si mesmo, o preco e mana fixo.
    #[test]
    fn sacrificio_de_si_a_menos_que_pague_mana() {
        let out = compile_card(
            &creature(
                "Spindrift Drake",
                "At the beginning of your upkeep, sacrifice this creature unless you pay {U}.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            triggered_effect(&out),
            &Effect::UnlessPays {
                who: PlayerRef::You,
                cost: Cost::Mana(vec![ManaSymbol::Colored(Color::Blue)]),
                otherwise: Box::new(Effect::Sacrifice {
                    player: PlayerRef::You,
                    count: Value::Const(1),
                    filter: Filter::IsSelf,
                }),
            }
        );
    }

    /// O preco tambem pode ser descarte (The Great Juggernaut) ou vida
    /// (Season of the Witch): as duas parcelas o motor cobra na resolucao.
    #[test]
    fn preco_de_descarte_e_de_vida() {
        let out = compile_card(
            &creature(
                "Juggernaut de Teste",
                "At the beginning of your upkeep, sacrifice this creature unless you discard a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(matches!(
            triggered_effect(&out),
            Effect::UnlessPays { cost: Cost::Discard(1, Filter::Any), .. }
        ));

        let out = compile_card(
            &creature(
                "Bruxa de Teste",
                "At the beginning of your upkeep, sacrifice this creature unless you pay 2 life.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(matches!(
            triggered_effect(&out),
            Effect::UnlessPays { cost: Cost::PayLife(Value::Const(2)), .. }
        ));
    }

    /// "Draw three cards. Then discard two cards unless you discard an artifact
    /// card." — o "then" que abre o periodo so ordena, e as frases do bloco ja
    /// entram em `Sequence` na ordem escrita.
    #[test]
    fn then_inicial_nao_impede_a_excecao() {
        let out = compile_card(
            &card(
                "Thirst for Knowledge",
                "Instant",
                "{2}{U}",
                "Draw three cards. Then discard two cards unless you discard an artifact card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(list)) = out.def.spell_effect.as_ref() else {
            panic!("esperava sequencia: {:?}", out.def.spell_effect);
        };
        assert!(
            matches!(
                &list[1],
                Effect::UnlessPays {
                    who: PlayerRef::You,
                    cost: Cost::Discard(1, Filter::HasType(CardType::Artifact)),
                    otherwise,
                } if matches!(**otherwise, Effect::Discard { count: Value::Const(2), .. })
            ),
            "{:?}",
            list[1]
        );
    }

    /// TRAVA A RECUSA. Numa habilidade disparada ninguem anunciou X e o
    /// interpretador chega com `x = 0`: aceitar {X} imprimiria uma carta que da
    /// o efeito de graca toda partida — jogavel e errada, que e pior do que nao
    /// jogavel.
    #[test]
    fn preco_com_x_nao_entra_no_catalogo() {
        for texto in [
            "At the beginning of your upkeep, sacrifice this creature unless you pay {X}.",
            "At the beginning of your upkeep, sacrifice this creature unless you pay {1}{X}.",
        ] {
            let out = compile_card(&creature("Trava X", texto), 0);
            assert!(!out.playable, "{texto} nao podia entrar jogavel");
        }
    }

    /// TRAVA A RECUSA. Preco por contagem perde o multiplicador que o IR de
    /// custo nao carrega: "pay {2} for each" viraria "pay {2}".
    #[test]
    fn preco_por_contagem_nao_entra_no_catalogo() {
        for texto in [
            "At the beginning of your upkeep, sacrifice this creature unless you pay {1} for each card in your hand.",
            "At the beginning of your upkeep, sacrifice this creature unless you pay 1 life for each creature you control.",
        ] {
            let out = compile_card(&creature("Trava contagem", texto), 0);
            assert!(!out.playable, "{texto} nao podia entrar jogavel");
        }
    }

    /// TRAVA A RECUSA. `Effect::UnlessPays` roda `otherwise` uma vez por
    /// jogador que nao pagou, e `otherwise` nao sabe quem pagou: com pagador
    /// plural, um oponente que nao pagasse faria TODOS sacrificarem.
    #[test]
    fn pagador_de_varios_jogadores_nao_entra_no_catalogo() {
        let out = compile_card(
            &creature(
                "Rishadan de Teste",
                "When this creature enters, each opponent sacrifices a permanent unless they pay {1}.",
            ),
            0,
        );
        assert!(!out.playable, "pagador plural nao podia entrar jogavel");
    }

    /// NAO REGRIDA A CONTRAMAGICA. "unless its controller pays" continua sendo
    /// dela, que a compila no campo `unless_pays` de `Effect::CounterSpell`;
    /// roubar a frase aqui trocaria carta que anula por IR que nao anula nada.
    #[test]
    fn contramagica_continua_com_o_reconhecedor_dela() {
        let out = compile_card(
            &card(
                "Mana Leak",
                "Instant",
                "{1}{U}",
                "Counter target spell unless its controller pays {3}.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(matches!(
            out.def.spell_effect,
            Some(Effect::CounterSpell { unless_pays: Some(Cost::Mana(_)), .. })
        ));
    }
}

/// Família "that many"/"that much" (`Value::ChosenNumber`, CR 608.2h). Módulo
/// próprio pelo mesmo motivo dos de cima: sessão paralela editando a mesma
/// família em `amount.rs` ao mesmo tempo, sem colidir aqui.
///
/// O motor (leitor em `query.rs`, escritor em `resolve.rs::note_produced`) já
/// tinha cobertura própria antes desta rodada —
/// `crates/mtg-core/tests/interactions_multiplicador_dano.rs::chosen_number_guarda_o_que_o_descarte_realizou`
/// prova o lado do motor com IR montado à mão. O que faltava, e o que estes
/// testes provam, é o COMPILADOR emitir esse IR a partir do texto de oráculo —
/// e recusar a forma que o motor não pode representar com fidelidade (mais de
/// um jogador produzindo o número na mesma resolução).
#[cfg(test)]
mod tests_that_many {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::card::Ability;
    use mtg_core::ir::{Effect, ObjRef, PlayerRef, Value};
    use mtg_core::types::CounterKind;

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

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

    /// Tolarian Winds, texto de oráculo real (conferido em `data/catalog.db`,
    /// 24/08/2026): "descarte, então compre aquela quantidade" no ponto mais
    /// simples da família — uma frase só, um `, then` só.
    ///
    /// VERMELHO antes desta rodada: `parse_amount` não tinha forma nenhuma
    /// para "that many", e "discard all the cards in your hand" (por extenso,
    /// não a forma curta "discard your hand") também não tinha entrada em
    /// `parse_card_count` — as duas faltavam para este teste ficar verde.
    #[test]
    fn descarte_a_mao_entao_compre_aquela_quantidade() {
        let out = compile_card(
            &card(
                "Probe Tolarian Winds",
                "Sorcery",
                "{2}{U}",
                "Discard all the cards in your hand, then draw that many cards.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Discard {
                    count: Value::CardsInHandOf(PlayerRef::You),
                    player: PlayerRef::You,
                    filter: mtg_core::ir::Filter::Any,
                    random: false,
                },
                Effect::DrawCards { count: Value::ChosenNumber, player: PlayerRef::You },
            ]))
        );
    }

    /// Foul-Tongue Shriek, texto real: duas FRASES (ponto, não `, then`) da
    /// mesma mágica — o sinal de "há passo anterior produtor" tem de atravessar
    /// `parse_effect_block`, não só `then_sequence`.
    #[test]
    fn duas_frases_da_mesma_magica_tambem_contam() {
        let out = compile_card(
            &card(
                "Probe Foul-Tongue Shriek",
                "Sorcery",
                "{3}{B}",
                "Target opponent loses 1 life for each attacking creature you control. You gain that much life.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert!(
            matches!(steps.as_slice(), [Effect::LoseLife { .. }, Effect::GainLife { amount: Value::ChosenNumber, .. }]),
            "segunda frase tinha de ler ChosenNumber da primeira: {steps:?}"
        );
    }

    /// Ageless Entity, texto real: "that many" aqui é o tanto de vida GANHA no
    /// EVENTO que disparou o gatilho — não um passo anterior desta resolução
    /// (a habilidade só tem ESTE passo, então `ChosenNumber` nunca ligava).
    ///
    /// Antes da rodada que ligou `Value::TriggerAmount` a
    /// `TriggerContext::amount` (29/08/2026), esta carta reprovava — e a
    /// recusa era o resultado CERTO até então: sem uma variante que lesse a
    /// magnitude do evento, deixar compilar teria significado "ganha 0
    /// marcadores" em silêncio, que é pior que não jogar a carta. Agora que a
    /// costura texto → IR → execução existe (`TriggerCondition::LifeGained`
    /// carrega a magnitude, `trigger::trigger_carries_magnitude` liga o sinal,
    /// `that_quantity` em `amount.rs` emite `Value::TriggerAmount`), a carta
    /// tem de compilar E o número tem de vir do evento, não de `ChosenNumber`
    /// nem do poder/resistência de `~`.
    #[test]
    fn gatilho_de_vida_ganha_le_a_magnitude_do_evento() {
        let out = compile_card(
            &card(
                "Probe Ageless Entity",
                "Creature — Test",
                "{2}{W}{W}",
                "Whenever you gain life, put that many +1/+1 counters on this creature.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let efeito = match out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))) {
            Some(Ability::Triggered(t)) => &t.effect,
            _ => panic!("carta sem habilidade disparada: {:?}", out.def.abilities),
        };
        assert_eq!(
            *efeito,
            Effect::AddCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::PlusOnePlusOne,
                count: Value::TriggerAmount,
            },
            "o marcador colocado tem de vir da magnitude do evento de vida ganha"
        );
    }

    /// RECUSA — a MESMA forma de Ageless Entity, mas dita como mágica solta,
    /// sem gatilho nenhum ao redor: sem evento, não há magnitude nenhuma para
    /// `Value::TriggerAmount` ler, e o compilador não pode inventar uma. Este
    /// teste tranca que `trigger_carries_magnitude`/`allow_trigger_amount`
    /// (`trigger.rs`) só ligam o sinal DENTRO de corpo de gatilho — nunca para
    /// o vocabulário geral de `parse_amount`.
    #[test]
    fn that_many_fora_de_gatilho_continua_recusado() {
        let out = compile_card(
            &card(
                "Probe That Many Solta",
                "Sorcery",
                "{1}{W}",
                "Put that many +1/+1 counters on target creature.",
            ),
            0,
        );
        assert!(!out.playable, "'that many' sem gatilho nem passo anterior não pode virar jogável");
    }

    /// RECUSA — Awaken the Erstwhile, texto real: "each player" produz um
    /// número POR JOGADOR, e `Value::ChosenNumber` só guarda um. O contrato
    /// documentado em `engine/resolve.rs::note_produced` proíbe isto
    /// explicitamente, e a recusa já vem de graça de `inherits_subject`
    /// (verbo "creates" em terceira pessoa depois de ", then" — sujeito
    /// herdado de "each player", não singular): este teste é o que garante
    /// que nenhuma mudança futura na família reabre essa porta sem querer.
    #[test]
    fn multiplos_jogadores_produzindo_continua_recusado() {
        let out = compile_card(
            &card(
                "Probe Awaken the Erstwhile",
                "Sorcery",
                "{4}{B}",
                "Each player discards all the cards in their hand, then creates that many 2/2 black Zombie creature tokens.",
            ),
            0,
        );
        assert!(!out.playable, "forma de vários jogadores não pode entrar jogável");
    }
}

/// Família "divided as you choose among" (`Effect::DivideDamage`, CR 608.2).
/// Módulo próprio pelo mesmo motivo dos de cima: sessão paralela editando este
/// mesmo arquivo na mesma rodada, sem colidir no fim de um módulo compartilhado.
/// (28/08/2026)
#[cfg(test)]
mod tests_divide_damage {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, Filter, Keyword, TargetKind, Value};
    use mtg_core::types::CardType;

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Electrolyze, texto real: "one or two targets" é `1..=2` sem
    /// substantivo — qualquer alvo legal (CR 115.1), como `Targets::any_target`
    /// contado. A segunda frase ("Draw a card") prova que o efeito continua
    /// compondo em `Sequence` normalmente depois da divisão.
    #[test]
    fn one_or_two_bare_targets_divides_between_them() {
        let out = compile_card(
            &spell(
                "Electrolyze",
                "{1}{U}{R}",
                "Electrolyze deals 2 damage divided as you choose among one or two targets. Draw a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(
            steps[0],
            Effect::DivideDamage { total: Value::Const(2), targets: vec![0, 1] }
        );
        assert_eq!(out.def.spell_targets.len(), 1, "uma faixa contada, um spec só");
        assert_eq!(out.def.spell_targets[0].min, 1);
        assert_eq!(out.def.spell_targets[0].max, 2);
    }

    /// Aerial Volley, texto real: "one, two, or three target creatures with
    /// flying" é a faixa de três por extenso, com substantivo — o dano se
    /// divide só entre criaturas voadoras, não qualquer alvo. Prova que
    /// `divide_victims` manda o sintagma para `parse_filter_phrase` e não para
    /// o caminho de "targets" nu.
    #[test]
    fn one_two_or_three_target_creatures_reads_the_filter() {
        let out = compile_card(
            &spell(
                "Aerial Volley",
                "{G}",
                "Aerial Volley deals 3 damage divided as you choose among one, two, or three target creatures with flying.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::DivideDamage { total: Value::Const(3), targets: vec![0, 1, 2] })
        );
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].min, 1);
        assert_eq!(out.def.spell_targets[0].max, 3);
        match &out.def.spell_targets[0].kind {
            TargetKind::Object(selector) => {
                assert_eq!(
                    selector.filter,
                    Filter::And(vec![Filter::HasType(CardType::Creature), Filter::HasKeyword(Keyword::Flying)])
                );
            }
            other => panic!("esperava alvo de objeto, veio {other:?}"),
        }
    }

    /// "up to N" também é faixa fixa — `0..=N`, lançável sem escolher alvo
    /// nenhum (CR 601.2c). Texto sintético no formato real de Iron Fist, Hero
    /// for Hire ("up to five targets"), isolado da habilidade ativada inteira
    /// para testar só a frase de dano.
    #[test]
    fn up_to_n_bare_targets_is_optional_from_zero() {
        let out = compile_card(
            &spell(
                "Probe Up To Five",
                "{3}{R}",
                "Probe Up To Five deals 5 damage divided as you choose among up to five targets.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::DivideDamage {
                total: Value::Const(5),
                targets: vec![0, 1, 2, 3, 4]
            })
        );
        assert_eq!(out.def.spell_targets[0].min, 0);
        assert_eq!(out.def.spell_targets[0].max, 5);
    }

    /// TRAVA A RECUSA — Conflagrate, texto real: "any number of" não tem teto
    /// impresso, e inventar um trocaria a mágica por outra. A frase já foi
    /// RECONHECIDA (o motivo não pode voltar a ser genérico) — é
    /// `divide_damage` quem recusa, não o despachante de frase desconhecida.
    #[test]
    fn any_number_of_still_rejects_with_its_own_reason() {
        let out = compile_card(
            &spell(
                "Conflagrate",
                "{X}{R}{R}",
                "Conflagrate deals X damage divided as you choose among any number of targets.",
            ),
            0,
        );
        assert!(!out.playable, "'any number of' não tem teto, não podia entrar jogável");
        let reason = out.reason.unwrap_or_default();
        assert!(
            reason.contains("dano dividido"),
            "motivo devia vir de divide_damage, veio '{reason}'"
        );
    }

    /// TRAVA A RECUSA — acima do teto de posições (`MAX_DIVIDE_TARGETS`) a
    /// carta continua recusada pelo mesmo motivo de "any number of": o teto
    /// existe para não virar combinatória gigante em silêncio, e Blaster Hulk
    /// ("up to eight targets") é o caso real que fica de fora dele.
    #[test]
    fn above_the_slot_cap_still_rejects() {
        let out = compile_card(
            &spell(
                "Probe Up To Eight",
                "{6}{R}{R}",
                "Probe Up To Eight deals 8 damage divided as you choose among up to eight targets.",
            ),
            0,
        );
        assert!(!out.playable, "acima do teto não podia entrar jogável");
    }
}

/// Família "that card's power/mana value" (anáfora de alvo já coletado por
/// uma frase anterior, dentro de `parse_damage_value`). Módulo próprio pelo
/// mesmo motivo dos de cima: sessão paralela editando este arquivo na mesma
/// rodada. (28/08/2026)
#[cfg(test)]
mod tests_that_card_damage_value {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, ObjRef, Value};

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Lie in Wait, texto real: "that card" retoma o alvo de cemitério da
    /// frase anterior — o mesmo `Targets` atravessa as duas frases da mágica.
    #[test]
    fn that_card_power_reads_the_earlier_graveyard_target() {
        let out = compile_card(
            &spell(
                "Lie in Wait",
                "{2}{B}",
                "Return target creature card from your graveyard to your hand. Lie in Wait deals damage equal to that card's power to target creature.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(
            steps[1],
            Effect::DealDamage {
                amount: Value::PowerOf(ObjRef::Target(0)),
                target: ObjRef::Target(1)
            }
        );
    }

    /// Volcanic Vision, texto real: "mana value" em vez de "power", e a vítima
    /// é uma coleção (`each creature your opponents control`), não um alvo —
    /// prova que a anáfora de VALOR não depende da vítima ser alvo simples.
    #[test]
    fn that_card_mana_value_reads_the_earlier_graveyard_target() {
        let out = compile_card(
            &spell(
                "Volcanic Vision",
                "{4}{R}{R}",
                "Return target instant or sorcery card from your graveyard to your hand. Volcanic Vision deals damage equal to that card's mana value to each creature your opponents control.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert!(
            matches!(
                &steps[1],
                Effect::DealDamage { amount: Value::ManaValueOf(ObjRef::Target(0)), .. }
            ),
            "{:?}",
            steps[1]
        );
    }

    /// TRAVA A RECUSA. Sem alvo de CARTA antes — "destroy target creature"
    /// não descreve carta nenhuma, só permanente — "that card" não tem de onde
    /// tirar o valor, e a mágica continua reprovando.
    #[test]
    fn that_card_without_a_prior_card_target_still_rejects() {
        let out = compile_card(
            &spell(
                "Probe Sem Carta Antes",
                "{2}{B}",
                "Destroy target creature. Probe Sem Carta Antes deals damage equal to that card's power to any target.",
            ),
            0,
        );
        assert!(!out.playable, "sem alvo de carta antes não podia entrar jogável");
    }

    /// TRAVA A RECUSA. Sem alvo NENHUM antes, `last_object` devolve `None` e a
    /// função tem de recusar, não usar um índice qualquer.
    #[test]
    fn that_card_without_any_prior_target_still_rejects() {
        let out = compile_card(
            &spell(
                "Probe Sem Alvo Antes",
                "{2}{B}",
                "Probe Sem Alvo Antes deals damage equal to that card's power to any target.",
            ),
            0,
        );
        assert!(!out.playable, "sem alvo nenhum antes não podia entrar jogável");
    }
}

/// Família "target creature deals damage to itself equal to its power"
/// (`creature_damages_itself`). Módulo próprio pelo mesmo motivo dos de cima.
/// (28/08/2026)
#[cfg(test)]
mod tests_creature_damages_itself {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, ObjRef, Value};

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{1}{B}".to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Repentance, texto real: fonte e vítima são o mesmo alvo.
    #[test]
    fn target_creature_deals_damage_to_itself() {
        let out = compile_card(
            &spell("Repentance", "Target creature deals damage to itself equal to its power."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::DealDamage {
                amount: Value::PowerOf(ObjRef::Target(0)),
                target: ObjRef::Target(0)
            })
        );
        assert_eq!(out.def.spell_targets.len(), 1, "fonte e vítima compartilham o mesmo alvo");
    }

    /// TRAVA A RECUSA. Cut Propulsion: a segunda frase troca o sujeito para
    /// "it" ("if that creature has flying, it deals twice that much damage to
    /// itself instead"), fora do vocabulário de sujeito — meia carta não pode
    /// compilar.
    #[test]
    fn second_clause_with_it_subject_still_rejects() {
        let out = compile_card(
            &spell(
                "Cut Propulsion",
                "Target creature deals damage to itself equal to its power. If that creature has flying, it deals twice that much damage to itself instead.",
            ),
            0,
        );
        assert!(!out.playable, "segunda frase com sujeito 'it' não podia compilar: {:?}", out.def.spell_effect);
    }
}

/// Família "target player equal to the number of cards in that player's
/// hand" (`damage_to_target_player_referencing_itself`). Módulo próprio pelo
/// mesmo motivo dos de cima. (28/08/2026)
#[cfg(test)]
mod tests_damage_to_target_player_about_itself {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, PlayerRef, Value};

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}{R}".to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Sudden Impact, texto real: o alvo e a anáfora do valor são o mesmo
    /// jogador, ambos na mesma frase.
    #[test]
    fn target_player_equal_to_cards_in_that_players_hand() {
        let out = compile_card(
            &spell(
                "Sudden Impact",
                "Sudden Impact deals damage to target player equal to the number of cards in that player's hand.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::DealDamageToPlayer {
                amount: Value::CardsInHandOf(PlayerRef::Target(0)),
                player: PlayerRef::Target(0),
            })
        );
        assert_eq!(out.def.spell_targets.len(), 1);
    }

    /// TRAVA A RECUSA. Chaotic Backlash, texto real: "twice the number of
    /// white and/or blue permanents they control" pede vocabulário de DONO em
    /// `parse_filter_phrase` (`selector.rs`) que esta rodada não abre — a
    /// carta continua reprovando, não aproxima para "sem dono" (que contaria
    /// permanentes de todo mundo, outra carta).
    #[test]
    fn twice_the_number_they_control_still_rejects() {
        let out = compile_card(
            &spell(
                "Chaotic Backlash",
                "Chaotic Backlash deals damage to target player equal to twice the number of white and/or blue permanents they control.",
            ),
            0,
        );
        assert!(!out.playable, "vocabulário de dono ainda não existe: {:?}", out.def.spell_effect);
    }

    /// TRAVA A RECUSA. Typhoon, texto real: "each opponent" some várias
    /// vítimas, e o motor só calcula o valor UMA VEZ para o lote inteiro
    /// (`resolve.rs::DealDamageToPlayer`) — "the number of Islands THAT
    /// PLAYER controls" varia por oponente, e aplicar o número de um só a
    /// todos seria dano errado para quem não é esse oponente. Isto é lacuna do
    /// motor, e a carta tem de continuar reprovando mesmo se um vocabulário de
    /// dono aparecesse amanhã.
    #[test]
    fn each_opponent_with_per_player_amount_still_rejects() {
        let out = compile_card(
            &spell(
                "Typhoon",
                "Typhoon deals damage to each opponent equal to the number of Islands that player controls.",
            ),
            0,
        );
        assert!(!out.playable, "valor por jogador não pode virar um número só: {:?}", out.def.spell_effect);
    }
}

/// Família "it deals damage equal to its power to X" (`it_deals_damage`).
/// Módulo próprio pelo mesmo motivo dos de cima: sessão paralela editando este
/// arquivo na mesma rodada. (28/08/2026)
#[cfg(test)]
mod tests_it_deals_damage {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::card::Ability;
    use mtg_core::ir::{Effect, ObjRef, Value};

    use crate::compile::{compile_card, Compiled};
    use crate::scryfall::ScryfallCard;

    fn creature(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}{R}".to_string()),
            type_line: Some("Creature — Test".to_string()),
            oracle_text: Some(text.to_string()),
            power: Some("3".to_string()),
            toughness: Some("3".to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    fn spell(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{1}{R}".to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    fn triggered_effect(out: &Compiled) -> &Effect {
        match out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))) {
            Some(Ability::Triggered(t)) => &t.effect,
            _ => panic!("carta sem habilidade disparada: {:?}", out.def.abilities),
        }
    }

    /// Warstorm Surge, texto real: "it" retoma o objeto do próprio gatilho —
    /// a criatura que entrou, não a fonte da habilidade.
    #[test]
    fn trigger_subject_is_the_object_that_entered() {
        let out = compile_card(
            &creature(
                "Warstorm Surge",
                "Whenever a creature you control enters, it deals damage equal to its power to any target.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(matches!(
            triggered_effect(&out),
            Effect::DealDamage { amount: Value::PowerOf(ObjRef::TriggerObject), .. }
        ));
    }

    /// Ambuscade, texto real: "it" retoma o alvo que a frase ANTERIOR da
    /// mesma mágica escolheu — não há gatilho nenhum aqui, então o antecedente
    /// só pode vir de `Targets::last_object`.
    #[test]
    fn spell_subject_is_the_earlier_target() {
        let out = compile_card(
            &spell(
                "Ambuscade",
                "Target creature you control gets +1/+0 until end of turn. It deals damage equal to its power to target creature an opponent controls.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(
            steps[1],
            Effect::DealDamage {
                amount: Value::PowerOf(ObjRef::Target(0)),
                target: ObjRef::Target(1),
            }
        );
        assert_eq!(out.def.spell_targets.len(), 2);
    }

    /// TRAVA A RECUSA. Sem antecedente nenhum — nem alvo de frase anterior,
    /// nem gatilho — "it" não tem para onde apontar, e a mágica continua
    /// reprovando em vez de adivinhar `SelfObject`.
    #[test]
    fn without_any_antecedent_still_rejects() {
        let out = compile_card(
            &spell("Probe Sem Antecedente", "It deals damage equal to its power to any target."),
            0,
        );
        assert!(
            !out.playable,
            "sem antecedente não podia entrar jogável: {:?}",
            out.def.spell_effect
        );
    }

    /// O único gatilho disparado da carta, com o campo `optional` junto — é
    /// ele, e não `Effect::May`, que carrega "você pode" de uma habilidade
    /// DISPARADA (`card::TriggeredAbility::optional`); `Effect::May` é só para
    /// "you may" dentro do efeito de uma MÁGICA.
    fn triggered_ability(out: &Compiled) -> &mtg_core::card::TriggeredAbility {
        match out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))) {
            Some(Ability::Triggered(t)) => t,
            _ => panic!("carta sem habilidade disparada: {:?}", out.def.abilities),
        }
    }

    /// Cosi's Ravager, texto real: "have ~ deal N damage to X" é a forma
    /// causativa que o oráculo usa dentro de "you may have ~ deal ..." —
    /// `optional` (aqui, o CAMPO do gatilho) já registra o "você pode", e
    /// `damage_source_prefix` aceita "have ~ deal " ao lado de "~ deals "
    /// pelo mesmo motivo que aceita "it deals ": é a MESMA frase, só noutra
    /// flexão do verbo. Landfall é palavra de habilidade e some na
    /// normalização (`text::ABILITY_WORDS`), então não aparece no texto lido.
    #[test]
    fn have_self_deal_is_the_same_sentence_in_the_causative_form() {
        let out = compile_card(
            &creature(
                "Cosi's Ravager",
                "Landfall \u{2014} Whenever a land you control enters, you may have this creature deal 1 damage to target player or planeswalker.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(!out.second_pass, "tinha de vir deste compilador, nao do mtg-oracle");
        let trigger = triggered_ability(&out);
        assert!(trigger.optional, "\"you may\" tinha de virar optional: true");
        assert!(matches!(trigger.effect, Effect::DealDamage { amount: Value::Const(1), .. }));
    }

    /// Laccolith Titan, texto real (só a primeira frase — a segunda, "if you
    /// do, this creature assigns no combat damage this turn", é capacidade à
    /// parte e continua fora de propósito): "have it deal damage equal to its
    /// power to X" é a mesma generalização causativa, agora dentro de
    /// `it_deals_damage`, onde a fonte resolvida IMPORTA (vira `PowerOf`).
    #[test]
    fn have_it_deal_equal_to_its_power_is_the_same_sentence_in_the_causative_form() {
        let out = compile_card(
            &creature(
                "Probe Laccolith Titan",
                "Whenever this creature becomes blocked, you may have it deal damage equal to its power to target creature.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(!out.second_pass, "tinha de vir deste compilador, nao do mtg-oracle");
        let trigger = triggered_ability(&out);
        assert!(trigger.optional, "\"you may\" tinha de virar optional: true");
        assert!(matches!(
            trigger.effect,
            Effect::DealDamage { amount: Value::PowerOf(ObjRef::TriggerObject), .. }
        ));
    }

    /// Gibbering Fiend, texto real: quantidade CONSTANTE (não "equal to its
    /// power") com sujeito "it" — a generalização de `damage_source_prefix`,
    /// não mais o caso estreito de `it_deals_damage`. A fonte resolvida não
    /// aparece no efeito: só quantidade e vítima importam aqui.
    ///
    /// `!second_pass` é a prova de que quem compilou foi ESTE arquivo — sem
    /// ela o teste continuaria verde mesmo que `damage_source_prefix` nunca
    /// tivesse sido escrita, porque `mtg_oracle::effects::damage_subject`
    /// também aceita "it deals" (com um "it" incondicional, sem checar
    /// antecedente nenhum) e resolveria a carta sozinho na segunda passada.
    #[test]
    fn constant_amount_with_pronoun_subject_reads_the_trigger_antecedent() {
        let out = compile_card(
            &creature("Gibbering Fiend", "When this creature enters, it deals 1 damage to each opponent."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(!out.second_pass, "tinha de vir deste compilador, nao do mtg-oracle");
        assert_eq!(
            triggered_effect(&out),
            &Effect::DealDamageToPlayer {
                amount: Value::Const(1),
                player: mtg_core::ir::PlayerRef::Opponents,
            }
        );
    }

    /// Inferno Titan, texto real: o mesmo sujeito pronominal generaliza para
    /// `divide_damage` também — a fonte não aparece em
    /// `Effect::DivideDamage` (só total e posições), pelo mesmo motivo da
    /// quantidade constante acima. Gatilho de "enters or attacks", como
    /// `it_deals_damage` já teria, mas para a faixa "one, two, or three"
    /// dividida, que só `divide_damage` sabe ler.
    #[test]
    fn pronoun_subject_generalizes_to_divide_damage() {
        let out = compile_card(
            &creature(
                "Inferno Titan",
                "Whenever this creature enters or attacks, it deals 3 damage divided as you choose among one, two, or three targets.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(!out.second_pass, "tinha de vir deste compilador, nao do mtg-oracle");
        assert_eq!(
            triggered_effect(&out),
            &Effect::DivideDamage { total: Value::Const(3), targets: vec![0, 1, 2] }
        );
    }

    /// TRAVA A RECUSA, e o limite documentado da família. Mouser Foundry,
    /// texto real: dentro de habilidade ATIVADA cujo custo sacrifica "this
    /// creature", não há NENHUM sinal que ligue "it" à fonte —
    /// `cost::sacrifice_self` é `fn(&str) -> Option<Parsed<Cost>>`, sem
    /// `&mut Targets`, então a cláusula de custo nunca chama
    /// `t.note_self_object()` (mesma lacuna documentada no comentário de
    /// `it_deals_damage`, para a forma "equal to its power"). Este arquivo
    /// continua recusando a frase — o que o motor entrega playable aqui vem
    /// da segunda passada (`mtg_oracle`, que resolve "it" incondicionalmente
    /// para `SelfObject` quando não há alvo anterior), não deste compilador.
    #[test]
    fn constant_amount_inside_activated_ability_still_declines_here() {
        let out = compile_card(
            &creature(
                "Probe Mouser Foundry",
                "{4}{R}, Sacrifice this creature: It deals 3 damage to target creature.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(
            out.second_pass,
            "sem antecedente de custo, ESTE compilador tinha de recusar e deixar para o mtg-oracle"
        );
    }

    /// TRAVA A RECUSA. Quantidade constante com sujeito "it" mas SEM
    /// antecedente nenhum, com vítima COMPOSTA ("each creature and each
    /// player") — a única forma de provar a recusa deste arquivo sem que a
    /// segunda passada (`mtg_oracle`) resgate a carta por outro caminho: o
    /// vocabulário de vítima composta é só de [`compound_victim`] (deste
    /// arquivo), e `mtg_oracle::effects::phrases` não lê "and" dentro do
    /// sintagma de vítima — as duas recusam pelo mesmo motivo, cada uma com
    /// o seu.
    #[test]
    fn constant_amount_without_any_antecedent_still_rejects() {
        let out = compile_card(
            &spell(
                "Probe Sem Antecedente Constante",
                "It deals 3 damage to each creature and each player.",
            ),
            0,
        );
        assert!(
            !out.playable,
            "sem antecedente não podia entrar jogável: {:?}",
            out.def.spell_effect
        );
    }
}

/// Família "choose one or both" (`parse_choose_one_or_both`). Módulo próprio
/// pelo mesmo motivo dos de cima: sessão paralela editando este arquivo na
/// mesma rodada. (28/08/2026)
#[cfg(test)]
mod tests_choose_one_or_both {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, ObjRef, Value};

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Criatura, para o gatilho de "when this creature enters" — texto de
    /// permanente é lido pelo caminho de `Ability`, não de `spell_effect`.
    fn creature(name: &str, mana: &str, text: &str) -> ScryfallCard {
        let mut c = spell(name, mana, text);
        c.type_line = Some("Creature \u{2014} Human".to_string());
        c.power = Some("2".to_string());
        c.toughness = Some("2".to_string());
        c
    }

    /// Winterflame, texto real: os dois modos têm alvo PRÓPRIO — é o caso que
    /// prova a reindexação do segundo modo na opção "os dois", o núcleo desta
    /// família. `choose: 1` entre TRÊS opções, não duas, é a marca de que a
    /// reescrita aconteceu.
    #[test]
    fn winterflame_reads_three_options_with_reindexed_second_target() {
        let out = compile_card(
            &spell(
                "Winterflame",
                "{1}{U}",
                "Choose one or both \u{2014}\n\u{2022} Tap target creature.\n\u{2022} Winterflame deals 2 damage to target creature.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::ModalTargeted { choose, options }) = out.def.spell_effect.as_ref() else {
            panic!("esperava ModalTargeted, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(*choose, 1);
        assert_eq!(options.len(), 3, "só o primeiro, só o segundo, e os dois");
        assert_eq!(options[0].targets.len(), 1);
        assert!(matches!(options[0].effect, Effect::Tap { target: ObjRef::Target(0) }));
        assert_eq!(options[1].targets.len(), 1);
        assert!(matches!(
            options[1].effect,
            Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(0) }
        ));
        // A opção "os dois" é quem prova a reindexação: o alvo do segundo modo
        // continua no índice 1, depois do único alvo do primeiro.
        assert_eq!(options[2].targets.len(), 2);
        assert_eq!(
            options[2].effect,
            Effect::Sequence(vec![
                Effect::Tap { target: ObjRef::Target(0) },
                Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(1) },
            ])
        );
    }

    /// Deafening Clarion, texto real: NENHUM dos dois modos pede alvo — a
    /// família cai em `Effect::Modal`, não `ModalTargeted`, porque a distinção
    /// entre as duas variantes (feita pelo mesmo teste de "algum modo tem
    /// alvo?" que `parse_modal` já usa) continua valendo para a opção "os
    /// dois" também.
    #[test]
    fn deafening_clarion_without_any_target_stays_plain_modal() {
        let out = compile_card(
            &spell(
                "Deafening Clarion",
                "{2}{R}{W}",
                "Choose one or both \u{2014}\n\u{2022} Deafening Clarion deals 3 damage to each creature.\n\u{2022} Creatures you control gain lifelink until end of turn.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Modal { choose, options }) = out.def.spell_effect.as_ref() else {
            panic!("esperava Modal, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(*choose, 1);
        assert_eq!(options.len(), 3);
        assert!(out.def.spell_targets.is_empty());
    }

    /// TRAVA A RECUSA — Mikey & Mona, Mutant Sitters, texto real: "each mode
    /// must target a different player" é restrição adicional (CR 601.2b) que
    /// o IR não carrega. Aceitar a carta sem ela deixaria o motor escolher o
    /// MESMO jogador para os dois modos — legal para o motor, ilegal pela
    /// carta impressa. `is_choose_one_or_both` só casa o cabeçalho EXATO, e
    /// por isso esta cauda extra faz a carta continuar reprovando.
    #[test]
    fn each_mode_targets_a_different_player_still_rejects() {
        let out = compile_card(
            &creature(
                "Probe Mikey e Mona",
                "{1}{U}{R}",
                "When this creature enters, choose one or both. Each mode must target a different player.\n\u{2022} Target player draws two cards.\n\u{2022} Target player creates two Treasure tokens.",
            ),
            0,
        );
        assert!(!out.playable, "restrição sem representação no IR não podia entrar jogável: {:?}", out.def.spell_effect);
    }
}

/// Família "choose one or more" (`parse_choose_one_or_more`). Módulo próprio
/// pelo mesmo motivo dos de cima. (29/08/2026)
#[cfg(test)]
mod tests_choose_one_or_more {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, ObjRef};

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Três modos, CADA UM com alvo próprio (a forma mais exigente:
    /// `ModalTargeted`, `2^3 - 1 = 7` opções). Não é o texto exato de nenhuma
    /// carta — mistura três verbos já provados noutras famílias (`destroy`,
    /// `tap`) para isolar só o mecanismo de combinação desta capacidade dos
    /// gaps de vocabulário de outra ("each player ..." das cartas reais de
    /// "choose one or more" pede sujeito que este arquivo ainda não cobre).
    #[test]
    fn three_targeted_modes_expand_to_seven_combinations() {
        let out = compile_card(
            &spell(
                "Escolha Tripla de Teste",
                "{2}{U}{R}",
                "Choose one or more \u{2014}\n\u{2022} Destroy target artifact.\n\u{2022} Destroy target creature.\n\u{2022} Tap target land.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::ModalTargeted { choose, options }) = out.def.spell_effect.as_ref() else {
            panic!("esperava ModalTargeted, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(*choose, 1);
        assert_eq!(options.len(), 7, "2^3 - 1 combinações não vazias");
        // Máscara 1 (só o primeiro modo): um alvo, Destroy simples.
        assert_eq!(options[0].targets.len(), 1);
        assert_eq!(
            options[0].effect,
            Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false }
        );
        // Máscara 4 (só o terceiro modo, sozinho): reindexa para Target(0)
        // mesmo sendo o terceiro modo impresso — cada combinação começa do
        // zero, não herda posição do modo que ficou de fora.
        assert_eq!(options[3].targets.len(), 1);
        assert_eq!(options[3].effect, Effect::Tap { target: ObjRef::Target(0) });
        // Máscara 5 (primeiro + terceiro modo): dois alvos, na ORDEM
        // IMPRESSA (destroy antes de tap), não na ordem dos bits da máscara.
        assert_eq!(options[4].targets.len(), 2);
        assert_eq!(
            options[4].effect,
            Effect::Sequence(vec![
                Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false },
                Effect::Tap { target: ObjRef::Target(1) },
            ])
        );
        // Máscara 7 (os três): três alvos, os três efeitos em sequência.
        assert_eq!(options[6].targets.len(), 3);
        assert_eq!(
            options[6].effect,
            Effect::Sequence(vec![
                Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false },
                Effect::Destroy { target: ObjRef::Target(1), no_regeneration: false },
                Effect::Tap { target: ObjRef::Target(2) },
            ])
        );
    }

    /// Variante de Final Act sem alvo (a carta real tem cinco modos; três
    /// bastam para provar o mecanismo sem depender de "exile all graveyards"
    /// e "each opponent loses all counters", vocabulário de outra família):
    /// NENHUM modo pede alvo — a família cai em `Effect::Modal`, não
    /// `ModalTargeted`, mesma distinção de `parse_choose_one_or_both`.
    #[test]
    fn three_untargeted_modes_stay_plain_modal() {
        let out = compile_card(
            &spell(
                "Final Act de Teste",
                "{4}{W}{W}",
                "Choose one or more \u{2014}\n\u{2022} Destroy all artifacts.\n\u{2022} Destroy all creatures.\n\u{2022} Destroy all enchantments.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Modal { choose, options }) = out.def.spell_effect.as_ref() else {
            panic!("esperava Modal, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(*choose, 1);
        assert_eq!(options.len(), 7, "2^3 - 1 combinações não vazias");
        assert!(out.def.spell_targets.is_empty());
    }

    /// TRAVA A RECUSA — Vindictive Lich, Balor, texto real: "choose one or
    /// more. Each mode must target a different player" é a mesma restrição
    /// adicional que `each_mode_targets_a_different_player_still_rejects`
    /// já trava para "choose one or both". `is_choose_one_or_more` só casa o
    /// cabeçalho EXATO, e por isso a cauda extra faz a carta continuar
    /// reprovando em vez de deixar o motor repetir o MESMO jogador em dois
    /// modos.
    #[test]
    fn each_mode_targets_a_different_player_still_rejects() {
        let mut card = spell(
            "Probe Vindictive Lich",
            "{3}{B}{B}",
            "When this creature dies, choose one or more. Each mode must target a different player.\n\u{2022} Target opponent sacrifices a creature of their choice.\n\u{2022} Target opponent discards two cards.\n\u{2022} Target opponent loses 5 life.",
        );
        card.type_line = Some("Creature \u{2014} Zombie".to_string());
        card.power = Some("2".to_string());
        card.toughness = Some("2".to_string());
        let out = compile_card(&card, 0);
        assert!(!out.playable, "restrição sem representação no IR não podia entrar jogável: {:?}", out.def.spell_effect);
    }

    /// TRAVA A RECUSA. Um modo depende do outro para casar (o segundo é uma
    /// oração que só faz sentido depois do primeiro rodar) — `parse_effect_
    /// block` recompilado sozinho tem de reprovar exatamente como reprova
    /// isolado, senão a combinação criaria alvo a menos em silêncio.
    /// `search_library` (não incluído nos arquivos desta rodada) não entra
    /// aqui; o texto abaixo é sintético só para provar que `Unsupported`
    /// nalgum modo isolado derruba a mágica inteira, não apenas o modo.
    #[test]
    fn a_mode_that_does_not_compile_alone_rejects_the_whole_card() {
        let out = compile_card(
            &spell(
                "Modo Impossivel de Teste",
                "{2}{U}",
                "Choose one or more \u{2014}\n\u{2022} Destroy target artifact.\n\u{2022} Frobnicate the sprocket twice.",
            ),
            0,
        );
        assert!(!out.playable, "modo que nao compila sozinho nao podia entrar jogavel: {:?}", out.def.spell_effect);
    }
}

/// Família "oração e oração" (`and_sequence`). Módulo próprio pelo mesmo
/// motivo dos de cima: sessão paralela editando o compilador ao mesmo tempo em
/// arquivos disjuntos, e duas anexando no fim do mesmo módulo é conflito
/// garantido para quem integra. (28/08/2026)
#[cfg(test)]
mod tests_and_sequence {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Duration, Effect, Filter, ObjRef, PlayerRef, Value};
    use mtg_core::types::{CardType, CounterKind};

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Burst of Strength, texto de oráculo real (conferido em
    /// `data/catalog.db`, 28/08/2026): duas orações imperativas, a segunda
    /// retomando o alvo da primeira por "it". Nenhuma das duas tem duração —
    /// caso simples, sem a trava de `gain_control`.
    #[test]
    fn put_counter_and_untap_it_is_a_sequence_on_the_same_target() {
        let out = compile_card(
            &spell("Burst of Strength", "{G}", "Put a +1/+1 counter on target creature and untap it."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::AddCounters {
                    target: ObjRef::Target(0),
                    kind: CounterKind::PlusOnePlusOne,
                    count: Value::Const(1),
                },
                Effect::Untap { target: ObjRef::Target(0) },
            ]))
        );
        assert_eq!(out.def.spell_targets.len(), 1, "só uma criatura é alvo: as duas orações apontam para ela");
    }

    /// Threaten, texto de oráculo real (conferido em `data/catalog.db`,
    /// 28/08/2026), só a primeira frase (a segunda, "That creature gains haste
    /// until end of turn.", é outro período e continua fora desta capacidade).
    /// Prova a forma segura da trava de `gain_control`: a duração compartilhada
    /// e a duração da própria oração são a MESMA cláusula porque ela é a
    /// ÚLTIMA, não uma que o corte separou de um sufixo alheio.
    #[test]
    fn untap_and_gain_control_until_end_of_turn_keeps_its_own_duration() {
        let out = compile_card(
            &spell(
                "Threaten de Teste",
                "{2}{R}",
                "Untap target creature and gain control of it until end of turn.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Untap { target: ObjRef::Target(0) },
                Effect::GainControl {
                    target: ObjRef::Target(0),
                    player: PlayerRef::You,
                    duration: Duration::EndOfTurn,
                },
            ]))
        );
        assert_eq!(out.def.spell_targets.len(), 1);
    }

    /// TRAVA A RECUSA — Grab the Reins, texto de oráculo real (conferido em
    /// `data/catalog.db`, 28/08/2026), um modo do "choose one —": "Until end
    /// of turn, you gain control of target creature and it gains haste." A
    /// duração no INÍCIO do período (`move_leading_until_end_of_turn` já a
    /// move para o fim antes de `and_sequence` ver a frase) vale para as DUAS
    /// orações — controle e velocidade acabam juntos —, mas o ganho de
    /// controle NÃO é a última oração. Sem a trava, `gain_control` aceitaria a
    /// ausência do próprio sufixo e devolveria `Duration::Permanent` — controle
    /// que nunca volta é OUTRA carta, o erro silencioso que a regra da
    /// capacidade proíbe. `and_sequence` tem de devolver `Ok(None)` aqui, não
    /// `Ok(Some(_))` com a duração errada.
    #[test]
    fn gain_control_before_a_shared_duration_is_refused_not_guessed() {
        let mut t = super::Targets::default();
        let rewritten = "you gain control of target creature and it gains haste until end of turn";
        let out = super::and_sequence(rewritten, &mut t).expect("não é erro, é 'não é comigo'");
        assert_eq!(out, None, "duração compartilhada com ganho de controle não-final não pode virar Sequence");
    }

    /// NÃO REGRIDA A UNIÃO DE FILTRO. "destroy all artifacts and enchantments"
    /// é UM verbo com um filtro de UNIÃO (`selector::parse_conjunction`), não
    /// duas orações — o lado direito ("enchantments") não tem verbo, então
    /// `and_sequence` desiste e quem compila é `effect_object::destroy`, como
    /// antes desta capacidade existir.
    #[test]
    fn destroy_all_x_and_y_stays_one_effect_with_a_union_filter() {
        let out = compile_card(
            &spell("União de Teste", "{2}{W}", "Destroy all artifacts and enchantments."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(out.def.spell_targets.len(), 0, "\"all\" não escolhe alvo");
        let mut expected = mtg_core::ir::Selector::battlefield(Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
        ]));
        expected.owner_scope = None;
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Destroy { target: ObjRef::All(expected), no_regeneration: false })
        );
    }

    /// NÃO REGRIDA O VERBO COM DOIS ALVOS. "destroy target creature and target
    /// land" (Spiteful Blow, texto real) é UM verbo com DOIS alvos de tipos
    /// diferentes — "target land" sozinho não tem verbo, então `and_sequence`
    /// não separa, e a carta continua reprovando pelo motivo de sempre
    /// (vocabulário de alvo composto por tipo, que não é desta capacidade).
    /// Prova que a peneira "cada oração precisa ter verbo próprio" também
    /// segura esta segunda leitura errada de " and ", não só a primeira.
    #[test]
    fn destroy_two_different_typed_targets_still_rejects() {
        let out = compile_card(
            &spell("Spiteful Blow de Teste", "{1}{B}", "Destroy target creature and target land."),
            0,
        );
        assert!(!out.playable, "verbo com dois alvos não podia virar duas orações: {:?}", out.def.spell_effect);
    }

    /// NÃO REGRIDA A BUSCA COM DOIS DESTINOS. Kodama's Reach, texto real: "put
    /// one onto the battlefield tapped and the other into your hand" é UMA
    /// cláusula de destino duplo que `search::segmentos`/`search::clausula` já
    /// sabem ler por dentro. Cortando no MESMO " and " por fora, o lado direito
    /// vira "the other into your hand, then shuffle" — sem sujeito nem verbo
    /// próprio, "the other" não é oração nenhuma — e o lado esquerdo perde o
    /// "and the other" que `clausula` exige para reconhecer "put one ..." como
    /// metade de um par. As duas falhas fazem `and_sequence` desistir antes de
    /// separar, e quem compila continua sendo `search_library`, como antes
    /// desta capacidade existir.
    #[test]
    fn kodama_reach_double_destination_stays_with_search_library() {
        let out = compile_card(
            &spell(
                "Kodama's Reach de Teste",
                "{2}{G}",
                "Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
    }
}

/// Família "then that creature deals damage equal to its power to X"
/// (`that_creature_source_damage`). Módulo próprio pelo mesmo motivo dos de
/// cima: sessão paralela editando este arquivo na mesma rodada. (29/08/2026)
#[cfg(test)]
mod tests_that_creature_source_damage {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, ObjRef, Value};
    use mtg_core::types::CounterKind;

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Hunter's Edge, texto de oráculo real (conferido em `data/catalog.db`,
    /// 29/08/2026): duas frases separadas por PONTO, a segunda abrindo com
    /// "Then" — "that creature" retoma o alvo que a primeira frase já pôs no
    /// campo de +1/+1.
    #[test]
    fn that_creature_reads_the_earlier_counter_target() {
        let out = compile_card(
            &spell(
                "Hunter's Edge",
                "{2}{G}",
                "Put a +1/+1 counter on target creature you control. Then that creature deals damage equal to its power to target creature you don't control.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert_eq!(
            steps[0],
            Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::Const(1),
            }
        );
        assert_eq!(
            steps[1],
            Effect::DealDamage { amount: Value::PowerOf(ObjRef::Target(0)), target: ObjRef::Target(1) }
        );
        assert_eq!(out.def.spell_targets.len(), 2);
    }

    /// TRAVA A RECUSA. O alvo da frase anterior é um ARTEFATO, não uma
    /// criatura — "that creature" não pode apontar para um objeto sem poder
    /// de criatura, e a carta continua reprovando em vez de causar dano
    /// fantasma.
    #[test]
    fn that_creature_without_a_prior_creature_target_still_rejects() {
        let out = compile_card(
            &spell(
                "Sem Criatura Antes",
                "{2}{G}",
                "Destroy target artifact. Then that creature deals damage equal to its power to any target.",
            ),
            0,
        );
        assert!(!out.playable, "sem alvo de criatura antes não podia entrar jogável: {:?}", out.def.spell_effect);
    }

    /// TRAVA A RECUSA. Sem alvo nenhum antes, `last_object` devolve `None` e a
    /// função tem de recusar, não usar um índice qualquer.
    #[test]
    fn that_creature_without_any_prior_target_still_rejects() {
        let out = compile_card(
            &spell(
                "Sem Alvo Antes",
                "{2}{G}",
                "Then that creature deals damage equal to its power to any target.",
            ),
            0,
        );
        assert!(!out.playable, "sem alvo nenhum antes não podia entrar jogável: {:?}", out.def.spell_effect);
    }
}

/// Família da correção de [`parse_damage_value`]: a quantidade de
/// "damage equal to X" delegada a `amount::parse_amount` em vez de um léxico
/// próprio e mais pobre. Módulo próprio pelo mesmo motivo dos de cima.
/// (29/08/2026)
#[cfg(test)]
mod tests_damage_value_shares_amount_vocabulary {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Effect, Filter, ObjRef, PlayerRef, Selector, Value, ZoneScope};
    use mtg_core::types::CardType;

    use crate::compile::compile_card;
    use crate::scryfall::ScryfallCard;

    fn spell(name: &str, mana: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana.to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Spite of Mogis, texto de oráculo real (conferido em `data/catalog.db`,
    /// 29/08/2026): "the number of instant and sorcery cards in your
    /// graveyard" é zona (cemitério) e não campo de batalha — o léxico antigo
    /// só sabia ler "the number of X" contra um seletor de CAMPO, e essa
    /// quantidade reprovava mesmo com o motor já sabendo contar cemitério
    /// (`amount::count_of`, usado por seis arquivos diferentes).
    #[test]
    fn number_of_cards_in_graveyard_now_reads_via_shared_vocabulary() {
        let out = compile_card(
            &spell(
                "Spite of Mogis",
                "{3}{B}{R}",
                "Spite of Mogis deals damage to target creature equal to the number of instant and sorcery cards in your graveyard.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let expected = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::Or(vec![
                Filter::HasType(CardType::Instant),
                Filter::HasType(CardType::Sorcery),
            ]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::DealDamage {
                amount: Value::Count(expected),
                target: ObjRef::Target(0),
            })
        );
    }
}

/// Família "then if <condição>, <efeito>" (`if_then`, `Effect::Conditional`,
/// CR 608.2b). Módulo próprio pelo mesmo motivo dos de cima: sessão paralela
/// editando este arquivo na mesma rodada. (29/08/2026)
#[cfg(test)]
mod tests_if_then {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::card::Ability;
    use mtg_core::ir::{Cmp, Condition, Effect, PlayerRef, Value};

    use crate::compile::{compile_card, Compiled};
    use crate::scryfall::ScryfallCard;

    fn creature(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}{W}".to_string()),
            type_line: Some("Creature — Human Soldier".to_string()),
            oracle_text: Some(text.to_string()),
            power: Some("2".to_string()),
            toughness: Some("2".to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// O efeito da unica habilidade disparada da carta.
    fn triggered_effect(out: &Compiled) -> &Effect {
        match out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))) {
            Some(Ability::Triggered(t)) => &t.effect,
            _ => panic!("carta sem habilidade disparada: {:?}", out.def.abilities),
        }
    }

    /// Isolado do padrão real do catálogo (Docent of Perfection: "Whenever
    /// you cast an instant or sorcery spell, create a 1/1 blue Human Wizard
    /// creature token. Then if you control three or more Wizards, transform
    /// this creature." — texto real, 29/08/2026), trocando "transform" (fora
    /// do escopo desta regra) por um efeito que já compila, para isolar só a
    /// interação gatilho + `if_then`: duas frases no MESMO corpo de gatilho, a
    /// segunda condicional. `engine/resolve.rs::Effect::Conditional` avalia a
    /// contagem de campo na resolução — não vira `Condition::Always` por
    /// aproximação.
    #[test]
    fn then_if_inside_a_trigger_body_compiles() {
        let out = compile_card(
            &creature(
                "Probe Docent",
                "Whenever you cast an instant or sorcery spell, you gain 1 life. Then if you control three or more Humans, draw a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = triggered_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", triggered_effect(&out));
        };
        assert!(matches!(steps[0], Effect::GainLife { amount: Value::Const(1), player: PlayerRef::You }));
        assert!(
            matches!(
                &steps[1],
                Effect::Conditional { then_do, else_do: None, .. }
                    if matches!(**then_do, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You })
            ),
            "{:?}",
            steps[1]
        );
    }

    /// TRAVA A RECUSA — Oil-Gorger Troll, texto real: "you control a permanent
    /// with an oil counter on it" ainda não fecha em `static_ability::
    /// parse_condition` (o léxico de qualificador de marcador que
    /// `selector::qualifier_counter` cobre para ALVO não é, hoje, o mesmo
    /// caminho que `owned_selector` usa para CONDIÇÃO). `if_then` devolve
    /// `Ok(None)` e a carta continua reprovando pelo motivo de sempre — prova
    /// que a regra não força a barra quando a condição não fecha. Pedido de
    /// cobertura futura em `static_ability.rs` (fora do escopo desta peça).
    #[test]
    fn oil_counter_qualifier_condition_still_rejects() {
        let out = compile_card(
            &creature(
                "Oil-Gorger Troll",
                "When this creature enters, you gain 3 life. Then if you control a permanent with an oil counter on it, draw a card.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }

    /// Hour of Promise, texto de oráculo real: a condição é contagem em campo
    /// ("three or more Deserts"), a mesma forma que `static_ability::
    /// control_condition` já lê para restrição estática — aqui reaproveitada
    /// sem duplicar léxico.
    #[test]
    fn then_if_you_control_n_or_more_reads_the_count() {
        let out = compile_card(
            &{
                let mut c = creature(
                    "Probe Hour of Promise",
                    "Then if you control three or more Deserts, create two 2/2 black Zombie creature tokens.",
                );
                c.type_line = Some("Sorcery".to_string());
                c.power = None;
                c.toughness = None;
                c
            },
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Conditional { cond, then_do, else_do: None }) = &out.def.spell_effect else {
            panic!("esperava Conditional, veio {:?}", out.def.spell_effect);
        };
        assert!(
            matches!(cond, Condition::Compare(Value::Count(_), Cmp::Ge, Value::Const(3))),
            "{cond:?}"
        );
        assert!(matches!(**then_do, Effect::CreateToken { .. }), "{then_do:?}");
    }

    /// TRAVA A RECUSA — Sphinx of Lost Truths, texto real: "it wasn't kicked"
    /// não é condição que `static_ability::parse_condition` reconheça (estado
    /// de kicker não tem vocabulário de `Condition` nenhum). Sem a condição,
    /// `if_then` devolve `Ok(None)` e a frase cai no motivo genérico — nunca
    /// vira `Condition::Always`, que tornaria o descarte incondicional.
    #[test]
    fn unrecognized_condition_still_rejects() {
        let out = compile_card(
            &creature(
                "Probe Sphinx Sem Kicker",
                "When this creature enters, draw three cards. Then if it wasn't kicked, discard three cards.",
            ),
            0,
        );
        assert!(!out.playable, "condição de kicker não podia entrar jogável: {:?}", out.def.abilities);
    }

    /// TRAVA A RECUSA — frase "if" sem vírgula não é desta forma; `split_once`
    /// falha e a função devolve `Ok(None)` em vez de tratar a frase inteira
    /// como condição sem efeito nenhum.
    #[test]
    fn if_without_comma_still_rejects() {
        let out = compile_card(
            &creature("Probe If Sem Virgula", "When this creature enters, if you control a Human."),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }

    // -----------------------------------------------------------------------
    // "if you do" / "if you don't" — CR 608.2b, rodada 15.
    // -----------------------------------------------------------------------

    /// A forma dominante do catálogo (Keldon Raider, Excavating Anurid,
    /// Viashino Racketeer, Vaultbreaker... texto real, 29/08/2026): "you may
    /// X. If you do, Y." Quando "you may" abre o CORPO INTEIRO do gatilho —
    /// este caso —, `trigger::parse_triggered` já descasca o "you may " para
    /// `ability.optional` (CR 603.5: a habilidade INTEIRA é opcional, não um
    /// sub-efeito), e o que sobra para `parse_effect_block` é só "discard a
    /// card. If you do, draw a card." — por isso `steps[0]` é `Effect::
    /// Discard` puro, nunca `Effect::May`: quando a habilidade é recusada,
    /// `resolve_effect` nem chega a rodar (`ctx.last_action_happened` fica
    /// `None`, que `eval_condition` já lê como `false`); quando é aceita,
    /// quem grava o sinal é o `Discard` de verdade. `Effect::May` explícito
    /// (o "you may" no MEIO de uma sequência) é provado por
    /// `if_you_do_otherwise_preenche_o_else_do`, abaixo.
    #[test]
    fn if_you_do_encadeia_com_gatilho_opcional() {
        let out = compile_card(
            &creature(
                "Probe Keldon Raider",
                "When this creature enters, you may discard a card. If you do, draw a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Ability::Triggered(t) = out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))).expect("carta sem habilidade disparada") else {
            unreachable!()
        };
        assert!(t.optional, "\"you may\" no início do corpo é a habilidade inteira opcional (CR 603.5)");
        let Effect::Sequence(steps) = &t.effect else {
            panic!("esperava Sequence, veio {:?}", t.effect);
        };
        assert!(
            matches!(steps[0], Effect::Discard { count: Value::Const(1), player: PlayerRef::You, .. }),
            "{:?}",
            steps[0]
        );
        assert!(
            matches!(
                &steps[1],
                Effect::Conditional { cond: Condition::LastActionHappened, then_do, else_do: None }
                    if matches!(**then_do, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You })
            ),
            "{:?}",
            steps[1]
        );
    }

    /// "Loot" — Smuggler's Copter, Skeleton Key, Abomination of Gudul e a
    /// família inteira (texto real, 29/08/2026): "you may draw a card. If you
    /// do, discard a card." É a MESMA forma do teste acima, com `DrawCards`
    /// no lugar de `Discard` como primeira frase — a família mais numerosa
    /// que faltava até `Effect::DrawCards` entrar em
    /// `produces_last_action_signal`: sem ele, "if you do, discard a card"
    /// caía no motivo genérico mesmo com "you may draw a card" já
    /// compilando, porque nada tinha gravado o sinal para a frase seguinte
    /// ler.
    #[test]
    fn if_you_do_encadeia_com_draw_cards() {
        let out = compile_card(
            &creature(
                "Probe Smugglers Copter",
                "When this creature enters, you may draw a card. If you do, discard a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Ability::Triggered(t) = out.def.abilities.iter().find(|a| matches!(a, Ability::Triggered(_))).expect("carta sem habilidade disparada") else {
            unreachable!()
        };
        assert!(t.optional, "\"you may\" no início do corpo é a habilidade inteira opcional");
        let Effect::Sequence(steps) = &t.effect else {
            panic!("esperava Sequence, veio {:?}", t.effect);
        };
        assert!(
            matches!(steps[0], Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You }),
            "{:?}",
            steps[0]
        );
        assert!(
            matches!(
                &steps[1],
                Effect::Conditional { cond: Condition::LastActionHappened, then_do, else_do: None }
                    if matches!(**then_do, Effect::Discard { count: Value::Const(1), player: PlayerRef::You, .. })
            ),
            "{:?}",
            steps[1]
        );
    }

    /// Mandatória, sem `May` nem gatilho opcional — Woeleecher ("{W}, {T}:
    /// Remove a -1/-1 counter from target creature. If you do, you gain 2
    /// life." — texto real, 29/08/2026), aqui como gatilho de entrada em vez
    /// de habilidade ativada só para reaproveitar `triggered_effect`; a
    /// família de `RemoveCounters` compila do mesmo jeito nos dois lugares.
    #[test]
    fn if_you_do_encadeia_com_remove_counters() {
        let out = compile_card(
            &creature(
                "Probe Woeleecher",
                "When this creature enters, remove a +1/+1 counter from target creature. If you do, you gain 2 life.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = triggered_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", triggered_effect(&out));
        };
        assert!(matches!(steps[0], Effect::RemoveCounters { .. }), "{:?}", steps[0]);
        assert!(
            matches!(
                &steps[1],
                Effect::Conditional { cond: Condition::LastActionHappened, then_do, else_do: None }
                    if matches!(**then_do, Effect::GainLife { amount: Value::Const(2), player: PlayerRef::You })
            ),
            "{:?}",
            steps[1]
        );
    }

    /// Mandatória, sem `May` nenhum — Ib Halfheart, Goblin Tactician ("...
    /// sacrifice it. If you do, it deals 4 damage..." — texto real,
    /// 29/08/2026) mostra a família; aqui com sacrifício POR FILTRO
    /// (`Effect::Sacrifice`, não `SacrificeObject`) para isolar só o
    /// encadeamento sem depender de um alvo anterior para "it".
    /// `produces_last_action_signal` cobre as duas variantes de sacrifício.
    #[test]
    fn if_you_do_encadeia_com_acao_mandatoria() {
        let out = compile_card(
            &creature(
                "Probe Sacrificio Mandatorio",
                "When this creature enters, sacrifice a Human. If you do, draw a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = triggered_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", triggered_effect(&out));
        };
        assert!(matches!(steps[0], Effect::Sacrifice { player: PlayerRef::You, .. }), "{:?}", steps[0]);
        assert!(
            matches!(
                &steps[1],
                Effect::Conditional { cond: Condition::LastActionHappened, then_do, else_do: None }
                    if matches!(**then_do, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You })
            ),
            "{:?}",
            steps[1]
        );
    }

    /// "if you don't, <efeito>" — a negação de `Condition::LastActionHappened`.
    /// Forma real da família "As this land enters, you may pay 3 life. If you
    /// don't, it enters tapped." (Fell Mire, Witch-Blessed Meadow — texto
    /// real, 29/08/2026), aqui com "it enters tapped" (efeito de
    /// substituição na entrada, fora do escopo desta peça) trocado por "draw
    /// a card" para isolar só o encadeamento NEGADO — mesma técnica de
    /// `then_if_inside_a_trigger_body_compiles`, acima.
    #[test]
    fn if_you_dont_encadeia_negando_a_condicao() {
        let out = compile_card(
            &creature(
                "Probe If You Dont",
                "When this creature enters, you may discard a card. If you don't, draw a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = triggered_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", triggered_effect(&out));
        };
        assert!(
            matches!(
                &steps[1],
                Effect::Conditional { cond: Condition::Not(inner), then_do, else_do: None }
                    if matches!(**inner, Condition::LastActionHappened)
                        && matches!(**then_do, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You })
            ),
            "{:?}",
            steps[1]
        );
    }

    /// TRAVA A RECUSA — "if you do" só encadeia quando a frase ANTERIOR é uma
    /// das que `engine/resolve.rs` grava em `ctx.last_action_happened`
    /// (`produces_last_action_signal`). "You gain 3 life" não é uma delas:
    /// sem o sinal ligado, a carta continua reprovando pelo motivo de sempre
    /// — nunca vira uma condição que leria `None` como `false` por mentira do
    /// compilador.
    #[test]
    fn if_you_do_sem_acao_anterior_qualificada_ainda_reprova() {
        let out = compile_card(
            &creature(
                "Probe If You Do Sem Antecedente",
                "When this creature enters, you gain 3 life. If you do, draw a card.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }

    /// TRAVA A RECUSA — regressão. "If you don't control a Human, ..." (Dire
    /// Tactics, texto real, 29/08/2026) tem VERBO depois de "don't" — não é a
    /// forma elíptica "if you don't, <efeito>" desta peça, e continua caindo
    /// no caminho genérico (`static_ability::parse_condition`, que hoje não
    /// lê negação de "you control"). Prova que o prefixo novo casa por texto
    /// EXATO ("you don't, ", vírgula colada) e não sequestra frase que não é
    /// dele — a carta reprova pelo MESMO motivo de antes desta rodada.
    #[test]
    fn if_you_dont_control_a_human_nao_e_sequestrada() {
        let out = compile_card(
            &creature(
                "Probe Dire Tactics",
                "When this creature enters, exile target creature. If you don't control a Human, you lose 1 life.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }

    /// "if you do, X. Otherwise, Y." como DOIS PERÍODOS — Giant Opportunity,
    /// texto real, 29/08/2026: "You may sacrifice two Foods. If you do,
    /// create a 7/7 green Giant creature token. Otherwise, create three Food
    /// tokens." Prova o rider de `Effect::Conditional` em
    /// `parse_effect_block` por cima do encadeamento desta peça — os dois
    /// mecanismos são independentes, e este é o único teste que os junta.
    #[test]
    fn if_you_do_otherwise_preenche_o_else_do() {
        let out = compile_card(
            &{
                let mut c = creature(
                    "Probe Giant Opportunity",
                    "You may sacrifice two Foods. If you do, create a 7/7 green Giant creature token. \
                     Otherwise, create three Food tokens.",
                );
                c.type_line = Some("Sorcery".to_string());
                c.power = None;
                c.toughness = None;
                c
            },
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava Sequence, veio {:?}", out.def.spell_effect);
        };
        assert!(matches!(&steps[0], Effect::May { .. }), "{:?}", steps[0]);
        let Effect::Conditional { cond, then_do, else_do } = &steps[1] else {
            panic!("esperava Conditional, veio {:?}", steps[1]);
        };
        assert!(matches!(cond, Condition::LastActionHappened), "{cond:?}");
        assert!(matches!(**then_do, Effect::CreateToken { .. }), "{then_do:?}");
        let Some(otherwise) = else_do else {
            panic!("\"otherwise\" tinha de preencher else_do");
        };
        assert!(matches!(**otherwise, Effect::CreateToken { .. }), "{otherwise:?}");
    }
}

/// Prova de ponta a ponta de `effect_player::reveal_top_card_if_type`, a
/// família "Look at the top card of your library. If it's a \<tipo\> card,
/// you may reveal it and put it into your hand." (Domri Rade, Dryad
/// Greenseeker, Frost Augur, Narset Transcendent — texto real, 29/08/2026).
///
/// Fica separado de `tests_if_then` porque testa uma FUNÇÃO diferente
/// (`reveal_top_card_if_type`, chamada por `if_then` ANTES do caminho
/// genérico), não `parse_condition`/`if_then` em si.
#[cfg(test)]
mod tests_reveal_top_card_if_type {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::card::Ability;
    use mtg_core::ir::{Condition, Effect, Filter, ObjRef, PlayerRef, Value};
    use mtg_core::types::{CardType, Supertype};

    use crate::compile::{compile_card, Compiled};
    use crate::scryfall::ScryfallCard;

    fn creature(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}{G}".to_string()),
            type_line: Some("Creature — Dryad".to_string()),
            oracle_text: Some(text.to_string()),
            power: Some("1".to_string()),
            toughness: Some("2".to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// O efeito da única habilidade ativada da carta.
    fn activated_effect(out: &Compiled) -> &Effect {
        match out.def.abilities.iter().find(|a| matches!(a, Ability::Activated(_))) {
            Some(Ability::Activated(a)) => &a.effect,
            _ => panic!("carta sem habilidade ativada: {:?}", out.def.abilities),
        }
    }

    /// Recorte de Dryad Greenseeker (texto real, 29/08/2026): prova que "it"
    /// vira `ObjRef::Remembered(0)` — a carta que a PRIMEIRA frase olhou —, e
    /// não o sujeito da habilidade (que `static_ability::parse_condition`
    /// leria em qualquer outro "it's"). Sem esta separação a carta compilaria
    /// perguntando se a PRÓPRIA Dryad Greenseeker é um terreno, nunca true, e
    /// a habilidade nunca dispararia — errado em silêncio, não por recusa.
    #[test]
    fn land_card_gate_reads_the_remembered_card_not_the_source() {
        let out = compile_card(
            &creature(
                "Probe Dryad Greenseeker",
                "{T}: Look at the top card of your library. If it's a land card, you may reveal it and put it into your hand.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = activated_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", activated_effect(&out));
        };
        assert_eq!(steps.len(), 2, "{steps:?}");
        assert_eq!(
            steps[0],
            Effect::RevealTopOfLibrary { count: Value::Const(1), player: PlayerRef::You }
        );
        let Effect::Conditional { cond, then_do, else_do: None } = &steps[1] else {
            panic!("esperava Conditional, veio {:?}", steps[1]);
        };
        assert_eq!(*cond, Condition::Matches(ObjRef::Remembered(0), Filter::HasType(CardType::Land)));
        assert_eq!(
            **then_do,
            Effect::May {
                do_: Box::new(Effect::ReturnToHand { target: ObjRef::Remembered(0) }),
                prompt: "reveal it and put it into your hand".to_string(),
            }
        );
    }

    /// Recorte de Frost Augur: "snow" é supertipo (CR 205.4g), não tipo —
    /// prova que o mesmo sintagma de `search::search_noun_phrase` (já usado
    /// por "search your library for a snow card") fecha os dois léxicos sem
    /// duplicar a leitura de tipo.
    #[test]
    fn snow_card_gate_uses_supertype() {
        let out = compile_card(
            &creature(
                "Probe Frost Augur",
                "{S}, {T}: Look at the top card of your library. If it's a snow card, you may reveal it and put it into your hand.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = activated_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", activated_effect(&out));
        };
        let Effect::Conditional { cond, .. } = &steps[1] else {
            panic!("esperava Conditional, veio {:?}", steps[1]);
        };
        // `search_noun_phrase("snow")` reprova sozinho ("snow" é adjetivo, não
        // substantivo) e cai no mesmo truque de recompor "snow card" que a
        // busca já usa para "nonland" — daí o `Any` extra do substantivo
        // reposto, semanticamente um "E" neutro.
        assert_eq!(
            *cond,
            Condition::Matches(
                ObjRef::Remembered(0),
                Filter::And(vec![Filter::HasSupertype(Supertype::Snow), Filter::Any])
            )
        );
    }

    /// Recorte de Narset Transcendent: "noncreature, nonland" são dois
    /// adjetivos coordenados por vírgula, SEM substantivo — prova que o
    /// truque de recompor "\<sintagma\> card" dentro de
    /// `search::search_noun_phrase` (a mesma leitura de "a nonland card" na
    /// busca) também fecha para a cláusula de olhar o topo.
    #[test]
    fn noncreature_nonland_gate_compiles() {
        let out = compile_card(
            &creature(
                "Probe Narset",
                "{T}: Look at the top card of your library. If it's a noncreature, nonland card, you may reveal it and put it into your hand.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Effect::Sequence(steps) = activated_effect(&out) else {
            panic!("esperava Sequence, veio {:?}", activated_effect(&out));
        };
        let Effect::Conditional { cond, .. } = &steps[1] else {
            panic!("esperava Conditional, veio {:?}", steps[1]);
        };
        // Mesmo truque de recomposição de `search_noun_phrase` que o teste do
        // Frost Augur documenta: "noncreature, nonland" sozinho não tem
        // substantivo (os dois são só adjetivo), a tentativa nua reprova, e a
        // recomposta ("... card") entra com o "card" da ÚLTIMA parcela virando
        // `Any` aninhado em vez de solto — mesma semântica, forma mais
        // verbosa.
        assert_eq!(
            *cond,
            Condition::Matches(
                ObjRef::Remembered(0),
                Filter::And(vec![
                    Filter::Not(Box::new(Filter::HasType(CardType::Creature))),
                    Filter::And(vec![Filter::Not(Box::new(Filter::HasType(CardType::Land))), Filter::Any]),
                ])
            )
        );
    }

    /// TRAVA A RECUSA — recorte de Sarinth Steelseeker: a cláusula extra "If
    /// you don't put the card into your hand, you may put it into your
    /// graveyard." pede mover a carta LEMBRADA (não a mão) para o cemitério —
    /// `Effect::DiscardObject` exige a carta estar na mão
    /// (`engine/turn.rs::discard_card`) e não há outro efeito genérico de
    /// cemitério por `ObjRef` — ver o comentário de
    /// `effect_player::reveal_top_card_if_type`. A carta continua reprovando
    /// pelo motivo de sempre, não vira metade da habilidade.
    #[test]
    fn trailing_graveyard_fallback_still_rejects() {
        let out = compile_card(
            &creature(
                "Probe Sarinth",
                "Whenever an artifact you control enters, look at the top card of your library. If it's a land card, you may reveal it and put it into your hand. If you don't put the card into your hand, you may put it into your graveyard.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }

    /// TRAVA A RECUSA — a família "put them back in any order" (Ponder e
    /// afins) não pode acidentalmente casar com este novo reconhecedor: o
    /// sufixo exigido (`", you may reveal it and put it into your hand"`) não
    /// bate, `reveal_top_card_if_type` devolve `Ok(None)` e `if_then` segue
    /// para o caminho genérico, que também não fecha. Mesma carta que
    /// `effect_player::tests::olhar_com_clausula_depois_nao_fecha` já prova
    /// no nível da frase isolada; aqui de ponta a ponta.
    #[test]
    fn put_them_back_in_any_order_still_rejects() {
        let out = compile_card(
            &creature(
                "Probe Ponder",
                "Look at the top three cards of your library, then put them back in any order. You may shuffle. Draw a card.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }
}


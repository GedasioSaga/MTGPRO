//! Corpo das **fichas predefinidas** (CR 111.4).
//!
//! Treasure, Gold, Food, Clue, Blood, Lander, Mutagen e Shard são fichas cujo
//! corpo é fixado pelas regras, não pelo texto da carta que as cria. A carta
//! quase sempre diz só quantas — "create a Treasure token" não conta o que um
//! Treasure faz —, e o lembrete entre parênteses que às vezes acompanha é
//! removido antes de o compilador ver a frase. Por isso o corpo mora aqui e
//! não é lido do texto: ler do texto erraria justamente na maioria das
//! cartas, que não o descreve.
//!
//! Espelha `cards/tokens.lua`. As duas fontes precisam concordar porque o
//! motor não distingue ficha vinda de Lua de ficha vinda do compilador.

use mtg_core::card::{
    Ability, ActivatedAbility, ManaAbility, ManaProduction, ReplacementAbility, ReplacementEvent,
};
use mtg_core::ir::{
    Condition, Cost, Effect, Filter, Keyword, ObjRef, PlayerRef, SearchDest, TargetSpec,
    TimingRestriction, TokenSpec, Value,
};
use mtg_core::mana::ManaSymbol;
use mtg_core::types::{CardType, CounterKind, Supertype, TypeLine};

use crate::parse::Parsed;

use super::ability::parse_permanent_paragraph;
use super::keyword::parse_keyword_line;
use super::selector::parse_object_phrase;
use super::targets::Targets;
use super::text::capitalize;

/// Habilidade citada entre aspas para a ficha que o efeito acabou de criar
/// (CR 111.4): "create a ... token with "<habilidade>"".
///
/// O texto dentro das aspas é parágrafo de permanente comum — a MESMA
/// gramática que [`parse_permanent_paragraph`] já lê para toda carta do
/// catálogo (rodada 16, 30/08/2026: o que faltava não era capacidade nova, era
/// recursar para dentro da citação em vez de tratar a frase inteira como
/// opaca). A única tradução que cabe aqui é "this token": dentro da citação
/// ela se refere à PRÓPRIA ficha, nunca à carta que a criou (a ficha é objeto
/// distinto e vive numa `TokenSpec` separada), então vira `~` — o mesmo
/// símbolo de autorreferência que qualquer outro parágrafo de permanente já
/// usa, e que faz `Filter::IsSelf`/`ObjRef::This` resolverem contra a ficha
/// quando a habilidade executa nela.
///
/// `None` quando `list` não é uma citação única e fechada — duas citações
/// coladas, ou texto sobrando depois do fecha-aspas (cauda de restrição de
/// ativação, por exemplo). Compilar um recorte mutilado arriscaria produzir a
/// habilidade errada calada; devolver `None` deixa o chamador cair no caminho
/// de recusa de sempre.
pub(super) fn parse_quoted_ability(list: &str) -> Option<Parsed<Vec<Ability>>> {
    let quoted = list.trim().strip_prefix('"')?.strip_suffix('"')?;
    compile_quoted(quoted)
}

/// "with flying and "this token can't block."" / "with toxic 1 and "this
/// token can't block."" — palavra-chave (ou lista delas) e habilidade citada
/// somadas na MESMA cauda, ligadas pelo "and" que o oráculo também usa para
/// fechar lista de palavra-chave.
///
/// Medido em 30/08/2026, depois da primeira versão de [`parse_quoted_ability`]
/// entrar: 12 cartas do catálogo têm exatamente esta forma composta e nenhuma
/// das duas funções sozinha a alcança — a citação sozinha reprova porque
/// `list` não começa em `"`, e a lista de palavra-chave sozinha reprova
/// porque `list` carrega uma aspa no meio.
///
/// O corte é pelo ÚLTIMO " and \"" da linha: é ali, e só ali, que a forma
/// garante que o que sobra depois é uma citação inteira e fechada. Cortar no
/// primeiro " and " colocaria pedaço de citação (que também usa "and" por
/// dentro, como em gatilho com duas cláusulas) do lado da lista de
/// palavra-chave, e a lista reprovaria por um item que não é palavra-chave.
///
/// `None` sempre que a forma não fechar limpo dos dois lados — cabeça que não
/// é lista de palavra-chave válida, ou cauda que não é citação única. Como em
/// [`parse_quoted_ability`], meio reconhecido não é a resposta: o chamador cai
/// no caminho de recusa de sempre.
pub(super) fn parse_keyword_and_quoted_ability(
    list: &str,
) -> Option<(Vec<Keyword>, Parsed<Vec<Ability>>)> {
    // A citação pura já tem função própria; chegar aqui com `list` começando
    // em aspas seria o mesmo corte de novo, com um "and" a menos de contexto.
    if list.trim_start().starts_with('"') {
        return None;
    }
    let cut = list.rfind(" and \"")?;
    let head = list[..cut].trim_end_matches(',').trim();
    let tail = &list[cut + " and ".len()..];
    if head.is_empty() {
        return None;
    }
    let keywords = parse_keyword_line(head)?;
    let quoted = tail.strip_prefix('"')?.strip_suffix('"')?;
    let abilities = compile_quoted(quoted)?;
    Some((keywords, abilities))
}

/// Habilidade citada entre aspas concedida a um permanente que JÁ EXISTE em
/// campo (rodada 17, CR 613.6) — "Enchanted creature has "<ability>".",
/// "Equipped creature has "<ability>".", "Target creature gains "<ability>"
/// until end of turn." Irmã de [`parse_quoted_ability`] (que compila o corpo
/// de uma FICHA nova), mas sem a troca "this token" -> "~": aqui o texto já
/// chega com "~" pronto, porque `text::SELF_PHRASES` normaliza "this
/// creature"/"this permanent"/"this land"/"this artifact" no oráculo INTEIRO
/// antes de qualquer reconhecedor rodar (ver o cabeçalho de `compile/text.rs`)
/// — refazer a troca aqui seria inócuo na pior hipótese, nunca necessário.
///
/// `None` pela mesma razão de [`parse_quoted_ability`]: `list` que não é uma
/// citação única e fechada, ou corpo vazio.
pub(super) fn parse_granted_ability(list: &str) -> Option<Parsed<Vec<Ability>>> {
    let quoted = list.trim().strip_prefix('"')?.strip_suffix('"')?;
    if quoted.contains('"') {
        return None;
    }
    let body = quoted.trim_end_matches('.').trim();
    if body.is_empty() {
        return None;
    }
    let original = capitalize(body);
    Some(parse_permanent_paragraph(body, &original))
}

/// Núcleo compartilhado por [`parse_quoted_ability`] e
/// [`parse_keyword_and_quoted_ability`]: recebe o texto JÁ sem as aspas
/// externas e devolve o `Vec<Ability>` que ele compila, ou `None` quando o
/// recorte em si é suspeito (aspa sobrando, corpo vazio) — antes mesmo de
/// tentar compilar.
fn compile_quoted(quoted: &str) -> Option<Parsed<Vec<Ability>>> {
    // Duas citações no mesmo "with" ("with "A." and "B."") deixariam uma aspa
    // solta no meio do recorte depois do strip do chamador — sinal de forma
    // composta que este reconhecedor não decompõe. Melhor recusar do que
    // compilar texto com aspa sobrando.
    if quoted.contains('"') {
        return None;
    }
    let body = quoted.trim_end_matches('.').trim();
    if body.is_empty() {
        return None;
    }
    let lower = body.replace("this token", "~");
    let original = capitalize(&lower);
    Some(parse_permanent_paragraph(&lower, &original))
}

/// Planta da ficha cujo nome aparece na frase, em minúsculas.
///
/// `None` para nome desconhecido: quem chama devolve `Unsupported` em vez de
/// inventar uma ficha 0/0 muda.
pub(super) fn predefined(name: &str) -> Option<TokenSpec> {
    // "create a tapped Treasure token" (Gemcutter Buccaneer, Long-Bodied Grey
    // Dog e outras): o adjetivo "tapped" nunca faz parte do NOME da ficha —
    // é a mesma cláusula de entrada de CR 614.1 que `replacement::enters_tapped`
    // reconhece em permanente comum, só que aqui construída direto, porque a
    // ficha nunca passa pelo texto de oráculo daquele reconhecedor (o corpo
    // dela é fixado pelas regras, não lido de um parágrafo). Recursivo para
    // que QUALQUER ficha predefinida ganhe "entra virada" de graça, em vez de
    // duplicar cada corpo com e sem a substituição.
    if let Some(base) = name.strip_prefix("tapped ") {
        let mut spec = predefined(base)?;
        spec.abilities
            .push(Ability::Replacement(ReplacementAbility {
                event: ReplacementEvent::EntersTapped,
                replacement: Effect::Nothing,
                text: "This token enters tapped.".to_string(),
            }));
        return Some(spec);
    }
    let spec = match name {
        "treasure" => artifact_token(
            "Treasure",
            vec![Ability::Mana(ManaAbility {
                cost: Cost::Composite(vec![Cost::Tap, Cost::Sacrifice(1, Filter::IsSelf)]),
                production: ManaProduction::AnyColor(1),
                restriction: Condition::always(),
                rider: None,
                uses_per_turn: None,
                text: "{T}, Sacrifice this artifact: Add one mana of any color.".to_string(),
            })],
        ),
        // Gold é a irmã mais simples do Treasure: mesma produção de mana de
        // qualquer cor, mas o custo NÃO tem {T} — só sacrifício. Compartilhar
        // o corpo do Treasure aqui erraria a ficha: um Gold pode ser
        // sacrificado no mesmo turno em que entra, sem summoning sickness
        // pesar, porque a habilidade não usa a marca de virar.
        "gold" => artifact_token(
            "Gold",
            vec![Ability::Mana(ManaAbility {
                cost: Cost::Sacrifice(1, Filter::IsSelf),
                production: ManaProduction::AnyColor(1),
                restriction: Condition::always(),
                rider: None,
                uses_per_turn: None,
                text: "Sacrifice this artifact: Add one mana of any color.".to_string(),
            })],
        ),
        "food" => artifact_token(
            "Food",
            vec![activated(
                Cost::Composite(vec![
                    Cost::Mana(vec![ManaSymbol::Generic(2)]),
                    Cost::Tap,
                    Cost::Sacrifice(1, Filter::IsSelf),
                ]),
                Effect::GainLife { amount: Value::c(3), player: PlayerRef::You },
                "{2}, {T}, Sacrifice this artifact: You gain 3 life.",
            )],
        ),
        "clue" => artifact_token(
            "Clue",
            vec![activated(
                Cost::Composite(vec![
                    Cost::Mana(vec![ManaSymbol::Generic(2)]),
                    Cost::Sacrifice(1, Filter::IsSelf),
                ]),
                Effect::DrawCards { count: Value::c(1), player: PlayerRef::You },
                "{2}, Sacrifice this artifact: Draw a card.",
            )],
        ),
        "blood" => artifact_token(
            "Blood",
            vec![activated(
                Cost::Composite(vec![
                    Cost::Mana(vec![ManaSymbol::Generic(1)]),
                    Cost::Tap,
                    Cost::Discard(1, Filter::Any),
                    Cost::Sacrifice(1, Filter::IsSelf),
                ]),
                Effect::DrawCards { count: Value::c(1), player: PlayerRef::You },
                "{1}, {T}, Discard a card, Sacrifice this artifact: Draw a card.",
            )],
        ),
        "lander" => artifact_token(
            "Lander",
            vec![activated(
                Cost::Composite(vec![
                    Cost::Mana(vec![ManaSymbol::Generic(2)]),
                    Cost::Tap,
                    Cost::Sacrifice(1, Filter::IsSelf),
                ]),
                // O "then shuffle" do texto é parte do efeito: sem ele a ficha
                // buscava e deixava a biblioteca na ordem (o Forge embaralha).
                Effect::Sequence(vec![
                    Effect::SearchLibrary {
                        count: Value::c(1),
                        filter: Filter::And(vec![
                            Filter::HasSupertype(Supertype::Basic),
                            Filter::HasType(CardType::Land),
                        ]),
                        player: PlayerRef::You,
                        dest: SearchDest::Battlefield { tapped: true },
                    },
                    Effect::ShuffleLibrary { player: PlayerRef::You },
                ]),
                "{2}, {T}, Sacrifice this artifact: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
            )],
        ),
        // Mutagen é o único corpo predefinido cuja habilidade tem alvo. O
        // `Targets` que ela usa é criado e descartado AQUI, isolado do
        // `Targets` da carta que criou a ficha: as duas listas de alvo nunca
        // se misturam, porque pertencem a habilidades diferentes — uma da
        // carta, outra da ficha que a carta produziu.
        "mutagen" => {
            let (targets, target) = mutagen_target()?;
            artifact_token(
                "Mutagen",
                vec![Ability::Activated(ActivatedAbility {
                    cost: Cost::Composite(vec![
                        Cost::Mana(vec![ManaSymbol::Generic(1)]),
                        Cost::Tap,
                        Cost::Sacrifice(1, Filter::IsSelf),
                    ]),
                    targets,
                    effect: Effect::AddCounters {
                        target,
                        kind: CounterKind::PlusOnePlusOne,
                        count: Value::c(1),
                    },
                    timing: TimingRestriction::Sorcery,
                    restriction: Condition::always(),
                    uses_per_turn: None,
                    loyalty_change: None,
                    text: "{1}, {T}, Sacrifice this artifact: Put a +1/+1 counter on target creature. Activate only as a sorcery.".to_string(),
                })],
            )
        }
        "shard" => enchantment_token(
            "Shard",
            vec![activated(
                Cost::Composite(vec![
                    Cost::Mana(vec![ManaSymbol::Generic(2)]),
                    Cost::Sacrifice(1, Filter::IsSelf),
                ]),
                Effect::Sequence(vec![
                    Effect::Scry { count: Value::c(1), player: PlayerRef::You },
                    Effect::DrawCards { count: Value::c(1), player: PlayerRef::You },
                ]),
                "{2}, Sacrifice this token: Scry 1, then draw a card.",
            )],
        ),
        // Powerstone e Vibranium ficam de fora de propósito (28/08/2026,
        // medido: 19+4 cartas). As duas têm "{T}: Add {C}. This mana can't be
        // spent to cast a nonartifact spell.", e a restrição não é decorativa
        // — é a diferença entre a ficha e um Mox liso. `ManaPool` (mana.rs)
        // não guarda de onde cada mana veio nem o que ele pode pagar; sem
        // isso, compilar só o "{T}: Add {C}" deixaria o bot gastar aquele
        // mana em qualquer mágica, folga que a carta impressa não dá. Pedido
        // de IR: um jeito de o pool lembrar mana com restrição de gasto (e
        // `resolve_effect`/`cast` de checá-la), do mesmo tipo que
        // `Effect::AddManaRestricted`/`ColorPool` já fazem para a COR — aqui a
        // restrição é sobre o TIPO da mágica paga, não a cor produzida.
        //
        // Map fica de fora pelo mesmo motivo que qualquer carta com Explorar:
        // "{1}, {T}, Sacrifice: Target creature you control explores" (5
        // cartas) não tem `Effect` nenhum para CR 701.51 (virar a carta do
        // topo, e condicionalmente comprar ou pôr +1/+1). Pedido de IR:
        // `Effect::Explore`.
        //
        // Incubator fica de fora porque a ficha se TRANSFORMA num Construct
        // cujo P/T nasce da contagem de marcadores +1/+1 que ela já tinha —
        // `TokenSpec` não carrega uma segunda face (nem `Effect::Transform`
        // sabe onde achar uma), e inventar o P/T final sem essa face seria
        // imprimir uma ficha diferente.
        //
        // Junk (4 cartas) fica de fora porque a habilidade é "exile the top
        // card of your library. You may play that card this turn" — nenhum
        // `Effect` do IR modela "jogável fora da mão até o fim do turno"
        // (impulso de compra). O motivo agregado é grande no relatório
        // ("frase 'search your library and/or graveyard for'" e vizinhos
        // deste mesmo formato aparecem em dezenas de outras cartas fora de
        // ficha), então este é o pedido de IR de maior alcance dos quatro.
        _ => return None,
    };
    Some(spec)
}

/// O par (specs, alvo) da única habilidade ativada de Mutagen.
///
/// Vive em função própria, e não inline no `match`, porque `ObjRef::Target`
/// só é válido junto da lista de `TargetSpec` que o gerou — construir os dois
/// juntos aqui impede que um dia se copie o índice sem copiar a lista.
/// Devolve `None` se o sintagma não compilar, em vez de entrar em pânico: o
/// gate de clippy deste projeto proíbe `expect` fora de teste, e a alternativa
/// honesta ao pânico não é espalhar `Result` — é a ficha simplesmente não
/// existir, que é o que `predefined` já sabe dizer.
fn mutagen_target() -> Option<(Vec<TargetSpec>, ObjRef)> {
    let mut t = Targets::default();
    let target = parse_object_phrase("target creature", &mut t).ok()?;
    Some((t.specs, target))
}

/// Encantamento sem P/T e sem tipo de criatura: mesma forma de
/// [`artifact_token`], só trocando o tipo — Shard é a única ficha predefinida
/// que as regras imprimem como encantamento, não artefato.
fn enchantment_token(name: &str, abilities: Vec<Ability>) -> TokenSpec {
    TokenSpec {
        name: name.to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Enchantment],
            subtypes: vec![name.to_string()],
        },
        abilities,
        ..Default::default()
    }
}

/// Artefato incolor sem P/T: 0/0 nunca é morto pela ação baseada em estado
/// porque a SBA de resistência só olha criatura.
fn artifact_token(name: &str, abilities: Vec<Ability>) -> TokenSpec {
    TokenSpec {
        name: name.to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Artifact],
            subtypes: vec![name.to_string()],
        },
        abilities,
        ..Default::default()
    }
}

fn activated(cost: Cost, effect: Effect, text: &str) -> Ability {
    Ability::Activated(ActivatedAbility {
        cost,
        targets: Vec::new(),
        effect,
        timing: TimingRestriction::Instant,
        restriction: Condition::always(),
        uses_per_turn: None,
        loyalty_change: None,
        text: text.to_string(),
    })
}

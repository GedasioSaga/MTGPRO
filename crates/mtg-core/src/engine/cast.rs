//! Legalidade de lançamento, ativação de habilidades e pagamento de custos.
//!
//! CR 117 (prioridade), CR 601 (lançar mágica), CR 602 (ativar habilidade),
//! CR 202 (custo de mana), CR 605 (habilidade de mana).
//!
//! O casamento de mana é resolvido como emparelhamento bipartido máximo:
//! cada "pip" do custo é um requisito, cada mana disponível (pool ou fonte
//! não usada) é uma unidade. Emparelhamento máximo é exato — heurística
//! gulosa erra em custos como {W}{U}{B} com duas terras duais e uma Ilha.
use std::sync::Arc;

use super::query::{self, EvalCtx};
use super::{commander, derived, layers, resolve, stack, turn, Game};
use crate::action::{Action, ActionError, ManaSourceChoice, Request, TargetChoice};
use crate::card::{Ability, CardDef, ManaProduction, StaticMod};
use crate::event::GameEvent;
use crate::ids::{AbilityRef, ObjectId, PlayerId};
use crate::ir::{Cost, Effect, Filter, Keyword, TargetSpec, TimingRestriction};
use crate::mana::{Color, ColorSet, ManaSymbol};
use crate::types::{CardType, CounterKind, Supertype};
use crate::view::MatchEvent;
use crate::zone::{ZoneId, ZoneKind};

/// Teto de combinações de alvo geradas por mágica/habilidade. Acima disso a
/// árvore de decisão explode sem ganho tático real para o bot.
const MAX_TARGET_COMBOS: usize = 40;
/// Teto de X enumerado. X maior que isso nunca é decisivo em jogo automático.
const MAX_X: u32 = 10;
/// Teto de pips num custo. Custo maior que isso é considerado impagável.
const MAX_REQS: usize = 64;
/// Teto de combinações de pagamento alternativo ({2/W}, {W/P}).
const MAX_SPECIAL_COMBOS: usize = 64;
/// Vida paga por símbolo Phyrexian (CR 107.4d).
const PHYREXIAN_LIFE: i32 = 2;
/// Genérico pago no lugar da cor num símbolo monohíbrido (CR 107.4e).
const MONOHYBRID_GENERIC: u8 = 2;

// ---------------------------------------------------------------------------
// Disponibilidade de mana
// ---------------------------------------------------------------------------

/// Resumo do mana que o jogador consegue produzir agora.
#[derive(Debug, Clone, Default)]
pub struct ManaAvailability {
    /// Mana que só sai de uma cor específica, na ordem de `Color::ALL`.
    pub by_color: [u16; 5],
    /// Fontes capazes de produzir mais de uma cor — coringas.
    pub any_color: u16,
    pub colorless: u16,
    pub total: u16,
}

// ---------------------------------------------------------------------------
// Modelo interno de mana
// ---------------------------------------------------------------------------

/// O que uma unidade de mana pode virar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Produce {
    colors: ColorSet,
    colorless: bool,
}

impl Produce {
    fn fixed(c: Color) -> Self {
        Produce { colors: ColorSet::single(c), colorless: false }
    }
    fn generic_colorless() -> Self {
        Produce { colors: ColorSet::COLORLESS, colorless: true }
    }
    fn any() -> Self {
        Produce {
            colors: Color::ALL.iter().fold(ColorSet::COLORLESS, |a, c| a.union(ColorSet::single(*c))),
            colorless: false,
        }
    }
    fn flexibility(self) -> u32 {
        self.colors.count() + u32::from(self.colorless)
    }
}

/// Uma unidade individual de mana disponível: 1 mana concreto.
#[derive(Debug, Clone, Copy)]
struct Unit {
    source: ObjectId,
    ability: u16,
    produce: Produce,
    snow: bool,
    from_pool: bool,
}

/// Habilidade de mana concreta encontrada no campo.
#[derive(Debug, Clone)]
struct SourceInfo {
    object: ObjectId,
    ability: u16,
    snow: bool,
    /// Uma entrada por mana produzido.
    units: Vec<Produce>,
    /// `Some(n)` quando produz n mana de **uma mesma** cor escolhida na hora.
    same_color_group: Option<u8>,
    /// Cores que a cor única do grupo pode assumir.
    ///
    /// `group_color_options` enumera as cinco cores sem saber de onde vieram as
    /// fontes, o que basta para `AnyColor(n)`. Uma produção restrita ("n mana
    /// de uma mesma cor que ... poderia produzir") aceita menos: sem este
    /// recorte o solucionador acharia que a fonte produz uma cor que a carta
    /// não produz, e prometeria um pagamento ilegal.
    group_allowed: ColorSet,
}

impl SourceInfo {
    fn flexibility(&self) -> u32 {
        self.units.iter().map(|u| u.flexibility()).sum()
    }
}

/// O que uma `ManaProduction` vira depois de avaliada contra o jogo.
#[derive(Debug, Clone)]
struct Production {
    units: Vec<Produce>,
    same_color_group: Option<u8>,
    group_allowed: ColorSet,
}

impl Production {
    fn plain(units: Vec<Produce>) -> Self {
        Production { units, same_color_group: None, group_allowed: query::ALL_COLORS }
    }
    /// Produção que não coloca mana nenhum no pool — cardápio de cores vazio.
    fn none() -> Self {
        Production::plain(Vec::new())
    }
}

/// O que um pip do custo aceita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Accept {
    /// Genérico: qualquer mana serve (CR 107.4).
    Generic,
    /// {C}: só mana incolor.
    Colorless,
    /// Uma das cores do conjunto.
    Colors(ColorSet),
}

#[derive(Debug, Clone, Copy)]
struct Req {
    accept: Accept,
    /// {S} exige mana produzido por permanente com o supertipo Neve.
    snow: bool,
}

/// Decisões tomadas sobre símbolos com pagamento alternativo, mais as
/// ativações necessárias. Precisa sobreviver do cálculo até o débito.
#[derive(Debug, Clone, Default)]
struct ManaSolution {
    activations: Vec<ManaSourceChoice>,
    /// Índices (na lista de símbolos) de Phyrexian pagos com vida.
    life_symbols: Vec<usize>,
    /// Índices de monohíbridos pagos como genérico.
    generic_symbols: Vec<usize>,
}

impl ManaSolution {
    fn life_cost(&self) -> i32 {
        self.life_symbols.len() as i32 * PHYREXIAN_LIFE
    }
}

// ---------------------------------------------------------------------------
// Leitura auxiliar de estado (sem panic)
// ---------------------------------------------------------------------------

/// `GameState::zone` entra em pânico se a zona não existir; aqui não.
fn zone_objects(game: &Game, z: ZoneId) -> Vec<ObjectId> {
    game.state
        .zones
        .get(&(z.kind, z.owner.map_or(u8::MAX, |p| p.0)))
        .map(|zone| zone.objects.clone())
        .unwrap_or_default()
}

fn card_of(game: &Game, obj: ObjectId) -> Option<crate::ids::CardDefId> {
    game.state.object(obj).map(|o| o.card)
}

/// Face que o objeto mostra agora. Zero para objeto que não existe mais:
/// inventar face para um objeto ausente esconderia o bug em vez de mostrá-lo.
fn face_of(game: &Game, obj: ObjectId) -> u8 {
    game.state.object(obj).map_or(0, |o| o.face)
}

/// Definição de uma face específica de um objeto.
fn face_def(game: &Game, obj: ObjectId, face: u8) -> Option<&CardDef> {
    game.db.face(card_of(game, obj)?, face)
}

fn life_of(game: &Game, player: PlayerId) -> i32 {
    game.state
        .players
        .get(player.index())
        .map(|p| p.life)
        .unwrap_or(0)
}

fn ctx_for(source: Option<ObjectId>, controller: PlayerId, x: u32) -> EvalCtx {
    EvalCtx { source, controller, x, ..EvalCtx::default() }
}

/// Chave total sobre `TargetChoice` — a lista de alvos precisa ser estável
/// entre execuções para que a semente reproduza a partida.
fn target_key(t: &TargetChoice) -> (u8, u32) {
    match t {
        TargetChoice::Object(o) => (0, o.0),
        TargetChoice::Player(p) => (1, u32::from(p.0)),
    }
}

// ---------------------------------------------------------------------------
// Custos: decomposição
// ---------------------------------------------------------------------------

/// Separa a parte de mana (agregada) das demais partes de um custo composto.
fn flatten_cost<'a>(cost: &'a Cost, symbols: &mut Vec<ManaSymbol>, parts: &mut Vec<&'a Cost>) {
    match cost {
        Cost::Mana(s) => symbols.extend(s.iter().copied()),
        Cost::Composite(inner) => {
            for c in inner {
                flatten_cost(c, symbols, parts);
            }
        }
        Cost::Free => {}
        other => parts.push(other),
    }
}

fn split_cost(cost: &Cost) -> (Vec<ManaSymbol>, Vec<&Cost>) {
    let mut symbols = Vec::new();
    let mut parts = Vec::new();
    flatten_cost(cost, &mut symbols, &mut parts);
    (symbols, parts)
}

/// CR 302.6 — criatura com enjoo de invocação não pode usar custo de {T}.
fn cost_taps_source(cost: &Cost) -> bool {
    match cost {
        Cost::Tap => true,
        Cost::Composite(parts) => parts.iter().any(cost_taps_source),
        _ => false,
    }
}

/// Vida comprometida pelas partes não-mana, para o Phyrexian não gastar duas vezes.
fn committed_life(game: &Game, player: PlayerId, source: Option<ObjectId>, parts: &[&Cost]) -> i32 {
    let ctx = ctx_for(source, player, 0);
    parts
        .iter()
        .map(|c| match c {
            Cost::PayLife(v) => query::eval_value(game, v, &ctx).max(0),
            _ => 0,
        })
        .sum()
}

// ---------------------------------------------------------------------------
// Fontes de mana
// ---------------------------------------------------------------------------

/// Traduz uma produção de mana em unidades individuais.
fn production_units(
    game: &Game,
    obj: ObjectId,
    controller: PlayerId,
    prod: &ManaProduction,
) -> Production {
    match prod {
        ManaProduction::Fixed(symbols) => {
            let mut out = Vec::new();
            for s in symbols {
                match s {
                    ManaSymbol::Colored(c) | ManaSymbol::MonoHybrid(c) | ManaSymbol::Phyrexian(c) => {
                        out.push(Produce::fixed(*c))
                    }
                    ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => out.push(Produce {
                        colors: ColorSet::single(*a).union(ColorSet::single(*b)),
                        colorless: false,
                    }),
                    ManaSymbol::Colorless | ManaSymbol::Snow => out.push(Produce::generic_colorless()),
                    ManaSymbol::Generic(n) => {
                        out.extend(std::iter::repeat_n(Produce::generic_colorless(), *n as usize))
                    }
                    // X em produção não tem valor definido fora de resolução.
                    ManaSymbol::X => {}
                }
            }
            Production::plain(out)
        }
        ManaProduction::AnyColor(n) => {
            let n = (*n).max(1);
            let units = vec![Produce::any(); n as usize];
            Production {
                units,
                same_color_group: if n > 1 { Some(n) } else { None },
                group_allowed: query::ALL_COLORS,
            }
        }
        ManaProduction::OneOf(symbols) => {
            // Uma única unidade que pode virar qualquer uma das opções.
            let mut colors = ColorSet::COLORLESS;
            let mut colorless = false;
            for s in symbols {
                match s {
                    ManaSymbol::Colorless | ManaSymbol::Snow | ManaSymbol::Generic(_) => colorless = true,
                    other => colors = colors.union(other.colors()),
                }
            }
            Production::plain(vec![Produce { colors, colorless }])
        }
        ManaProduction::Dynamic { symbol, amount } => {
            let ctx = ctx_for(Some(obj), controller, 0);
            let n = query::eval_value(game, amount, &ctx).max(0) as usize;
            let p = match symbol {
                ManaSymbol::Colored(c) | ManaSymbol::MonoHybrid(c) | ManaSymbol::Phyrexian(c) => {
                    Produce::fixed(*c)
                }
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => Produce {
                    colors: ColorSet::single(*a).union(ColorSet::single(*b)),
                    colorless: false,
                },
                _ => Produce::generic_colorless(),
            };
            Production::plain(vec![p; n])
        }
        // CR 605.1a — habilidade de mana de cardápio restrito: Fellwar Stone,
        // Exotic Orchard, Reflecting Pool, Mox Amber.
        //
        // O cardápio é avaliado AGORA, contra o jogo, porque ele muda a cada
        // permanente que entra ou sai. Cardápio vazio devolve produção vazia, e
        // `collect_sources` descarta a fonte logo em seguida: uma fonte que não
        // produz mana nenhum não pode entrar no emparelhamento como coringa.
        ManaProduction::Restricted { count, pool } => {
            let ctx = ctx_for(Some(obj), controller, 0);
            let colors = query::color_pool(game, pool, &ctx);
            if colors.is_colorless() {
                return Production::none();
            }
            let n = (*count).max(1);
            Production {
                units: vec![Produce { colors, colorless: false }; n as usize],
                same_color_group: if n > 1 { Some(n) } else { None },
                group_allowed: colors,
            }
        }
    }
}

/// Habilidades de mana usáveis agora. Exclui as que exigem mana no custo:
/// resolvê-las exigiria recursão no solucionador, e o ganho tático é nulo
/// para os decks do simulador.
fn collect_sources(game: &Game, player: PlayerId, exclude: Option<ObjectId>) -> Vec<SourceInfo> {
    let mut out: Vec<SourceInfo> = Vec::new();
    let mut battlefield = zone_objects(game, ZoneId::BATTLEFIELD);
    battlefield.sort_unstable();

    for obj in battlefield {
        if Some(obj) == exclude {
            continue;
        }
        let Some(state) = game.state.object(obj) else { continue };
        if state.controller != player {
            continue;
        }
        let snow = layers::characteristics(game, obj)
            .map(|c| c.type_line.has_supertype(Supertype::Snow))
            .unwrap_or(false);

        for (index, ability) in crate::card::mana_abilities(&game.abilities_of(obj)) {
            let (mana_part, _) = split_cost(&ability.cost);
            if !mana_part.is_empty() {
                continue;
            }
            let ctx = ctx_for(Some(obj), player, 0);
            if !query::eval_condition(game, &ability.restriction, &ctx) {
                continue;
            }
            // Mesmo teto e mesmo contador da habilidade ativada (CR 602.5f): o
            // índice é o da habilidade dentro do objeto, então os dois tipos
            // dividem `ability_uses` sem colidir.
            if let Some(limit) = ability.uses_per_turn {
                if state.ability_uses.get(&(index as u16)).copied().unwrap_or(0) >= limit {
                    continue;
                }
            }
            // CR 302.6 — o PLANEJADOR tem de recusar exatamente a mesma fonte
            // que o executor (`activate_mana_ability`) vai recusar.
            //
            // Sem isto, criatura de mana recém-jogada entrava na lista como se
            // estivesse pronta. O desempate de `sort_by_key` abaixo é
            // `(flexibility, object.0)`, então um elfo de {G} com id BAIXO
            // ficava à frente de uma floresta de {G} com id alto, `match_all`
            // gastava o único pip nele, e `activate_mana_ability` recusava na
            // hora de executar. `pay_mana` não replaneja: o pool ficava vazio
            // e o lançamento caía com "pool insuficiente após ativar fontes".
            //
            // Achado JOGANDO em 30/08/2026, turno 3 de um Commander: Fyndhorn
            // Elves recém-descido ao lado de uma Forest desvirada, e o motor
            // recusando um custo de {G} que a Forest pagava sozinha. A
            // impressão digital estava no próprio cardápio — ele oferecia
            // "Ativar Forest (mana)" e NÃO "Ativar Fyndhorn Elves (mana)",
            // porque `collect_mana_activation_actions` já aplicava o enjoo e
            // só este ponto tinha ficado de fora.
            if enjoo_impede_o_custo(game, obj, &ability.cost) {
                continue;
            }
            if !can_pay_from(game, player, Some(obj), &ability.cost, 0) {
                continue;
            }
            let production = production_units(game, obj, player, &ability.production);
            if production.units.is_empty() {
                continue;
            }
            out.push(SourceInfo {
                object: obj,
                ability: index as u16,
                snow,
                units: production.units,
                same_color_group: production.same_color_group,
                group_allowed: production.group_allowed,
            });
        }
    }

    // Menos flexível primeiro: gastar a Floresta antes da terra dual.
    out.sort_by_key(|s| (s.flexibility(), s.object.0, s.ability));
    out
}

fn pool_units(game: &Game, player: PlayerId) -> Vec<Unit> {
    let mut out = Vec::new();
    let Some(p) = game.state.players.get(player.index()) else { return out };
    for c in Color::ALL {
        for _ in 0..p.mana_pool.colored[c.index()] {
            out.push(Unit {
                source: ObjectId::NONE,
                ability: 0,
                produce: Produce::fixed(c),
                snow: false,
                from_pool: true,
            });
        }
    }
    for _ in 0..p.mana_pool.colorless {
        out.push(Unit {
            source: ObjectId::NONE,
            ability: 0,
            produce: Produce::generic_colorless(),
            snow: false,
            from_pool: true,
        });
    }
    out
}

/// Unidades das fontes, com as cores dos grupos "n de uma cor só" já fixadas.
fn source_units(infos: &[SourceInfo], group_colors: &[Color]) -> Vec<Unit> {
    let mut out = Vec::new();
    let mut group_idx = 0usize;
    for info in infos {
        let fixed = if info.same_color_group.is_some() {
            let c = group_colors.get(group_idx).copied();
            group_idx += 1;
            c
        } else {
            None
        };
        // Cor de grupo fora do cardápio da fonte: a fonte não produz NADA nessa
        // hipótese, e não "produz outra coisa". Emitir unidade aqui prometeria
        // um pagamento que `produced_mana` não consegue honrar; pular deixa
        // `group_color_options` continuar a enumeração e achar a cor certa.
        if fixed.is_some_and(|c| !info.group_allowed.contains(c)) {
            continue;
        }
        for produce in &info.units {
            out.push(Unit {
                source: info.object,
                ability: info.ability,
                produce: fixed.map(Produce::fixed).unwrap_or(*produce),
                snow: info.snow,
                from_pool: false,
            });
        }
    }
    out
}

pub fn available_mana(game: &Game, player: PlayerId) -> ManaAvailability {
    let infos = collect_sources(game, player, None);
    let mut units = pool_units(game, player);
    units.extend(source_units(&infos, &[]));

    let mut avail = ManaAvailability::default();
    for u in &units {
        avail.total = avail.total.saturating_add(1);
        if u.produce.flexibility() >= 2 {
            avail.any_color = avail.any_color.saturating_add(1);
        } else if u.produce.colorless {
            avail.colorless = avail.colorless.saturating_add(1);
        } else if let Some(c) = u.produce.colors.iter().next() {
            avail.by_color[c.index()] = avail.by_color[c.index()].saturating_add(1);
        }
    }
    avail
}

// ---------------------------------------------------------------------------
// Emparelhamento pip x mana
// ---------------------------------------------------------------------------

fn unit_satisfies(u: &Unit, r: &Req) -> bool {
    if r.snow && !u.snow {
        return false;
    }
    match r.accept {
        Accept::Generic => true,
        Accept::Colorless => u.produce.colorless,
        Accept::Colors(set) => u.produce.colors.intersects(set),
    }
}

fn augment(
    req: usize,
    reqs: &[Req],
    units: &[Unit],
    seen: &mut [bool],
    unit_of_req: &mut [usize],
    req_of_unit: &mut [usize],
) -> bool {
    for (i, u) in units.iter().enumerate() {
        if seen[i] || !unit_satisfies(u, &reqs[req]) {
            continue;
        }
        seen[i] = true;
        let holder = req_of_unit[i];
        if holder == usize::MAX || augment(holder, reqs, units, seen, unit_of_req, req_of_unit) {
            req_of_unit[i] = req;
            unit_of_req[req] = i;
            return true;
        }
    }
    false
}

/// Emparelhamento máximo (Kuhn). `Some` só quando **todo** pip foi coberto.
fn match_all(reqs: &[Req], units: &[Unit]) -> Option<Vec<usize>> {
    if reqs.len() > units.len() {
        return None;
    }
    let mut unit_of_req = vec![usize::MAX; reqs.len()];
    let mut req_of_unit = vec![usize::MAX; units.len()];
    for r in 0..reqs.len() {
        let mut seen = vec![false; units.len()];
        if !augment(r, reqs, units, &mut seen, &mut unit_of_req, &mut req_of_unit) {
            return None;
        }
    }
    Some(unit_of_req)
}

/// Traduz símbolos em pips, dadas as decisões sobre Phyrexian/monohíbrido.
fn build_reqs(
    symbols: &[ManaSymbol],
    x: u32,
    life_symbols: &[usize],
    generic_symbols: &[usize],
) -> Option<Vec<Req>> {
    let mut reqs: Vec<Req> = Vec::new();
    macro_rules! push {
        ($accept:expr, $snow:expr) => {
            reqs.push(Req { accept: $accept, snow: $snow })
        };
    }

    for (i, s) in symbols.iter().enumerate() {
        match s {
            ManaSymbol::Generic(n) => {
                for _ in 0..*n {
                    push!(Accept::Generic, false);
                }
            }
            ManaSymbol::X => {
                for _ in 0..x {
                    push!(Accept::Generic, false);
                }
            }
            ManaSymbol::Colored(c) => push!(Accept::Colors(ColorSet::single(*c)), false),
            ManaSymbol::Colorless => push!(Accept::Colorless, false),
            ManaSymbol::Snow => push!(Accept::Generic, true),
            ManaSymbol::Hybrid(a, b) => {
                push!(Accept::Colors(ColorSet::single(*a).union(ColorSet::single(*b))), false)
            }
            ManaSymbol::MonoHybrid(c) => {
                if generic_symbols.contains(&i) {
                    for _ in 0..MONOHYBRID_GENERIC {
                        push!(Accept::Generic, false);
                    }
                } else {
                    push!(Accept::Colors(ColorSet::single(*c)), false);
                }
            }
            ManaSymbol::Phyrexian(c) => {
                if !life_symbols.contains(&i) {
                    push!(Accept::Colors(ColorSet::single(*c)), false);
                }
            }
            // CR 107.4f — qualquer uma das duas cores, ou 2 de vida.
            ManaSymbol::HybridPhyrexian(a, b) => {
                if !life_symbols.contains(&i) {
                    push!(Accept::Colors(ColorSet::single(*a).union(ColorSet::single(*b))), false);
                }
            }
        }
        if reqs.len() > MAX_REQS {
            return None;
        }
    }
    Some(reqs)
}

/// Índices dos símbolos que admitem pagamento alternativo.
fn special_symbols(symbols: &[ManaSymbol]) -> (Vec<usize>, Vec<usize>) {
    let mut mono = Vec::new();
    let mut phyrexian = Vec::new();
    for (i, s) in symbols.iter().enumerate() {
        match s {
            ManaSymbol::MonoHybrid(_) => mono.push(i),
            ManaSymbol::Phyrexian(_) | ManaSymbol::HybridPhyrexian(_, _) => phyrexian.push(i),
            _ => {}
        }
    }
    (mono, phyrexian)
}

/// Máscaras de pagamento alternativo ordenadas por quantidade de alternativas
/// usadas: pagar com mana colorido é sempre a primeira tentativa.
fn alternative_masks(count: usize) -> Vec<u32> {
    if count == 0 || count > 6 {
        return vec![0];
    }
    let mut masks: Vec<u32> = (0..(1u32 << count)).collect();
    masks.sort_by_key(|m| (m.count_ones(), *m));
    masks.truncate(MAX_SPECIAL_COMBOS);
    masks
}

/// Cor de fallback para fontes "n mana de uma mesma cor" quando há grupos
/// demais para enumerar: a primeira cor que o custo pede.
fn dominant_color(symbols: &[ManaSymbol]) -> Color {
    for s in symbols {
        if let Some(c) = s.colors().iter().next() {
            return c;
        }
    }
    Color::White
}

/// Assinaturas de cor para os grupos "n de uma mesma cor".
fn group_color_options(groups: usize, symbols: &[ManaSymbol]) -> Vec<Vec<Color>> {
    match groups {
        0 => vec![Vec::new()],
        1 => Color::ALL.iter().map(|c| vec![*c]).collect(),
        2 => {
            let mut out = Vec::with_capacity(25);
            for a in Color::ALL {
                for b in Color::ALL {
                    out.push(vec![a, b]);
                }
            }
            out
        }
        n => vec![vec![dominant_color(symbols); n]],
    }
}

/// Resolve o pagamento: quais fontes ativar, quais símbolos vão por vida.
fn solve_mana(
    game: &Game,
    player: PlayerId,
    symbols: &[ManaSymbol],
    x: u32,
    exclude: Option<ObjectId>,
    extra_life: i32,
) -> Option<ManaSolution> {
    if symbols.is_empty() {
        return Some(ManaSolution::default());
    }
    let (mono, phyrexian) = special_symbols(symbols);
    let specials: Vec<usize> = phyrexian.iter().chain(mono.iter()).copied().collect();
    let infos = collect_sources(game, player, exclude);
    let pool = pool_units(game, player);
    let groups = infos.iter().filter(|i| i.same_color_group.is_some()).count();
    let color_options = group_color_options(groups, symbols);
    let life = life_of(game, player) - extra_life;

    for mask in alternative_masks(specials.len()) {
        let mut life_symbols = Vec::new();
        let mut generic_symbols = Vec::new();
        for (bit, idx) in specials.iter().enumerate() {
            if mask & (1 << bit) == 0 {
                continue;
            }
            if phyrexian.contains(idx) {
                life_symbols.push(*idx);
            } else {
                generic_symbols.push(*idx);
            }
        }
        // CR 118.4 — só se pode pagar vida que se tem.
        if life < life_symbols.len() as i32 * PHYREXIAN_LIFE {
            continue;
        }
        let Some(reqs) = build_reqs(symbols, x, &life_symbols, &generic_symbols) else { continue };
        if reqs.is_empty() {
            return Some(ManaSolution { activations: Vec::new(), life_symbols, generic_symbols });
        }

        for colors in &color_options {
            let mut units = pool.clone();
            units.extend(source_units(&infos, colors));
            let Some(assignment) = match_all(&reqs, &units) else { continue };

            let mut activations: Vec<ManaSourceChoice> = Vec::new();
            for (r, unit_idx) in assignment.iter().enumerate() {
                let Some(unit) = units.get(*unit_idx) else { continue };
                if unit.from_pool {
                    continue;
                }
                if activations
                    .iter()
                    .any(|a| a.source == unit.source && a.ability_index == unit.ability)
                {
                    continue;
                }
                activations.push(ManaSourceChoice {
                    source: unit.source,
                    ability_index: unit.ability,
                    color: pick_color(unit, &reqs[r]),
                });
            }
            activations.sort_by_key(|a| (a.source.0, a.ability_index));
            return Some(ManaSolution { activations, life_symbols, generic_symbols });
        }
    }
    None
}

/// Cor concreta que a fonte deve produzir para satisfazer o pip.
fn pick_color(unit: &Unit, req: &Req) -> Option<Color> {
    let wanted = match req.accept {
        Accept::Colorless => return None,
        Accept::Colors(set) => set,
        Accept::Generic => unit.produce.colors,
    };
    unit.produce.colors.iter().find(|c| wanted.contains(*c))
}

// ---------------------------------------------------------------------------
// can_pay
// ---------------------------------------------------------------------------

pub fn can_pay(game: &Game, player: PlayerId, cost: &Cost) -> bool {
    can_pay_from(game, player, None, cost, 0)
}

/// Versão com fonte e X explícitos — custos como {T} e {E} só fazem sentido
/// com a fonte conhecida.
pub fn can_pay_from(
    game: &Game,
    player: PlayerId,
    source: Option<ObjectId>,
    cost: &Cost,
    x: u32,
) -> bool {
    let (symbols, parts) = split_cost(cost);
    let ctx = ctx_for(source, player, x);

    for part in &parts {
        if !can_pay_part(game, player, source, part, &ctx) {
            return false;
        }
    }
    if symbols.is_empty() {
        return true;
    }
    // A própria fonte, se o custo a vira, não pode também produzir mana.
    let exclude = if cost_taps_source(cost) { source } else { None };
    let extra_life = committed_life(game, player, source, &parts);
    solve_mana(game, player, &symbols, x, exclude, extra_life).is_some()
}

fn can_pay_part(
    game: &Game,
    player: PlayerId,
    source: Option<ObjectId>,
    cost: &Cost,
    ctx: &EvalCtx,
) -> bool {
    match cost {
        Cost::Free => true,
        Cost::Tap => source
            .and_then(|s| game.state.object(s))
            .map(|o| o.on_battlefield() && !o.tapped && o.controller == player)
            .unwrap_or(false),
        Cost::Untap => source
            .and_then(|s| game.state.object(s))
            .map(|o| o.on_battlefield() && o.tapped && o.controller == player)
            .unwrap_or(false),
        Cost::PayLife(v) => {
            let amount = query::eval_value(game, v, ctx);
            amount <= 0 || life_of(game, player) >= amount
        }
        Cost::Discard(n, filter) => {
            matching_in_zone(game, ZoneId::hand(player), filter, ctx).len() >= *n as usize
        }
        Cost::ExileFromGraveyard(n, filter) => {
            matching_in_zone(game, ZoneId::graveyard(player), filter, ctx).len() >= *n as usize
        }
        Cost::Sacrifice(n, filter) => sacrificeable(game, player, filter, ctx).len() >= *n as usize,
        Cost::TapOther(n, filter) => tappable(game, player, source, filter, ctx).len() >= *n as usize,
        Cost::RemoveCounters(n, kind) => source
            .and_then(|s| game.state.object(s))
            .map(|o| o.counter(kind) >= *n as i32)
            .unwrap_or(false),
        Cost::AddCountersToSelf(_, _) => source.is_some(),
        // Mana e Composite já foram achatados por `split_cost`.
        Cost::Mana(_) | Cost::Composite(_) => true,
    }
}

fn matching_in_zone(game: &Game, zone: ZoneId, filter: &Filter, ctx: &EvalCtx) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = zone_objects(game, zone)
        .into_iter()
        // CR 601.2a — quando o custo é pago, a mágica já está na pilha: ela
        // não pode se descartar nem se exilar para pagar o próprio custo
        // adicional. Sem esta exclusão o enumerador ofereceria um lançamento
        // que o pagamento depois desfaz — ação legal que falha ao executar.
        .filter(|o| Some(*o) != ctx.source)
        .filter(|o| query::matches_filter(game, *o, filter, ctx))
        .collect();
    out.sort_unstable();
    out
}

fn sacrificeable(game: &Game, player: PlayerId, filter: &Filter, ctx: &EvalCtx) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = zone_objects(game, ZoneId::BATTLEFIELD)
        .into_iter()
        .filter(|o| {
            game.state.object(*o).map(|s| s.controller == player).unwrap_or(false)
                && query::matches_filter(game, *o, filter, ctx)
        })
        .collect();
    out.sort_unstable();
    out
}

fn tappable(
    game: &Game,
    player: PlayerId,
    source: Option<ObjectId>,
    filter: &Filter,
    ctx: &EvalCtx,
) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = zone_objects(game, ZoneId::BATTLEFIELD)
        .into_iter()
        .filter(|o| Some(*o) != source)
        .filter(|o| {
            game.state
                .object(*o)
                .map(|s| s.controller == player && !s.tapped)
                .unwrap_or(false)
                && query::matches_filter(game, *o, filter, ctx)
        })
        .collect();
    out.sort_unstable();
    out
}

// ---------------------------------------------------------------------------
// pay_cost
// ---------------------------------------------------------------------------

pub fn pay_cost(
    game: &mut Game,
    player: PlayerId,
    cost: &Cost,
    plan: &[ManaSourceChoice],
) -> Result<(), ActionError> {
    pay_cost_from(game, player, None, cost, 0, plan)
}

/// Paga de fato. Ordem: partes não-mana primeiro (virar a fonte impede que ela
/// mesma seja usada como fonte de mana — CR 602.2b), depois o mana.
pub fn pay_cost_from(
    game: &mut Game,
    player: PlayerId,
    source: Option<ObjectId>,
    cost: &Cost,
    x: u32,
    plan: &[ManaSourceChoice],
) -> Result<(), ActionError> {
    if !can_pay_from(game, player, source, cost, x) {
        return Err(ActionError::CannotPay(describe_cost(cost)));
    }
    let (symbols, parts) = split_cost(cost);
    let owned: Vec<Cost> = parts.into_iter().cloned().collect();
    for part in &owned {
        pay_part(game, player, source, part, x)?;
    }
    if symbols.is_empty() {
        return Ok(());
    }
    pay_mana(game, player, &symbols, x, plan)
}

fn pay_part(
    game: &mut Game,
    player: PlayerId,
    source: Option<ObjectId>,
    cost: &Cost,
    x: u32,
) -> Result<(), ActionError> {
    let ctx = ctx_for(source, player, x);
    match cost {
        Cost::Free | Cost::Mana(_) | Cost::Composite(_) => Ok(()),
        Cost::Tap => {
            let Some(obj) = source else {
                return Err(ActionError::CannotPay("{T} sem fonte".into()));
            };
            tap_object(game, obj);
            Ok(())
        }
        Cost::Untap => {
            let Some(obj) = source else {
                return Err(ActionError::CannotPay("{Q} sem fonte".into()));
            };
            if let Some(state) = game.state.object_mut(obj) {
                state.tapped = false;
            }
            game.state.emit(GameEvent::Untapped { object: obj });
            game.push_event(MatchEvent::Untapped { card: obj });
            Ok(())
        }
        Cost::PayLife(v) => {
            let amount = query::eval_value(game, v, &ctx);
            if amount > 0 {
                lose_life(game, player, amount);
            }
            Ok(())
        }
        Cost::Discard(n, filter) => {
            let candidates = matching_in_zone(game, ZoneId::hand(player), filter, &ctx);
            let chosen = choose_objects(game, player, "descarte como custo", candidates, *n);
            for obj in chosen {
                turn::move_object(game, obj, ZoneId::graveyard(player));
                game.state.emit(GameEvent::CardDiscarded { player, object: obj });
            }
            Ok(())
        }
        Cost::ExileFromGraveyard(n, filter) => {
            let candidates = matching_in_zone(game, ZoneId::graveyard(player), filter, &ctx);
            let chosen = choose_objects(game, player, "exile do cemitério como custo", candidates, *n);
            for obj in chosen {
                turn::move_object(game, obj, ZoneId::EXILE);
                game.state.emit(GameEvent::Exiled { object: obj });
                game.push_event(MatchEvent::Exiled { card: obj });
            }
            Ok(())
        }
        Cost::Sacrifice(n, filter) => {
            let candidates = sacrificeable(game, player, filter, &ctx);
            let chosen = choose_objects(game, player, "sacrifique como custo", candidates, *n);
            for obj in chosen {
                game.state.emit(GameEvent::Sacrificed { object: obj, controller: player });
                turn::move_object(game, obj, ZoneId::graveyard(player));
            }
            Ok(())
        }
        Cost::TapOther(n, filter) => {
            let candidates = tappable(game, player, source, filter, &ctx);
            let chosen = choose_objects(game, player, "vire permanentes como custo", candidates, *n);
            for obj in chosen {
                tap_object(game, obj);
            }
            Ok(())
        }
        Cost::RemoveCounters(n, kind) => {
            let Some(obj) = source else {
                return Err(ActionError::CannotPay("remoção de marcador sem fonte".into()));
            };
            if let Some(state) = game.state.object_mut(obj) {
                state.add_counter(kind.clone(), -(*n as i32));
            }
            game.state.emit(GameEvent::CountersRemoved {
                object: obj,
                kind: kind.clone(),
                amount: *n as i32,
            });
            Ok(())
        }
        Cost::AddCountersToSelf(n, kind) => {
            let Some(obj) = source else {
                return Err(ActionError::CannotPay("marcador sem fonte".into()));
            };
            if let Some(state) = game.state.object_mut(obj) {
                state.add_counter(kind.clone(), *n as i32);
            }
            game.state.emit(GameEvent::CountersAdded {
                object: obj,
                kind: kind.clone(),
                amount: *n as i32,
            });
            Ok(())
        }
    }
}

/// CR 601.2g/h — ativa as habilidades de mana necessárias e debita o pool.
fn pay_mana(
    game: &mut Game,
    player: PlayerId,
    symbols: &[ManaSymbol],
    x: u32,
    plan: &[ManaSourceChoice],
) -> Result<(), ActionError> {
    // Plano vindo do agente tem precedência; o solucionador completa o resto.
    for choice in plan {
        if !activate_mana_ability(game, player, *choice) {
            game.state.push_log(
                format!("fonte de mana {} do plano ignorada", choice.source),
                Some(player),
            );
        }
    }

    let Some(solution) = solve_mana(game, player, symbols, x, None, 0) else {
        return Err(ActionError::CannotPay(render_symbols(symbols)));
    };
    for choice in &solution.activations {
        if !activate_mana_ability(game, player, *choice) {
            game.state
                .push_log(format!("falha ao ativar mana de {}", choice.source), Some(player));
        }
    }

    let life = solution.life_cost();
    if life > 0 {
        lose_life(game, player, life);
    }

    let Some(reqs) = build_reqs(symbols, x, &solution.life_symbols, &solution.generic_symbols)
    else {
        return Err(ActionError::CannotPay(render_symbols(symbols)));
    };
    if reqs.is_empty() {
        return Ok(());
    }
    let units = pool_units(game, player);
    let Some(assignment) = match_all(&reqs, &units) else {
        game.state.push_log(
            format!("pool insuficiente após ativar fontes para {}", render_symbols(symbols)),
            Some(player),
        );
        return Err(ActionError::CannotPay(render_symbols(symbols)));
    };

    for unit_idx in assignment {
        let Some(unit) = units.get(unit_idx) else { continue };
        let color = unit.produce.colors.iter().next();
        if let Some(p) = game.state.players.get_mut(player.index()) {
            if !p.mana_pool.take(color, 1) {
                game.state
                    .push_log("débito de mana inconsistente no pool", Some(player));
            }
        }
    }
    Ok(())
}

/// CR 605.3a — habilidade de mana resolve na hora, sem usar a pilha.
fn activate_mana_ability(game: &mut Game, player: PlayerId, choice: ManaSourceChoice) -> bool {
    // Cópia em vez de empréstimo: o pagamento do custo mexe no jogo, e a
    // habilidade pode estar numa ficha que o próprio custo sacrifica.
    let ability = match game.abilities_of(choice.source).get(choice.ability_index as usize) {
        Some(Ability::Mana(a)) => a.clone(),
        _ => return false,
    };
    let Some(state) = game.state.object(choice.source) else { return false };
    if state.controller != player || !state.on_battlefield() {
        return false;
    }
    let ctx = ctx_for(Some(choice.source), player, 0);
    if !query::eval_condition(game, &ability.restriction, &ctx) {
        return false;
    }
    if let Some(limit) = ability.uses_per_turn {
        if state.ability_uses.get(&choice.ability_index).copied().unwrap_or(0) >= limit {
            return false;
        }
    }
    if enjoo_impede_o_custo(game, choice.source, &ability.cost) {
        return false;
    }
    if !can_pay_from(game, player, Some(choice.source), &ability.cost, 0) {
        return false;
    }

    // Custo de habilidade de mana nunca inclui mana aqui (filtrado em
    // `collect_sources`), então não há recursão de pagamento.
    let (_, parts) = split_cost(&ability.cost);
    let owned: Vec<Cost> = parts.into_iter().cloned().collect();
    for part in &owned {
        if pay_part(game, player, Some(choice.source), part, 0).is_err() {
            return false;
        }
    }

    let produced = produced_mana(game, choice.source, player, &ability.production, choice.color);
    if let Some(p) = game.state.players.get_mut(player.index()) {
        for (color, amount) in &produced {
            p.mana_pool.add(*color, *amount);
        }
    }
    if ability.uses_per_turn.is_some() {
        if let Some(state) = game.state.object_mut(choice.source) {
            *state.ability_uses.entry(choice.ability_index).or_insert(0) += 1;
        }
    }
    // CR 605.1a — a cláusula-carona faz parte da MESMA habilidade de mana: ela
    // resolve aqui, sem pilha e sem prioridade, logo depois de o mana entrar no
    // pool. A ordem importa: Ancient Tomb paga o custo com o mana que produziu
    // mesmo quando o dano da carona a seguir é letal.
    if let Some(rider) = ability.rider.clone() {
        let mut ctx = ctx_for(Some(choice.source), player, 0);
        resolve::resolve_effect(game, &rider, &mut ctx);
    }
    let name = game.card_name(choice.source);
    game.state.push_log(format!("{name} produz mana"), Some(player));
    true
}

/// Ponta de execução de `Action::ActivateManaAbility` (defeito 8). Reusa
/// exatamente a mesma `activate_mana_ability` que `pay_mana` chama para o
/// solucionador automático — a ativação manual do humano e a automática do
/// bot correm o mesmíssimo código, então não existem dois caminhos para o
/// mesmo efeito divergirem entre si.
///
/// CR 605.3a: não usa a pilha (`activate_mana_ability` nunca chama
/// `stack::push_*`) e por isso `turn::run_game` devolve a prioridade a quem
/// agiu — mesmo braço genérico que já faz isso para qualquer ação que não
/// seja passar (`turn.rs`, `other => { ...; priority_player = player }`).
fn activate_mana_ability_action(
    game: &mut Game,
    player: PlayerId,
    source: ObjectId,
    index: u16,
    color: Option<Color>,
) -> Result<(), ActionError> {
    let choice = ManaSourceChoice { source, ability_index: index, color };
    if activate_mana_ability(game, player, choice) {
        Ok(())
    } else {
        Err(ActionError::Illegal("habilidade de mana não pode ser ativada agora".into()))
    }
}

/// Mana concreto que uma produção coloca no pool.
fn produced_mana(
    game: &Game,
    obj: ObjectId,
    player: PlayerId,
    prod: &ManaProduction,
    color: Option<Color>,
) -> Vec<(Option<Color>, u16)> {
    match prod {
        ManaProduction::Fixed(symbols) => symbols
            .iter()
            .filter_map(|s| match s {
                ManaSymbol::Colored(c) | ManaSymbol::MonoHybrid(c) | ManaSymbol::Phyrexian(c) => {
                    Some((Some(*c), 1))
                }
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => {
                    let chosen = color.filter(|c| c == a || c == b).unwrap_or(*a);
                    Some((Some(chosen), 1))
                }
                ManaSymbol::Colorless | ManaSymbol::Snow => Some((None, 1)),
                ManaSymbol::Generic(n) if *n > 0 => Some((None, u16::from(*n))),
                _ => None,
            })
            .collect(),
        ManaProduction::AnyColor(n) => {
            vec![(Some(color.unwrap_or(Color::White)), u16::from((*n).max(1)))]
        }
        ManaProduction::OneOf(symbols) => {
            let chosen = color.filter(|c| symbols.iter().any(|s| s.colors().contains(*c)));
            match chosen {
                Some(c) => vec![(Some(c), 1)],
                None => match symbols.first() {
                    Some(ManaSymbol::Colored(c)) => vec![(Some(*c), 1)],
                    Some(ManaSymbol::Hybrid(a, _)) => vec![(Some(*a), 1)],
                    _ => vec![(None, 1)],
                },
            }
        }
        ManaProduction::Dynamic { symbol, amount } => {
            let ctx = ctx_for(Some(obj), player, 0);
            let n = query::eval_value(game, amount, &ctx).max(0).min(u16::MAX as i32) as u16;
            let c = symbol.colors().iter().next();
            vec![(c, n)]
        }
        // A escolha continua sendo do jogador (CR 106.1b), mas ela é conferida
        // na volta: `ManaSourceChoice::color` vem do solucionador ou do agente,
        // e nenhum dos dois está obrigado a respeitar o cardápio. Cor de fora
        // cai na primeira cor válida em vez de virar mana que a carta não
        // produz — o mesmo tratamento que `resolve.rs` dá ao efeito.
        ManaProduction::Restricted { count, pool } => {
            let ctx = ctx_for(Some(obj), player, 0);
            let allowed = query::color_pool(game, pool, &ctx);
            let chosen = color.filter(|c| allowed.contains(*c)).or_else(|| allowed.iter().next());
            // Cardápio vazio: nenhum mana entra no pool. O `Vec` vazio é o
            // caminho normal de Exotic Orchard contra oponente sem terreno.
            match chosen {
                Some(c) => vec![(Some(c), u16::from((*count).max(1)))],
                None => Vec::new(),
            }
        }
    }
}

fn tap_object(game: &mut Game, obj: ObjectId) {
    let already = game.state.object(obj).map(|o| o.tapped).unwrap_or(true);
    if already {
        return;
    }
    if let Some(state) = game.state.object_mut(obj) {
        state.tapped = true;
    }
    game.state.emit(GameEvent::Tapped { object: obj });
    game.push_event(MatchEvent::Tapped { card: obj });
}

fn lose_life(game: &mut Game, player: PlayerId, amount: i32) {
    let Some(p) = game.state.players.get_mut(player.index()) else { return };
    p.life -= amount;
    p.life_lost_this_turn += amount;
    let total = p.life;
    game.state.emit(GameEvent::LifeLost { player, amount });
    game.push_event(MatchEvent::LifeChanged { player, delta: -amount, total });
}

/// Escolha de objetos para custos que exigem seleção.
fn choose_objects(
    game: &mut Game,
    player: PlayerId,
    prompt: &str,
    candidates: Vec<ObjectId>,
    count: u8,
) -> Vec<ObjectId> {
    if count == 0 || candidates.is_empty() {
        return Vec::new();
    }
    if candidates.len() <= count as usize {
        return candidates;
    }
    let action = game.ask(Request::SelectObjects {
        player,
        prompt: prompt.to_string(),
        candidates: candidates.clone(),
        min: count,
        max: count,
    });
    match action {
        Action::SelectObjects { objects } if objects.len() == count as usize => objects,
        // Agente devolveu coisa inesperada: escolha determinística pelo menor id.
        _ => candidates.into_iter().take(count as usize).collect(),
    }
}

fn render_symbols(symbols: &[ManaSymbol]) -> String {
    symbols
        .iter()
        .map(|s| match s {
            ManaSymbol::Generic(n) => format!("{{{n}}}"),
            ManaSymbol::Colored(c) => format!("{{{}}}", c.letter()),
            ManaSymbol::Colorless => "{C}".to_string(),
            ManaSymbol::Hybrid(a, b) => format!("{{{}/{}}}", a.letter(), b.letter()),
            ManaSymbol::MonoHybrid(c) => format!("{{2/{}}}", c.letter()),
            ManaSymbol::Phyrexian(c) => format!("{{{}/P}}", c.letter()),
            ManaSymbol::HybridPhyrexian(a, b) => format!("{{{}/{}/P}}", a.letter(), b.letter()),
            ManaSymbol::Snow => "{S}".to_string(),
            ManaSymbol::X => "{X}".to_string(),
        })
        .collect()
}

fn describe_cost(cost: &Cost) -> String {
    let (symbols, parts) = split_cost(cost);
    let mut s = render_symbols(&symbols);
    for p in parts {
        s.push_str(match p {
            Cost::Tap => " {T}",
            Cost::Untap => " {Q}",
            Cost::PayLife(_) => " vida",
            Cost::Discard(_, _) => " descarte",
            Cost::Sacrifice(_, _) => " sacrifício",
            Cost::ExileFromGraveyard(_, _) => " exílio",
            Cost::RemoveCounters(_, _) => " marcadores",
            Cost::AddCountersToSelf(_, _) => " marcadores",
            Cost::TapOther(_, _) => " virar outros",
            _ => "",
        });
    }
    if s.is_empty() {
        "custo livre".to_string()
    } else {
        s
    }
}

// ---------------------------------------------------------------------------
// Custo total de uma mágica (CR 601.2f)
// ---------------------------------------------------------------------------

/// Custo de mana da mágica depois de redutores e aumentadores estáticos.
///
/// A zona de origem é lida do próprio objeto. Depois de CR 601.2a a carta já
/// está na pilha e essa leitura mente sobre a taxa de comandante — quem já
/// moveu a carta deve usar `spell_total_cost_from` com a zona original.
pub fn spell_total_cost(game: &Game, object: ObjectId, controller: PlayerId) -> Vec<ManaSymbol> {
    let from = game.state.object(object).map(|o| o.zone);
    spell_total_cost_from(game, object, controller, from)
}

/// Igual a `spell_total_cost`, com a zona de onde a mágica está sendo lançada
/// dada explicitamente (CR 903.8 depende dela).
pub fn spell_total_cost_from(
    game: &Game,
    object: ObjectId,
    controller: PlayerId,
    from: Option<ZoneId>,
) -> Vec<ManaSymbol> {
    spell_face_cost(game, object, controller, from, face_of(game, object))
}

/// Custo de uma face que o objeto **ainda não mostra**.
///
/// Existe porque a enumeração precisa cobrar o preço da metade que o jogador
/// escolheria: enquanto a carta está na mão ela mostra a face 0, e o custo de
/// "Ice" não está lá. Depois de CR 601.2a a carta já está na pilha com a face
/// escolhida virada para cima, e aí as duas funções concordam.
pub fn spell_face_cost(
    game: &Game,
    object: ObjectId,
    controller: PlayerId,
    from: Option<ZoneId>,
    face: u8,
) -> Vec<ManaSymbol> {
    let Some(card_id) = card_of(game, object) else { return Vec::new() };
    let Some(card) = game.db.face(card_id, face) else { return Vec::new() };
    let mut symbols = match flashback_symbols(game, object, from, face) {
        Some(alternativo) => alternativo,
        None => card.mana_cost.symbols.clone(),
    };
    // CR 903.8 — a taxa é aumento de custo, então entra no mesmo saldo que os
    // aumentadores estáticos e pode ser cortada por redutores (CR 601.2f).
    let tax = match from {
        Some(zone) if zone.kind == ZoneKind::Command => {
            commander::cast_tax(&game.state, object) as i32
        }
        _ => 0,
    };
    let delta = cost_delta(game, object, controller) + tax;
    apply_generic_delta(&mut symbols, delta);
    symbols
}

/// CR 702.34a — do cemitério, a carta com flashback é lançada pelo custo de
/// flashback no lugar do custo de mana. Devolve `None` para todo lançamento
/// normal, que é o que faz o resto da função continuar cobrando o preço
/// impresso.
fn flashback_symbols(
    game: &Game,
    object: ObjectId,
    from: Option<ZoneId>,
    face: u8,
) -> Option<Vec<ManaSymbol>> {
    if face != 0 || !matches!(from, Some(z) if z.kind == ZoneKind::Graveyard) {
        return None;
    }
    let cost = derived::flashback_cost(&game.abilities_of(object))?;
    let (symbols, _) = split_cost(&cost);
    Some(symbols)
}

/// Soma dos modificadores estáticos aplicáveis a esta mágica.
fn cost_delta(game: &Game, object: ObjectId, _controller: PlayerId) -> i32 {
    let mut delta = 0;
    let mut battlefield = zone_objects(game, ZoneId::BATTLEFIELD);
    battlefield.sort_unstable();
    for permanent in battlefield {
        let Some(state) = game.state.object(permanent) else { continue };
        let owner = state.controller;
        let Some(card) = game.db.face(state.card, state.face) else { continue };
        for (_, ability) in card.statics() {
            let ctx = ctx_for(Some(permanent), owner, 0);
            if !query::eval_condition(game, &ability.condition, &ctx) {
                continue;
            }
            match &ability.modification {
                StaticMod::CostReduction(value, filter) => {
                    if query::matches_filter(game, object, filter, &ctx) {
                        delta -= query::eval_value(game, value, &ctx);
                    }
                }
                StaticMod::CostIncrease(value, filter)
                    if query::matches_filter(game, object, filter, &ctx) =>
                {
                    delta += query::eval_value(game, value, &ctx);
                }
                _ => {}
            }
        }
    }
    delta
}

/// CR 601.2f — redução só corta a parte genérica; aumento vira genérico novo.
fn apply_generic_delta(symbols: &mut Vec<ManaSymbol>, delta: i32) {
    if delta == 0 {
        return;
    }
    if delta > 0 {
        symbols.push(ManaSymbol::Generic(delta.min(u8::MAX as i32) as u8));
        return;
    }
    let mut remaining = (-delta) as u32;
    for s in symbols.iter_mut() {
        if remaining == 0 {
            break;
        }
        if let ManaSymbol::Generic(n) = s {
            let cut = remaining.min(u32::from(*n));
            *n -= cut as u8;
            remaining -= cut;
        }
    }
    symbols.retain(|s| !matches!(s, ManaSymbol::Generic(0)));
}

// ---------------------------------------------------------------------------
// Timing
// ---------------------------------------------------------------------------

/// CR 307.1 / 305.1 — janela de feitiço: seu turno, fase principal, pilha vazia.
fn sorcery_timing(game: &Game, player: PlayerId) -> bool {
    game.state.active_player == player
        && game.state.step.is_main()
        && game.state.stack.is_empty()
}

/// CR 117.1a — instantâneo e mágica com Flash a qualquer momento com prioridade.
///
/// A face 0 passa pelas camadas porque um efeito pode ter dado Flash à carta na
/// mão; as outras faces leem o impresso, já que camada nenhuma alcança uma face
/// que o objeto ainda não mostra.
fn can_cast_now(game: &Game, player: PlayerId, object: ObjectId, face: u8, def: &CardDef) -> bool {
    let (instant, flash) = if face == 0 {
        match layers::characteristics(game, object) {
            Some(ch) => (
                ch.type_line.has_type(CardType::Instant),
                ch.has_keyword(&Keyword::Flash),
            ),
            None => return false,
        }
    } else {
        (
            def.type_line.has_type(CardType::Instant),
            def.has_keyword(&Keyword::Flash),
        )
    };
    if instant || flash {
        return true;
    }
    sorcery_timing(game, player)
}

/// Faces que este jogador pode pôr na pilha (ou em jogo, se forem terreno) a
/// partir da zona em que o objeto está AGORA.
///
/// É a única função do motor que sabe a diferença entre os layouts. Split e
/// Aventura oferecem duas partes de custo próprio da mão; a face de trás de
/// uma MDFC também sai da mão; a de uma carta que transforma, não — ela só
/// existe no campo. E a criatura que foi para a aventura é a única carta do
/// exílio que volta a ser lançável (CR 715.3d).
fn origin_faces(game: &Game, player: PlayerId, object: ObjectId) -> Vec<u8> {
    let Some(state) = game.state.object(object) else { return Vec::new() };
    if state.zone == ZoneId::hand(player) {
        return game.db.hand_faces(state.card);
    }
    // CR 903.8 — o comandante sai da zona de comando, e sempre pela frente.
    if state.zone == ZoneId::command(player) && commander::is_commander(&game.state, object) {
        return vec![0];
    }
    if state.zone.kind == ZoneKind::Exile && state.on_adventure && state.owner == player {
        return game.db.adventure_return_faces(state.card);
    }
    // CR 702.34a — flashback é permissão de lançar do cemitério, e sempre pela
    // face da frente: a palavra-chave só aparece em instantâneo e feitiço de
    // uma face só.
    if state.zone == ZoneId::graveyard(player) && derived::has_flashback(&game.abilities_of(object))
    {
        return vec![0];
    }
    Vec::new()
}

/// Terreno é jogado, não lançado (CR 305.1). É esta pergunta que separa a face
/// de trás de uma MDFC de terreno da de uma MDFC de mágica: as duas saem da
/// mão, por portas diferentes.
fn is_land_face(game: &Game, object: ObjectId, face: u8) -> bool {
    if face == 0 {
        return layers::characteristics(game, object)
            .map(|c| c.type_line.is_land())
            .unwrap_or(false);
    }
    face_def(game, object, face).is_some_and(|d| d.type_line.is_land())
}

// ---------------------------------------------------------------------------
// Enumeração de ações
// ---------------------------------------------------------------------------

pub fn priority_actions(game: &Game, player: PlayerId) -> Vec<Action> {
    enumerate_priority(game, player).0
}

/// Igual a `priority_actions`, mas registra no log os cortes de combinação.
/// Existe porque a enumeração precisa ser pura (`&Game`) para `legal_actions_for`.
pub fn priority_actions_logged(game: &mut Game, player: PlayerId) -> Vec<Action> {
    let (actions, notes) = enumerate_priority(game, player);
    for note in notes {
        game.state.push_log(note, Some(player));
    }
    actions
}

fn enumerate_priority(game: &Game, player: PlayerId) -> (Vec<Action>, Vec<String>) {
    let mut actions = vec![Action::PassPriority];
    let mut notes = Vec::new();
    if game.state.is_over() {
        return (actions, notes);
    }
    // Defeito 8 — só o assento humano ganha a ação de tapar mana à mão. Ver
    // o comentário de `Agent::is_human`: para o bot isto é ruído puro, então
    // nem entra na enumeração.
    let human = game.agents.get(player.index()).map(|a| a.is_human()).unwrap_or(false);
    let mut hand = zone_objects(game, ZoneId::hand(player));
    hand.sort_unstable();

    // CR 305.1 — jogar terreno é ação especial, não usa a pilha.
    if sorcery_timing(game, player) {
        let played = game
            .state
            .players
            .get(player.index())
            .map(|p| (p.lands_played_this_turn, p.max_lands_per_turn))
            .unwrap_or((0, 0));
        if played.0 < played.1 {
            for obj in &hand {
                for face in origin_faces(game, player, *obj) {
                    if is_land_face(game, *obj, face) {
                        actions.push(Action::PlayLand { object: *obj, face });
                    }
                }
            }
        }
    }

    for obj in &hand {
        collect_cast_actions(game, player, *obj, &mut actions, &mut notes);
    }

    // CR 702.29a — ciclar é habilidade ativada da MÃO. A mão já foi varrida
    // acima pela porta de lançamento; esta segunda passada é a porta de
    // ativação, e é a única maneira de uma carta na mão gerar uma ativação.
    for obj in &hand {
        collect_activation_actions(game, player, *obj, &mut actions, &mut notes);
    }

    // CR 702.34a — flashback deixa a carta ser lançada do cemitério.
    // `origin_faces` é quem recusa todo o resto que está lá.
    let mut graveyard = zone_objects(game, ZoneId::graveyard(player));
    graveyard.sort_unstable();
    for obj in &graveyard {
        collect_cast_actions(game, player, *obj, &mut actions, &mut notes);
    }

    // CR 903.8 — o comandante também pode ser lançado da zona de comando.
    let mut command = zone_objects(game, ZoneId::command(player));
    command.sort_unstable();
    for obj in &command {
        collect_cast_actions(game, player, *obj, &mut actions, &mut notes);
    }

    // CR 715.3d — a carta que foi para a aventura volta a ser lançável, do
    // exílio. `origin_faces` é quem recusa todo o resto que está lá.
    let mut exile = zone_objects(game, ZoneId::EXILE);
    exile.sort_unstable();
    for obj in &exile {
        collect_cast_actions(game, player, *obj, &mut actions, &mut notes);
    }

    let mut battlefield = zone_objects(game, ZoneId::BATTLEFIELD);
    battlefield.sort_unstable();
    for obj in battlefield {
        let controlled = game
            .state
            .object(obj)
            .map(|o| o.controller == player)
            .unwrap_or(false);
        if controlled {
            collect_activation_actions(game, player, obj, &mut actions, &mut notes);
            if human {
                collect_mana_activation_actions(game, player, obj, &mut actions);
            }
        }
    }

    // CR 104.4a — propor empate só faz sentido para o assento humano (o bot
    // não tem com quem "conversar" fora da árvore de busca, mesma razão de
    // `ActivateManaAbility` acima) e só quando sobra alguém para responder.
    //
    // **POR ÚLTIMO, e isso não é arrumação.** Estava logo depois de
    // `PassPriority`, portanto sempre no índice 1 — na frente de jogar um
    // terreno, de conjurar, de ativar qualquer coisa. A tela lê essa ordem, e
    // o resultado medido em 28/08/2026 foi "Propor empate" virar o botão
    // principal do prompt no lugar do OK, com o jogador perguntando por que a
    // opção de passar tinha sumido. Propor empate é a ação mais rara da mesa;
    // ela vai no fim da lista, atrás de tudo que se faz de verdade num turno.
    if human && turn::alive_count(&game.state) > 1 {
        actions.push(Action::OfferDraw);
    }

    // CR 104.3a — conceder é possível a qualquer momento em que o jogador
    // tenha prioridade. Só para o assento HUMANO, pela mesma razão de
    // `ActivateManaAbility`/`OfferDraw` acima: um `FirstLegalAgent` (ou
    // qualquer bot que pegue a primeira ação legal) concederia na primeira
    // janela em que a ação aparecesse e a partida acabaria sozinha — sem
    // decisão nenhuma, só um artefato da ordem de `legal`.
    //
    // Mesma razão de posição do `OfferDraw` logo acima: vai no FIM da lista,
    // nunca antes de `PassPriority`. `HumanAgent::acoes_de_jogo`
    // (`mtg-server/src/human.rs`) já exclui `Action::Concede` da contagem que
    // decide se vale perguntar — essa exclusão foi escrita ANTES desta linha
    // existir, prevendo este dia, e sem ela todo passo de todo turno viraria
    // pergunta só por causa desta ação sempre presente.
    if human {
        actions.push(Action::Concede);
    }

    (actions, notes)
}

fn collect_cast_actions(
    game: &Game,
    player: PlayerId,
    object: ObjectId,
    actions: &mut Vec<Action>,
    notes: &mut Vec<String>,
) {
    for face in origin_faces(game, player, object) {
        collect_face_cast_actions(game, player, object, face, actions, notes);
    }
}

/// Lançamentos possíveis de UMA face. Duas metades de um split geram duas
/// famílias de ação independentes: custo próprio, alvos próprios, modos
/// próprios.
fn collect_face_cast_actions(
    game: &Game,
    player: PlayerId,
    object: ObjectId,
    face: u8,
    actions: &mut Vec<Action>,
    notes: &mut Vec<String>,
) {
    let Some(card_id) = card_of(game, object) else { return };
    let Some(card) = game.db.face(card_id, face) else { return };
    // Terreno não é lançado (CR 305.1); permanentes e mágicas sim.
    if is_land_face(game, object, face) {
        return;
    }
    if !can_cast_now(game, player, object, face, card) {
        return;
    }

    let from = game.state.object(object).map(|o| o.zone);
    let symbols = spell_face_cost(game, object, player, from, face);
    let has_x = symbols.iter().any(|s| matches!(s, ManaSymbol::X));
    let cost = spell_full_cost(symbols, card);
    let modal_size = modal_option_count(card.spell_effect.as_ref());

    let x_values: Vec<u32> = if has_x { (0..=MAX_X).collect() } else { vec![0] };
    for x in x_values {
        // CR 601.2h — mana e custo adicional são pagos juntos, então a
        // legalidade é uma pergunta só. Custo cresce com X: falhou aqui,
        // falha para todo X maior.
        if !can_pay_from(game, player, Some(object), &cost, x) {
            break;
        }
        // CR 601.2b/c — o modo escolhido é que diz quais alvos a mágica exige,
        // então cada combinação de modos tem a sua própria lista de alvos.
        for modes in mode_choices(modal_size) {
            let specs = spell_specs_for_modes(card, &modes);
            let (combos, truncated) = target_combinations(game, object, player, &specs, x);
            if truncated {
                notes.push(format!(
                    "combinações de alvo de {} cortadas em {MAX_TARGET_COMBOS}",
                    game.card_name(object)
                ));
            }
            // CR 601.2c — sem alvo legal a mágica não pode ser lançada neste
            // modo; outro modo pode continuar viável.
            for targets in combos {
                actions.push(Action::CastSpell {
                    object,
                    face,
                    targets,
                    x,
                    modes: modes.clone(),
                    mana_plan: Vec::new(),
                });
            }
        }
    }
}

fn collect_activation_actions(
    game: &Game,
    player: PlayerId,
    source: ObjectId,
    actions: &mut Vec<Action>,
    notes: &mut Vec<String>,
) {
    let loyalty_used = loyalty_ability_used(game, source);

    for (index, ability) in crate::card::activated_abilities(&game.abilities_of(source)) {
        let index = index as u16;
        if !activation_legal(
            game,
            player,
            source,
            index,
            ability,
            loyalty_used,
            ZoneKind::Battlefield,
        ) {
            continue;
        }
        push_activation_actions(game, player, source, index, ability, actions, notes);
    }

    // CR 702.6a / 702.29a — Equipar e Ciclar sao habilidades ativadas que
    // ninguem escreveu: o indice delas e o da propria palavra-chave, e daqui
    // para baixo elas percorrem exatamente o mesmo caminho das impressas.
    for (index, keyword) in game.abilities_of(source).iter().enumerate() {
        let Some(d) = derived::from_ability(keyword) else { continue };
        let index = index as u16;
        if !activation_legal(game, player, source, index, &d.ability, loyalty_used, d.zone) {
            continue;
        }
        push_activation_actions(game, player, source, index, &d.ability, actions, notes);
    }
}

/// Acoes de ativacao de UMA habilidade ja considerada legal: um ramo por valor
/// de X e por combinacao de alvo.
fn push_activation_actions(
    game: &Game,
    player: PlayerId,
    source: ObjectId,
    index: u16,
    ability: &crate::card::ActivatedAbility,
    actions: &mut Vec<Action>,
    notes: &mut Vec<String>,
) {
    let (symbols, _) = split_cost(&ability.cost);
    let has_x = symbols.iter().any(|s| matches!(s, ManaSymbol::X));
    let x_values: Vec<u32> = if has_x { (0..=MAX_X).collect() } else { vec![0] };

    for x in x_values {
        if !can_pay_from(game, player, Some(source), &ability.cost, x) {
            break;
        }
        let (combos, truncated) = target_combinations(game, source, player, &ability.targets, x);
        if truncated {
            notes.push(format!(
                "combinações de alvo da habilidade {index} de {} cortadas em {MAX_TARGET_COMBOS}",
                game.card_name(source)
            ));
        }
        if combos.is_empty() {
            continue;
        }
        for targets in combos {
            actions.push(Action::ActivateAbility {
                source,
                index,
                targets,
                x,
                mana_plan: Vec::new(),
            });
        }
    }
}

/// Defeito 8 — oferece `Action::ActivateManaAbility` para cada habilidade de
/// mana de `source` que o jogador pode pagar agora. Só é chamada para
/// assento humano (`enumerate_priority` filtra por `Agent::is_human`); o bot
/// nunca vê isto porque `pay_mana`/`solve_mana` já resolvem a mana sozinhos
/// quando um custo pede.
///
/// Espelha as mesmas checagens de `activate_mana_ability` (cast.rs) —
/// restrição, teto de usos, capacidade de pagar o custo da própria
/// habilidade — porque oferecer uma ação que a execução depois rejeita é
/// pior que não oferecer: o cliente mostraria um botão que falha ao clicar.
fn collect_mana_activation_actions(
    game: &Game,
    player: PlayerId,
    source: ObjectId,
    actions: &mut Vec<Action>,
) {
    let Some(state) = game.state.object(source) else { return };
    for (index, ability) in crate::card::mana_abilities(&game.abilities_of(source)) {
        let index = index as u16;
        let ctx = ctx_for(Some(source), player, 0);
        if !query::eval_condition(game, &ability.restriction, &ctx) {
            continue;
        }
        if let Some(limit) = ability.uses_per_turn {
            if state.ability_uses.get(&index).copied().unwrap_or(0) >= limit {
                continue;
            }
        }
        if enjoo_impede_o_custo(game, source, &ability.cost) {
            continue;
        }
        if !can_pay_from(game, player, Some(source), &ability.cost, 0) {
            continue;
        }
        for color in mana_choice_colors(game, source, player, &ability.production) {
            actions.push(Action::ActivateManaAbility { source, index, color });
        }
    }
}

/// Cores distintas que vale oferecer como escolha para UMA habilidade de
/// mana — não a mana que ela produz (isso é `produced_mana`), mas quantas
/// ações DIFERENTES a enumeração deve gerar.
///
/// `[None]` quando a produção não depende de cor nenhuma (terreno básico,
/// fonte incolor): uma ação só, sem escolha. Uma entrada por cor quando há
/// escolha real (híbrido, "qualquer cor", cardápio calculado em jogo) — CR
/// 106.1b diz que a escolha é do jogador, e cada cor vira uma ação clicável
/// diferente em vez de uma só que o servidor decidiria sozinho.
///
/// `Vec::new()` só no caso de `Restricted` (Exotic Orchard e primos) sem
/// nenhuma cor disponível agora: mesma leitura que `produced_mana` já dá a
/// esse cardápio vazio, CR 106.7 — não produz mana nenhum, não oferece ação
/// nenhuma.
fn mana_choice_colors(
    game: &Game,
    obj: ObjectId,
    player: PlayerId,
    prod: &ManaProduction,
) -> Vec<Option<Color>> {
    let colors_or_none = |set: ColorSet| -> Vec<Option<Color>> {
        if set.count() == 0 {
            vec![None]
        } else {
            set.iter().map(Some).collect()
        }
    };
    match prod {
        ManaProduction::Fixed(symbols) => {
            // Só o símbolo híbrido carrega escolha (CR 107.4c); os demais
            // símbolos do custo são fixos e não mudam com `color`.
            let hybrid = symbols.iter().fold(ColorSet::COLORLESS, |acc, s| match s {
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => {
                    acc.union(ColorSet::single(*a)).union(ColorSet::single(*b))
                }
                _ => acc,
            });
            colors_or_none(hybrid)
        }
        ManaProduction::AnyColor(_) => Color::ALL.into_iter().map(Some).collect(),
        ManaProduction::OneOf(symbols) => {
            let set = symbols.iter().fold(ColorSet::COLORLESS, |acc, s| acc.union(s.colors()));
            colors_or_none(set)
        }
        ManaProduction::Dynamic { symbol, .. } => colors_or_none(symbol.colors()),
        ManaProduction::Restricted { pool, .. } => {
            let ctx = ctx_for(Some(obj), player, 0);
            let allowed = query::color_pool(game, pool, &ctx);
            if allowed.count() == 0 {
                Vec::new()
            } else {
                allowed.iter().map(Some).collect()
            }
        }
    }
}

/// Alguma habilidade de lealdade desta fonte já foi ativada neste turno?
/// CR 606.3 — só uma por turno, por permanente.
fn loyalty_ability_used(game: &Game, source: ObjectId) -> bool {
    let Some(state) = game.state.object(source) else { return true };
    crate::card::activated_abilities(&game.abilities_of(source)).any(|(i, a)| {
        a.loyalty_change.is_some() && state.ability_uses.get(&(i as u16)).copied().unwrap_or(0) > 0
    })
}

fn activation_legal(
    game: &Game,
    player: PlayerId,
    source: ObjectId,
    index: u16,
    ability: &crate::card::ActivatedAbility,
    loyalty_used: bool,
    zone: ZoneKind,
) -> bool {
    let Some(state) = game.state.object(source) else { return false };
    // Zona vem de fora porque nem toda habilidade ativada mora no campo: ciclar
    // só existe na mão de quem a ativa (CR 702.29a). Zona por jogador é
    // comparada inteira — a mão do oponente tem o mesmo `ZoneKind` e não serve.
    let zone_ok = match zone {
        ZoneKind::Hand => state.zone == ZoneId::hand(player),
        ZoneKind::Graveyard => state.zone == ZoneId::graveyard(player),
        other => state.zone.kind == other,
    };
    if state.controller != player || !zone_ok {
        return false;
    }
    match ability.timing {
        TimingRestriction::Instant => {}
        TimingRestriction::Sorcery => {
            if !sorcery_timing(game, player) {
                return false;
            }
        }
    }
    if let Some(limit) = ability.uses_per_turn {
        if state.ability_uses.get(&index).copied().unwrap_or(0) >= limit {
            return false;
        }
    }
    if ability.loyalty_change.is_some() {
        // CR 606.3 — lealdade tem janela de feitiço e uma ativação por turno.
        if loyalty_used || !sorcery_timing(game, player) {
            return false;
        }
        if let Some(change) = ability.loyalty_change {
            if change < 0 && state.counter(&CounterKind::Loyalty) < -change {
                return false;
            }
        }
    }
    if enjoo_impede_o_custo(game, source, &ability.cost) {
        return false;
    }
    let ctx = ctx_for(Some(source), player, 0);
    if !query::eval_condition(game, &ability.restriction, &ctx) {
        return false;
    }
    can_pay_from(game, player, Some(source), &ability.cost, 0)
}

/// CR 302.6 — criatura que não está sob o mesmo controle desde o início do
/// turno do controlador não paga custo que a vire, salvo Ímpeto.
///
/// Virou função porque a checagem existia SÓ na habilidade ativada comum, e a
/// de mana passava batido: `activate_mana_ability` é o caminho compartilhado
/// entre a ativação manual do humano e o solucionador automático de mana do
/// bot, então Llanowar Elves recém-jogada produzia {G} no mesmo turno para os
/// dois. Achado em 28/08/2026 por sondagem da interface — o rótulo acessível
/// já dizia "com enjoo de invocação" enquanto o botão funcionava.
fn enjoo_impede_o_custo(game: &Game, source: ObjectId, cost: &Cost) -> bool {
    if !cost_taps_source(cost) {
        return false;
    }
    let Some(state) = game.state.object(source) else { return false };
    if !state.summoning_sick {
        return false;
    }
    layers::characteristics(game, source)
        .is_some_and(|chars| chars.is_creature() && !chars.has_keyword(&Keyword::Haste))
}

fn modal_option_count(effect: Option<&Effect>) -> Option<(usize, u8)> {
    match effect {
        Some(Effect::Modal { choose, options }) => Some((options.len(), *choose)),
        Some(e) => e.modal_targeted().map(|(choose, opts)| (opts.len(), choose)),
        None => None,
    }
}

/// CR 601.2f — custo total do lançamento: o mana já calculado mais os custos
/// adicionais impressos na carta. Um só `Cost` porque CR 601.2h manda pagar
/// tudo junto: `can_pay_from` responde por todas as partes de uma vez, e não
/// existe estado intermediário em que metade foi paga.
fn spell_full_cost(symbols: Vec<ManaSymbol>, card: &CardDef) -> Cost {
    match card.additional_cost() {
        Some(extra) => Cost::Composite(vec![Cost::Mana(symbols), extra]),
        None => Cost::Mana(symbols),
    }
}

/// Alvos exigidos pelo lançamento: os fixos da carta e, na cauda, os dos modos
/// escolhidos (CR 601.2b). É o mesmo layout que `stack::target_specs` monta na
/// resolução — as duas pontas usam `Effect::modal_target_specs`.
fn spell_specs_for_modes(card: &CardDef, modes: &[u8]) -> Vec<TargetSpec> {
    let mut specs = card.spell_targets.clone();
    if let Some(effect) = card.spell_effect.as_ref() {
        specs.extend(effect.modal_target_specs(modes));
    }
    specs
}

/// Combinações de modo. Sem modal, uma única entrada vazia.
fn mode_choices(modal: Option<(usize, u8)>) -> Vec<Vec<u8>> {
    let Some((count, choose)) = modal else { return vec![Vec::new()] };
    let choose = choose.max(1) as usize;
    if count == 0 || choose > count {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    let mut current = Vec::with_capacity(choose);
    combine_modes(count, choose, 0, &mut current, &mut out);
    if out.is_empty() {
        vec![Vec::new()]
    } else {
        out
    }
}

fn combine_modes(count: usize, choose: usize, start: usize, cur: &mut Vec<u8>, out: &mut Vec<Vec<u8>>) {
    if cur.len() == choose {
        out.push(cur.clone());
        return;
    }
    for i in start..count {
        cur.push(i as u8);
        combine_modes(count, choose, i + 1, cur, out);
        cur.pop();
    }
}

/// Produto cartesiano das listas de alvos legais, com teto determinístico.
///
/// Cada spec contribui `spec.slots()` posições, sempre — as que a escolha não
/// preencheu vão com [`TargetChoice::EMPTY`]. Assim `ObjRef::Target(i)`
/// continua sendo índice de posição para qualquer quantidade, e a ação
/// enumerada aqui tem exatamente o tamanho que `cast_spell` confere.
fn target_combinations(
    game: &Game,
    source: ObjectId,
    controller: PlayerId,
    specs: &[TargetSpec],
    x: u32,
) -> (Vec<Vec<TargetChoice>>, bool) {
    if specs.is_empty() {
        return (vec![Vec::new()], false);
    }
    let ctx = ctx_for(Some(source), controller, x);
    let mut combos: Vec<Vec<TargetChoice>> = vec![Vec::new()];
    let mut truncated = false;

    for spec in specs {
        let mut options = query::legal_targets(game, spec, &ctx);
        // CR 601.2a antes de 601.2c: a carta vai para a PILHA e só depois os
        // alvos são escolhidos, então uma mágica lançada do cemitério nunca é
        // candidata a alvo de si mesma — quando a escolha acontece, ela já não
        // está lá. A enumeração roda com a carta ainda no cemitério e por isso
        // enxergava o alvo; a execução, que move primeiro, recusava.
        //
        // O efeito disso numa mesa de verdade foi um SOFT-LOCK: Coffin Purge
        // (flashback, "exile target card from a graveyard") era oferecida
        // mirando a si mesma, o clique movia a carta para a pilha e a trazia de
        // volta sem lançar, sem gastar mana e sem mensagem, e o mesmo cardápio
        // reaparecia — 110 vezes seguidas numa partida de teste, no turno 48.
        options.retain(|alvo| !matches!(alvo, TargetChoice::Object(o) if *o == source));
        options.sort_by_key(target_key);
        options.dedup();
        // CR 601.2c — sem candidatos para o mínimo, o lançamento inteiro é
        // ilegal. Com mínimo zero, lista vazia de candidatos ainda deixa
        // lançar: "up to one target creature" sai com o campo limpo.
        if options.len() < spec.min_count() {
            return (Vec::new(), truncated);
        }
        let mut next: Vec<Vec<TargetChoice>> = Vec::new();
        'build: for base in &combos {
            // CR 601.2c — o mesmo objeto não pode ocupar dois alvos.
            let free: Vec<TargetChoice> =
                options.iter().copied().filter(|o| !base.contains(o)).collect();
            for group in spec_groups(&free, spec) {
                let mut extended = base.clone();
                extended.extend(group);
                next.push(extended);
                if next.len() >= MAX_TARGET_COMBOS {
                    truncated = true;
                    break 'build;
                }
            }
        }
        if next.is_empty() {
            return (Vec::new(), truncated);
        }
        combos = next;
    }
    (combos, truncated)
}

/// Escolhas possíveis para UM spec, já preenchidas até `spec.slots()`.
///
/// Enumera do maior número de alvos para o menor de propósito. O teto de
/// `MAX_TARGET_COMBOS` corta o fim da lista, e quem escreveu "up to two target
/// creatures" quase sempre quer as duas — deixar as escolhas cheias serem as
/// cortadas daria uma IA que nunca usa a carta por inteiro num campo grande.
fn spec_groups(free: &[TargetChoice], spec: &TargetSpec) -> Vec<Vec<TargetChoice>> {
    let slots = spec.slots();
    let min = spec.min_count();
    let mut out: Vec<Vec<TargetChoice>> = Vec::new();
    if min > free.len() {
        return out;
    }
    let mut size = slots.min(free.len());
    loop {
        let mut current: Vec<TargetChoice> = Vec::with_capacity(size);
        subsets(free, size, 0, &mut current, &mut out, slots);
        if size == min {
            break;
        }
        size -= 1;
    }
    out
}

/// Subconjuntos de `size` elementos em ordem crescente de índice, cada um já
/// completado com [`TargetChoice::EMPTY`] até `slots`.
fn subsets(
    free: &[TargetChoice],
    size: usize,
    start: usize,
    current: &mut Vec<TargetChoice>,
    out: &mut Vec<Vec<TargetChoice>>,
    slots: usize,
) {
    if current.len() == size {
        let mut group = current.clone();
        group.resize(slots, TargetChoice::EMPTY);
        out.push(group);
        return;
    }
    for i in start..free.len() {
        current.push(free[i]);
        subsets(free, size, i + 1, current, out, slots);
        current.pop();
    }
}

/// CR 601.2c — os alvos escolhidos servem para esta lista de specs?
///
/// Confere o que a enumeração já garante por construção, porque a mesma ação
/// também chega pela rede: tamanho total, quantidade dentro da faixa de cada
/// spec, posição vazia só no fim do bloco do spec, sem repetir alvo dentro do
/// mesmo spec, e cada alvo escolhido legal agora.
fn validate_target_slots(
    game: &Game,
    specs: &[TargetSpec],
    targets: &[TargetChoice],
    ctx: &EvalCtx,
) -> Result<(), ActionError> {
    let expected = crate::ir::target_slot_count(specs);
    if targets.len() != expected {
        return Err(ActionError::BadTargets(format!(
            "esperado {expected} posicao(oes) de alvo, recebido {}",
            targets.len()
        )));
    }
    for (spec, base) in specs.iter().zip(crate::ir::target_slot_bases(specs)) {
        let slice = &targets[base..base + spec.slots()];
        let chosen: Vec<TargetChoice> = slice.iter().copied().filter(|t| !t.is_empty()).collect();
        if chosen.len() < spec.min_count() {
            return Err(ActionError::BadTargets(format!(
                "{}: exige ao menos {} alvo(s)",
                spec.description,
                spec.min_count()
            )));
        }
        if slice[..chosen.len()].iter().any(TargetChoice::is_empty) {
            return Err(ActionError::BadTargets(format!(
                "{}: posicao vazia antes de alvo escolhido",
                spec.description
            )));
        }
        for (i, target) in chosen.iter().enumerate() {
            if chosen[..i].contains(target) {
                return Err(ActionError::BadTargets(format!(
                    "{}: mesmo alvo escolhido duas vezes",
                    spec.description
                )));
            }
            if !query::target_still_legal(game, *target, spec, ctx) {
                return Err(ActionError::BadTargets(spec.description.clone()));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Execução
// ---------------------------------------------------------------------------

pub fn execute(game: &mut Game, player: PlayerId, action: Action) -> Result<(), ActionError> {
    if game.state.is_over() {
        return Err(ActionError::GameOver);
    }
    match action {
        Action::PlayLand { object, face } => play_land(game, player, object, face),
        Action::CastSpell { object, face, targets, x, modes, mana_plan } => cast_spell(
            game,
            player,
            object,
            CastChoices { face, targets, x, modes, mana_plan },
        ),
        Action::ActivateAbility { source, index, targets, x, mana_plan } => {
            activate_ability(game, player, source, index, targets, x, &mana_plan)
        }
        Action::ActivateManaAbility { source, index, color } => {
            activate_mana_ability_action(game, player, source, index, color)
        }
        Action::PassPriority => Ok(()),
        other => Err(ActionError::Illegal(format!(
            "cast::execute não trata a ação {}",
            other.label()
        ))),
    }
}

/// CR 305.1 — jogar terreno não usa a pilha e não pode ser respondido.
fn play_land(
    game: &mut Game,
    player: PlayerId,
    object: ObjectId,
    face: u8,
) -> Result<(), ActionError> {
    if !sorcery_timing(game, player) {
        return Err(ActionError::Illegal("terreno fora da janela de feitiço".into()));
    }
    let in_hand = game
        .state
        .object(object)
        .map(|o| o.zone == ZoneId::hand(player) && o.controller == player)
        .unwrap_or(false);
    if !in_hand {
        return Err(ActionError::BadObject(object));
    }
    if !origin_faces(game, player, object).contains(&face) {
        return Err(ActionError::Illegal("face não é jogável desta zona".into()));
    }
    if !is_land_face(game, object, face) {
        return Err(ActionError::Illegal("objeto não é terreno".into()));
    }
    let Some(p) = game.state.players.get(player.index()) else {
        return Err(ActionError::WrongPlayer(player));
    };
    if p.lands_played_this_turn >= p.max_lands_per_turn {
        return Err(ActionError::Illegal("limite de terrenos do turno atingido".into()));
    }

    // CR 712.9 — a face escolhida vira para cima ANTES de o terreno entrar: é
    // ela que os efeitos de entrada e as camadas leem, e depois da mudança de
    // zona já é tarde.
    if let Some(o) = game.state.object_mut(object) {
        o.face = face;
    }
    let name = game.card_name(object);
    turn::move_object(game, object, ZoneId::BATTLEFIELD);
    if let Some(p) = game.state.players.get_mut(player.index()) {
        p.lands_played_this_turn += 1;
    }
    game.state.emit(GameEvent::LandPlayed { player, object });
    game.state.push_log(format!("joga {name}"), Some(player));
    Ok(())
}

/// Tudo que o jogador já decidiu ao mandar lançar. Anda junto de
/// `Action::CastSpell` até o pagamento, e viaja como um valor só porque nenhuma
/// etapa usa só metade: os modos dizem quais alvos existem, os alvos e o X
/// dizem o custo, e o plano de mana paga o custo.
struct CastChoices {
    face: u8,
    targets: Vec<TargetChoice>,
    x: u32,
    modes: Vec<u8>,
    mana_plan: Vec<ManaSourceChoice>,
}

/// CR 601.2 — a sequência completa de lançar uma mágica.
fn cast_spell(
    game: &mut Game,
    player: PlayerId,
    object: ObjectId,
    choices: CastChoices,
) -> Result<(), ActionError> {
    let CastChoices { face, targets, x, modes, mana_plan } = choices;
    let from = game
        .state
        .object(object)
        .map(|o| o.zone)
        .ok_or(ActionError::BadObject(object))?;
    // Uma pergunta só decide origem E face: `origin_faces` é a autoridade sobre
    // quem é lançável de onde, e recusa tanto a zona errada quanto a face que
    // aquela zona não oferece (a de trás de uma carta que transforma, a carta
    // inteira de um split).
    if !origin_faces(game, player, object).contains(&face) {
        return Err(ActionError::BadObject(object));
    }
    // CR 903.8 — só a zona de comando cobra taxa.
    let from_command = from == ZoneId::command(player)
        && commander::is_commander(&game.state, object);
    let Some(card_id) = card_of(game, object) else {
        return Err(ActionError::BadObject(object));
    };
    let db = Arc::clone(&game.db);
    let Some(card) = db.face(card_id, face) else {
        return Err(ActionError::BadObject(object));
    };
    if !can_cast_now(game, player, object, face, card) {
        return Err(ActionError::Illegal("timing inválido para lançar".into()));
    }
    // CR 715.3d — a marca de aventura não sobrevive à ida para a pilha, e não
    // deve mesmo: o lançamento consome a volta. Mas um lançamento revertido
    // (CR 601.2h) nunca aconteceu, e sem guardar a marca aqui a criatura ficaria
    // presa no exílio para sempre por uma tentativa que não deu em nada.
    let was_on_adventure = game.state.object(object).is_some_and(|o| o.on_adventure);
    // CR 601.2a — a carta vai para a pilha antes de escolher modos e alvos.
    turn::move_object(game, object, ZoneId::STACK);
    // CR 601.3e — o objeto na pilha É a metade escolhida. A face é virada logo
    // depois da mudança de zona porque `reset_for_zone_change` roda dentro dela;
    // daqui para a frente nome, custo, tipo e efeito lidos do objeto já são os
    // da face certa.
    if let Some(o) = game.state.object_mut(object) {
        o.face = face;
    }

    // CR 601.2b — modos. Vêm antes da conferência de alvos porque é o modo
    // escolhido que diz quantos alvos a mágica exige (`ModalTargeted`).
    let modes = resolve_modes(game, player, card.spell_effect.as_ref(), modes);
    let specs = spell_specs_for_modes(card, &modes);

    // CR 601.2c — alvos precisam ser legais no momento da escolha, e em
    // quantidade dentro da faixa que cada spec pede.
    // O nome é resolvido ANTES de reverter, e guardado: `revert_cast` toma
    // `game` emprestado como mutável, e depois dela o objeto já mudou de zona.
    // Sem o nome, a linha de log diz o QUE aconteceu e nunca A QUEM — foi
    // assim que 19.995 reversões numa mesma partida não identificaram a carta
    // (`docs/partidas/laco-de-lancamento-revertido.md`, 29/08/2026).
    let name = game.card_name(object);

    let ctx = ctx_for(Some(object), player, x);
    if let Err(err) = validate_target_slots(game, &specs, &targets, &ctx) {
        revert_cast(game, object, from, was_on_adventure);
        // O caminho de custo já falava; este calava, e a diferença aparece na
        // mesa: o jogador clica, nada acontece, e nada explica por quê.
        game.state
            .push_log(format!("lançamento revertido: alvo ilegal ({name})"), Some(player));
        return Err(err);
    }

    // CR 601.2f/g/h — custo total (mana e custos adicionais), habilidades de
    // mana, pagamento.
    let symbols = spell_face_cost(game, object, player, Some(from), face);
    let cost = spell_full_cost(symbols, card);
    if let Err(err) = pay_cost_from(game, player, Some(object), &cost, x, &mana_plan) {
        // CR 601.2h — pagamento impossível desfaz o lançamento.
        revert_cast(game, object, from, was_on_adventure);
        game.state
            .push_log(format!("lançamento revertido: custo não pago ({name})"), Some(player));
        return Err(err);
    }

    // CR 903.8 — só o lançamento que de fato aconteceu encarece o próximo.
    if from_command {
        commander::note_cast_from_command_zone(&mut game.state, object);
    }

    if let Some(p) = game.state.players.get_mut(player.index()) {
        p.spells_cast_this_turn += 1;
    }
    game.state.push_log(format!("lança {name}"), Some(player));
    game.state.emit(GameEvent::SpellCast { object, controller: player });
    game.push_event(MatchEvent::SpellCast {
        card: object,
        player,
        targets: object_targets(&targets),
    });

    stack::push_spell(game, object, player, targets, x, modes);
    Ok(())
}

/// CR 601.2h — lançamento ilegal é desfeito e o jogo volta ao estado anterior.
///
/// Isso não é mudança de zona de verdade: o evento nunca aconteceu, então
/// efeito de substituição nenhum pode se aplicar. A designação de comandante é
/// suspensa durante o retorno para que CR 903.9 não sequestre a carta a caminho
/// de casa.
fn revert_cast(game: &mut Game, object: ObjectId, from: ZoneId, was_on_adventure: bool) {
    let was_commander = game
        .state
        .object_mut(object)
        .map(|o| std::mem::replace(&mut o.is_commander, false))
        .unwrap_or(false);
    turn::move_object(game, object, from);
    if let Some(o) = game.state.object_mut(object) {
        o.is_commander = was_commander;
        o.on_adventure = was_on_adventure;
    }
}

/// CR 602.2 — ativar habilidade: custo pago, item vai para a pilha.
fn activate_ability(
    game: &mut Game,
    player: PlayerId,
    source: ObjectId,
    index: u16,
    targets: Vec<TargetChoice>,
    x: u32,
    plan: &[ManaSourceChoice],
) -> Result<(), ActionError> {
    // Cópia e não empréstimo: daqui para baixo o jogo é mutado — o custo pode
    // sacrificar a própria ficha em que a habilidade está impressa.
    let Some(printed) = game.abilities_of(source).get(index as usize).cloned() else {
        return Err(ActionError::Illegal(format!(
            "habilidade {index} de {source} não existe"
        )));
    };
    // A palavra-chave vira habilidade ativada aqui e em `collect_activation_actions`
    // pela mesma função, então o que o enumerador ofereceu é exatamente o que a
    // execução cobra — divergir entre os dois é oferecer ação que falha.
    let (ability, zone, discards_self) = match (&printed, derived::from_ability(&printed)) {
        (Ability::Activated(a), _) => (a.clone(), ZoneKind::Battlefield, false),
        (_, Some(d)) => (d.ability, d.zone, d.discards_self),
        _ => {
            return Err(ActionError::Illegal(format!(
                "habilidade {index} de {source} não é ativada"
            )))
        }
    };
    let loyalty_used = loyalty_ability_used(game, source);
    if !activation_legal(game, player, source, index, &ability, loyalty_used, zone) {
        return Err(ActionError::Illegal("habilidade não pode ser ativada agora".into()));
    }
    let ctx = ctx_for(Some(source), player, x);
    validate_target_slots(game, &ability.targets, &targets, &ctx)?;

    // CR 601.2h — custos são pagos juntos: confere antes de mexer em lealdade,
    // senão um X impagável deixaria o planeswalker com um marcador a menos.
    if !can_pay_from(game, player, Some(source), &ability.cost, x) {
        return Err(ActionError::CannotPay(describe_cost(&ability.cost)));
    }
    // CR 606.2 — o custo de lealdade é marcador, pago junto com o resto.
    if let Some(change) = ability.loyalty_change {
        apply_loyalty(game, source, change);
    }
    let cost = ability.cost.clone();
    pay_cost_from(game, player, Some(source), &cost, x, plan)?;

    // CR 702.29a — descartar ESTA carta é parte do custo de ciclar. Fica fora
    // de `pay_cost_from` porque `Cost::Discard` procura na mão com
    // `matching_in_zone`, que exclui `ctx.source` de propósito (CR 601.2a): a
    // mágica na pilha não pode se descartar para pagar a si mesma. Ciclar é o
    // caso oposto — a carta ainda está na mão e é justamente ela que sai.
    if discards_self {
        turn::move_object(game, source, ZoneId::graveyard(player));
        game.state
            .emit(GameEvent::CardDiscarded { player, object: source });
    }

    if let Some(state) = game.state.object_mut(source) {
        *state.ability_uses.entry(index).or_insert(0) += 1;
    }
    let name = game.card_name(source);
    let text = ability.text.clone();
    game.state
        .push_log(format!("{name} ativa: {text}"), Some(player));
    game.state.emit(GameEvent::AbilityActivated {
        ability: AbilityRef { object: source, index },
        controller: player,
    });
    game.push_event(MatchEvent::Log { text: format!("{name}: {text}") });

    stack::push_activated(game, source, index, player, targets, x);
    Ok(())
}

fn apply_loyalty(game: &mut Game, source: ObjectId, change: i32) {
    if change == 0 {
        return;
    }
    if let Some(state) = game.state.object_mut(source) {
        state.add_counter(CounterKind::Loyalty, change);
    }
    let event = if change > 0 {
        GameEvent::CountersAdded {
            object: source,
            kind: CounterKind::Loyalty,
            amount: change,
        }
    } else {
        GameEvent::CountersRemoved {
            object: source,
            kind: CounterKind::Loyalty,
            amount: -change,
        }
    };
    game.state.emit(event);
    game.push_event(MatchEvent::CountersChanged {
        card: source,
        kind: "Loyalty".to_string(),
        delta: change,
    });
}

/// Se a mágica é modal e o agente não trouxe modos, pergunta agora (CR 601.2b).
fn resolve_modes(
    game: &mut Game,
    player: PlayerId,
    effect: Option<&Effect>,
    modes: Vec<u8>,
) -> Vec<u8> {
    let Some((count, choose)) = modal_option_count(effect) else { return modes };
    if !modes.is_empty() || count == 0 {
        return modes;
    }
    let labels: Vec<String> = match effect {
        Some(Effect::Modal { options, .. }) => options.iter().map(|(l, _)| l.clone()).collect(),
        Some(e) => match e.modal_targeted() {
            Some((_, options)) => options.iter().map(|o| o.label.clone()).collect(),
            None => Vec::new(),
        },
        None => Vec::new(),
    };
    let action = game.ask(Request::ChooseModes {
        player,
        prompt: "escolha os modos".to_string(),
        options: labels,
        choose,
    });
    match action {
        Action::ChooseModes { modes } => modes,
        // Fallback determinístico: os primeiros modos da lista.
        _ => (0..choose.min(count as u8)).collect(),
    }
}

fn object_targets(targets: &[TargetChoice]) -> Vec<ObjectId> {
    targets
        .iter()
        .filter_map(|t| match t {
            TargetChoice::Object(o) => Some(*o),
            TargetChoice::Player(_) => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Testes — defeito 8 (tapar terreno à mão)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests_mana_manual {
    // `unwrap`/`expect` em teste é idiomático: o teste PRECISA explodir
    // quando a premissa falha, e a mensagem de pânico é o relatório. Interno
    // ao módulo de teste, não ao arquivo, para o código de produção acima
    // continuar coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::card::ManaAbility;
    use crate::engine::stack::testkit::{card, game_with_agents};
    use crate::engine::{Agent, FirstLegalAgent};
    use crate::event::Step;
    use crate::ids::CardDefId;
    use crate::ir::{Condition, PlayerRef, Value};
    use crate::mana::Color;
    use crate::types::CardType;

    const P0: PlayerId = PlayerId::P0;

    /// Placeholder de assento humano: só existe para `Agent::is_human()`
    /// devolver `true`. Nenhum teste aqui chama `decide` de verdade —
    /// `cast::priority_actions`/`cast::execute` são usados direto, então
    /// "decide" nunca precisa ser exercitado.
    struct HumanoDeMentira;
    impl Agent for HumanoDeMentira {
        fn name(&self) -> &str {
            "humano-de-mentira"
        }
        fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
            legal.first().cloned().unwrap_or(Action::PassPriority)
        }
        fn is_human(&self) -> bool {
            true
        }
    }

    /// Terreno básico sintético: `{T}: Adicione {R}`, sem carona.
    fn montanha(id: u32) -> CardDef {
        let mut def = card(id, "Montanha de Teste", vec![CardType::Land]);
        def.power = None;
        def.toughness = None;
        def.abilities = vec![Ability::Mana(ManaAbility {
            cost: Cost::Tap,
            production: ManaProduction::Fixed(vec![ManaSymbol::Colored(Color::Red)]),
            restriction: Condition::always(),
            rider: None,
            uses_per_turn: None,
            text: "{T}: Adicione {R}.".to_string(),
        })];
        def
    }

    /// Criatura artefato de custo `{3}` — o Palladium Myr do relato de
    /// 27/08/2026: "virei 3 mana e quando iria jogar um myr incolor o jogo
    /// não deixou". Genérico puro, nenhum símbolo colorido, para o teste
    /// medir exatamente a regra de que `{3}` se paga com mana de qualquer
    /// cor (CR 202.1).
    fn myr(id: u32) -> CardDef {
        let mut def = card(id, "Myr de Teste", vec![CardType::Artifact, CardType::Creature]);
        def.power = Some(2);
        def.toughness = Some(2);
        def.mana_cost = crate::mana::ManaCost { symbols: vec![ManaSymbol::Generic(3)] };
        def
    }

    /// Instantâneo sintético que custa `{R}` — só para provar que o pool
    /// flutuante é gasto antes de tapar outra fonte (requisito 4).
    fn choque(id: u32) -> CardDef {
        let mut def = card(id, "Choque de Teste", vec![CardType::Instant]);
        def.power = None;
        def.toughness = None;
        def.mana_cost = crate::mana::ManaCost { symbols: vec![ManaSymbol::Colored(Color::Red)] };
        def.spell_effect = Some(Effect::GainLife { amount: Value::Const(0), player: PlayerRef::You });
        def
    }

    /// Igual a `stack::testkit::put_on_battlefield`, mas escolhendo QUAL
    /// carta o objeto assume — o deck de teste é sempre 12 cópias da
    /// primeira carta da lista (`game_with_agents`), então uma mesa com
    /// Montanha E Choque precisa trocar o `CardDefId` do objeto depois de
    /// tirá-lo da biblioteca. Mesmo truque de `derived.rs::spawn_de`.
    fn spawn(game: &mut Game, dono: PlayerId, card_id: u32, zona: ZoneId) -> ObjectId {
        let id = zone_objects(game, ZoneId::library(dono))
            .first()
            .copied()
            .expect("biblioteca de teste vazia");
        if let Some(o) = game.state.object_mut(id) {
            o.card = CardDefId(card_id);
        }
        turn::move_object(game, id, zona);
        if let Some(o) = game.state.object_mut(id) {
            o.summoning_sick = false;
            o.tapped = false;
        }
        game.state.event_queue.clear();
        game.state.pending_triggers.clear();
        id
    }

    /// Mesa parada na fase principal de P0, pilha vazia, pool vazio — a
    /// janela de prioridade "comum" em que o defeito 8 acontece.
    fn mesa(cards: Vec<CardDef>, agents: Vec<Box<dyn Agent>>) -> Game {
        let mut game = game_with_agents(cards, agents);
        game.state.active_player = P0;
        game.state.priority_player = P0;
        game.state.step = Step::PrecombatMain;
        game.state.consecutive_passes = 0;
        game.state.event_queue.clear();
        game.state.pending_triggers.clear();
        game
    }

    /// Elfo de mana — criatura com `{T}: Adicione {G}`, o caso que expõe
    /// CR 302.6 na habilidade de MANA em vez da ativada comum.
    fn elfo(id: u32) -> CardDef {
        let mut def = card(id, "Elfo de Teste", vec![CardType::Creature]);
        def.power = Some(1);
        def.toughness = Some(1);
        def.abilities = vec![Ability::Mana(ManaAbility {
            cost: Cost::Tap,
            production: ManaProduction::Fixed(vec![ManaSymbol::Colored(Color::Green)]),
            restriction: Condition::always(),
            rider: None,
            uses_per_turn: None,
            text: "{T}: Adicione {G}.".to_string(),
        })];
        def
    }

    /// Floresta de teste — o par VERDE de `montanha`.
    ///
    /// Existe para montar mesa com duas fontes de `{G}` de flexibilidade
    /// IGUAL: é o empate que faz `collect_sources` cair no desempate por id,
    /// e é ele que expõe o defeito do teste abaixo.
    fn floresta(id: u32) -> CardDef {
        let mut def = card(id, "Floresta de Teste", vec![CardType::Land]);
        def.power = None;
        def.toughness = None;
        def.abilities = vec![Ability::Mana(ManaAbility {
            cost: Cost::Tap,
            production: ManaProduction::Fixed(vec![ManaSymbol::Colored(Color::Green)]),
            restriction: Condition::always(),
            rider: None,
            uses_per_turn: None,
            text: "{T}: Adicione {G}.".to_string(),
        })];
        def
    }

    /// Elfo enjoado não pode ROUBAR o pagamento de uma floresta sã.
    ///
    /// Achado JOGANDO em 30/08/2026, turno 3 de um Commander: Fyndhorn Elves
    /// recém-descido ao lado de uma Forest desvirada, e o motor recusando um
    /// custo de `{G}` que a Forest pagava sozinha, com "pool insuficiente após
    /// ativar fontes para {G}".
    ///
    /// `collect_sources` não aplicava CR 302.6, então o elfo entrava na lista
    /// de fontes. A ordenação `(flexibility, object.0)` o punha ANTES da
    /// floresta (id menor, mesma flexibilidade), `match_all` casava o único
    /// pip com ele, e `activate_mana_ability` — que aplica CR 302.6 — recusava
    /// na execução. `pay_mana` não replaneja: o pool ficava vazio.
    ///
    /// Por que `elfo_enjoado_nao_produz_mana_nem_e_oferecido` não pegou: lá o
    /// elfo está SOZINHO no campo. Com uma fonte só, não há solução para
    /// roubar, e o buraco de `collect_sources` fica invisível. É preciso a
    /// segunda fonte, sã, para o defeito aparecer.
    #[test]
    fn elfo_enjoado_nao_rouba_pagamento_de_floresta_sa() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![elfo(0), floresta(1)], agents);

        // A floresta nasce PRIMEIRO de proposito: `spawn` consome a
        // biblioteca pelo topo, entao quem nasce antes fica com o id MAIOR. O
        // elfo precisa do id menor para vencer o desempate de
        // `sort_by_key((flexibility, object.0))` — e essa vitoria que fazia o
        // planejador gastar o pip nele.
        let mata = spawn(&mut game, P0, 1, ZoneId::BATTLEFIELD);
        let elf = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);

        // O defeito depende da ORDEM: sem este guard o teste poderia passar
        // por acidente numa montagem em que a floresta já viesse primeiro.
        assert!(
            elf.0 < mata.0,
            "montagem inválida: o elfo precisa ter id MENOR que a floresta,              senão o desempate de collect_sources não é exercitado"
        );

        if let Some(o) = game.state.object_mut(elf) {
            o.summoning_sick = true;
        }

        let simbolos = vec![ManaSymbol::Colored(Color::Green)];

        let solucao = match solve_mana(&game, P0, &simbolos, 0, None, 0) {
            Some(s) => s,
            None => panic!("a floresta desvirada paga {{G}} sozinha"),
        };
        assert!(
            solucao.activations.iter().all(|a| a.source != elf),
            "CR 302.6 — solve_mana escolheu o elfo enjoado como fonte: {:?}",
            solucao.activations
        );
        assert!(
            solucao.activations.iter().any(|a| a.source == mata),
            "a floresta sã tinha que ser a fonte escolhida"
        );

        assert!(
            pay_mana(&mut game, P0, &simbolos, 0, &[]).is_ok(),
            "com uma floresta desvirada no campo, {{G}} TEM de ser pagável"
        );
        assert!(
            game.state.object(mata).is_some_and(|o| o.tapped),
            "a floresta é que devia ter virado"
        );
        assert!(
            game.state.object(elf).is_some_and(|o| !o.tapped),
            "o elfo enjoado não podia ter sido virado"
        );

        // Contraprova: sem a floresta o custo é MESMO impagável. Sem ela as
        // asserções acima passariam num motor que ignora fonte nenhuma.
        if let Some(o) = game.state.object_mut(mata) {
            o.tapped = true;
        }
        assert!(
            solve_mana(&game, P0, &simbolos, 0, None, 0).is_none(),
            "só o elfo enjoado disponível: {{G}} tem de ser impagável"
        );
    }

    /// CR 302.6 na habilidade de MANA, nos dois caminhos que existem.
    ///
    /// A checagem morava só em `can_activate` (habilidade ativada comum). A de
    /// mana passava batido, e `activate_mana_ability` é COMPARTILHADA entre a
    /// ativação manual do humano e o solucionador automático do bot — então
    /// uma criatura recém-jogada produzia mana no mesmo turno para os dois.
    /// Achado em 28/08/2026 sondando a interface: o rótulo acessível já dizia
    /// "com enjoo de invocação" enquanto o botão funcionava.
    #[test]
    fn elfo_enjoado_nao_produz_mana_nem_e_oferecido() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![elfo(0)], agents);
        let elf = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);
        if let Some(o) = game.state.object_mut(elf) {
            o.summoning_sick = true;
        }

        let legal = priority_actions(&game, P0);
        assert!(
            !legal.iter().any(|a| matches!(a, Action::ActivateManaAbility { source, .. } if *source == elf)),
            "criatura enjoada não pode NEM SER OFERECIDA: botão que falha ao clicar é pior que botão ausente: {legal:?}"
        );

        // O caminho de execução é o que vale de verdade: é por ele que o bot
        // resolve mana sozinho, sem passar pela lista de ações do humano.
        let choice = ManaSourceChoice { source: elf, ability_index: 0, color: None };
        assert!(
            !activate_mana_ability(&mut game, P0, choice),
            "CR 302.6 — custo que vira criatura sem Impeto recem-jogada nao pode ser pago"
        );

        // Sem o par abaixo as duas asserções acima passariam num motor que
        // simplesmente nunca deixa elfo nenhum produzir mana.
        if let Some(o) = game.state.object_mut(elf) {
            o.summoning_sick = false;
        }
        let choice = ManaSourceChoice { source: elf, ability_index: 0, color: None };
        assert!(
            activate_mana_ability(&mut game, P0, choice),
            "passado o enjoo, o mesmo elfo TEM de produzir mana"
        );
    }

    /// Mágica lançada do cemitério não é alvo de si mesma (CR 601.2a/2c).
    ///
    /// Achado JOGANDO, e o defeito era um soft-lock: Coffin Purge (flashback,
    /// "exile target card from a graveyard") aparecia no cardápio mirando a si
    /// mesma. A enumeração roda com a carta ainda no cemitério e a enxergava
    /// como alvo; a execução move para a pilha ANTES de conferir alvos, então
    /// recusava — e revertia em silêncio. O jogador clicava, nada acontecia, o
    /// mesmo cardápio voltava. Numa partida de teste isso se repetiu 110 vezes
    /// seguidas, e o `Stack -> Exile` do flashback nunca chegava a rodar.
    #[test]
    fn magica_do_cemiterio_nao_se_oferece_como_proprio_alvo() {
        use crate::ir::{Selector, TargetKind, TargetSpec, ZoneScope};

        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![montanha(0)], agents);
        let no_cemiterio = spawn(&mut game, P0, 0, ZoneId::graveyard(P0));
        let outra = spawn(&mut game, P0, 0, ZoneId::graveyard(P0));

        let spec = TargetSpec {
            kind: TargetKind::Object(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::Any,
                owner_scope: None,
                max: None,
            }),
            description: "alvo de carta num cemitério".to_string(),
            min: 1,
            max: 1,
        };
        let (combos, _) = target_combinations(&game, no_cemiterio, P0, &[spec], 0);

        assert!(
            !combos
                .iter()
                .any(|c| c.contains(&TargetChoice::Object(no_cemiterio))),
            "a própria mágica não pode ser candidata: quando os alvos são              escolhidos ela já está na pilha, e a execução recusaria — o              cardápio prometeria uma jogada impossível: {combos:?}"
        );
        assert!(
            combos
                .iter()
                .any(|c| c.contains(&TargetChoice::Object(outra))),
            "a OUTRA carta do cemitério continua alvo legal — sem isto a              asserção acima passaria num motor que não oferece alvo nenhum: {combos:?}"
        );
    }

    /// Requisito 1: assento humano com terreno desvirado ganha a ação.
    #[test]
    fn humano_ve_ativacao_manual_de_terreno_desvirado() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![montanha(0)], agents);
        let mtn = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);

        let legal = priority_actions(&game, P0);
        assert!(
            legal.iter().any(
                |a| matches!(a, Action::ActivateManaAbility { source, color: None, .. } if *source == mtn)
            ),
            "Montanha desvirada tem que oferecer ActivateManaAbility ao assento humano: {legal:?}"
        );
    }

    /// Requisito 2: o mesmo tabuleiro, mas o assento é bot — a lista de
    /// ações legais nunca inclui `ActivateManaAbility`. Como o bot nunca
    /// ganhou esta variante em nenhum ponto do código (só
    /// `enumerate_priority` a adiciona, e só quando `is_human()` é
    /// verdadeiro), provar "nunca aparece" aqui é o mesmo que provar que a
    /// lista do bot é idêntica à de antes desta mudança — não havia
    /// `ActivateManaAbility` para aparecer ANTES da mudança, e continua não
    /// havendo DEPOIS para este assento.
    #[test]
    fn bot_nunca_ganha_ativacao_manual_de_mana() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![montanha(0)], agents);
        let _mtn = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);

        let legal = priority_actions(&game, P0);
        assert!(
            !legal.iter().any(|a| matches!(a, Action::ActivateManaAbility { .. })),
            "bot não pode ganhar ação de ativação manual de mana: {legal:?}"
        );
    }

    /// Defeito "concede-nao-concede" (`docs/partidas/verificacao-2.md`, seção
    /// 1): a metade de fora do conserto. `HumanAgent::decide`
    /// (`mtg-server/src/human.rs`) já sabia transformar uma concessão
    /// pendente em `Action::Concede` — mas só quando essa ação já estava em
    /// `legal`, e `enumerate_priority` nunca a colocava lá. Este teste prova
    /// a metade que faltava: o assento HUMANO em janela de prioridade tem
    /// `Action::Concede` no cardápio (CR 104.3a — conceder vale a qualquer
    /// momento em que se tem prioridade), mesmo sem carta nenhuma em campo.
    #[test]
    fn humano_ganha_oferta_de_concessao_em_prioridade() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let game = mesa(vec![montanha(0)], agents);

        let legal = priority_actions(&game, P0);
        assert!(
            legal.iter().any(|a| matches!(a, Action::Concede)),
            "assento humano em janela de prioridade tem que poder conceder (CR 104.3a): {legal:?}"
        );
    }

    /// A outra armadilha que o próprio pedido do conserto nomeia: o BOT não
    /// pode ganhar esta opção. Um `FirstLegalAgent` pega sempre a primeira
    /// ação legal — se `Action::Concede` aparecesse na lista dele, a partida
    /// se encerraria sozinha na primeira janela de prioridade, sem decisão
    /// nenhuma, só um artefato de `enumerate_priority` ter esquecido de
    /// filtrar por `is_human()`.
    #[test]
    fn bot_nunca_ganha_oferta_de_concessao() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
        let game = mesa(vec![montanha(0)], agents);

        let legal = priority_actions(&game, P0);
        assert!(
            !legal.iter().any(|a| matches!(a, Action::Concede)),
            "bot não pode ganhar a opção de conceder — ele concederia sozinho na primeira janela: {legal:?}"
        );
    }

    /// Requisito 3: ativar credita o pool, vira o terreno, e — CR 605.3a —
    /// não usa a pilha. A prioridade continuar com quem agiu é o mesmo braço
    /// genérico de `turn.rs` que qualquer ação não-passe já usa (`other =>
    /// { ...; priority_player = player }`), então o que prova a ativação de
    /// mana em particular é justamente ISTO: a pilha continuar vazia — uma
    /// habilidade ativada comum teria empilhado algo ali.
    #[test]
    fn ativar_mana_credita_pool_vira_terreno_e_nao_usa_pilha() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![montanha(0)], agents);
        let mtn = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);

        let acao = Action::ActivateManaAbility { source: mtn, index: 0, color: None };
        execute(&mut game, P0, acao).expect("ativação de mana legal tem que executar");

        assert_eq!(
            game.state.player(P0).mana_pool.colored[Color::Red.index()],
            1,
            "o pool tinha que ganhar 1 mana vermelho"
        );
        assert!(
            game.state.object(mtn).expect("montanha sumiu").tapped,
            "a montanha tinha que virar"
        );
        assert!(
            game.state.stack.is_empty(),
            "CR 605.3a: habilidade de mana não usa a pilha"
        );
    }

    /// Requisito 4: com {R} flutuando no pool, conjurar um feitiço de {R}
    /// usa o pool — a segunda Montanha continua desvirada. Prova que
    /// `solve_mana` (que já colocava o pool na frente das fontes novas)
    /// continua fazendo isso quando o pool foi enchido pela ativação MANUAL,
    /// não só pela automática.
    #[test]
    fn mana_flutuante_e_usada_antes_de_tapar_outro_terreno() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![montanha(0), choque(1)], agents);
        let mtn_a = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);
        let mtn_b = spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD);
        let choque_obj = spawn(&mut game, P0, 1, ZoneId::hand(P0));

        // Flutua {R} tapando só a primeira Montanha.
        let tap = Action::ActivateManaAbility { source: mtn_a, index: 0, color: None };
        execute(&mut game, P0, tap).expect("ativação de mana legal tem que executar");
        assert!(game.state.object(mtn_a).expect("montanha A sumiu").tapped);
        assert!(!game.state.object(mtn_b).expect("montanha B sumiu").tapped);

        let conjurar = Action::CastSpell {
            object: choque_obj,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        execute(&mut game, P0, conjurar).expect("Choque de {R} tinha que ser lançável com o pool cheio");

        assert!(
            !game.state.object(mtn_b).expect("montanha B sumiu").tapped,
            "a segunda Montanha não podia ter sido tapada: o pool já cobria o custo"
        );
        assert_eq!(
            game.state.player(P0).mana_pool.colored[Color::Red.index()],
            0,
            "o {{R}} flutuante tinha que ser gasto no pagamento"
        );
    }

    /// O relato de 27/08/2026, reproduzido: "virei 3 mana e quando iria jogar
    /// um myr incolor o jogo não deixou".
    ///
    /// Três Montanhas desviradas e um `{3}` na mão. A jogada tem que estar
    /// disponível nos DOIS momentos, e por caminhos diferentes:
    ///
    /// - ANTES de tapar, porque `solve_mana` conta as fontes desviradas além
    ///   do pool — é o que faz a carta aparecer como jogável de saída;
    /// - DEPOIS de tapar as três, porque aí o pool tem {R}{R}{R} e `{3}` é
    ///   genérico, que CR 202.1 manda pagar com mana de qualquer cor.
    ///
    /// O segundo é o que o relato acusa. Se ele quebrar, o sintoma no jogo é
    /// duplo e foi exatamente o que o usuário viu: a carta não pode ser
    /// lançada E o turno acaba sozinho, porque sem `CastSpell` na lista sobra
    /// só `PassPriority`, e `human.rs::vale_perguntar` (`legal.len() > 1`)
    /// para de perguntar quando só resta passar.
    #[test]
    fn tres_terrenos_tapados_pagam_custo_generico_de_tres() {
        let agents: Vec<Box<dyn Agent>> =
            vec![Box::new(HumanoDeMentira), Box::new(FirstLegalAgent)];
        let mut game = mesa(vec![montanha(0), myr(1)], agents);
        let mtns: Vec<ObjectId> =
            (0..3).map(|_| spawn(&mut game, P0, 0, ZoneId::BATTLEFIELD)).collect();
        let myr_obj = spawn(&mut game, P0, 1, ZoneId::hand(P0));

        let lanca_o_myr = |g: &Game| {
            priority_actions(g, P0)
                .iter()
                .any(|a| matches!(a, Action::CastSpell { object, .. } if *object == myr_obj))
        };

        assert!(
            lanca_o_myr(&game),
            "com 3 fontes desviradas, o {{3}} tinha que aparecer como lançável ANTES de tapar"
        );

        for mtn in &mtns {
            let tap = Action::ActivateManaAbility { source: *mtn, index: 0, color: None };
            execute(&mut game, P0, tap).expect("tapar Montanha desvirada é legal");
        }

        assert_eq!(
            game.state.player(P0).mana_pool.colored[Color::Red.index()],
            3,
            "as três Montanhas tinham que ter deixado {{R}}{{R}}{{R}} flutuando"
        );
        assert!(
            lanca_o_myr(&game),
            "CR 202.1: {{3}} é genérico e se paga com mana de QUALQUER cor — \
             com {{R}}{{R}}{{R}} no pool o Myr tinha que continuar lançável"
        );

        // E lançar de verdade tem que consumir o pool, não pedir fonte nova
        // (não há nenhuma: as três Montanhas já estão tapadas).
        let conjurar = Action::CastSpell {
            object: myr_obj,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        };
        execute(&mut game, P0, conjurar).expect("o Myr tinha que ser lançável com o pool cheio");
        assert_eq!(
            game.state.player(P0).mana_pool.colored[Color::Red.index()],
            0,
            "o pagamento tinha que zerar o pool"
        );
    }
}

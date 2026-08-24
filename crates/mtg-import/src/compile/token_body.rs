//! Corpo das **fichas predefinidas** (CR 111.4).
//!
//! Treasure, Food, Clue, Blood e Lander são fichas cujo corpo é fixado pelas
//! regras, não pelo texto da carta que as cria. A carta quase sempre diz só
//! quantas — "create a Treasure token" não conta o que um Treasure faz —, e o
//! lembrete entre parênteses que às vezes acompanha é removido antes de o
//! compilador ver a frase. Por isso o corpo mora aqui e não é lido do texto:
//! ler do texto erraria justamente na maioria das cartas, que não o descreve.
//!
//! Espelha `cards/tokens.lua`. As duas fontes precisam concordar porque o
//! motor não distingue ficha vinda de Lua de ficha vinda do compilador.

use mtg_core::card::{Ability, ActivatedAbility, ManaAbility, ManaProduction};
use mtg_core::ir::{
    Condition, Cost, Effect, Filter, PlayerRef, SearchDest, TimingRestriction, TokenSpec, Value,
};
use mtg_core::mana::ManaSymbol;
use mtg_core::types::{CardType, Supertype, TypeLine};

/// Planta da ficha cujo nome aparece na frase, em minúsculas.
///
/// `None` para nome desconhecido: quem chama devolve `Unsupported` em vez de
/// inventar uma ficha 0/0 muda.
pub(super) fn predefined(name: &str) -> Option<TokenSpec> {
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
                Effect::SearchLibrary {
                    count: Value::c(1),
                    filter: Filter::And(vec![
                        Filter::HasSupertype(Supertype::Basic),
                        Filter::HasType(CardType::Land),
                    ]),
                    player: PlayerRef::You,
                    dest: SearchDest::Battlefield { tapped: true },
                },
                "{2}, {T}, Sacrifice this artifact: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
            )],
        ),
        _ => return None,
    };
    Some(spec)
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

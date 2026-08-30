//! Linha de tipos, supertipos, subtipos, marcadores.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CardType {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Land,
    Planeswalker,
    Sorcery,
    Kindred,
}

impl CardType {
    /// CR 110.4a — tipos que produzem permanentes.
    pub fn is_permanent(self) -> bool {
        matches!(
            self,
            CardType::Artifact
                | CardType::Battle
                | CardType::Creature
                | CardType::Enchantment
                | CardType::Land
                | CardType::Planeswalker
        )
    }
    pub fn is_spell_only(self) -> bool {
        matches!(self, CardType::Instant | CardType::Sorcery)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Supertype {
    Basic,
    Legendary,
    Snow,
    World,
}

/// Subtipo é string livre: o conjunto muda a cada set e não cabe em enum fechado.
pub type Subtype = String;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TypeLine {
    pub supertypes: Vec<Supertype>,
    pub types: Vec<CardType>,
    pub subtypes: Vec<Subtype>,
}

impl TypeLine {
    pub fn has_type(&self, t: CardType) -> bool {
        self.types.contains(&t)
    }
    pub fn has_supertype(&self, t: Supertype) -> bool {
        self.supertypes.contains(&t)
    }
    pub fn has_subtype(&self, s: &str) -> bool {
        self.subtypes.iter().any(|x| x.eq_ignore_ascii_case(s))
    }
    pub fn is_permanent(&self) -> bool {
        self.types.iter().any(|t| t.is_permanent())
    }
    pub fn is_creature(&self) -> bool {
        self.has_type(CardType::Creature)
    }
    pub fn is_land(&self) -> bool {
        self.has_type(CardType::Land)
    }
    pub fn render(&self) -> String {
        let mut s = String::new();
        for sup in &self.supertypes {
            s.push_str(&format!("{sup:?} "));
        }
        let types: Vec<String> = self.types.iter().map(|t| format!("{t:?}")).collect();
        s.push_str(&types.join(" "));
        if !self.subtypes.is_empty() {
            s.push_str(" — ");
            s.push_str(&self.subtypes.join(" "));
        }
        s
    }
}

// ---------------------------------------------------------------------------
// Tipos de criatura (CR 205.3m)
// ---------------------------------------------------------------------------

/// Todos os tipos de criatura que o catálogo conhece.
///
/// Não é digitada de memória: é **derivada** de `data/catalog.db`
/// (`type_line_text`) — todo subtipo que aparece numa linha de tipo que
/// contém "Creature" é, por construção, um tipo de criatura. Rodada 13
/// recusou esta lista por não existir fonte canônica; a fonte é o próprio
/// dado, e é isso que licencia o `changeling` (CR 702.73a) a existir.
///
/// Curadoria aplicada sobre a extração crua (387 tokens) antes de congelar
/// esta lista, cada uma com o motivo medido no dado, não suposto:
///   - Cartas de sets silver-border/playtest excluídas da derivação —
///     `ugl` (Unglued), `unh` (Unhinged), `ust` (Unstable), `unf`/`tunf`
///     (Unfinity), `und` (Unsanctioned), `unk` (Unknown Event), `cmb2`
///     (Mystery Booster Playtest Cards 2). A linha de tipo delas é piada,
///     não regra: `B.F.M. (Big Furry Monster)` é
///     `Creature — The Biggest, Baddest, Nastiest,` porque o nome do tipo
///     continua na segunda metade da carta, e um lorde de tribo que
///     absorvesse "The" ou "Baddest," como tipo de criatura estaria errado
///     silenciosamente. Sem essa exclusão a extração trazia 353 tokens; com
///     ela, os 7 tokens não-alfabéticos (`Baddest,`, `and/or`, `of`, ...)
///     desapareceram sozinhos.
///   - `Forest` e `Mountain` excluídos mesmo depois do filtro de sets: são
///     tipos de TERRENO (CR 205.3g), não de criatura, e aparecem na
///     extração só porque `Dryad Arbor` (`Land Creature — Forest Dryad`,
///     real, legal) e `Gobland` (`Land Creature — Mountain Goblin`, real,
///     `mb2`) são "Land Creature": a linha de tipo não separa qual subtipo
///     pertence a qual tipo de carta, e `Dryad`/`Goblin` são os tipos de
///     CRIATURA verdadeiros dessas duas cartas — `Forest`/`Mountain` não
///     entram aqui mesmo assim.
///
/// 334 entradas depois da curadoria — mais que a ordem de grandeza ~290 de
/// antes das cruzadas Universes Beyond (Doctor Who, Star Trek, Marvel's
/// Spider-Man, Transformers/Warhammer 40k, Final Fantasy) neste catálogo,
/// cada uma somando tipos novos e reais (`Time`, `Lord`, `Klingon`,
/// `Astartes`, `C'tan`, `Qu`, ...) que não existiam na lista antiga.
///
/// Cada palavra é um subtipo por si — a linha de tipo do jogo nunca tem
/// subtipo de duas palavras. "Time Lord" na carta é DOIS tipos, `Time` e
/// `Lord`, não um só: é assim que o próprio jogo lê a linha de tipo, e é
/// por isso que os dois aparecem separados aqui.
pub const CREATURE_TYPES: &[&str] = &[
    "Advisor", "Aetherborn", "Alicorn", "Alien", "Ally", "Andorian", "Angel", "Antelope", "Ape",
    "Archer", "Archon", "Armadillo", "Armored", "Artificer", "Assassin", "Assembly-Worker",
    "Astartes", "Athlete", "Atog", "Aurochs", "Autobot", "Avatar", "Azra", "Background",
    "Badger", "Barbarian", "Bard", "Basilisk", "Bat", "Bear", "Beast", "Beaver", "Beeble",
    "Beholder", "Berserker", "Bird", "Bison", "Boar", "Book", "Borg", "Bringer", "Brushwagg",
    "C'tan", "Caitian", "Camel", "Capybara", "Carrier", "Cat", "Centaur", "Champion", "Chicken",
    "Chimera", "Citizen", "Cleric", "Clown", "Clue", "Cockatrice", "Construct", "Cow", "Coward",
    "Coyote", "Crab", "Crocodile", "Custodes", "Cyberman", "Cyclops", "Dalek", "Dauthi",
    "Demigod", "Demon", "Detective", "Devil", "Dinosaur", "Djinn", "Doctor", "Dog", "Dragon",
    "Drake", "Dreadnought", "Drix", "Drone", "Druid", "Dryad", "Dwarf", "Echidna", "Efreet",
    "Egg", "Elder", "Eldrazi", "Elemental", "Elephant", "Elf", "Elk", "Equipment", "Eternal",
    "Eye", "Faerie", "Ferret", "Fish", "Flagbearer", "Food", "Fox", "Fractal", "Frog", "Fungus",
    "Gamer", "Gamma", "Gargoyle", "Giant", "Giraffe", "Gith", "Glimmer", "Gnoll", "Gnome",
    "Goat", "Goblin", "God", "Golem", "Gorgon", "Gorn", "Gremlin", "Griffin", "Hag", "Halfling",
    "Hamster", "Harpy", "Hedgehog", "Hellion", "Hero", "Hippo", "Hippogriff", "Homarid",
    "Homunculus", "Horror", "Horse", "Human", "Hydra", "Hyena", "Illusion", "Imp", "Incarnation",
    "Inhuman", "Inkling", "Inquisitor", "Insect", "Jackal", "Jellyfish", "Juggernaut",
    "Kangaroo", "Kavu", "Kelpien", "Kirin", "Kithkin", "Klingon", "Knight", "Kobold", "Kor",
    "Kraken", "Kree", "Lamia", "Lammasu", "Lanthanite", "Leech", "Lemur", "Leviathan",
    "Lhurgoyf", "Licid", "Lizard", "Lobster", "Lord", "Manticore", "Masticore", "Mercenary",
    "Merfolk", "Metathran", "Minion", "Minotaur", "Mite", "Mole", "Monger", "Mongoose", "Monk",
    "Monkey", "Moogle", "Moonfolk", "Mount", "Mouse", "Mutant", "Myr", "Mystic", "Nautilus",
    "Necron", "Nephilim", "Nightmare", "Nightstalker", "Ninja", "Noble", "Noggle", "Nomad",
    "Nymph", "Octopus", "Officer", "Ogre", "Ooze", "Orc", "Orgg", "Orion", "Otter", "Ouphe",
    "Ox", "Oyster", "Pangolin", "Peasant", "Pegasus", "Performer", "Pest", "Phelddagrif",
    "Phoenix", "Phyrexian", "Pilot", "Pirate", "Plant", "Platypus", "Pony", "Porcupine",
    "Possum", "Praetor", "Primarch", "Processor", "Q", "Qu", "Rabbit", "Raccoon", "Ranger",
    "Rat", "Rebel", "Rhino", "Rigger", "Robot", "Rogue", "Sable", "Saga", "Salamander",
    "Samurai", "Sand", "Saproling", "Satyr", "Scarecrow", "Scientist", "Scorpion", "Scout",
    "Seal", "Serpent", "Shade", "Shaman", "Shapeshifter", "Shark", "Sheep", "Shi'ar", "Shrine",
    "Siren", "Skeleton", "Skrull", "Skunk", "Slith", "Sliver", "Sloth", "Slug", "Snail",
    "Snake", "Soldier", "Soltari", "Sorcerer", "Spawn", "Specter", "Spellshaper", "Sphinx",
    "Spider", "Spike", "Spirit", "Sponge", "Spuzzem", "Spy", "Squid", "Squirrel", "Starfish",
    "Surrakar", "Survivor", "Symbiote", "Synth", "Talosian", "Tellarite", "Thalakos",
    "Tholian", "Thopter", "Thrull", "Tiefling", "Time", "Tosk", "Toy", "Treasure", "Treefolk",
    "Trilobite", "Troll", "Turtle", "Tyranid", "Unicorn", "Utrom", "Vampire", "Varmint",
    "Vedalken", "Villain", "Volver", "Vorta", "Vulcan", "Wall", "Walrus", "Warlock", "Warrior",
    "Weasel", "Weird", "Werewolf", "Whale", "Wizard", "Wolf", "Wolverine", "Wombat", "Worm",
    "Wraith", "Wurm", "Xindi", "Yeti", "Zombie", "Zubera",
];

/// CR 205.3m — `s` é um dos tipos de criatura conhecidos (comparação sem
/// diferenciar maiúscula/minúscula, como o resto de `TypeLine`).
pub fn is_creature_type(s: &str) -> bool {
    CREATURE_TYPES.iter().any(|t| t.eq_ignore_ascii_case(s))
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CounterKind {
    PlusOnePlusOne,
    MinusOneMinusOne,
    Loyalty,
    Charge,
    Poison,
    Stun,
    Shield,
    Named(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
    Special,
}

impl Rarity {
    /// Nome usado pelo Scryfall e gravado no banco. Ida e volta com
    /// `from_slug`; há teste garantindo.
    pub fn slug(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Mythic => "mythic",
            Rarity::Special => "special",
        }
    }

    /// Converte o texto do Scryfall. `bonus` é a raridade das folhas de bônus
    /// e não tem variante própria: cai em `Special`, que é o que ela é na
    /// prática para qualquer regra de construção.
    pub fn from_slug(s: &str) -> Option<Rarity> {
        match s.trim().to_ascii_lowercase().as_str() {
            "common" => Some(Rarity::Common),
            "uncommon" => Some(Rarity::Uncommon),
            "rare" => Some(Rarity::Rare),
            "mythic" => Some(Rarity::Mythic),
            "special" | "bonus" => Some(Rarity::Special),
            _ => None,
        }
    }
}

#[cfg(test)]
mod rarity_tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::Rarity;

    const ALL: [Rarity; 5] = [
        Rarity::Common,
        Rarity::Uncommon,
        Rarity::Rare,
        Rarity::Mythic,
        Rarity::Special,
    ];

    #[test]
    fn raridade_faz_ida_e_volta_pelo_slug() {
        for r in ALL {
            let Some(voltou) = Rarity::from_slug(r.slug()) else {
                panic!("slug '{}' de {r:?} nao volta a ser raridade", r.slug());
            };
            assert_eq!(voltou, r);
        }
        assert_eq!(Rarity::from_slug("MYTHIC"), Some(Rarity::Mythic));
        assert_eq!(Rarity::from_slug("bonus"), Some(Rarity::Special));
        assert_eq!(Rarity::from_slug("lendaria"), None);
    }
}

#[cfg(test)]
mod creature_types_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::{is_creature_type, CREATURE_TYPES};
    use std::collections::HashSet;

    /// A ordem de grandeza esperada era ~290 (lista antiga, sem as cruzadas
    /// Universes Beyond). Esta trava não fixa 334 exato — só garante que uma
    /// edição futura não derrape para "esqueci de colar a lista inteira"
    /// (poucas dezenas) nem para "colei o dump cru sem curar" (387, com lixo).
    #[test]
    fn tamanho_bate_a_ordem_de_grandeza_esperada() {
        let n = CREATURE_TYPES.len();
        assert!(
            (300..360).contains(&n),
            "CREATURE_TYPES tem {n} entradas, fora da faixa 300..360 \
             esperada para a curadoria desta rodada"
        );
    }

    #[test]
    fn nenhuma_entrada_repetida() {
        let unique: HashSet<&&str> = CREATURE_TYPES.iter().collect();
        assert_eq!(
            unique.len(),
            CREATURE_TYPES.len(),
            "CREATURE_TYPES tem entrada duplicada"
        );
    }

    /// Defesa em profundidade contra a armadilha de "Land Creature" (Dryad
    /// Arbor, Gobland): mesmo que uma edição futura reintroduza a lista sem
    /// o filtro, este teste pega antes do lorde de tribo errar em jogo.
    #[test]
    fn nenhum_tipo_de_terreno_vaza_para_a_lista() {
        for terreno in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            assert!(
                !CREATURE_TYPES.contains(&terreno),
                "{terreno} e tipo de TERRENO (CR 205.3g), nao de criatura"
            );
        }
    }

    #[test]
    fn nenhum_fragmento_de_linha_de_tipo_piada_sobrevive() {
        // Os 7 tokens não-alfabéticos que a extração crua trazia de
        // B.F.M., Shellephant, Miss Demeanor, Question Elemental? e The
        // Good Time Sleuth (sets silver-border) — ver doc de
        // `CREATURE_TYPES`.
        for lixo in ["Baddest,", "Biggest,", "Nastiest,", "and/or", "of", "Elemental?", "Human?"] {
            assert!(!CREATURE_TYPES.contains(&lixo), "'{lixo}' e lixo de set piada, nao tipo");
        }
    }

    #[test]
    fn tipos_conhecidos_estao_presentes() {
        for t in ["Human", "Elf", "Zombie", "Dragon", "Shapeshifter", "Sliver", "Goblin"] {
            assert!(is_creature_type(t), "'{t}' deveria ser tipo de criatura conhecido");
        }
        assert!(is_creature_type("human"), "comparacao ignora maiuscula/minuscula");
        assert!(!is_creature_type("Aura"), "Aura e tipo de ENCANTAMENTO, nao de criatura");
        assert!(!is_creature_type("Forest"), "Forest e tipo de TERRENO, nao de criatura");
    }
}

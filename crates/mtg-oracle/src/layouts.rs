//! Política de layout: qual face o compilador lê, e qual layout do Scryfall
//! tem representação no IR.
//!
//! Vive aqui, e não no importador, porque é decisão de **regras**, não de
//! formato de arquivo. O Scryfall só informa o nome do layout; o que cada
//! layout significa para o motor é conhecimento do compilador.
//!
//! A regra é a mesma do resto do compilador — fidelidade acima de cobertura.
//! Um layout só é compilável quando **tudo o que a carta faz cabe numa face
//! só**:
//!
//! * Layouts de uma face (`saga`, `class`, `case`, `prototype`, `mutate`,
//!   `leveler`) só eram bloqueados por serem diferentes de `normal`. O texto
//!   deles é texto comum e carrega a mecânica inteira; se o compilador de
//!   texto não der conta, ele mesmo recusa, com o padrão registrado no
//!   relatório. Bloquear pelo nome do layout escondia essa informação.
//! * `transform` e `modal_dfc` têm duas faces, e **as duas viram `CardDef`**:
//!   o catálogo guarda o conjunto de faces e o motor pergunta a ele quem é
//!   lançável de onde. A diferença entre os dois é justamente essa resposta —
//!   em `transform` só a frente sai da mão, em `modal_dfc` saem as duas —, e
//!   ela mora no motor, não aqui.
//! * `split` (CR 709) tem duas metades lançáveis da mão, cada uma com custo
//!   próprio, e as duas viram `CardDef` também. A face 0 do conjunto é a carta
//!   inteira, que existe para a mão e o cemitério e nunca vai para a pilha.
//! * `adventure` e `prepare` têm **mais de uma face lançável da mão**.
//!   Compilar a face esquerda daria uma carta que o motor nunca joga do outro
//!   jeito — jogada legal que nunca acontece é partida errada em silêncio.
//!   Ficam bloqueados até o IR ter como representar custo alternativo por face.
//! * `flip` e `meld` mudam a identidade do permanente em jogo, e isso não
//!   existe no IR.

/// O que fazer com uma carta, decidido só pelo layout e pela contagem de faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutPlan {
    /// Índice da face de onde sair nome, custo, tipo, P/T, texto e imagem.
    /// `None` quer dizer "a raiz da carta", que é o caso de carta de uma face.
    pub face: Option<usize>,
    pub verdict: LayoutVerdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutVerdict {
    /// Tente compilar o texto da face escolhida como carta de uma face só.
    Compile,
    /// Layout conhecido e sem representação fiel no IR. O texto é o motivo
    /// que vai para o relatório.
    Blocked(&'static str),
    /// Layout que o Scryfall passou a emitir depois deste código. Nunca é
    /// compilado: layout desconhecido significa regra desconhecida.
    Unknown,
}

/// Layouts de uma face só cujo texto de oráculo carrega a mecânica inteira.
/// Para o compilador eles são indistinguíveis de `normal`.
const SINGLE_FACE_COMPILABLE: [&str; 7] =
    ["normal", "saga", "class", "case", "prototype", "mutate", "leveler"];

/// Layouts em que **todas** as faces viram `CardDef` e vão para o catálogo.
///
/// A face que `plan_for` aponta continua sendo a 0: é dela que saem o nome, as
/// cores e a arte da carta física. O que muda é que as outras não somem — elas
/// são compiladas também, e quem decide o que é lançável de onde é
/// `CardDatabase::hand_faces`, olhando o `FaceLayout` registrado.
const EVERY_FACE_COMPILABLE: [&str; 4] = ["transform", "modal_dfc", "split", "adventure"];

/// `true` quando o importador tem de compilar **todas** as faces da carta, e
/// não só a apontada por [`plan_for`].
pub fn compiles_every_face(layout: &str) -> bool {
    EVERY_FACE_COMPILABLE.contains(&layout.trim())
}

/// Decide o plano de compilação. `face_count` é quantas entradas vieram em
/// `card_faces` (0 quando o campo não veio).
pub fn plan_for(layout: &str, face_count: usize) -> LayoutPlan {
    let layout = if layout.trim().is_empty() { "normal" } else { layout.trim() };
    let face = if face_count > 0 { Some(0) } else { None };

    if SINGLE_FACE_COMPILABLE.contains(&layout) || EVERY_FACE_COMPILABLE.contains(&layout) {
        return LayoutPlan { face, verdict: LayoutVerdict::Compile };
    }
    match blocked_reason(layout) {
        Some(why) => LayoutPlan { face, verdict: LayoutVerdict::Blocked(why) },
        None => LayoutPlan { face, verdict: LayoutVerdict::Unknown },
    }
}

/// Motivo estável por layout bloqueado. Estável porque vira chave de
/// agrupamento no relatório: mudar a frase muda o diff inteiro.
fn blocked_reason(layout: &str) -> Option<&'static str> {
    let why = match layout {
        "adventure" => {
            "layout 'adventure': criatura e aventura sao lancaveis, cada uma com custo proprio"
        }
        "prepare" => "layout 'prepare': a face de tras e lancavel como copia, com custo proprio",
        "flip" => "layout 'flip': virar a carta em jogo troca nome, tipo e P/T",
        "meld" => "layout 'meld': fundir duas cartas numa terceira",
        "token" | "double_faced_token" | "emblem" | "art_series" | "reversible_card"
        | "minigame" | "front_card" => "layout sem carta de jogo",
        "planar" | "scheme" | "vanguard" | "augment" | "host" | "attraction" => {
            "layout de formato casual sem regras no motor"
        }
        _ => return None,
    };
    Some(why)
}

/// Marcas de que a face escolhida depende da outra face da carta.
///
/// Devolve a marca encontrada, para o motivo dizer **o que** travou. Aplicada
/// só a carta de mais de uma face: numa carta de uma face "transform" é verbo
/// comum e não indica dependência nenhuma.
///
/// A lista é deliberadamente ampla. Falso positivo custa uma carta a menos no
/// catálogo jogável; falso negativo custa uma carta que joga metade do que
/// está escrito — e essa é a falha que este projeto não pode ter.
pub fn references_other_face(oracle_text: &str) -> Option<&'static str> {
    const MARKS: [&str; 18] = [
        "transform",
        "//",
        "back face",
        "front face",
        "other face",
        "double-faced",
        "daybound",
        "nightbound",
        "disturb",
        "melds with",
        "meld",
        "it becomes day",
        "it becomes night",
        "becomes day",
        "becomes night",
        // Sinônimos de "transform" que o oráculo usa sem dizer a palavra.
        // "convert" é o verbo dos Transformers, "craft" é o de Ixalan e
        // "more than meets the eye" é custo alternativo para lançar a carta
        // já virada. Sem estes três, 18 frentes das 401 do bulk passavam pelo
        // filtro e virariam cartas que ignoram metade do que está escrito.
        "convert",
        "craft",
        "more than meets the eye",
    ];
    let hay = oracle_text.to_ascii_lowercase();
    MARKS.into_iter().find(|m| hay.contains(m))
}

/// Mecânica de carta de duas faces que o motor **não sabe executar**, mesmo
/// tendo as duas faces no catálogo.
///
/// É a versão estreita de [`references_other_face`], para os layouts de
/// [`compiles_every_face`]. A diferença entre as duas listas é o que mudou: com
/// as duas faces registradas, dizer "transforme" deixou de ser defeito, porque
/// a face de trás existe e `Effect::Transform` chega nela. O que sobra aqui é
/// mecânica sem motor nenhum — não é questão de a outra face faltar, é de a
/// regra não existir:
///
/// * `daybound`/`nightbound` e as frases de dia e noite dependem do ciclo de
///   dia/noite (CR 730), que o motor não tem.
/// * `disturb` e `more than meets the eye` lançam a face de trás **da mão ou do
///   cemitério** por custo alternativo; `hand_faces` de uma `Transform` devolve
///   só a frente, de propósito.
/// * `craft` exila a carta e a devolve virada; `convert` é o "transforme" dos
///   Transformers e vem sempre colado a uma forma de custo que não existe.
/// * `meld` funde duas cartas numa terceira.
///
/// Falso positivo custa uma carta a menos; falso negativo custa uma carta que
/// joga metade do que está escrito.
pub fn mechanic_without_engine(oracle_text: &str) -> Option<&'static str> {
    const MARKS: [&str; 12] = [
        "daybound",
        "nightbound",
        "it becomes day",
        "it becomes night",
        "becomes day",
        "becomes night",
        "disturb",
        "melds with",
        "meld",
        "craft",
        "convert",
        "more than meets the eye",
    ];
    let hay = oracle_text.to_ascii_lowercase();
    MARKS.into_iter().find(|m| hay.contains(m))
}

/// Tipos cuja face de trás é alcançada por **regra**, sem uma palavra sequer
/// no texto da frente.
///
/// `Battle — Siege` é o caso: CR 310.9 manda exilar a batalha e lançar a face
/// de trás quando sai o último contador de defesa. Uma frente de Siege lida
/// sozinha é uma carta que entra em jogo e nunca faz o que a carta faz.
///
/// Só se aplica a carta de mais de uma face: sem outra face não há de que
/// depender.
pub fn type_depends_on_other_face(type_line: &str) -> Option<&'static str> {
    if type_line.to_ascii_lowercase().contains("battle") {
        return Some("battle");
    }
    None
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn single_face_layouts_are_compiled_like_normal() {
        for layout in ["normal", "saga", "class", "case", "prototype", "mutate", "leveler"] {
            let plan = plan_for(layout, 0);
            assert_eq!(
                plan,
                LayoutPlan { face: None, verdict: LayoutVerdict::Compile },
                "layout '{layout}' e carta de uma face e deve chegar ao compilador de texto"
            );
        }
    }

    #[test]
    fn transform_reads_the_front_face() {
        let plan = plan_for("transform", 2);
        assert_eq!(plan.face, Some(0), "a face lancavel de uma carta transform e a frontal");
        assert_eq!(plan.verdict, LayoutVerdict::Compile);
    }

    /// `modal_dfc` saiu da lista de bloqueados quando o catálogo passou a
    /// guardar as duas faces: quem decide que a de trás sai da mão é
    /// `CardDatabase::hand_faces`, e o metadado continua vindo da face 0.
    #[test]
    fn both_faces_of_a_modal_dfc_are_compiled() {
        let plan = plan_for("modal_dfc", 2);
        assert_eq!(plan.face, Some(0), "o metadado da carta fisica vem da face 0");
        assert_eq!(plan.verdict, LayoutVerdict::Compile);
        assert!(compiles_every_face("modal_dfc"));
        assert!(compiles_every_face("transform"));
        assert!(!compiles_every_face("normal"));
    }

    /// CR 709 — as duas metades passaram a virar `CardDef`, e o motivo de
    /// bloqueio de `split` saiu de `blocked_reason` junto. A face 0 do conjunto
    /// é a carta inteira, e é dela que sai o metadado do catálogo.
    #[test]
    fn both_halves_of_a_split_are_compiled() {
        let plan = plan_for("split", 2);
        assert_eq!(plan.face, Some(0), "o metadado da carta fisica vem da face 0");
        assert_eq!(plan.verdict, LayoutVerdict::Compile);
        assert!(compiles_every_face("split"));
    }

    /// MUDOU DE SENTIDO em 21/08, quando o modelo de face entrou.
    ///
    /// `adventure` saiu daqui e foi para `compiles_every_face`: as duas faces
    /// viram `CardDef`, e o que a distingue de um `split` — a carta ir para o
    /// exilio ao resolver a aventura, e a criatura ainda ser lancavel de la
    /// (CR 715.3d) — e regra de RESOLUCAO, que o motor executa a partir do
    /// `FaceLayout`. Layout deixou de ser bloqueio para ela.
    ///
    /// `prepare` continua bloqueada, e e ela que este teste passa a guardar:
    /// enquanto houver layout de duas faces lancaveis SEM modelo no IR, o
    /// motivo tem de dizer por que, em vez de a carta sumir sem explicacao.
    #[test]
    fn layout_de_duas_faces_sem_modelo_e_bloqueado_com_motivo() {
        let plan = plan_for("prepare", 2);
        assert_eq!(plan.face, Some(0), "mesmo bloqueada, a face 0 da o metadado do catalogo");
        match plan.verdict {
            LayoutVerdict::Blocked(why) => assert!(
                why.contains("custo proprio"),
                "o motivo tem de dizer que ha mais de um custo, veio: {why}"
            ),
            other => panic!("'prepare' nao tem modelo de face e nao pode compilar, veio {other:?}"),
        }
    }

    /// O par positivo do teste acima: `adventure` compila todas as faces.
    #[test]
    fn adventure_compila_todas_as_faces() {
        assert!(compiles_every_face("adventure"));
        assert_eq!(plan_for("adventure", 2).verdict, LayoutVerdict::Compile);
        assert_eq!(
            plan_for("adventure", 2).face,
            Some(0),
            "a face 0 continua sendo a criatura, de onde sai o metadado do catalogo"
        );
    }

    #[test]
    fn flip_and_meld_are_blocked() {
        assert!(matches!(plan_for("flip", 2).verdict, LayoutVerdict::Blocked(_)));
        assert!(matches!(plan_for("meld", 0).verdict, LayoutVerdict::Blocked(_)));
    }

    #[test]
    fn unknown_layout_never_compiles() {
        assert_eq!(plan_for("hyperspace_dfc", 2).verdict, LayoutVerdict::Unknown);
        assert_eq!(plan_for("hyperspace_dfc", 2).face, Some(0));
    }

    #[test]
    fn empty_layout_counts_as_normal() {
        assert_eq!(plan_for("", 0).verdict, LayoutVerdict::Compile);
        assert_eq!(plan_for("   ", 0).verdict, LayoutVerdict::Compile);
    }

    #[test]
    fn normal_card_with_faces_reads_face_zero() {
        assert_eq!(plan_for("normal", 2).face, Some(0));
    }

    #[test]
    fn front_face_that_talks_about_the_other_side_is_detected() {
        assert_eq!(
            references_other_face(
                "At the beginning of your upkeep, look at the top card of your library. \
                 You may reveal that card. If an instant or sorcery card is revealed this way, \
                 transform Delver of Secrets."
            ),
            Some("transform")
        );
        assert_eq!(references_other_face("Daybound (reminder)"), Some("daybound"));
        assert_eq!(
            references_other_face("Melds with Gisela, the Broken Blade."),
            Some("melds with")
        );
    }

    #[test]
    fn transform_synonyms_are_treated_as_the_word_transform() {
        // "Arcee, Sharpshooter" vira sem nunca dizer "transform".
        assert_eq!(
            references_other_face(
                "{1}, Remove one or more +1/+1 counters from Arcee: It deals that much \
                 damage to target creature. Convert Arcee."
            ),
            Some("convert")
        );
        // "Braided Net": craft exila a carta e devolve a face de trás.
        assert_eq!(references_other_face("Craft with artifact {1}{U}"), Some("craft"));
        // "Optimus Prime, Hero": custo alternativo para lançar já virada.
        assert_eq!(
            references_other_face("More Than Meets the Eye {2}{U}{R}{W}"),
            Some("more than meets the eye")
        );
    }

    #[test]
    fn a_siege_depends_on_its_back_face_without_saying_so() {
        // "Invasion of Alara": o texto da frente não cita a outra face, mas
        // CR 310.9 lança a de trás quando sai o último contador de defesa.
        assert_eq!(type_depends_on_other_face("Battle \u{2014} Siege"), Some("battle"));
        assert_eq!(type_depends_on_other_face("Creature \u{2014} Human Wizard"), None);
        assert_eq!(type_depends_on_other_face(""), None);
    }

    /// A lista estreita e a ampla discordam de propósito em "transform": com as
    /// duas faces no catálogo, transformar tem para onde apontar; dia e noite
    /// continuam sem motor.
    #[test]
    fn with_both_faces_compiled_only_the_engineless_mechanics_still_block() {
        assert_eq!(mechanic_without_engine("{5}{G}{G}: Transform this creature."), None);
        assert_eq!(references_other_face("{5}{G}{G}: Transform this creature."), Some("transform"));
        assert_eq!(mechanic_without_engine("Daybound (reminder)"), Some("daybound"));
        assert_eq!(mechanic_without_engine("Disturb {1}{W}"), Some("disturb"));
        assert_eq!(mechanic_without_engine("Craft with artifact {1}{U}"), Some("craft"));
        assert_eq!(mechanic_without_engine("Flying\nWhen this creature enters, draw a card."), None);
    }

    #[test]
    fn self_contained_front_face_is_not_flagged() {
        assert_eq!(references_other_face("Flying\nWhen this creature enters, draw a card."), None);
        assert_eq!(references_other_face(""), None);
    }
}

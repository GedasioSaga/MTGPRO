//! Amostra para a auditoria CEGA das cartas que jogam pelo Forge (plano
//! §6.4 item 6): N cartas sorteadas com semente fixa, cada uma com o oráculo
//! do Scryfall e o IR traduzido legível — e nada mais. Sem veredito do
//! portão, sem peça, sem dizer de onde o IR veio: o auditor só tem o texto e
//! o que o motor vai rodar, e diz se é fiel.
//!
//! Os campos de exibição do IR (`text`, `description`, `prompt`, `label`)
//! saem zerados: vêm da descrição do script e se parecem com o oráculo, o
//! que faria o auditor ler o texto em vez da estrutura.
//!
//! Medido na Fase 2: com 32 regras liberadas só 11 cartas NOVAS jogam pelo
//! Forge — menos que as 40 do plano. [`compor`] põe todas e completa com
//! sorteio do gabarito cujas peças estão todas liberadas; qual carta é de
//! qual grupo vai num arquivo de chave à parte ([`markdown_chave`]), para o
//! auditor seguir cego e quem pediu poder ler os dois grupos separados.
use std::collections::BTreeSet;

use mtg_core::card::CardDef;
use mtg_db::LinhaGabarito;
use mtg_forge_ir::normaliza::zerar_exibicao;

/// Semente padrão da primeira auditoria (data em que foi fixada).
// Agrupamento AAAA_MM_DD (data), não por magnitude.
#[allow(clippy::inconsistent_digit_grouping)]
pub const SEMENTE_PADRAO: u64 = 2026_10_12;

/// SplitMix64 — o mesmo gerador de `examples/fidelity_sample.rs`.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Índices sorteados (sem repetição, em ordem crescente) de `0..total`.
pub fn sortear(total: usize, n: usize, semente: u64) -> Vec<usize> {
    let alvo = n.min(total);
    let mut rng = Rng(semente);
    let mut escolhidos: Vec<usize> = Vec::with_capacity(alvo);
    while escolhidos.len() < alvo {
        // `total` é tamanho de vetor (cabe em u64) e o resto é menor que ele:
        // volta para usize sem truncar.
        let i = (rng.next() % total as u64) as usize;
        if !escolhidos.contains(&i) {
            escolhidos.push(i);
        }
    }
    escolhidos.sort_unstable();
    escolhidos
}

fn legivel<T: serde::Serialize + serde::de::DeserializeOwned + std::fmt::Debug>(v: &T) -> String {
    let sem_texto: Option<T> = serde_json::to_value(v).ok().map(zerar_exibicao).and_then(|j| serde_json::from_value(j).ok());
    match sem_texto {
        Some(t) => format!("{t:#?}"),
        None => format!("{v:#?}"),
    }
}

/// De onde veio cada carta da amostra (vai só para a CHAVE, nunca para o
/// arquivo do auditor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grupo {
    /// Joga pelo Forge no sync: o compilador não a compila.
    Nova,
    /// Do gabarito, com toda peça liberada: completa a amostra quando não há
    /// cartas novas suficientes (o compilador também a compila).
    Gabarito,
}

impl Grupo {
    pub fn rotulo(self) -> &'static str {
        match self {
            Grupo::Nova => "nova (joga pelo Forge no sync)",
            Grupo::Gabarito => "gabarito (peças liberadas; o compilador também compila)",
        }
    }
}

/// A amostra composta, em ordem de nome (os grupos ficam misturados).
pub struct Selecao {
    pub linhas: Vec<LinhaGabarito>,
    pub chave: Vec<(String, Grupo)>,
    pub total_novas: usize,
    pub total_gabarito: usize,
}

/// Todas as novas que couberem em `n` (sorteadas se passarem de `n`); se
/// faltar, completa com sorteio do gabarito liberado (quem chama já tirou a
/// carta sem peça nenhuma, que não exercita regra). Mesma semente, mesma
/// amostra: as duas listas entram ordenadas por nome.
pub fn compor(novas: &[LinhaGabarito], gabarito: &[LinhaGabarito], n: usize, semente: u64) -> Selecao {
    let mut escolhidas: Vec<(LinhaGabarito, Grupo)> =
        sortear(novas.len(), n, semente).into_iter().filter_map(|i| novas.get(i)).map(|l| (l.clone(), Grupo::Nova)).collect();
    let falta = n.saturating_sub(escolhidas.len());
    let resto: Vec<&LinhaGabarito> = gabarito.iter().filter(|g| !novas.iter().any(|x| x.name == g.name)).collect();
    escolhidas.extend(
        sortear(resto.len(), falta, semente ^ 0x6A_B0_A1_70)
            .into_iter()
            .filter_map(|i| resto.get(i))
            .map(|l| ((*l).clone(), Grupo::Gabarito)),
    );
    escolhidas.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    Selecao {
        chave: escolhidas.iter().map(|(l, g)| (l.name.clone(), *g)).collect(),
        linhas: escolhidas.into_iter().map(|(l, _)| l).collect(),
        total_novas: novas.len(),
        total_gabarito: resto.len(),
    }
}

/// Carta do gabarito que pode completar a amostra: usa ao menos uma peça,
/// todas liberadas e, com `base` (a lista de um lote já auditado), ao menos
/// uma FORA dela. Sem esse corte o complemento cairia em cartas que só usam
/// regras auditadas antes e a auditoria não olharia o lote novo.
pub fn entra_no_complemento(pecas: &BTreeSet<String>, liberadas: &BTreeSet<String>, base: Option<&BTreeSet<String>>) -> bool {
    !pecas.is_empty() && pecas.is_subset(liberadas) && base.is_none_or(|b| pecas.iter().any(|p| !b.contains(p)))
}

/// A chave da amostra (para quem pediu a auditoria, NÃO para o auditor).
pub fn markdown_chave(sel: &Selecao, semente: u64) -> String {
    let mut md = format!(
        "# Chave da auditoria cega (não mandar ao auditor)\n\nSemente `{semente}`. Universo: {} cartas novas \
         (jogam pelo Forge no sync) e {} do gabarito com ao menos uma peça, todas liberadas.\n\n\
         | # | Carta | Grupo |\n|---|---|---|\n",
        sel.total_novas, sel.total_gabarito
    );
    for (k, (nome, g)) in sel.chave.iter().enumerate() {
        md.push_str(&format!("| {} | {nome} | {} |\n", k + 1, g.rotulo()));
    }
    md
}

/// Markdown da amostra (para o auditor). Linha cujo `definition` não
/// desserializa entra com o aviso no lugar do IR — some da amostra só o que
/// não existe.
pub fn markdown(sel: &Selecao, semente: u64) -> String {
    let mut md = String::new();
    md.push_str(&format!("# Auditoria cega: {} cartas\n\n", sel.linhas.len()));
    md.push_str("Para cada carta abaixo há duas coisas: o texto de oráculo (Scryfall) e o comportamento que o motor\n");
    md.push_str("do jogo vai executar (o IR traduzido, com os campos de texto de exibição apagados).\n\n");
    md.push_str("**Pergunta, carta a carta:** o IR faz exatamente o que o texto diz, nem mais nem menos?\n");
    md.push_str("Responda `FIEL` ou `ERRO: <a diferença>`. Custo, tipo e P/T vêm do Scryfall e estão aqui só\n");
    md.push_str("como contexto; julgue o comportamento.\n\n");
    md.push_str(&format!("Sorteio com semente `{semente}`; cartas em ordem de nome.\n\n"));
    for (k, l) in sel.linhas.iter().enumerate() {
        md.push_str(&format!("## {}. {}\n\n", k + 1, l.name));
        match serde_json::from_str::<CardDef>(&l.definition) {
            Ok(d) => {
                md.push_str(&format!(
                    "- Tipo: `{:?}`\n- Custo: `{:?}`\n- P/T: `{:?}/{:?}`\n\n",
                    d.type_line, d.mana_cost.symbols, d.power, d.toughness
                ));
                md.push_str("Oráculo:\n\n");
                if l.oracle_text.trim().is_empty() {
                    md.push_str("> (sem texto de regras)\n");
                }
                for linha in l.oracle_text.lines() {
                    md.push_str(&format!("> {linha}\n"));
                }
                md.push_str("\nIR:\n\n```text\n");
                md.push_str(&format!("abilities = {}\n", legivel(&d.abilities)));
                md.push_str(&format!("spell_effect = {}\n", legivel(&d.spell_effect)));
                md.push_str(&format!("spell_targets = {}\n", legivel(&d.spell_targets)));
                md.push_str("```\n\n");
            }
            Err(e) => md.push_str(&format!("IR ilegível no banco: {e}\n\n")),
        }
    }
    md
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn sorteio_e_reproduzivel_sem_repeticao_e_cabe_no_total() {
        let a = sortear(500, 40, SEMENTE_PADRAO);
        assert_eq!(a, sortear(500, 40, SEMENTE_PADRAO), "mesma semente, mesma amostra");
        assert_eq!(a.len(), 40);
        assert!(a.windows(2).all(|w| w[0] < w[1]), "ordenado e sem repetição");
        assert_ne!(a, sortear(500, 40, SEMENTE_PADRAO + 1));
        assert_eq!(sortear(3, 40, 1), vec![0, 1, 2], "pool menor que n: todas");
        assert!(sortear(0, 40, 1).is_empty(), "pool vazio não trava");
    }

    #[test]
    fn markdown_tem_oraculo_e_ir_sem_texto_de_exibicao() {
        use mtg_core::ids::CardDefId;
        use mtg_core::ir::{Effect, PlayerRef, TargetKind, TargetSpec, Value};
        use mtg_core::mana::{Color, ManaCost, ManaSymbol};
        use mtg_core::types::{CardType, Rarity, TypeLine};
        let def = CardDef {
            id: CardDefId(0),
            name: "Faisca Inventada".into(),
            mana_cost: ManaCost { symbols: vec![ManaSymbol::Colored(Color::Red)] },
            type_line: TypeLine { types: vec![CardType::Instant], ..TypeLine::default() },
            color_override: None,
            power: None,
            toughness: None,
            loyalty: None,
            abilities: vec![],
            spell_effect: Some(Effect::DealDamageToPlayer { amount: Value::Const(3), player: PlayerRef::Target(0) }),
            spell_targets: vec![TargetSpec::single(TargetKind::Player(PlayerRef::Each), "TEXTO QUE NAO PODE APARECER")],
            oracle_text: "x".into(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "tst".into(),
            collector_number: "1".into(),
            artist: None,
            art_key: None,
        };
        let linha = LinhaGabarito {
            name: "Faisca Inventada".into(),
            oracle_text: "Faisca Inventada deals 3 damage to target player.".into(),
            behavior_source: "forge".into(),
            definition: serde_json::to_string(&def).unwrap(),
            faces: false,
        };
        let sel = compor(std::slice::from_ref(&linha), &[], 40, 7);
        let md = markdown(&sel, 7);
        assert!(md.contains("## 1. Faisca Inventada"));
        assert!(md.contains("> Faisca Inventada deals 3 damage to target player."));
        assert!(md.contains("DealDamageToPlayer"));
        assert!(!md.contains("TEXTO QUE NAO PODE APARECER"), "{md}");
        assert!(!md.to_lowercase().contains("forge"), "a fonte não vaza para o auditor cego");
        assert!(!md.contains("gabarito"), "o grupo não vaza para o auditor cego");
        let mut vazia = linha.clone();
        vazia.oracle_text = String::new();
        assert!(markdown(&compor(&[vazia], &[], 1, 7), 7).contains("> (sem texto de regras)"));
        let mut ruim = linha;
        ruim.definition = "{".into();
        assert!(markdown(&compor(&[ruim], &[], 1, 7), 7).contains("IR ilegível"));
    }

    fn conj(pecas: &[&str]) -> BTreeSet<String> {
        pecas.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn complemento_exige_peca_liberada_e_fora_da_base() {
        let liberadas = conj(&["API:Draw", "K:Flying", "T:Attacks"]);
        let base = conj(&["API:Draw", "K:Flying"]);
        // Sem base: qualquer carta com peça, todas liberadas.
        assert!(entra_no_complemento(&conj(&["API:Draw"]), &liberadas, None));
        // Borda: carta sem peça nenhuma (baunilha) nunca entra.
        assert!(!entra_no_complemento(&conj(&[]), &liberadas, None));
        assert!(!entra_no_complemento(&conj(&[]), &liberadas, Some(&base)));
        // Peça fora das liberadas recusa, com ou sem base.
        assert!(!entra_no_complemento(&conj(&["API:Draw", "API:Dig"]), &liberadas, None));
        assert!(!entra_no_complemento(&conj(&["T:Attacks", "API:Dig"]), &liberadas, Some(&base)));
        // Com base: só entra quem usa ao menos uma regra nova.
        assert!(!entra_no_complemento(&conj(&["API:Draw", "K:Flying"]), &liberadas, Some(&base)));
        assert!(entra_no_complemento(&conj(&["API:Draw", "T:Attacks"]), &liberadas, Some(&base)));
        // Base vazia equivale a "tudo é novo".
        assert!(entra_no_complemento(&conj(&["API:Draw"]), &liberadas, Some(&conj(&[]))));
    }

    fn so_nome(nome: &str) -> LinhaGabarito {
        LinhaGabarito {
            name: nome.into(),
            oracle_text: String::new(),
            behavior_source: String::new(),
            definition: String::new(),
            faces: false,
        }
    }

    #[test]
    fn compor_poe_todas_as_novas_e_completa_com_o_gabarito() {
        let novas: Vec<LinhaGabarito> = ["Nova B", "Nova A"].iter().map(|n| so_nome(n)).collect();
        let gabarito: Vec<LinhaGabarito> = (0..50).map(|i| so_nome(&format!("Gab {i:02}"))).chain([so_nome("Nova A")]).collect();
        let sel = compor(&novas, &gabarito, 10, 3);
        assert_eq!(sel.linhas.len(), 10);
        assert_eq!(sel.chave.iter().filter(|(_, g)| *g == Grupo::Nova).count(), 2, "toda nova entra");
        assert!(sel.chave.iter().filter(|(n, _)| n == "Nova A").count() == 1, "nova repetida no gabarito não entra duas vezes");
        assert!(sel.linhas.windows(2).all(|w| w[0].name <= w[1].name), "em ordem de nome, grupos misturados");
        assert_eq!(sel.total_gabarito, 50);
        assert_eq!(compor(&novas, &gabarito, 10, 3).chave, sel.chave, "reproduzível");
        assert!(markdown_chave(&sel, 3).contains("| Nova A | nova"));
        // Mais novas que n: só novas, sorteadas.
        let muitas: Vec<LinhaGabarito> = (0..30).map(|i| so_nome(&format!("Nova {i:02}"))).collect();
        let s = compor(&muitas, &gabarito, 10, 3);
        assert!(s.chave.iter().all(|(_, g)| *g == Grupo::Nova));
        assert_eq!(s.linhas.len(), 10);
    }
}

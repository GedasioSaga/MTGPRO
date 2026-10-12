//! Portão de fidelidade do tradutor do Forge — níveis N0 e N1 (Fase 1).
//!
//! O gabarito é o que JÁ joga: linhas `playable` com `behavior_source` em
//! `lua`, `compilador` ou `compilador-2a` (`mtg_db::CardStore::gabarito_forge`).
//! Para cada uma o portão traduz o script do Forge SEM exigir liberação e
//! compara com o IR de referência:
//!
//! | Nível | Pergunta | Desfecho |
//! |---|---|---|
//! | N0 | o tradutor aceitou? | RECUSADA (cobertura perdida, não erro) |
//! | N1 | forma canônica igual (`mtg_forge_ir::normaliza`)? | IGUAL ou DIVERGENTE |
//! | — | panic no tradutor | PANIC (falha dura) |
//!
//! A liberação é POR REGRA (peça usada): n ≥ 30 aceitas, ≥ 98% iguais e zero
//! panic. Entre 10 e 29 a regra precisa de 100% e auditoria; abaixo de 10, só
//! auditoria — nenhuma das duas é automática. Trava global: concordância sobre
//! todo o gabarito aceito ≥ 97%, senão nada é liberado. N2 (bancada
//! diferencial) é da Fase 2: aqui DIVERGENTE conta contra a regra.
use std::collections::{BTreeMap, BTreeSet};

use mtg_core::card::CardDef;
use mtg_db::LinhaGabarito;
use mtg_forge_ir::normaliza::canonica;

use crate::compile::forge::{terceira_passada, MolduraScryfall, PECA_PANIC};
use crate::forge_fonte::ForgeIndice;

pub const SUPORTE_MINIMO: u64 = 30;
pub const SUPORTE_AUDITORIA: u64 = 10;
pub const CONCORDANCIA_REGRA: f64 = 0.98;
pub const CONCORDANCIA_GLOBAL: f64 = 0.97;
/// Quantos exemplos de divergência o relatório guarda por regra.
const EXEMPLOS_POR_REGRA: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Veredito {
    Igual,
    Divergente { forge: String, referencia: String },
    Recusada(String),
    Panic,
    /// `definition` do banco não desserializa: nem é comparável.
    Ilegivel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PorRegra {
    /// Cartas do gabarito ACEITAS pelo tradutor que usam a regra.
    pub n: u64,
    pub iguais: u64,
    pub exemplos_divergentes: Vec<String>,
}

impl PorRegra {
    pub fn concordancia(&self) -> f64 {
        razao(self.iguais, self.n)
    }
}

/// `parte / total` em f64. As contagens são de cartas (dezenas de milhares),
/// muito abaixo de 2^53: a conversão `as f64` é exata aqui.
fn razao(parte: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    parte as f64 / total as f64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Liberada,
    /// 10 ≤ n < 30 e 100%: libera depois de auditoria de 5 cartas não-gabarito.
    AuditoriaPendente,
    /// n < 10: só auditoria de 10 cartas libera.
    SoAuditoria,
    Reprovada,
}

impl Status {
    pub fn rotulo(self) -> &'static str {
        match self {
            Status::Liberada => "LIBERADA",
            Status::AuditoriaPendente => "auditoria (100%, n<30)",
            Status::SoAuditoria => "só auditoria (n<10)",
            Status::Reprovada => "REPROVADA",
        }
    }
}

#[derive(Debug, Default)]
pub struct Resultado {
    pub gabarito: u64,
    pub ilegiveis: u64,
    pub iguais: u64,
    pub divergentes: u64,
    pub recusadas: u64,
    pub panics: u64,
    pub por_regra: BTreeMap<String, PorRegra>,
    pub recusas: BTreeMap<String, u64>,
    /// `(nome, forma do Forge, forma de referência)` das primeiras divergências.
    pub divergencias: Vec<(String, String, String)>,
}

impl Resultado {
    pub fn aceitas(&self) -> u64 {
        self.iguais + self.divergentes
    }

    pub fn concordancia_global(&self) -> f64 {
        razao(self.iguais, self.aceitas())
    }

    /// Trava global: concordância ≥ 97% e nenhum panic.
    pub fn trava_global_ok(&self) -> bool {
        self.panics == 0 && self.aceitas() > 0 && self.concordancia_global() >= CONCORDANCIA_GLOBAL
    }

    pub fn status(&self, regra: &PorRegra) -> Status {
        status(regra, self.panics)
    }

    /// Regras que o portão libera agora (vazio se a trava global falhar).
    pub fn liberadas(&self) -> BTreeSet<String> {
        if !self.trava_global_ok() {
            return BTreeSet::new();
        }
        self.por_regra
            .iter()
            .filter(|(_, r)| self.status(r) == Status::Liberada)
            .map(|(p, _)| p.clone())
            .collect()
    }
}

/// Status de uma regra pelas faixas de suporte do plano (§6.3).
pub fn status(r: &PorRegra, panics: u64) -> Status {
    if panics > 0 {
        return Status::Reprovada;
    }
    if r.n >= SUPORTE_MINIMO {
        if r.concordancia() >= CONCORDANCIA_REGRA {
            Status::Liberada
        } else {
            Status::Reprovada
        }
    } else if r.n >= SUPORTE_AUDITORIA {
        if r.iguais == r.n {
            Status::AuditoriaPendente
        } else {
            Status::Reprovada
        }
    } else {
        Status::SoAuditoria
    }
}

/// Julga UMA carta do gabarito. Devolve o veredito e as peças que a tradução
/// usou (vazio quando recusou).
pub fn julgar(indice: &ForgeIndice, linha: &LinhaGabarito) -> (Veredito, BTreeSet<String>) {
    let def: CardDef = match serde_json::from_str(&linha.definition) {
        Ok(d) => d,
        Err(_) => return (Veredito::Ilegivel, BTreeSet::new()),
    };
    let faces = if linha.faces || linha.name.contains(" // ") { 2 } else { 1 };
    let cores = def.colors();
    let m = MolduraScryfall {
        nome_carta: &linha.name,
        nome_face: &linha.name,
        faces,
        custo: &def.mana_cost,
        tipo: &def.type_line,
        poder: def.power,
        resistencia: def.toughness,
        lealdade: def.loyalty,
        cores,
        oraculo: &linha.oracle_text,
    };
    match terceira_passada(indice, &m, false) {
        Err(r) if r.peca == PECA_PANIC => (Veredito::Panic, BTreeSet::new()),
        Err(r) => (Veredito::Recusada(r.resumo()), BTreeSet::new()),
        Ok(out) => {
            let forge = canonica(&out.abilities, out.spell_effect.as_ref(), &out.spell_targets);
            let referencia = canonica(&def.abilities, def.spell_effect.as_ref(), &def.spell_targets);
            let v = if forge == referencia { Veredito::Igual } else { Veredito::Divergente { forge, referencia } };
            (v, out.pecas)
        }
    }
}

/// Roda o portão sobre o gabarito inteiro.
pub fn rodar(indice: &ForgeIndice, gabarito: &[LinhaGabarito], max_divergencias: usize) -> Resultado {
    let mut res = Resultado { gabarito: u64::try_from(gabarito.len()).unwrap_or(u64::MAX), ..Resultado::default() };
    for linha in gabarito {
        let (v, pecas) = julgar(indice, linha);
        let igual = matches!(v, Veredito::Igual);
        match v {
            Veredito::Igual => res.iguais += 1,
            Veredito::Divergente { forge, referencia } => {
                res.divergentes += 1;
                if res.divergencias.len() < max_divergencias {
                    res.divergencias.push((linha.name.clone(), forge, referencia));
                }
            }
            Veredito::Recusada(motivo) => *res.recusas.entry(motivo).or_insert(0) += 1,
            Veredito::Panic => res.panics += 1,
            Veredito::Ilegivel => res.ilegiveis += 1,
        }
        for p in pecas {
            let r = res.por_regra.entry(p).or_default();
            r.n += 1;
            if igual {
                r.iguais += 1;
            } else if r.exemplos_divergentes.len() < EXEMPLOS_POR_REGRA {
                r.exemplos_divergentes.push(linha.name.clone());
            }
        }
    }
    res
}

/// Texto de `liberadas.txt` — determinístico (sem data), para que rodar o
/// portão de novo sobre o mesmo banco e commit não produza diff.
pub fn texto_liberadas(res: &Resultado, commit: &str) -> String {
    let cabecalho = vec![
        "Regras do tradutor liberadas pelo portão (mtg-import forge-portao --escrever-liberadas).".to_string(),
        "Escrito SÓ pelo portão; não editar à mão. Vazio = nenhuma carta entra pelo Forge.".to_string(),
        format!("commit {commit}"),
        format!(
            "gabarito {} | aceitas {} | iguais {} | concordância global {:.2}%",
            res.gabarito,
            res.aceitas(),
            res.iguais,
            res.concordancia_global() * 100.0
        ),
        format!(
            "critério: n >= {SUPORTE_MINIMO} aceitas, >= {:.0}% iguais, 0 panic; trava global >= {:.0}%",
            CONCORDANCIA_REGRA * 100.0,
            CONCORDANCIA_GLOBAL * 100.0
        ),
    ];
    mtg_forge_ir::liberacao::formatar(&res.liberadas(), &cabecalho)
}

/// Tabela por regra (ordenada por suporte), em texto fixo.
pub fn tabela(res: &Resultado, filtro: Option<&BTreeSet<String>>) -> Vec<String> {
    let mut linhas: Vec<(&String, &PorRegra)> = res
        .por_regra
        .iter()
        .filter(|(p, _)| filtro.is_none_or(|f| f.contains(*p)))
        .collect();
    linhas.sort_by(|a, b| b.1.n.cmp(&a.1.n).then(a.0.cmp(b.0)));
    let mut out = vec![format!("{:<40} {:>6} {:>7} {:>8}  {}", "regra", "n", "iguais", "%", "status")];
    for (p, r) in linhas {
        out.push(format!(
            "{:<40} {:>6} {:>7} {:>7.1}%  {}",
            p,
            r.n,
            r.iguais,
            r.concordancia() * 100.0,
            res.status(r).rotulo()
        ));
    }
    out
}

/// Relatório completo em Markdown (vai para fora do repositório).
pub fn markdown(res: &Resultado, commit: &str, segundos: f64) -> String {
    let mut md = String::new();
    md.push_str("# Portão do tradutor do Forge (N0 + N1)\n\n");
    md.push_str(&format!("Commit do Forge: `{commit}`. Tempo: {segundos:.1} s.\n\n"));
    md.push_str("| Medida | Valor |\n|---|---|\n");
    md.push_str(&format!("| gabarito (lua + compilador + compilador-2a) | {} |\n", res.gabarito));
    md.push_str(&format!("| aceitas pelo tradutor (N0) | {} |\n", res.aceitas()));
    md.push_str(&format!("| iguais (N1) | {} |\n", res.iguais));
    md.push_str(&format!("| divergentes (N1) | {} |\n", res.divergentes));
    md.push_str(&format!("| recusadas (N0) | {} |\n", res.recusadas_total()));
    md.push_str(&format!("| panic | {} |\n", res.panics));
    md.push_str(&format!("| definition ilegível | {} |\n", res.ilegiveis));
    md.push_str(&format!("| concordância global | {:.2}% (trava {:.0}%) |\n", res.concordancia_global() * 100.0, CONCORDANCIA_GLOBAL * 100.0));
    md.push_str(&format!("| regras liberadas | {} |\n\n", res.liberadas().len()));
    md.push_str("## Por regra\n\n```text\n");
    for l in tabela(res, None) {
        md.push_str(&l);
        md.push('\n');
    }
    md.push_str("```\n\n## Divergências por regra (exemplos)\n\n");
    for (p, r) in &res.por_regra {
        if !r.exemplos_divergentes.is_empty() {
            md.push_str(&format!("- `{p}`: {}\n", r.exemplos_divergentes.join("; ")));
        }
    }
    md.push_str("\n## Divergências (forma canônica: Forge × referência)\n\n");
    for (nome, forge, referencia) in &res.divergencias {
        md.push_str(&format!("### {nome}\n\n```text\nForge: {}\nRef:   {}\n```\n\n", corta(forge), corta(referencia)));
    }
    md.push_str("## Recusas no gabarito (cobertura perdida, não erro)\n\n");
    let mut recusas: Vec<(&String, &u64)> = res.recusas.iter().collect();
    recusas.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (motivo, n) in recusas.into_iter().take(40) {
        md.push_str(&format!("- {n} — {motivo}\n"));
    }
    md
}

impl Resultado {
    pub fn recusadas_total(&self) -> u64 {
        self.recusas.values().sum()
    }
}

fn corta(s: &str) -> String {
    const LIMITE: usize = 900;
    match s.char_indices().nth(LIMITE) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::path::Path;

    fn regra(n: u64, iguais: u64) -> PorRegra {
        PorRegra { n, iguais, exemplos_divergentes: vec![] }
    }

    #[test]
    fn faixas_de_suporte_do_plano() {
        assert_eq!(status(&regra(30, 30), 0), Status::Liberada);
        assert_eq!(status(&regra(100, 98), 0), Status::Liberada, "98% exato libera");
        assert_eq!(status(&regra(100, 97), 0), Status::Reprovada);
        assert_eq!(status(&regra(29, 29), 0), Status::AuditoriaPendente);
        assert_eq!(status(&regra(10, 9), 0), Status::Reprovada);
        assert_eq!(status(&regra(9, 9), 0), Status::SoAuditoria);
        assert_eq!(status(&regra(0, 0), 0), Status::SoAuditoria);
        assert_eq!(status(&regra(1000, 1000), 1), Status::Reprovada, "um panic reprova tudo");
    }

    #[test]
    fn trava_global_segura_toda_liberacao() {
        let mut res = Resultado { iguais: 96, divergentes: 4, ..Resultado::default() };
        res.por_regra.insert("API:Draw".into(), regra(50, 50));
        assert!(!res.trava_global_ok(), "96% < 97%");
        assert!(res.liberadas().is_empty());
        res.iguais = 97;
        res.divergentes = 3;
        assert!(res.trava_global_ok());
        assert_eq!(res.liberadas().into_iter().collect::<Vec<_>>(), vec!["API:Draw".to_string()]);
    }

    fn gabarito_de(nome: &str, oraculo: &str, def: &CardDef) -> LinhaGabarito {
        LinhaGabarito {
            name: nome.into(),
            oracle_text: oraculo.into(),
            behavior_source: "compilador".into(),
            definition: serde_json::to_string(def).unwrap(),
            faces: false,
        }
    }

    #[test]
    fn julga_igual_divergente_e_recusada() {
        use mtg_core::ids::CardDefId;
        use mtg_core::ir::{Effect, PlayerRef, Value};
        use mtg_core::mana::{Color, ManaCost, ManaSymbol};
        use mtg_core::types::{CardType, Rarity, TypeLine};
        let def = |efeito: Effect| CardDef {
            id: CardDefId(0),
            name: "Visao Inventada".into(),
            mana_cost: ManaCost { symbols: vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Blue)] },
            type_line: TypeLine { types: vec![CardType::Sorcery], ..TypeLine::default() },
            color_override: None,
            power: None,
            toughness: None,
            loyalty: None,
            abilities: vec![],
            spell_effect: Some(efeito),
            spell_targets: vec![],
            oracle_text: "Draw two cards.".into(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "tst".into(),
            collector_number: "1".into(),
            artist: None,
            art_key: None,
        };
        let script = "Name:Visao Inventada\nManaCost:2 U\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 2\nOracle:Draw two cards.\n";
        let idx = ForgeIndice::de_arquivos(
            Path::new("f"),
            "abc1234".into(),
            vec![("forge-gui/res/cardsfolder/v/visao.txt".into(), script.into())],
        );
        let certo = def(Effect::DrawCards { count: Value::Const(2), player: PlayerRef::You });
        let errado = def(Effect::DrawCards { count: Value::Const(3), player: PlayerRef::You });
        let (v, pecas) = julgar(&idx, &gabarito_de("Visao Inventada", "Draw two cards.", &certo));
        assert_eq!(v, Veredito::Igual);
        assert!(pecas.contains("API:Draw"));
        let (v, _) = julgar(&idx, &gabarito_de("Visao Inventada", "Draw two cards.", &errado));
        assert!(matches!(v, Veredito::Divergente { .. }), "referência diferente é DIVERGENTE: {v:?}");
        let (v, _) = julgar(&idx, &gabarito_de("Visao Inventada", "Draw three cards.", &certo));
        assert!(matches!(v, Veredito::Recusada(ref m) if m.starts_with("Conferência:oráculo")), "{v:?}");
        let mut ilegivel = gabarito_de("Visao Inventada", "x", &certo);
        ilegivel.definition = "{".into();
        assert_eq!(julgar(&idx, &ilegivel).0, Veredito::Ilegivel);

        let res = rodar(&idx, &[gabarito_de("Visao Inventada", "Draw two cards.", &certo)], 10);
        assert_eq!((res.gabarito, res.iguais, res.aceitas()), (1, 1, 1));
        assert_eq!(res.por_regra["API:Draw"], regra(1, 1));
        let t = texto_liberadas(&res, "abc1234");
        assert!(t.contains("# commit abc1234"));
        assert_eq!(mtg_forge_ir::liberacao::ler(&t).len(), 0, "n=1 não libera nada sozinho");
        assert_eq!(texto_liberadas(&res, "abc1234"), t, "determinístico");
    }
}

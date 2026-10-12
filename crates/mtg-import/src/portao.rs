//! Portão de fidelidade do tradutor do Forge — N0, N1, N2 e triagem (Fase 2).
//!
//! O gabarito é o que JÁ joga: linhas `playable` com `behavior_source` em
//! `lua`, `compilador` ou `compilador-2a` (`mtg_db::CardStore::gabarito_forge`).
//! Para cada uma o portão traduz o script do Forge SEM exigir liberação e
//! compara com o IR de referência:
//!
//! | Nível | Pergunta | Desfecho |
//! |---|---|---|
//! | N0 | o tradutor aceitou? | RECUSADA (cobertura perdida, não erro) |
//! | N1 | forma canônica igual (`mtg_forge_ir::normaliza`)? | IGUAL, senão segue |
//! | N2 | mesma partida na bancada (`crate::bancada`)? | EQUIVALENTE, senão segue |
//! | triagem | `mapa/triagem.tsv` diz quem está certo? | FORGE-CERTO sai do denominador; o resto é DIVERGENTE |
//! | — | panic no tradutor ou no motor | PANIC (falha dura) |
//!
//! A liberação é POR REGRA (peça usada): n ≥ 30 aceitas (sem as forge-certo),
//! ≥ 98% de concordância (IGUAL + EQUIVALENTE) e zero panic. Entre 10 e 29 a
//! regra precisa de 100% e auditoria; abaixo de 10, só auditoria — nenhuma das
//! duas é automática. Peça de [`liberacao::QUARENTENA_FIXA`] nunca sai por
//! auditoria. Trava global: concordância sobre todo o gabarito aceito ≥ 97%,
//! senão nada é liberado.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;

use mtg_core::card::CardDef;
use mtg_db::LinhaGabarito;
use mtg_forge_ir::mapa::{self, Veredito as VereditoTriagem};
use mtg_forge_ir::normaliza::canonica;
use mtg_forge_ir::recusa::{desfecho_do_resumo, Desfecho};
use mtg_forge_ir::{liberacao, Recusa};

use crate::bancada::{self, DesfechoN2};
use crate::compile::forge::{terceira_passada, Modo, MolduraScryfall, PECA_PANIC};
use crate::forge_fonte::{normalizar_nome, ForgeIndice};

pub const SUPORTE_MINIMO: u64 = 30;
pub const SUPORTE_AUDITORIA: u64 = 10;
pub const CONCORDANCIA_REGRA: f64 = 0.98;
pub const CONCORDANCIA_GLOBAL: f64 = 0.97;
/// Quantos exemplos de divergência o relatório guarda por regra.
const EXEMPLOS_POR_REGRA: usize = 5;

/// Triagem lida de `mapa/triagem.tsv`, por nome normalizado.
#[derive(Debug, Default)]
pub struct Triagens {
    por_nome: HashMap<String, (VereditoTriagem, String)>,
}

impl Triagens {
    pub fn de_texto(texto: &str) -> Result<Triagens, String> {
        let por_nome = mapa::ler_triagem(texto)?
            .into_iter()
            .map(|t| (normalizar_nome(t.nome), (t.veredito, format!("{} ({}, {})", t.nota, t.peca, t.data))))
            .collect();
        Ok(Triagens { por_nome })
    }

    /// A versionada em `crates/mtg-forge-ir/mapa/triagem.tsv`.
    pub fn embutida() -> Result<Triagens, String> {
        Triagens::de_texto(mapa::TRIAGEM)
    }

    pub fn de(&self, nome: &str) -> Option<&(VereditoTriagem, String)> {
        self.por_nome.get(&normalizar_nome(nome))
    }

    pub fn len(&self) -> usize {
        self.por_nome.len()
    }

    pub fn is_empty(&self) -> bool {
        self.por_nome.is_empty()
    }

    fn nomes(&self) -> impl Iterator<Item = &String> {
        self.por_nome.keys()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Veredito {
    Igual,
    /// N1 diferente, N2 igual.
    Equivalente,
    /// N1 e N2 diferentes, e a triagem diz que o erro é do compilador.
    ForgeCerto { forge: String, referencia: String, n2: String, nota: String },
    /// N1 e N2 diferentes, sem triagem ou com triagem que conta contra.
    Divergente { forge: String, referencia: String, n2: String, triagem: Option<String> },
    Recusada(String),
    /// Panic no tradutor (N0) ou no motor (N2).
    Panic(String),
    /// `definition` do banco não desserializa: nem é comparável.
    Ilegivel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PorRegra {
    /// Cartas do gabarito ACEITAS pelo tradutor que usam a regra, sem as
    /// forge-certo (que saem do denominador).
    pub n: u64,
    pub iguais: u64,
    pub equivalentes: u64,
    /// Fora do denominador, só para o relatório.
    pub forge_certo: u64,
    pub exemplos_divergentes: Vec<String>,
}

impl PorRegra {
    pub fn concordantes(&self) -> u64 {
        self.iguais + self.equivalentes
    }

    pub fn concordancia(&self) -> f64 {
        razao(self.concordantes(), self.n)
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
    /// Peça que o motor não prova: auditoria não basta (plano §6.3).
    QuarentenaFixa,
    Reprovada,
}

impl Status {
    pub fn rotulo(self) -> &'static str {
        match self {
            Status::Liberada => "LIBERADA",
            Status::AuditoriaPendente => "auditoria (100%, n<30)",
            Status::SoAuditoria => "só auditoria (n<10)",
            Status::QuarentenaFixa => "quarentena fixa (motor não prova)",
            Status::Reprovada => "REPROVADA",
        }
    }
}

#[derive(Debug, Default)]
pub struct Resultado {
    pub gabarito: u64,
    pub ilegiveis: u64,
    pub iguais: u64,
    pub equivalentes: u64,
    pub forge_certo: u64,
    pub divergentes: u64,
    pub panics: u64,
    pub por_regra: BTreeMap<String, PorRegra>,
    pub recusas: BTreeMap<String, u64>,
    /// `(nome, forma do Forge, forma de referência, N2, triagem)` das primeiras
    /// divergências (forge-certo incluídas).
    pub divergencias: Vec<(String, String, String, String, String)>,
    /// Desfecho do N2 de cada carta que chegou nele.
    pub n2: Vec<(String, String)>,
    pub panics_detalhe: Vec<(String, String)>,
    /// Divergentes que ainda não têm veredito em `triagem.tsv`.
    pub sem_triagem: Vec<String>,
    /// Linhas de `triagem.tsv` que não bateram com divergente nenhum (carta
    /// que o compilador consertou, ou que o N2 achou equivalente).
    pub triagem_sem_uso: Vec<String>,
    /// Comportamento traduzido de toda carta ACEITA (versão Forge do
    /// `CardDef`) e as peças: é o pool da fumaça.
    pub traduzidas: Vec<(CardDef, BTreeSet<String>)>,
    pub segundos_n0_n1: f64,
    pub segundos_n2: f64,
}

impl Resultado {
    /// Aceitas pelo tradutor (N0), forge-certo incluídas.
    pub fn aceitas(&self) -> u64 {
        self.iguais + self.equivalentes + self.forge_certo + self.divergentes
    }

    /// Denominador da concordância: aceitas sem as forge-certo.
    pub fn julgadas(&self) -> u64 {
        self.iguais + self.equivalentes + self.divergentes
    }

    pub fn concordancia_global(&self) -> f64 {
        razao(self.iguais + self.equivalentes, self.julgadas())
    }

    /// Trava global: concordância ≥ 97% e nenhum panic.
    pub fn trava_global_ok(&self) -> bool {
        self.panics == 0 && self.julgadas() > 0 && self.concordancia_global() >= CONCORDANCIA_GLOBAL
    }

    pub fn status(&self, peca: &str, regra: &PorRegra) -> Status {
        status(peca, regra, self.panics)
    }

    /// Regras que o portão libera agora (vazio se a trava global falhar).
    pub fn liberadas(&self) -> BTreeSet<String> {
        if !self.trava_global_ok() {
            return BTreeSet::new();
        }
        self.por_regra
            .iter()
            .filter(|(p, r)| self.status(p, r) == Status::Liberada)
            .map(|(p, _)| p.clone())
            .collect()
    }

    pub fn recusadas_total(&self) -> u64 {
        self.recusas.values().sum()
    }

    /// Recusas do gabarito agrupadas pelos quatro desfechos do §5.4.
    pub fn recusas_por_desfecho(&self) -> BTreeMap<Desfecho, u64> {
        let mut out = BTreeMap::new();
        for (motivo, n) in &self.recusas {
            *out.entry(desfecho_do_resumo(motivo)).or_insert(0) += n;
        }
        out
    }

    /// Cartas aceitas cujas peças estão TODAS em `liberadas`: o que jogaria
    /// pelo Forge se o compilador não existisse. É o pool da fumaça.
    pub fn traduzidas_liberadas(&self, liberadas: &BTreeSet<String>) -> Vec<CardDef> {
        self.traduzidas.iter().filter(|(_, p)| p.is_subset(liberadas)).map(|(d, _)| d.clone()).collect()
    }
}

/// Status de uma regra pelas faixas de suporte do plano (§6.3).
pub fn status(peca: &str, r: &PorRegra, panics: u64) -> Status {
    if panics > 0 {
        return Status::Reprovada;
    }
    if r.n >= SUPORTE_MINIMO {
        if r.concordancia() >= CONCORDANCIA_REGRA {
            Status::Liberada
        } else {
            Status::Reprovada
        }
    } else if liberacao::QUARENTENA_FIXA.contains(&peca) {
        Status::QuarentenaFixa
    } else if r.n >= SUPORTE_AUDITORIA {
        if r.concordantes() == r.n {
            Status::AuditoriaPendente
        } else {
            Status::Reprovada
        }
    } else {
        Status::SoAuditoria
    }
}

/// Recusa do tradutor como veredito: panic é falha dura, o resto é cobertura.
fn veredito_da_recusa(r: &Recusa) -> Veredito {
    if r.peca == PECA_PANIC {
        Veredito::Panic(r.motivo.clone())
    } else {
        Veredito::Recusada(r.resumo())
    }
}

/// O julgamento de UMA carta do gabarito.
pub struct Julgamento {
    pub veredito: Veredito,
    /// Peças que a tradução usou (vazio quando recusou).
    pub pecas: BTreeSet<String>,
    /// A carta com o comportamento do Forge (quando aceita).
    pub traduzida: Option<CardDef>,
}

/// Julga UMA carta do gabarito: N0, N1 e, se preciso, N2 e triagem.
pub fn julgar(indice: &ForgeIndice, linha: &LinhaGabarito, triagens: &Triagens) -> Julgamento {
    let nada = |v| Julgamento { veredito: v, pecas: BTreeSet::new(), traduzida: None };
    let def: CardDef = match serde_json::from_str(&linha.definition) {
        Ok(d) => d,
        Err(_) => return nada(Veredito::Ilegivel),
    };
    let faces = if linha.faces || linha.name.contains(" // ") { 2 } else { 1 };
    let m = MolduraScryfall {
        nome_carta: &linha.name,
        nome_face: &linha.name,
        faces,
        custo: &def.mana_cost,
        tipo: &def.type_line,
        poder: def.power,
        resistencia: def.toughness,
        lealdade: def.loyalty,
        cores: def.colors(),
        oraculo: &linha.oracle_text,
    };
    let out = match terceira_passada(indice, &m, Modo::Portao) {
        Ok(out) => out,
        Err(r) => return nada(veredito_da_recusa(&r)),
    };
    let mut traduzida = def.clone();
    traduzida.abilities = out.abilities;
    traduzida.spell_effect = out.spell_effect;
    traduzida.spell_targets = out.spell_targets;
    let forge = canonica(&traduzida.abilities, traduzida.spell_effect.as_ref(), &traduzida.spell_targets);
    let referencia = canonica(&def.abilities, def.spell_effect.as_ref(), &def.spell_targets);
    let veredito = if forge == referencia {
        Veredito::Igual
    } else {
        veredito_depois_do_n1(bancada::comparar(&def, &traduzida), forge, referencia, triagens.de(&linha.name))
    };
    Julgamento { veredito, pecas: out.pecas, traduzida: Some(traduzida) }
}

/// N2 e triagem de uma carta que o N1 achou diferente. INCONCLUSIVO conta
/// como DIVERGENTE: igualdade que a bancada não conseguiu provar não libera.
fn veredito_depois_do_n1(
    n2: DesfechoN2,
    forge: String,
    referencia: String,
    triagem: Option<&(VereditoTriagem, String)>,
) -> Veredito {
    match n2 {
        DesfechoN2::Equivalente => Veredito::Equivalente,
        DesfechoN2::Panic { versao, mensagem } => Veredito::Panic(format!("motor, versão {versao}: {mensagem}")),
        n2 => {
            let n2 = n2.resumo();
            match triagem {
                Some((VereditoTriagem::ForgeCerto, nota)) => Veredito::ForgeCerto { forge, referencia, n2, nota: nota.clone() },
                Some((v, nota)) => {
                    Veredito::Divergente { forge, referencia, n2, triagem: Some(format!("{}: {nota}", v.texto())) }
                }
                None => Veredito::Divergente { forge, referencia, n2, triagem: None },
            }
        }
    }
}

/// Roda o portão sobre o gabarito inteiro.
pub fn rodar(indice: &ForgeIndice, gabarito: &[LinhaGabarito], triagens: &Triagens, max_divergencias: usize) -> Resultado {
    let mut res = Resultado { gabarito: u64::try_from(gabarito.len()).unwrap_or(u64::MAX), ..Resultado::default() };
    let inicio = Instant::now();
    let mut usadas_na_triagem: BTreeSet<String> = BTreeSet::new();
    for linha in gabarito {
        let antes_n2 = Instant::now();
        let j = julgar(indice, linha, triagens);
        let passou_por_n2 = !matches!(j.veredito, Veredito::Igual | Veredito::Recusada(_) | Veredito::Ilegivel)
            && j.traduzida.is_some();
        if passou_por_n2 {
            res.segundos_n2 += antes_n2.elapsed().as_secs_f64();
        }
        let concorda = matches!(j.veredito, Veredito::Igual | Veredito::Equivalente);
        let mut fora_do_denominador = false;
        match &j.veredito {
            Veredito::Igual => res.iguais += 1,
            Veredito::Equivalente => {
                res.equivalentes += 1;
                res.n2.push((linha.name.clone(), "EQUIVALENTE".into()));
            }
            Veredito::ForgeCerto { forge, referencia, n2, nota } => {
                res.forge_certo += 1;
                fora_do_denominador = true;
                usadas_na_triagem.insert(normalizar_nome(&linha.name));
                res.n2.push((linha.name.clone(), n2.clone()));
                if res.divergencias.len() < max_divergencias {
                    res.divergencias.push((
                        linha.name.clone(),
                        forge.clone(),
                        referencia.clone(),
                        n2.clone(),
                        format!("forge-certo: {nota}"),
                    ));
                }
            }
            Veredito::Divergente { forge, referencia, n2, triagem } => {
                res.divergentes += 1;
                res.n2.push((linha.name.clone(), n2.clone()));
                match triagem {
                    Some(_) => {
                        usadas_na_triagem.insert(normalizar_nome(&linha.name));
                    }
                    None => res.sem_triagem.push(linha.name.clone()),
                }
                if res.divergencias.len() < max_divergencias {
                    res.divergencias.push((
                        linha.name.clone(),
                        forge.clone(),
                        referencia.clone(),
                        n2.clone(),
                        triagem.clone().unwrap_or_else(|| "SEM TRIAGEM".into()),
                    ));
                }
            }
            Veredito::Recusada(motivo) => *res.recusas.entry(motivo.clone()).or_insert(0) += 1,
            Veredito::Panic(m) => {
                res.panics += 1;
                res.panics_detalhe.push((linha.name.clone(), m.clone()));
            }
            Veredito::Ilegivel => res.ilegiveis += 1,
        }
        for p in &j.pecas {
            let r = res.por_regra.entry(p.clone()).or_default();
            if fora_do_denominador {
                r.forge_certo += 1;
                continue;
            }
            r.n += 1;
            match j.veredito {
                Veredito::Igual => r.iguais += 1,
                Veredito::Equivalente => r.equivalentes += 1,
                _ if !concorda && r.exemplos_divergentes.len() < EXEMPLOS_POR_REGRA => {
                    r.exemplos_divergentes.push(linha.name.clone());
                }
                _ => {}
            }
        }
        if let Some(d) = j.traduzida {
            res.traduzidas.push((d, j.pecas));
        }
    }
    res.triagem_sem_uso = triagens.nomes().filter(|n| !usadas_na_triagem.contains(*n)).cloned().collect();
    res.triagem_sem_uso.sort();
    res.segundos_n0_n1 = (inicio.elapsed().as_secs_f64() - res.segundos_n2).max(0.0);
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
            "gabarito {} | aceitas {} | iguais {} | equivalentes (N2) {} | forge-certo {} | concordância global {:.2}%",
            res.gabarito,
            res.aceitas(),
            res.iguais,
            res.equivalentes,
            res.forge_certo,
            res.concordancia_global() * 100.0
        ),
        format!(
            "critério: n >= {SUPORTE_MINIMO} aceitas (sem forge-certo), >= {:.0}% iguais+equivalentes, 0 panic; trava global >= {:.0}%",
            CONCORDANCIA_REGRA * 100.0,
            CONCORDANCIA_GLOBAL * 100.0
        ),
    ];
    liberacao::formatar(&res.liberadas(), &cabecalho)
}

/// Tabela por regra (ordenada por suporte), em texto fixo.
pub fn tabela(res: &Resultado, filtro: Option<&BTreeSet<String>>) -> Vec<String> {
    let mut linhas: Vec<(&String, &PorRegra)> = res
        .por_regra
        .iter()
        .filter(|(p, _)| filtro.is_none_or(|f| f.contains(*p)))
        .collect();
    linhas.sort_by(|a, b| b.1.n.cmp(&a.1.n).then(a.0.cmp(b.0)));
    let mut out = vec![format!(
        "{:<40} {:>6} {:>7} {:>5} {:>6} {:>8}  {}",
        "regra", "n", "iguais", "N2=", "f-cert", "%", "status"
    )];
    for (p, r) in linhas {
        out.push(format!(
            "{:<40} {:>6} {:>7} {:>5} {:>6} {:>7.1}%  {}",
            p,
            r.n,
            r.iguais,
            r.equivalentes,
            r.forge_certo,
            r.concordancia() * 100.0,
            res.status(p, r).rotulo()
        ));
    }
    out
}

/// Relatório completo em Markdown (vai para fora do repositório).
pub fn markdown(res: &Resultado, commit: &str, segundos: f64) -> String {
    let mut md = String::new();
    md.push_str("# Portão do tradutor do Forge (N0 + N1 + N2 + triagem)\n\n");
    md.push_str(&format!(
        "Commit do Forge: `{commit}`. Tempo total: {segundos:.1} s (N0+N1 {:.1} s, N2 {:.1} s).\n\n",
        res.segundos_n0_n1, res.segundos_n2
    ));
    md.push_str("| Medida | Valor |\n|---|---|\n");
    md.push_str(&format!("| gabarito (lua + compilador + compilador-2a) | {} |\n", res.gabarito));
    md.push_str(&format!("| aceitas pelo tradutor (N0) | {} |\n", res.aceitas()));
    md.push_str(&format!("| iguais (N1) | {} |\n", res.iguais));
    md.push_str(&format!("| equivalentes na bancada (N2) | {} |\n", res.equivalentes));
    md.push_str(&format!("| forge-certo (triagem; fora do denominador) | {} |\n", res.forge_certo));
    md.push_str(&format!("| divergentes (contam contra) | {} |\n", res.divergentes));
    md.push_str(&format!("| divergentes sem triagem | {} |\n", res.sem_triagem.len()));
    md.push_str(&format!("| recusadas (N0) | {} |\n", res.recusadas_total()));
    md.push_str(&format!("| panic | {} |\n", res.panics));
    md.push_str(&format!("| definition ilegível | {} |\n", res.ilegiveis));
    md.push_str(&format!(
        "| concordância global | {:.2}% (trava {:.0}%) |\n",
        res.concordancia_global() * 100.0,
        CONCORDANCIA_GLOBAL * 100.0
    ));
    md.push_str(&format!("| regras liberadas | {} |\n\n", res.liberadas().len()));
    md.push_str("## Recusas por desfecho (§5.4)\n\n| Desfecho | Cartas |\n|---|---|\n");
    for (d, n) in res.recusas_por_desfecho() {
        md.push_str(&format!("| {} | {n} |\n", d.rotulo()));
    }
    md.push_str("\n## Por regra\n\n```text\n");
    for l in tabela(res, None) {
        md.push_str(&l);
        md.push('\n');
    }
    md.push_str("```\n\n## N2 (bancada diferencial)\n\n");
    for (nome, d) in &res.n2 {
        md.push_str(&format!("- {nome}: {d}\n"));
    }
    if !res.panics_detalhe.is_empty() {
        md.push_str("\n## PANIC\n\n");
        for (nome, m) in &res.panics_detalhe {
            md.push_str(&format!("- {nome}: {m}\n"));
        }
    }
    if !res.sem_triagem.is_empty() {
        md.push_str(&format!("\n## Divergentes sem triagem ({})\n\n", res.sem_triagem.len()));
        for nome in &res.sem_triagem {
            md.push_str(&format!("- {nome}\n"));
        }
    }
    if !res.triagem_sem_uso.is_empty() {
        md.push_str("\n## Triagem sem uso (carta não divergiu nesta rodada)\n\n");
        for nome in &res.triagem_sem_uso {
            md.push_str(&format!("- {nome}\n"));
        }
    }
    md.push_str("\n## Divergências por regra (exemplos que contam contra)\n\n");
    for (p, r) in &res.por_regra {
        if !r.exemplos_divergentes.is_empty() {
            md.push_str(&format!("- `{p}`: {}\n", r.exemplos_divergentes.join("; ")));
        }
    }
    md.push_str("\n## Divergências (forma canônica: Forge × referência)\n\n");
    for (nome, forge, referencia, n2, triagem) in &res.divergencias {
        md.push_str(&format!(
            "### {nome}\n\nN2: {n2}\n\nTriagem: {triagem}\n\n```text\nForge: {}\nRef:   {}\n```\n\n",
            corta(forge),
            corta(referencia)
        ));
    }
    md.push_str("## Recusas no gabarito (cobertura perdida, não erro)\n\n");
    let mut recusas: Vec<(&String, &u64)> = res.recusas.iter().collect();
    recusas.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (motivo, n) in recusas.into_iter().take(40) {
        md.push_str(&format!("- {n} — {motivo}\n"));
    }
    md
}

fn corta(s: &str) -> String {
    const LIMITE: usize = 3000;
    match s.char_indices().nth(LIMITE) {
        Some((i, _)) => format!("{}…", s.get(..i).unwrap_or_default()),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ids::CardDefId;
    use mtg_core::ir::{Effect, PlayerRef, TargetKind, TargetSpec, Value};
    use mtg_core::mana::{Color, ManaCost, ManaSymbol};
    use mtg_core::types::{CardType, Rarity, TypeLine};
    use std::path::Path;

    fn regra(n: u64, iguais: u64) -> PorRegra {
        PorRegra { n, iguais, ..PorRegra::default() }
    }

    #[test]
    fn faixas_de_suporte_do_plano() {
        assert_eq!(status("API:Draw", &regra(30, 30), 0), Status::Liberada);
        assert_eq!(status("API:Draw", &regra(100, 98), 0), Status::Liberada, "98% exato libera");
        assert_eq!(status("API:Draw", &regra(100, 97), 0), Status::Reprovada);
        assert_eq!(status("API:Draw", &regra(29, 29), 0), Status::AuditoriaPendente);
        assert_eq!(status("API:Draw", &regra(10, 9), 0), Status::Reprovada);
        assert_eq!(status("API:Draw", &regra(9, 9), 0), Status::SoAuditoria);
        assert_eq!(status("API:Draw", &regra(0, 0), 0), Status::SoAuditoria);
        assert_eq!(status("API:Draw", &regra(1000, 1000), 1), Status::Reprovada, "um panic reprova tudo");
        let n2 = PorRegra { n: 30, iguais: 28, equivalentes: 2, ..PorRegra::default() };
        assert_eq!(status("API:Draw", &n2, 0), Status::Liberada, "EQUIVALENTE do N2 conta como concordância");
    }

    #[test]
    fn quarentena_fixa_nao_sai_por_auditoria_so_por_numero() {
        assert_eq!(status("Loyalty", &regra(12, 12), 0), Status::QuarentenaFixa);
        assert_eq!(status("Type:Battle", &regra(0, 0), 0), Status::QuarentenaFixa);
        assert_eq!(status("Loyalty", &regra(40, 40), 0), Status::Liberada, "com carta jogável que a use, o número manda");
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
        // Forge-certo sai do denominador global também.
        let res = Resultado { iguais: 96, forge_certo: 4, ..Resultado::default() };
        assert!((res.concordancia_global() - 1.0).abs() < f64::EPSILON);
        assert_eq!(res.aceitas(), 100);
    }

    #[test]
    fn panic_do_tradutor_e_falha_dura_e_o_resto_e_cobertura() {
        assert!(matches!(veredito_da_recusa(&Recusa::new(PECA_PANIC, "x")), Veredito::Panic(_)));
        assert!(matches!(veredito_da_recusa(&Recusa::new("API:Charm", "y")), Veredito::Recusada(_)));
    }

    #[test]
    fn depois_do_n1_cada_desfecho_do_n2_vira_o_veredito_certo() {
        let v = |n2, t: Option<&(VereditoTriagem, String)>| veredito_depois_do_n1(n2, "f".into(), "r".into(), t);
        let div = || DesfechoN2::Divergente { cenario: 1, detalhe: "x".into() };
        assert_eq!(v(DesfechoN2::Equivalente, None), Veredito::Equivalente);
        let panic = v(DesfechoN2::Panic { versao: "Forge", mensagem: "estouro".into() }, None);
        assert!(matches!(panic, Veredito::Panic(ref m) if m.contains("motor") && m.contains("estouro")), "{panic:?}");
        let certo = (VereditoTriagem::ForgeCerto, "nota".to_string());
        assert!(matches!(v(div(), Some(&certo)), Veredito::ForgeCerto { .. }));
        let errado = (VereditoTriagem::TradutorErrado, "nota".to_string());
        assert!(matches!(v(div(), Some(&errado)), Veredito::Divergente { triagem: Some(ref t), .. } if t.starts_with("tradutor-errado")));
        assert!(matches!(v(div(), None), Veredito::Divergente { triagem: None, .. }));
        // INCONCLUSIVO não vira concordância: segue para a triagem como divergente.
        let inc = v(DesfechoN2::Inconclusivo("nada exercido".into()), None);
        assert!(matches!(inc, Veredito::Divergente { ref n2, .. } if n2.starts_with("INCONCLUSIVO")), "{inc:?}");
    }

    fn def(nome: &str, efeito: Effect, alvos: Vec<TargetSpec>) -> CardDef {
        CardDef {
            id: CardDefId(0),
            name: nome.into(),
            mana_cost: ManaCost { symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Black)] },
            type_line: TypeLine { types: vec![CardType::Sorcery], ..TypeLine::default() },
            color_override: None,
            power: None,
            toughness: None,
            loyalty: None,
            abilities: vec![],
            spell_effect: Some(efeito),
            spell_targets: alvos,
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "tst".into(),
            collector_number: "1".into(),
            artist: None,
            art_key: None,
        }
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

    fn idx(nome_arq: &str, script: &str) -> ForgeIndice {
        ForgeIndice::de_arquivos(
            Path::new("f"),
            "abc1234".into(),
            vec![(format!("forge-gui/res/cardsfolder/v/{nome_arq}.txt"), script.into())],
        )
    }

    #[test]
    fn julga_igual_divergente_recusada_e_ilegivel() {
        let compra = |n| Effect::DrawCards { count: Value::Const(n), player: PlayerRef::You };
        let script = "Name:Visao Inventada\nManaCost:1 B\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 2\nOracle:Draw two cards.\n";
        let i = idx("visao", script);
        let sem = Triagens::default();
        let certo = def("Visao Inventada", compra(2), vec![]);
        let errado = def("Visao Inventada", compra(3), vec![]);
        let j = julgar(&i, &gabarito_de("Visao Inventada", "Draw two cards.", &certo), &sem);
        assert_eq!(j.veredito, Veredito::Igual);
        assert!(j.pecas.contains("API:Draw"));
        let j = julgar(&i, &gabarito_de("Visao Inventada", "Draw two cards.", &errado), &sem);
        assert!(
            matches!(j.veredito, Veredito::Divergente { triagem: None, ref n2, .. } if n2.starts_with("DIVERGENTE")),
            "comprar 3 × 2 é diferente na mesa também: {:?}",
            j.veredito
        );
        let j = julgar(&i, &gabarito_de("Visao Inventada", "Draw three cards.", &certo), &sem);
        assert!(matches!(j.veredito, Veredito::Recusada(ref m) if m.starts_with("Conferência:oráculo")), "{:?}", j.veredito);
        let mut ilegivel = gabarito_de("Visao Inventada", "x", &certo);
        ilegivel.definition = "{".into();
        assert_eq!(julgar(&i, &ilegivel, &sem).veredito, Veredito::Ilegivel);

        let res = rodar(&i, &[gabarito_de("Visao Inventada", "Draw two cards.", &certo)], &sem, 10);
        assert_eq!((res.gabarito, res.iguais, res.aceitas()), (1, 1, 1));
        assert_eq!(res.por_regra["API:Draw"], regra(1, 1));
        assert_eq!(res.traduzidas.len(), 1, "a tradução aceita vai para o pool da fumaça");
        let t = texto_liberadas(&res, "abc1234");
        assert!(t.contains("# commit abc1234"));
        assert_eq!(liberacao::ler(&t).len(), 0, "n=1 não libera nada sozinho");
        assert_eq!(texto_liberadas(&res, "abc1234"), t, "determinístico");
    }

    /// O caso Blood Pact da Fase 1: N1 diferente, N2 diferente, e a triagem
    /// decide. Forge-certo sai do denominador; sem triagem conta contra.
    #[test]
    fn n2_e_triagem_decidem_o_divergente() {
        let jogador_alvo = || vec![TargetSpec::single(TargetKind::Player(PlayerRef::Each), "jogador alvo")];
        let pacto = |perde: PlayerRef| {
            def(
                "Pacto Inventado",
                Effect::Sequence(vec![
                    Effect::DrawCards { count: Value::Const(2), player: PlayerRef::Target(0) },
                    Effect::LoseLife { amount: Value::Const(2), player: perde },
                ]),
                jogador_alvo(),
            )
        };
        let script = "Name:Pacto Inventado\nManaCost:1 B\nTypes:Sorcery\n\
                      A:SP$ Draw | ValidTgts$ Player | NumCards$ 2 | SubAbility$ DBPerde\n\
                      SVar:DBPerde:DB$ LoseLife | Defined$ Targeted | LifeAmount$ 2\n\
                      Oracle:Target player draws two cards and loses 2 life.\n";
        let i = idx("pacto", script);
        let oraculo = "Target player draws two cards and loses 2 life.";
        // Referência com o bug do compilador: a perda vai para "você".
        let linha = gabarito_de("Pacto Inventado", oraculo, &pacto(PlayerRef::You));

        let sem = Triagens::default();
        let j = julgar(&i, &linha, &sem);
        assert!(matches!(j.veredito, Veredito::Divergente { triagem: None, .. }), "{:?}", j.veredito);

        let com = Triagens::de_texto("pacto inventado\tDef:Targeted\tforge-certo\t2026-10-12\tperda vai para You\n").unwrap();
        let res = rodar(&i, std::slice::from_ref(&linha), &com, 10);
        assert_eq!((res.forge_certo, res.divergentes, res.julgadas()), (1, 0, 0));
        assert_eq!(res.por_regra["API:LoseLife"].n, 0, "forge-certo sai do denominador da regra");
        assert_eq!(res.por_regra["API:LoseLife"].forge_certo, 1);
        assert!(res.triagem_sem_uso.is_empty());

        let errado = Triagens::de_texto("Pacto Inventado\tDef:Targeted\ttradutor-errado\t2026-10-12\tn\n").unwrap();
        let res = rodar(&i, std::slice::from_ref(&linha), &errado, 10);
        assert_eq!((res.forge_certo, res.divergentes), (0, 1), "tradutor-errado conta contra");
        assert_eq!(res.por_regra["API:LoseLife"].n, 1);

        // Referência certa: igual já no N1, e a linha da triagem fica sem uso.
        let res = rodar(&i, &[gabarito_de("Pacto Inventado", oraculo, &pacto(PlayerRef::Target(0)))], &com, 10);
        assert_eq!(res.iguais, 1);
        assert_eq!(res.triagem_sem_uso, vec!["pacto inventado".to_string()]);
    }

    #[test]
    fn triagem_embutida_e_legivel_e_so_tem_os_lotes_conhecidos() {
        // As 14 divergências do lote 1 eram bugs do compilador e foram
        // consertadas (12/10/2026) e retiradas. A partir da Fase 3 a triagem
        // guarda o que o tradutor NÃO conserta: toda linha tem veredito válido
        // (`embutida` falha se não), e linha que deixou de divergir aparece em
        // `triagem_sem_uso` no relatório do portão.
        //
        // Regra única (merges F1, F4, F2, F5 e F3): a triagem tem EXATAMENTE
        // os lotes abaixo, contados por veredito. As famílias tinham três
        // versões deste teste — contagem total (F1/F4/F2), lista de nomes
        // (F5) e "nenhum forge-certo" (F3) — e a intenção comum é a mesma:
        // linha nova sem dono reprova até alguém olhar a carta e pô-la num
        // lote com nota. Por veredito, porque cada um pede uma ação diferente:
        // - `forge-certo` é achado do compilador de oráculo que ninguém
        //   consertou ainda (a preocupação da F3). Os de F1/F4/F2/F5 são
        //   conhecidos e esperam o conserto no compilador, que nenhuma família
        //   podia tocar; consertado um, a linha sai e o número aqui desce.
        // - `tradutor-errado` é o script do Forge que erra; não há o que
        //   consertar do nosso lado, a linha fica e conta contra a regra.
        // - `ambos-errados`: nenhum por ora.
        //
        // F1: 4 forge-certo (Harsh Sustenance, Minions' Murmurs, Toil to
        //     Renown no compilador; Duress na Lua) e 3 tradutor-errado
        //     (Letter of Acceptance, Orzhov Locket, Psychic Symbiont).
        // F4: 24 forge-certo, fichas "artifact/enchantment/land creature" que o
        //     compilador grava com o tipo como subtipo.
        // F2: 1 forge-certo (Rathi Assassin, "permanent card" fora do campo) e
        //     5 tradutor-errado (Dune Mover, Myr Kinsmith, Prayer of Binding,
        //     Rend Spirit, 70,000 Light-Years from Home).
        // F5: 1 forge-certo (Caltrops) e 1 tradutor-errado (Radiant Essence).
        // F3: 2 tradutor-errado (Evasive Maneuvers, Rage-Scarred Berserker:
        //     alvo sem o controlador que o oráculo pede).
        const FICHAS_F4: usize = 24;
        // (lote, forge-certo, tradutor-errado)
        const LOTES: &[(&str, usize, usize)] = &[("F1", 4, 3), ("F4", FICHAS_F4, 0), ("F2", 1, 5), ("F5", 1, 1), ("F3", 0, 2)];
        let forge_certo_esperado: usize = LOTES.iter().map(|l| l.1).sum();
        let tradutor_errado_esperado: usize = LOTES.iter().map(|l| l.2).sum();
        let t = Triagens::embutida().unwrap();
        let com_veredito = |v: &VereditoTriagem| t.nomes().filter(|n| t.de(n).is_some_and(|(x, _)| x == v)).count();
        assert_eq!(
            com_veredito(&VereditoTriagem::ForgeCerto),
            forge_certo_esperado,
            "achado do compilador fora dos lotes (ou consertado): confira a carta e ajuste o lote"
        );
        assert_eq!(com_veredito(&VereditoTriagem::TradutorErrado), tradutor_errado_esperado, "tradutor-errado fora dos lotes");
        assert_eq!(t.len(), forge_certo_esperado + tradutor_errado_esperado, "triagem com linha fora dos lotes");
        let linhas = mapa::ler_triagem(mapa::TRIAGEM).unwrap();
        let do_lote_f4 = linhas
            .iter()
            .filter(|l| l.peca == "API:Token" && l.veredito == VereditoTriagem::ForgeCerto && l.nota.contains("com subtipo"))
            .count();
        assert_eq!(do_lote_f4, FICHAS_F4, "o lote F4 mudou: confira se o compilador já conserta o tipo da ficha");
        for nome in ["Rathi Assassin", "Caltrops", "Radiant Essence", "Evasive Maneuvers", "Rage-Scarred Berserker"] {
            assert!(t.de(nome).is_some(), "lote embutido sem {nome} (busca por nome normalizado)");
        }
        let com = Triagens::de_texto("Lava Axe\tValid:Planeswalker\tforge-certo\t2026-10-12\tnota\n").unwrap();
        assert!(matches!(com.de("LAVA AXE"), Some((VereditoTriagem::ForgeCerto, _))), "busca normalizada");
    }
}

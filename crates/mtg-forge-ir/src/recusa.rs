//! Recusa: o tradutor ou devolve IR fiel, ou diz exatamente por que não.
//!
//! Toda peça do script cai num de três desfechos, nunca num quarto:
//!
//! 1. **traduzida** — existe regra e ela consumiu todos os parâmetros;
//! 2. **recusa conhecida** — a peça está em `mapa/recusas.tsv` (status `nao` no
//!    mapeamento), e o motivo é o de lá;
//! 3. **recusa sem regra** — a peça tem equivalente no IR mas o tradutor ainda
//!    não tem a regra (o grosso da Fase 1), ou nem está no mapa.
//!
//! A peça vai junto com o motivo porque, agregada no banco (`forge_recusa`), ela
//! é o ranking vivo do que construir a seguir.
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

/// Motivo de uma peça que tem equivalente no IR mas ainda não tem regra.
pub const MOTIVO_SEM_REGRA: &str = "peça sem regra no tradutor ainda";

/// Tabela de peças sem equivalente no IR, versionada junto com o crate.
const RECUSAS_TSV: &str = include_str!("../mapa/recusas.tsv");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recusa {
    /// Nome da peça no vocabulário do mapeamento: `API:DealDamage`,
    /// `API:DealDamage/ExcessSVar`, `K:Crew`, `Def:Remembered`...
    pub peca: String,
    pub motivo: String,
    /// Linha do script (1-based), quando a recusa nasceu de uma linha.
    pub linha: Option<usize>,
}

impl Recusa {
    pub fn new(peca: impl Into<String>, motivo: impl Into<String>) -> Recusa {
        Recusa { peca: peca.into(), motivo: motivo.into(), linha: None }
    }

    pub fn na_linha(mut self, linha: usize) -> Recusa {
        if self.linha.is_none() {
            self.linha = Some(linha);
        }
        self
    }

    /// Peça que o tradutor não sabe traduzir: motivo de `recusas.tsv` quando a
    /// peça está lá, senão "sem regra ainda".
    pub fn sem_regra(peca: impl Into<String>) -> Recusa {
        let peca = peca.into();
        let motivo = motivo_conhecido(&peca).unwrap_or(MOTIVO_SEM_REGRA).to_string();
        Recusa { peca, motivo, linha: None }
    }

    /// Forma que vai para a coluna `forge_recusa`: peça e motivo, sem a linha,
    /// para que a agregação por `GROUP BY` junte a mesma causa de cartas
    /// diferentes.
    pub fn resumo(&self) -> String {
        format!("{}: {}", self.peca, self.motivo)
    }
}

impl fmt::Display for Recusa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.linha {
            Some(n) => write!(f, "{}: {} (linha {n})", self.peca, self.motivo),
            None => write!(f, "{}: {}", self.peca, self.motivo),
        }
    }
}

/// Motivo registrado em `mapa/recusas.tsv` para a peça, se ela estiver lá.
pub fn motivo_conhecido(peca: &str) -> Option<&'static str> {
    tabela().get(peca).copied()
}

/// Quantas peças a tabela de recusas conhece (para o resumo do portão).
pub fn total_conhecidas() -> usize {
    tabela().len()
}

fn tabela() -> &'static HashMap<&'static str, &'static str> {
    static TABELA: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABELA.get_or_init(|| {
        RECUSAS_TSV
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| l.split_once('\t'))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn peca_conhecida_traz_o_motivo_da_tabela() {
        let r = Recusa::sem_regra("API:DelayedTrigger");
        assert_eq!(r.motivo, "sem gatilho atrasado no IR");
        assert!(total_conhecidas() > 3000, "a tabela inteira tem de ter sido lida");
    }

    #[test]
    fn peca_fora_da_tabela_vira_sem_regra() {
        let r = Recusa::sem_regra("API:InventadaParaTeste");
        assert_eq!(r.motivo, MOTIVO_SEM_REGRA);
    }

    #[test]
    fn resumo_nao_leva_a_linha() {
        let r = Recusa::new("K:Crew", "x").na_linha(7);
        assert_eq!(r.resumo(), "K:Crew: x");
        assert_eq!(r.to_string(), "K:Crew: x (linha 7)");
        // A primeira linha vence: a recusa já localizada não é relocalizada.
        assert_eq!(r.na_linha(9).linha, Some(7));
    }
}

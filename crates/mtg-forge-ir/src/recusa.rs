//! Recusa: o tradutor ou devolve IR fiel, ou diz exatamente por que não.
//!
//! Toda peça do script cai num de quatro desfechos ([`Desfecho`]):
//!
//! 1. **traduzida** — existe regra e ela consumiu todos os parâmetros;
//! 2. **recusa conhecida** — a peça está em `mapa/recusas.tsv` (status `nao` no
//!    mapeamento): o IR não tem como dizer aquilo, e o motivo é o de lá;
//! 3. **sem regra no tradutor ainda** — a peça está em
//!    `mapa/com_equivalente.txt` (status `sim`/`parcial`): o IR já sabe dizer,
//!    falta a regra do tradutor. É o ranking de trabalho da Fase 3;
//! 4. **desconhecida** — a peça não está em nenhuma das duas tabelas: nem o
//!    mapeamento da Fase 0 a viu. Ou é nome que o tradutor monta diferente do
//!    mapeamento, ou é peça nova do Forge.
//!
//! O plano original (§5.4) tinha três desfechos e juntava 3 e 4 no mesmo
//! motivo; separados, o ranking de `forge_recusa` diz o que é trabalho de
//! regra (3) e o que é trabalho de mapeamento (4).
//!
//! A peça vai junto com o motivo porque, agregada no banco (`forge_recusa`), ela
//! é o ranking vivo do que construir a seguir.
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::OnceLock;

/// Motivo de uma peça que tem equivalente no IR mas ainda não tem regra.
pub const MOTIVO_SEM_REGRA: &str = "peça sem regra no tradutor ainda";
/// Motivo de uma peça que nenhuma tabela do mapeamento conhece.
pub const MOTIVO_DESCONHECIDA: &str = "peça desconhecida (fora do mapeamento)";

/// Tabela de peças sem equivalente no IR, versionada junto com o crate.
const RECUSAS_TSV: &str = include_str!("../mapa/recusas.tsv");
/// Peças com equivalente no IR (status `sim`/`parcial` no mapeamento).
const COM_EQUIVALENTE: &str = include_str!("../mapa/com_equivalente.txt");

/// Em que desfecho do §5.4 uma recusa cai. `Outra` é a recusa que não é de
/// peça do mapeamento: conferência de moldura/oráculo, layout, script
/// malformado, quarentena, carta bloqueada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Desfecho {
    RecusaConhecida,
    SemRegraAinda,
    Desconhecida,
    Outra,
}

impl Desfecho {
    pub fn rotulo(self) -> &'static str {
        match self {
            Desfecho::RecusaConhecida => "recusa conhecida (sem equivalente no IR)",
            Desfecho::SemRegraAinda => "sem regra no tradutor ainda",
            Desfecho::Desconhecida => "peça desconhecida (fora do mapeamento)",
            Desfecho::Outra => "outra (conferência, layout, script, quarentena)",
        }
    }
}

/// Desfecho de uma peça que o tradutor não traduziu, só pelas tabelas.
pub fn desfecho_da_peca(peca: &str) -> Desfecho {
    if motivo_conhecido(peca).is_some() {
        Desfecho::RecusaConhecida
    } else if com_equivalente().contains(peca) {
        Desfecho::SemRegraAinda
    } else {
        Desfecho::Desconhecida
    }
}

/// Desfecho de uma recusa já gravada (`peça: motivo`, a forma de
/// [`Recusa::resumo`] e da coluna `forge_recusa`). Só os motivos que o
/// próprio tradutor põe pelas tabelas contam como peça; o resto é `Outra`.
pub fn desfecho_do_resumo(resumo: &str) -> Desfecho {
    let Some((peca, motivo)) = resumo.split_once(": ") else {
        return Desfecho::Outra;
    };
    if motivo_conhecido(peca) == Some(motivo) {
        return Desfecho::RecusaConhecida;
    }
    match motivo {
        MOTIVO_SEM_REGRA | crate::params::MOTIVO_PARAMETRO => Desfecho::SemRegraAinda,
        MOTIVO_DESCONHECIDA | crate::params::MOTIVO_PARAMETRO_DESCONHECIDO => Desfecho::Desconhecida,
        _ => Desfecho::Outra,
    }
}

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
    /// peça está lá, "sem regra ainda" quando tem equivalente no IR, e
    /// "desconhecida" quando nenhuma tabela a conhece.
    pub fn sem_regra(peca: impl Into<String>) -> Recusa {
        let peca = peca.into();
        let motivo = match desfecho_da_peca(&peca) {
            Desfecho::SemRegraAinda => MOTIVO_SEM_REGRA,
            Desfecho::Desconhecida | Desfecho::Outra => MOTIVO_DESCONHECIDA,
            Desfecho::RecusaConhecida => motivo_conhecido(&peca).unwrap_or(MOTIVO_DESCONHECIDA),
        };
        Recusa { peca, motivo: motivo.to_string(), linha: None }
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

fn com_equivalente() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        COM_EQUIVALENTE.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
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
        assert_eq!(desfecho_do_resumo(&r.resumo()), Desfecho::RecusaConhecida);
    }

    #[test]
    fn peca_com_equivalente_e_sem_regra_ainda() {
        // S:Continuous lidera o ranking de forge_recusa e tem equivalente no IR.
        let r = Recusa::sem_regra("S:Continuous");
        assert_eq!(r.motivo, MOTIVO_SEM_REGRA);
        assert_eq!(desfecho_da_peca("S:Continuous"), Desfecho::SemRegraAinda);
        assert_eq!(desfecho_do_resumo(&r.resumo()), Desfecho::SemRegraAinda);
        assert!(com_equivalente().len() > 3000, "a tabela inteira tem de ter sido lida");
    }

    #[test]
    fn peca_fora_das_duas_tabelas_e_desconhecida() {
        let r = Recusa::sem_regra("API:InventadaParaTeste");
        assert_eq!(r.motivo, MOTIVO_DESCONHECIDA);
        assert_eq!(desfecho_do_resumo(&r.resumo()), Desfecho::Desconhecida);
    }

    #[test]
    fn resumo_que_nao_e_de_peca_e_outra() {
        assert_eq!(desfecho_do_resumo("Conferência:oráculo: oráculo do Forge diverge do Scryfall"), Desfecho::Outra);
        assert_eq!(desfecho_do_resumo("sem dois-pontos"), Desfecho::Outra);
        // Motivo escrito à mão numa peça que está em recusas.tsv não finge ser
        // o da tabela.
        assert_eq!(desfecho_do_resumo("API:DelayedTrigger: outro texto"), Desfecho::Outra);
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

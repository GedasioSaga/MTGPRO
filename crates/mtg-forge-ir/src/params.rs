//! Parâmetros com consumo obrigatório — a garantia contra aproximação.
//!
//! Cada regra pede os parâmetros que entende (`tomar`, `exigir`). No fim, o
//! despacho chama [`Params::exigir_tudo_consumido`]: qualquer parâmetro que a
//! regra não leu, e que não é só texto de exibição ou dica da IA do Forge, vira
//! recusa com o nome da peça (`API:DealDamage/ExcessSVar`). É isso que impede a
//! carta de jogar "quase igual": um parâmetro ignorado em silêncio é exatamente
//! a regra que a carta faria diferente.
use crate::recusa::{desfecho_da_peca, motivo_conhecido, Desfecho, Recusa};

/// Motivo de parâmetro que existe no IR mas que a regra ainda não lê.
pub const MOTIVO_PARAMETRO: &str = "parâmetro sem regra no tradutor ainda";
/// Motivo de parâmetro que nenhuma tabela do mapeamento conhece.
pub const MOTIVO_PARAMETRO_DESCONHECIDO: &str = "parâmetro desconhecido (fora do mapeamento)";

#[derive(Debug)]
pub struct Params<'a> {
    peca: String,
    pares: Vec<(&'a str, &'a str)>,
    usados: Vec<bool>,
    linha: usize,
}

impl<'a> Params<'a> {
    /// `peca` é o nome da regra dona dos parâmetros (`API:Draw`, `T:ChangesZone`).
    /// Chave repetida recusa: o Forge leria uma das duas, e não há como saber
    /// qual sem reproduzir o parser dele.
    pub fn new(peca: impl Into<String>, pares: Vec<(&'a str, &'a str)>, linha: usize) -> Result<Params<'a>, Recusa> {
        let peca = peca.into();
        for (i, (k, _)) in pares.iter().enumerate() {
            if pares[..i].iter().any(|(outro, _)| outro == k) {
                return Err(Recusa::new(format!("{peca}/{k}"), "parâmetro repetido").na_linha(linha));
            }
        }
        let usados = vec![false; pares.len()];
        Ok(Params { peca, pares, usados, linha })
    }

    pub fn peca(&self) -> &str {
        &self.peca
    }

    pub fn linha(&self) -> usize {
        self.linha
    }

    /// Lê e marca como consumido. `None` quando o parâmetro não está presente.
    pub fn tomar(&mut self, chave: &str) -> Option<&'a str> {
        let i = self.pares.iter().position(|(k, _)| *k == chave)?;
        self.usados[i] = true;
        Some(self.pares[i].1)
    }

    /// Como [`tomar`](Params::tomar), mas a ausência recusa.
    pub fn exigir(&mut self, chave: &str) -> Result<&'a str, Recusa> {
        self.tomar(chave).ok_or_else(|| {
            Recusa::new(format!("{}/{chave}", self.peca), "parâmetro obrigatório ausente").na_linha(self.linha)
        })
    }

    /// Recusa já localizada nesta regra.
    pub fn recusa(&self, sufixo: &str, motivo: impl Into<String>) -> Recusa {
        Recusa::new(format!("{}/{sufixo}", self.peca), motivo).na_linha(self.linha)
    }

    /// O primeiro parâmetro não lido, e não ignorável, recusa a carta inteira.
    pub fn exigir_tudo_consumido(&self) -> Result<(), Recusa> {
        for ((k, _), usado) in self.pares.iter().zip(&self.usados) {
            if *usado || ignoravel(k) {
                continue;
            }
            let peca = format!("{}/{k}", self.peca);
            let motivo = match desfecho_da_peca(&peca) {
                Desfecho::RecusaConhecida => motivo_conhecido(&peca).unwrap_or(MOTIVO_PARAMETRO_DESCONHECIDO),
                Desfecho::SemRegraAinda => MOTIVO_PARAMETRO,
                Desfecho::Desconhecida | Desfecho::Outra => MOTIVO_PARAMETRO_DESCONHECIDO,
            };
            return Err(Recusa::new(peca, motivo).na_linha(self.linha));
        }
        Ok(())
    }
}

/// Parâmetros que não mudam regra: texto de exibição e dica da IA do Forge.
///
/// A lista é curta e explícita de propósito. Qualquer coisa fora dela que a
/// regra não leu é tratada como regra, e recusa.
pub fn ignoravel(chave: &str) -> bool {
    chave.ends_with("Description")
        || chave.ends_with("Desc")
        || chave.starts_with("AI")
        || matches!(chave, "StackDescription" | "TgtPrompt" | "SpellDescription" | "PrecostDesc" | "IsCurse")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn parametro_nao_lido_recusa_com_o_nome_da_peca() {
        let mut p = Params::new("API:DealDamage", vec![("NumDmg", "3"), ("ExcessSVar", "X")], 4).unwrap();
        assert_eq!(p.tomar("NumDmg"), Some("3"));
        let r = p.exigir_tudo_consumido().unwrap_err();
        assert_eq!(r.peca, "API:DealDamage/ExcessSVar");
        assert_eq!(r.linha, Some(4));
    }

    #[test]
    fn texto_e_dica_da_ia_nao_recusam() {
        let p = Params::new(
            "API:Draw",
            vec![("SpellDescription", "x"), ("TgtPrompt", "y"), ("AILogic", "z"), ("StackDescription", "w")],
            1,
        )
        .unwrap();
        assert!(p.exigir_tudo_consumido().is_ok());
    }

    #[test]
    fn chave_repetida_recusa() {
        let r = Params::new("API:Draw", vec![("NumCards", "1"), ("NumCards", "2")], 2).unwrap_err();
        assert_eq!(r.motivo, "parâmetro repetido");
    }

    #[test]
    fn exigir_ausente_recusa() {
        let mut p = Params::new("API:GainLife", vec![], 3).unwrap();
        let r = p.exigir("LifeAmount").unwrap_err();
        assert_eq!(r.peca, "API:GainLife/LifeAmount");
    }

    #[test]
    fn parametro_de_recusa_conhecida_traz_o_motivo_da_tabela() {
        let p = Params::new("API:Draw", vec![("ActivationZone", "Graveyard")], 1).unwrap();
        let r = p.exigir_tudo_consumido().unwrap_err();
        assert_eq!(r.motivo, "ativar de outra zona (cemiterio/mao)");
    }

    #[test]
    fn parametro_com_equivalente_e_parametro_desconhecido_se_separam() {
        // ChangeZone/Origin tem equivalente no IR (status sim no mapeamento).
        let p = Params::new("API:ChangeZone", vec![("Origin", "Graveyard")], 1).unwrap();
        assert_eq!(p.exigir_tudo_consumido().unwrap_err().motivo, MOTIVO_PARAMETRO);
        let p = Params::new("API:Draw", vec![("ParametroInventado", "1")], 1).unwrap();
        assert_eq!(p.exigir_tudo_consumido().unwrap_err().motivo, MOTIVO_PARAMETRO_DESCONHECIDO);
    }
}

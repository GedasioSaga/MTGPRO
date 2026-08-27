//! Despachante do **parágrafo de permanente**.
//!
//! A tabela `ABILITY_RULES` é tentada de cima para baixo e a primeira regra que
//! devolve alguma habilidade fica com o parágrafo. O motivo reportado quando
//! nenhuma fica é o que o relatório de cobertura agrega: `texto '<seis
//! primeiras palavras>'`.
//!
//! # Um parágrafo pode render VÁRIAS habilidades (21/08/2026)
//!
//! Até esta data o despachante fazia `return Ok(vec![found])` — a regra devolvia
//! `Option<Ability>` e o parágrafo estava limitado a UMA habilidade. Isso era
//! teto estrutural, não balde de texto: "~ gets +1/+1 and has deathtouch" é uma
//! modificação de P/T (camada 7c) mais uma concessão de palavra-chave (camada
//! 6), o motor já aplica as duas em separado (`engine/layers.rs`), e mesmo assim
//! a segunda sumia — o IR ficava parcial e, porque IR parcial é reprovado, a
//! CARTA INTEIRA caía.
//!
//! Hoje a regra devolve `Vec<Ability>`: ela entrega **todas** as habilidades que
//! extraiu do parágrafo, e o despachante repassa a lista inteira. O consumidor
//! (`compile::mod`) já recebia com `extend`, então nada mais precisou mudar.
//!
//! # Por que a segmentação continua sendo do parágrafo inteiro, e não por frase
//!
//! A alternativa desenhada e **medida** em 21/08/2026 foi cortar o parágrafo em
//! sentenças quando nenhuma regra o reivindicasse, e exigir que todas as
//! sentenças rendessem habilidade. Sobre as 33.518 cartas do catálogo esse
//! caminho foi alcançado 4.996 vezes e completou **zero**. O motivo é simples e
//! vale saber antes de tentar de novo: o oráculo já separa habilidade por quebra
//! de linha, e `text::paragraphs` corta ali. Parágrafo com duas sentenças é,
//! quase sempre, UMA habilidade de corpo composto.
//!
//! Pior: das 1.047 tentativas que cobriram a primeira sentença e falharam na
//! segunda, a segunda era continuação da primeira — "if you do, draw a card",
//! "activate only once each turn", "spend this mana only to cast a creature
//! spell". Aceitar cobertura parcial ali imprimiria outra carta, sem a
//! restrição, e nenhum teste de cobertura pegaria.
//!
//! # Duas regras que aceitam o MESMO texto são falso positivo, não conjunção
//!
//! Por isso "a primeira ganha" continua valendo entre regras: a tabela é
//! ordenada da mais específica para a mais genérica de propósito, e emitir as
//! duas duplicaria o efeito em partida — o que é pior do que não compilar. A
//! conjunção legítima ("gets +1/+1 **and has** deathtouch") é de UMA regra, que
//! leu a frase inteira e sabe que os dois pedaços não se sobrepõem. Essa é a
//! diferença que o `Vec` no retorno expressa e o `Option` não expressava.

use mtg_core::card::Ability;

use crate::parse::{Parsed, Unsupported};

use super::registry;
use super::text::trim_for_reason;

pub(super) fn parse_permanent_paragraph(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for &rule in registry::ABILITY_RULES {
        let found = rule(lower, original)?;
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Err(Unsupported::text(format!("texto '{}'", trim_for_reason(lower)), lower))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// O parágrafo já chega normalizado por `text.rs`: sem texto-lembrete, sem
    /// ponto final e com o nome próprio trocado por `~`.
    fn compila(par: &str) -> Vec<Ability> {
        parse_permanent_paragraph(&par.to_lowercase(), par).expect("deveria compilar")
    }

    #[test]
    fn paragrafo_simples_rende_uma_habilidade() {
        let found = compila("As long as you control a Forest, ~ gets +1/+1");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(matches!(found[0], Ability::Static(_)));
    }

    #[test]
    fn corpo_de_gatilho_com_duas_frases_nao_vira_habilidade_solta() {
        // A segunda frase é o corpo do MESMO gatilho. O parágrafo tem de cair
        // inteiro: aceitar só a primeira daria uma carta que compra e nunca
        // descarta. É a razão de o despachante não cortar por sentença.
        let par = "When ~ enters, draw a card. Then discard a card";
        assert!(parse_permanent_paragraph(&par.to_lowercase(), par).is_err());
    }

    #[test]
    fn restricao_de_ativacao_solta_nao_e_aceita_sozinha() {
        // Medido em 21/08/2026: "activate only once each turn" é uma das caudas
        // mais comuns depois do ponto final. Nenhuma regra pode reivindicá-la —
        // uma habilidade sem a restrição joga errado e passa em toda cobertura.
        let par = "Activate only once each turn";
        assert!(parse_permanent_paragraph(&par.to_lowercase(), par).is_err());
    }
}

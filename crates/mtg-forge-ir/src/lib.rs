//! Tradutor de scripts de carta do Forge para o IR do MTGPRO.
//!
//! **Ou a carta vira IR fiel, ou recusa com motivo.** Nada é aproximado: todo
//! parâmetro que uma regra não consome recusa ([`params`]), toda peça sem
//! regra recusa com o nome dela ([`recusa`]), e mesmo a tradução aceita só vira
//! carta jogável quando todas as peças que usou foram liberadas pelo portão
//! ([`liberacao`]).
//!
//! O crate é puro: recebe `&str`, devolve IR. Ler o disco, achar o script pelo
//! nome, conferir moldura e oráculo contra o Scryfall e decidir QUANDO o Forge é
//! consultado (só depois das duas passadas do compilador) é `mtg-import`.
//!
//! | Peça | Arquivo |
//! |---|---|
//! | formato `.txt` | [`script`] |
//! | moldura (custo, tipo, P/T) | [`moldura`] |
//! | oráculo | [`oraculo`] |
//! | `K:` | [`keyword`] |
//! | `Cost$` | [`cost`] |
//! | `T:` | [`trigger`] |
//! | `S:` | [`static_`] |
//! | `R:` | [`replacement`] |
//! | `API$` | [`efeito`] |
//! | `ValidTgts$`, `Defined$`, quantidade | [`expr`] |
//! | forma canônica do portão | [`normaliza`] |
//! | regras liberadas, quarentena fixa | [`liberacao`] |
//! | cartas bloqueadas, quarentena do Java, triagem | [`mapa`] |
//! | os quatro desfechos de uma peça | [`recusa`] |
#![forbid(unsafe_code)]

pub mod coletor;
pub mod cost;
pub mod efeito;
pub mod expr;
pub mod keyword;
pub mod liberacao;
pub mod mapa;
pub mod moldura;
pub mod normaliza;
pub mod oraculo;
pub mod params;
pub mod recusa;
pub mod replacement;
pub mod script;
pub mod static_;
pub mod trigger;

use std::collections::BTreeSet;

use mtg_core::card::{Ability, ActivatedAbility};
use mtg_core::ir::{Condition, Effect, TargetSpec, TimingRestriction};

pub use coletor::Coletor;
pub use moldura::MolduraForge;
pub use recusa::Recusa;
pub use script::{parse_script, FaceForge, ScriptForge};

/// Comportamento traduzido de UMA face: só os campos de comportamento do
/// `CardDef`, mais as peças usadas (é por elas que o portão mede e libera).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traducao {
    pub abilities: Vec<Ability>,
    pub spell_effect: Option<Effect>,
    pub spell_targets: Vec<TargetSpec>,
    pub pecas: BTreeSet<String>,
}

/// Traduz o comportamento de uma face. A moldura (custo, tipo, P/T) não entra
/// no resultado — ela é conferida por quem chama, via [`moldura::moldura`].
pub fn traduzir_face(face: &FaceForge) -> Result<Traducao, Recusa> {
    if let Some((o_que, linha)) = face.estranhas.first() {
        return Err(Recusa::new(format!("Script:{o_que}"), "linha de script sem tradução").na_linha(*linha));
    }
    if face.defesa.is_some() {
        return Err(Recusa::sem_regra("Type:Battle"));
    }
    let nome = face.nome.as_deref().ok_or_else(|| Recusa::new("Script:Name", "face sem Name"))?;
    let tipo = moldura::tipo(face.tipos.as_deref().unwrap_or_default())?;
    let e_magica = !tipo.types.is_empty() && tipo.types.iter().all(|t| t.is_spell_only());

    let mut col = Coletor::new(nome, &face.svars);
    // Lealdade é peça própria: o motor ainda não prova planeswalker (nenhum
    // dos 321 do catálogo joga pelo compilador nem pela Lua), então toda carta
    // com `Loyalty:` só entra quando o portão liberar a peça por número — e
    // auditoria não basta (`liberacao::QUARENTENA_FIXA`).
    if face.lealdade.is_some() {
        col.peca(liberacao::PECA_LEALDADE);
    }
    let mut out = Traducao::default();
    // Gatilhos ficam à parte até o fim da face: a metade secundária de "X ou
    // Y" só se junta à principal depois que as duas foram lidas.
    let mut gatilhos = Vec::new();
    for linha in &face.linhas {
        match linha.tipo {
            script::TipoLinha::K => {
                let kw = keyword::traduzir(&linha.valor, &mut col).map_err(|r| r.na_linha(linha.numero))?;
                out.abilities.push(Ability::Keyword(kw));
            }
            script::TipoLinha::A => habilidade(&linha.valor, linha.numero, e_magica, &mut col, &mut out)?,
            script::TipoLinha::T => {
                if e_magica {
                    return Err(Recusa::new("T:em mágica", "gatilho em instantâneo/feitiço").na_linha(linha.numero));
                }
                gatilhos.push(trigger::traduzir_linha(&linha.valor, linha.numero, &mut col)?);
            }
            script::TipoLinha::S => {
                if e_magica {
                    return Err(em_magica(cabeca("S", "Mode", &linha.valor)).na_linha(linha.numero));
                }
                out.abilities.extend(static_::traduzir(&linha.valor, linha.numero, &mut col)?);
            }
            script::TipoLinha::R => {
                out.abilities.push(replacement::traduzir(&linha.valor, linha.numero, e_magica, &mut col)?);
            }
        }
    }
    out.abilities.extend(trigger::juntar(gatilhos, &mut col)?.into_iter().map(Ability::Triggered));
    if e_magica && out.spell_effect.is_none() {
        return Err(Recusa::new("Script:SP$", "instantâneo/feitiço sem SP$"));
    }
    // SVar de habilidade que nada traduzido referenciou: alguém de fora do que
    // entendemos (uma chave, uma estática) a usa, e ignorá-la seria perder regra.
    for (nome_svar, svar) in &face.svars {
        if script::svar_e_habilidade(&svar.valor) && !col.svar_usada(nome_svar) {
            return Err(Recusa::new("Script:SVar órfã", format!("SVar de habilidade '{nome_svar}' sem referência traduzida"))
                .na_linha(svar.numero));
        }
    }
    out.pecas = col.into_pecas();
    Ok(out)
}

/// Peça de uma linha `S:`/`R:` em instantâneo/feitiço (custo reduzido da
/// própria mágica, efeito que vale da mão): `S:<Mode>`/`R:<Event>`, sem regra.
fn cabeca(prefixo: &str, chave: &str, valor: &str) -> Recusa {
    let modo = script::pares(valor)
        .ok()
        .and_then(|ps| ps.into_iter().find(|(k, _)| *k == chave).map(|(_, v)| v.to_string()))
        .unwrap_or_else(|| "?".to_string());
    Recusa::sem_regra(format!("{prefixo}:{modo}"))
}

/// Estática que vale enquanto a mágica está na mão ou na pilha: o IR só tem
/// as que valem com a carta no campo.
fn em_magica(r: Recusa) -> Recusa {
    Recusa::new(format!("{}[em mágica]", r.peca), "estática em instantâneo/feitiço sem regra ainda")
}

/// `A:` — `SP$` é o efeito da mágica, `AB$` é habilidade ativada.
fn habilidade<'s>(
    valor: &'s str,
    linha: usize,
    e_magica: bool,
    col: &mut Coletor<'s>,
    out: &mut Traducao,
) -> Result<(), Recusa> {
    let ps = script::pares(valor).map_err(|p| Recusa::new("Script:A", format!("corpo malformado '{p}'")).na_linha(linha))?;
    let Some(((tipo, api), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:A", "habilidade vazia").na_linha(linha));
    };
    let mut p = params::Params::new(format!("API:{api}"), resto.to_vec(), linha)?;
    match tipo {
        "SP" => {
            if !e_magica {
                return Err(Recusa::new(
                    format!("API:{api}[SP$ em permanente]"),
                    "mágica de permanente com efeito próprio (Aura, custo alternativo): sem regra ainda",
                )
                .na_linha(linha));
            }
            if out.spell_effect.is_some() {
                return Err(Recusa::new("Script:SP$", "mais de uma SP$ na face").na_linha(linha));
            }
            let efeito = efeito::traduzir_efeito(api, p, col, 0)?;
            out.spell_effect = Some(efeito);
            out.spell_targets = col.fechar_habilidade();
        }
        "AB" => {
            if e_magica {
                return Err(Recusa::new(format!("API:{api}[AB$ em mágica]"), "habilidade ativada em instantâneo/feitiço")
                    .na_linha(linha));
            }
            let custo_bruto = p.exigir("Cost")?;
            let cost = cost::traduzir(custo_bruto, col).map_err(|r| r.na_linha(linha))?;
            let timing = match p.tomar("SorcerySpeed") {
                None => TimingRestriction::Instant,
                Some("True") => TimingRestriction::Sorcery,
                Some(v) => return Err(p.recusa("SorcerySpeed", format!("valor '{v}'"))),
            };
            let descricao = col.texto(p.tomar("SpellDescription"));
            let effect = efeito::traduzir_efeito(api, p, col, 0)?;
            out.abilities.push(Ability::Activated(ActivatedAbility {
                cost,
                targets: col.fechar_habilidade(),
                effect,
                timing,
                restriction: Condition::Always,
                uses_per_turn: None,
                loyalty_change: None,
                text: format!("{}: {descricao}", cost::texto(custo_bruto)),
            }));
        }
        outro => return Err(Recusa::new(format!("Script:{outro}$"), "linha A: que não é SP$ nem AB$").na_linha(linha)),
    }
    Ok(())
}

/// Atalho para teste e diagnóstico: script inteiro de uma face só.
pub fn traduzir_script(texto: &str) -> Result<(MolduraForge, Traducao), Recusa> {
    let s = parse_script(texto);
    let [face] = s.faces.as_slice() else {
        return Err(Recusa::new("Layout:multiface", "script de mais de uma face (fica para a peça F6)"));
    };
    let moldura = moldura::moldura(face)?;
    let traducao = traduzir_face(face)?;
    Ok((moldura, traducao))
}

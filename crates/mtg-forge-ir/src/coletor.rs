//! Estado que a tradução de UMA face carrega de regra em regra.
//!
//! Dois escopos convivem aqui e não podem se misturar:
//!
//! - **da face**: peças usadas (é por elas que o portão mede e libera) e SVars
//!   já referenciadas (SVar de habilidade que ninguém referenciou recusa);
//! - **da habilidade**: a lista de alvos. Cada `ValidTgts$` em qualquer elo da
//!   cadeia empilha um `TargetSpec` na ordem em que aparece, e `Defined$
//!   Targeted` aponta para o alvo mais recente — o do elo pai, que é como o
//!   Forge resolve. [`Coletor::fechar_habilidade`] entrega a lista e zera.
use std::collections::{BTreeMap, BTreeSet};

use mtg_core::ir::{target_slot_count, ObjRef, PlayerRef, TargetKind, TargetSpec};

use crate::ficha::FonteFichas;
use crate::recusa::Recusa;
use crate::script::Svar;

/// Que tipo de coisa o último alvo escolhe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alcance {
    Jogador,
    Objeto,
    ObjetoOuJogador,
}

/// O que um `Defined$ Triggered...` nomeia dentro do corpo de um gatilho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefGatilho {
    Jogador(PlayerRef),
    Objeto(ObjRef),
}

/// `Debug` escrito à mão (F4): `FonteFichas` é `dyn` sem `Debug`.
pub struct Coletor<'s> {
    /// Nome da face, para trocar `CARDNAME` no texto exibido.
    pub nome: &'s str,
    svars: &'s BTreeMap<String, Svar>,
    pecas: BTreeSet<String>,
    svars_usadas: BTreeSet<String>,
    alvos: Vec<TargetSpec>,
    ultimo_alvo: Option<(u8, Alcance)>,
    /// De onde vêm os tokenscripts (`crate::ficha`), e quantas fichas dentro
    /// de fichas esta face já está: a ficha que cria ficha não pode recursar
    /// sem fim.
    fichas: Option<&'s dyn FonteFichas>,
    profundidade_ficha: u8,
    /// `Defined$ Triggered...` que o gatilho sendo traduzido sabe resolver.
    /// Vazio fora de corpo de gatilho: ali não há evento de onde ler.
    refs_gatilho: Vec<(&'static str, RefGatilho)>,
}

impl std::fmt::Debug for Coletor<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Coletor")
            .field("nome", &self.nome)
            .field("pecas", &self.pecas)
            .field("alvos", &self.alvos)
            .field("ultimo_alvo", &self.ultimo_alvo)
            .field("fichas", &self.fichas.is_some())
            .field("profundidade_ficha", &self.profundidade_ficha)
            .field("refs_gatilho", &self.refs_gatilho)
            .finish_non_exhaustive()
    }
}

impl<'s> Coletor<'s> {
    pub fn new(nome: &'s str, svars: &'s BTreeMap<String, Svar>) -> Coletor<'s> {
        Coletor {
            nome,
            svars,
            pecas: BTreeSet::new(),
            svars_usadas: BTreeSet::new(),
            alvos: Vec::new(),
            ultimo_alvo: None,
            fichas: None,
            profundidade_ficha: 0,
            refs_gatilho: Vec::new(),
        }
    }

    /// Liga a fonte de tokenscripts. `profundidade` é quantas fichas acima
    /// desta face estão sendo traduzidas (0 para a carta).
    pub fn com_fichas(mut self, fichas: Option<&'s dyn FonteFichas>, profundidade: u8) -> Coletor<'s> {
        self.fichas = fichas;
        self.profundidade_ficha = profundidade;
        self
    }

    pub fn fichas(&self) -> Option<&'s dyn FonteFichas> {
        self.fichas
    }

    pub fn profundidade_ficha(&self) -> u8 {
        self.profundidade_ficha
    }

    /// Entra no corpo de um gatilho: estes `Defined$ Triggered...` passam a
    /// ter referente. [`Coletor::sair_do_gatilho`] os apaga.
    pub fn entrar_no_gatilho(&mut self, refs: Vec<(&'static str, RefGatilho)>) {
        self.refs_gatilho = refs;
    }

    pub fn sair_do_gatilho(&mut self) {
        self.refs_gatilho.clear();
    }

    /// Referente de um `Defined$ Triggered...`, marcando a peça `Def:<nome>`.
    /// Fora de gatilho, ou num gatilho cujo evento não tem esse referente,
    /// recusa com a mesma peça.
    pub fn ref_do_gatilho(&mut self, nome: &str) -> Result<RefGatilho, Recusa> {
        let r = self
            .refs_gatilho
            .iter()
            .find(|(n, _)| *n == nome)
            .map(|(_, r)| r.clone())
            .ok_or_else(|| Recusa::sem_regra(format!("Def:{nome}")))?;
        self.peca(format!("Def:{nome}"));
        Ok(r)
    }

    /// Só classifica (sem marcar peça): o `Defined$` é de jogador ou objeto?
    pub fn lado_do_gatilho(&self, nome: &str) -> Option<&RefGatilho> {
        self.refs_gatilho.iter().find(|(n, _)| *n == nome).map(|(_, r)| r)
    }

    pub fn peca(&mut self, peca: impl Into<String>) {
        self.pecas.insert(peca.into());
    }

    pub fn pecas(&self) -> &BTreeSet<String> {
        &self.pecas
    }

    pub fn into_pecas(self) -> BTreeSet<String> {
        self.pecas
    }

    /// SVar pelo nome, marcando-a como referenciada.
    pub fn svar(&mut self, nome: &str) -> Option<&'s Svar> {
        let s = self.svars.get(nome)?;
        self.svars_usadas.insert(nome.to_string());
        Some(s)
    }

    pub fn svar_usada(&self, nome: &str) -> bool {
        self.svars_usadas.contains(nome)
    }

    /// Empilha um alvo e devolve a posição dele em `ctx.targets`.
    pub fn novo_alvo(&mut self, kind: TargetKind, descricao: String) -> Result<u8, Recusa> {
        let alcance = match &kind {
            TargetKind::Player(_) => Alcance::Jogador,
            TargetKind::Object(_) => Alcance::Objeto,
            TargetKind::ObjectOrPlayer(_, _) => Alcance::ObjetoOuJogador,
            TargetKind::SpellOnStack(_) => {
                return Err(Recusa::new("Base:Spell", "alvo na pilha: sem regra no tradutor ainda"));
            }
        };
        let posicao = u8::try_from(target_slot_count(&self.alvos))
            .map_err(|_| Recusa::new("Alvos:quantidade", "mais de 255 posições de alvo"))?;
        self.alvos.push(TargetSpec::single(kind, descricao));
        self.ultimo_alvo = Some((posicao, alcance));
        Ok(posicao)
    }

    /// Alvo CONTADO (`TargetMin$`/`TargetMax$`): um `TargetSpec::count` que
    /// ocupa `max` posições, devolvidas em ordem — a forma de
    /// `compile/targets.rs::objects_count` ("up to two target creatures":
    /// `Sequence[X(Target 0), X(Target 1)]`, um elo por posição).
    ///
    /// Objeto no campo/numa zona (F4, F2) ou mágica na pilha (F2, anular;
    /// mágica é objeto, CR 109.1: `TargetedController` de um elo seguinte é
    /// quem a lançou). Jogador contado recusa: sem regra no tradutor ainda.
    ///
    /// Com uma posição só (`max == 1`, inclusive o padrão 1..1 da F2) o último
    /// alvo é ela, e `Defined$ Targeted` num elo seguinte aponta para ela. Com
    /// mais de uma, `Defined$ Targeted` falaria de TODOS os alvos, o que um
    /// `ObjRef` só não diz: o último alvo fica vazio e a referência recusa.
    ///
    /// Merge F2+F4: as duas famílias tinham um `novo_alvo_contado` cada, com a
    /// mesma faixa de posições; esta versão é a união (pilha da F2, posições
    /// em `Vec` da F4, último alvo da F2 quando há uma posição só).
    pub fn novo_alvo_contado(&mut self, kind: TargetKind, descricao: String, min: u8, max: u8) -> Result<Vec<u8>, Recusa> {
        let alcance = match &kind {
            TargetKind::Object(_) | TargetKind::SpellOnStack(_) => Alcance::Objeto,
            TargetKind::Player(_) | TargetKind::ObjectOrPlayer(_, _) => {
                return Err(Recusa::new("Alvos:contado", "alvo contado que não é objeto: sem regra no tradutor ainda"));
            }
        };
        if max == 0 || min > max {
            return Err(Recusa::new("Alvos:contado", format!("faixa de alvos {min}..{max}")));
        }
        let base = target_slot_count(&self.alvos);
        let spec = TargetSpec::count(min, max, kind, descricao);
        // Cada posição tem de caber em `Target(u8)`: a última é `base + max - 1`.
        let posicoes = (0..spec.slots())
            .map(|k| u8::try_from(base + k).map_err(|_| Recusa::new("Alvos:quantidade", "mais de 255 posições de alvo")))
            .collect::<Result<Vec<u8>, Recusa>>()?;
        self.alvos.push(spec);
        self.ultimo_alvo = match posicoes.as_slice() {
            [unica] => Some((*unica, alcance)),
            _ => None,
        };
        Ok(posicoes)
    }

    pub fn ultimo_alvo(&self) -> Option<(u8, Alcance)> {
        self.ultimo_alvo
    }

    /// Entrega os alvos da habilidade que acabou e prepara a próxima.
    pub fn fechar_habilidade(&mut self) -> Vec<TargetSpec> {
        self.ultimo_alvo = None;
        std::mem::take(&mut self.alvos)
    }

    /// Texto exibido: descrição do Forge com o nome no lugar de `CARDNAME`.
    pub fn texto(&self, descricao: Option<&str>) -> String {
        descricao.unwrap_or_default().replace("CARDNAME", self.nome).replace("NICKNAME", self.nome)
    }

    /// Alvo contado (`TargetMin$`/`TargetMax$`): um spec de `min..=max`
    /// posições, e a posição de cada uma em `ctx.targets`, em ordem.
    ///
    /// Imita `compile/targets.rs::objects_count`: o spec ocupa `max`
    /// posições, as vazias ficam no fim, e `Defined$ Targeted` depois dele
    /// retoma a PRIMEIRA posição — como "it" retoma o primeiro alvo de uma
    /// frase "up to two" no compilador (`Targets::last_object`).
    pub fn novos_alvos(&mut self, kind: TargetKind, descricao: String, min: u8, max: u8) -> Result<Vec<u8>, Recusa> {
        if max == 0 || min > max {
            return Err(Recusa::new("Alvos:quantidade", format!("faixa de alvos {min}..={max} inválida")));
        }
        if (min, max) == (1, 1) {
            return self.novo_alvo(kind, descricao).map(|i| vec![i]);
        }
        let alcance = match &kind {
            TargetKind::Player(_) => Alcance::Jogador,
            TargetKind::Object(_) => Alcance::Objeto,
            TargetKind::ObjectOrPlayer(_, _) => Alcance::ObjetoOuJogador,
            TargetKind::SpellOnStack(_) => {
                return Err(Recusa::new("Base:Spell", "alvo na pilha: sem regra no tradutor ainda"));
            }
        };
        let base = target_slot_count(&self.alvos);
        let posicoes = (0..usize::from(max))
            .map(|k| u8::try_from(base + k).map_err(|_| Recusa::new("Alvos:quantidade", "mais de 255 posições de alvo")))
            .collect::<Result<Vec<u8>, Recusa>>()?;
        let primeira = *posicoes.first().ok_or_else(|| Recusa::new("Alvos:quantidade", "faixa de alvos vazia"))?;
        self.alvos.push(TargetSpec::count(min, max, kind, descricao));
        self.ultimo_alvo = Some((primeira, alcance));
        Ok(posicoes)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::PlayerRef;

    #[test]
    fn alvos_sao_por_habilidade_e_em_ordem() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        assert_eq!(c.novo_alvo(TargetKind::Player(PlayerRef::Each), "a".into()).unwrap(), 0);
        assert_eq!(c.novo_alvo(TargetKind::Player(PlayerRef::Opponents), "b".into()).unwrap(), 1);
        assert_eq!(c.ultimo_alvo(), Some((1, Alcance::Jogador)));
        assert_eq!(c.fechar_habilidade().len(), 2);
        assert_eq!(c.ultimo_alvo(), None, "a habilidade seguinte não herda alvo");
        assert_eq!(c.novo_alvo(TargetKind::Player(PlayerRef::Each), "c".into()).unwrap(), 0);
    }

    /// A versão unida F2+F4 de `novo_alvo_contado`: pilha aceita (F2),
    /// jogador recusa (F4), todas as posições em ordem (F4) e último alvo só
    /// com uma posição (F2).
    #[test]
    fn alvo_contado_une_f2_e_f4() {
        use mtg_core::ir::{Filter, Selector};
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        let magica = TargetKind::SpellOnStack(Filter::Any);
        assert_eq!(c.novo_alvo_contado(magica, "m".into(), 1, 1).unwrap(), vec![0]);
        assert_eq!(c.ultimo_alvo(), Some((0, Alcance::Objeto)), "uma posição: Defined$ Targeted aponta para ela");
        let criaturas = TargetKind::Object(Selector::creatures());
        assert_eq!(c.novo_alvo_contado(criaturas.clone(), "c".into(), 0, 2).unwrap(), vec![1, 2]);
        assert_eq!(c.ultimo_alvo(), None, "várias posições: nenhum ObjRef sozinho diz todas");
        // "up to one" também é uma posição só.
        assert_eq!(c.novo_alvo_contado(criaturas.clone(), "u".into(), 0, 1).unwrap(), vec![3]);
        assert_eq!(c.ultimo_alvo(), Some((3, Alcance::Objeto)));
        let r = c.novo_alvo_contado(TargetKind::Player(PlayerRef::Each), "j".into(), 1, 2).unwrap_err();
        assert_eq!(r.peca, "Alvos:contado");
        assert_eq!(c.novo_alvo_contado(criaturas.clone(), "z".into(), 0, 0).unwrap_err().peca, "Alvos:contado");
        assert_eq!(c.novo_alvo_contado(criaturas, "i".into(), 3, 2).unwrap_err().peca, "Alvos:contado");
        assert_eq!(c.fechar_habilidade().len(), 3, "recusa não empilha spec");
    }
}

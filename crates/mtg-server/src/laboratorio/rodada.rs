//! Estado e agenda de uma rodada do Laboratório, sem I/O.
//!
//! Uma rodada é uma lista de partidas, cada uma numa mesa (os 3 oponentes, a
//! posição do baralho do jogador e uma semente). A agenda decide:
//!
//! - quem roda a seguir ([`Rodada::proxima`]): a primeira partida esperando,
//!   enquanto houver menos de `paralelas` rodando;
//! - o que fazer com o fim de cada uma ([`Rodada::concluir`]): válida vira
//!   `pronta`; falha vira `falhou` com o motivo e enfileira, no fim da lista,
//!   uma substituta na MESMA mesa com OUTRA semente, até
//!   [`MAX_SUBSTITUTAS`] por rodada — é o que fecha `total` partidas válidas
//!   quando uma ou outra trava;
//! - quando a rodada fecha: `pronta` com `total` válidas, `erro` sem elas.
//!
//! Nada aqui sobe JVM nem toca relógio: a duração chega pronta de quem rodou.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;

use crate::protocol::ResumoPartida;

/// Teto de substitutas por rodada. Cinco cobre a partida que trava de vez em
/// quando; um motor que falha sempre (Java ausente, baralho que o Forge
/// recusa) não vira uma fila sem fim.
pub const MAX_SUBSTITUTAS: usize = 5;

/// Quantas rodadas o servidor guarda na memória, a que roda incluída.
pub const RODADAS_GUARDADAS: usize = 5;

/// Multiplicador ímpar (a razão áurea em 32 bits) para derivar a semente da
/// substituta. Ímpar é inversível módulo 2^32: `n` diferentes dão produtos
/// diferentes, e nenhum `n` de 1 a [`MAX_SUBSTITUTAS`] dá zero.
const PASSO_DA_SEMENTE: u32 = 0x9E37_79B9;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EstadoRodada {
    Rodando,
    Pronta,
    Cancelada,
    Erro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EstadoPartida {
    Esperando,
    Rodando,
    Pronta,
    Falhou,
}

/// Como uma partida terminou, do ponto de vista do Laboratório.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Desfecho {
    /// Terminou normalmente e com resumo: entra na estatística.
    Valida { turnos: u32, resumo: ResumoPartida },
    /// Não serve para a estatística: erro, prazo, sem resumo, cancelada.
    Falhou { motivo: String, turno: Option<u32> },
}

impl Desfecho {
    pub fn falhou(motivo: impl Into<String>, turno: Option<u32>) -> Desfecho {
        Desfecho::Falhou { motivo: motivo.into(), turno }
    }
}

/// O `done` da ponte julgado pelo Laboratório.
///
/// - `status` diferente de `ok` (`prazo`, `interrompido`, `erro: ...`) é
///   falha: o empate por prazo não diz nada sobre os baralhos;
/// - sem `summary` é falha: sem ele não há estatística;
/// - empate com `status` `ok` (todos perderam juntos) é partida válida — o
///   resumo traz `winnerSeat: null` e a tela conta como empate.
///
/// `status` ausente (ponte antiga) não reprova sozinho; a ponte antiga
/// também não manda resumo, e é isso que reprova.
pub fn avaliar_fim(turnos: u32, status: Option<&str>, resumo: Option<ResumoPartida>) -> Desfecho {
    match (status, resumo) {
        (Some("prazo"), _) => Desfecho::falhou("prazo da partida estourado (empate por prazo)", Some(turnos)),
        (Some(s), _) if s != "ok" => Desfecho::falhou(format!("a ponte terminou a partida com status '{s}'"), Some(turnos)),
        (_, None) => Desfecho::falhou("a ponte não mandou o resumo (summary) no done", Some(turnos)),
        (_, Some(resumo)) => Desfecho::Valida { turnos, resumo },
    }
}

/// A semente da `n`-ésima substituta (`n` a partir de 1). Sempre diferente
/// da original e das outras substitutas da mesma mesa (ver
/// [`PASSO_DA_SEMENTE`]); determinística, para a rodada ser reproduzível.
pub fn outra_semente(semente: u32, n: u32) -> u32 {
    semente ^ PASSO_DA_SEMENTE.wrapping_mul(n)
}

/// Uma mesa pedida: o que a agenda precisa saber dela. O baralho de cada
/// assento fica com quem roda (`motor`), indexado pela posição na lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MesaDoLab {
    /// Nomes dos três oponentes, na ordem da mesa.
    pub oponentes: Vec<String>,
    /// Assento do baralho do jogador, de 0 a 3.
    pub posicao: u8,
    pub semente: u32,
}

/// Uma partida da rodada, no formato do `GET /api/lab/rodadas/<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Partida {
    pub indice: usize,
    pub estado: EstadoPartida,
    pub oponentes: Vec<String>,
    pub posicao: u8,
    /// Turno ao vivo enquanto roda; o último turno depois.
    pub turno: Option<u32>,
    pub duracao_ms: Option<u64>,
    pub erro: Option<String>,
    /// O índice da partida que esta substitui.
    pub substituta_de: Option<usize>,
    pub resumo: Option<ResumoPartida>,
    /// Índice da mesa (baralhos) na lista do pedido.
    #[serde(skip)]
    pub mesa: usize,
    #[serde(skip)]
    pub semente: u32,
}

/// A vez de uma partida: o que quem roda precisa para subir a mesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vez {
    pub indice: usize,
    pub mesa: usize,
    pub semente: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rodada {
    pub id: String,
    pub estado: EstadoRodada,
    /// Quantas partidas válidas a rodada quer: o número de mesas pedidas.
    pub total: usize,
    pub partidas: Vec<Partida>,
    /// O motivo quando a rodada fecha em `erro`; `null` nos outros estados.
    /// A tela mostra este texto em vez de um erro genérico.
    pub erro: Option<String>,
    #[serde(skip)]
    paralelas: usize,
    #[serde(skip)]
    substitutas: usize,
    /// Aceso pelo `DELETE`: quem roda partida desta rodada lê e mata a JVM.
    #[serde(skip)]
    cancelamento: Arc<AtomicBool>,
}

impl Rodada {
    /// Uma rodada com uma partida esperando por mesa. `paralelas` abaixo de 1
    /// vira 1: com zero nada rodaria e a rodada nunca fecharia.
    pub fn nova(id: String, mesas: &[MesaDoLab], paralelas: usize) -> Rodada {
        let partidas = mesas
            .iter()
            .enumerate()
            .map(|(indice, m)| Partida {
                indice,
                estado: EstadoPartida::Esperando,
                oponentes: m.oponentes.clone(),
                posicao: m.posicao,
                turno: None,
                duracao_ms: None,
                erro: None,
                substituta_de: None,
                resumo: None,
                mesa: indice,
                semente: m.semente,
            })
            .collect();
        let mut rodada = Rodada {
            id,
            estado: EstadoRodada::Rodando,
            total: mesas.len(),
            partidas,
            erro: None,
            paralelas: paralelas.max(1),
            substitutas: 0,
            cancelamento: Arc::new(AtomicBool::new(false)),
        };
        // Rodada sem mesa nenhuma fecha na hora (a rota recusa antes; isto é
        // só para o tipo não ter um estado que nunca termina).
        rodada.fechar_se_acabou();
        rodada
    }

    /// O sinal de cancelamento, para quem roda as partidas.
    pub fn cancelamento(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelamento)
    }

    pub fn rodando(&self) -> usize {
        self.partidas.iter().filter(|p| p.estado == EstadoPartida::Rodando).count()
    }

    pub fn prontas(&self) -> usize {
        self.partidas.iter().filter(|p| p.estado == EstadoPartida::Pronta).count()
    }

    /// A próxima partida a rodar, já marcada `rodando`, ou `None` se a
    /// rodada não roda mais, se o teto de paralelas está cheio ou se não há
    /// partida esperando.
    pub fn proxima(&mut self) -> Option<Vez> {
        if self.estado != EstadoRodada::Rodando || self.rodando() >= self.paralelas {
            return None;
        }
        let partida = self.partidas.iter_mut().find(|p| p.estado == EstadoPartida::Esperando)?;
        partida.estado = EstadoPartida::Rodando;
        Some(Vez { indice: partida.indice, mesa: partida.mesa, semente: partida.semente })
    }

    /// O turno ao vivo de uma partida que roda. Partida que já terminou (ou
    /// foi cancelada) não muda mais.
    pub fn marcar_turno(&mut self, indice: usize, turno: u32) {
        if let Some(p) = self.partidas.get_mut(indice) {
            if p.estado == EstadoPartida::Rodando {
                p.turno = Some(turno);
            }
        }
    }

    /// O fim de uma partida que rodava. Fim de partida que não está rodando
    /// (cancelada pelo `DELETE` antes de a JVM morrer) é ignorado: o
    /// cancelamento já a marcou.
    pub fn concluir(&mut self, indice: usize, desfecho: Desfecho, duracao_ms: u64) {
        let Some(p) = self.partidas.get_mut(indice) else {
            return;
        };
        if p.estado != EstadoPartida::Rodando {
            return;
        }
        p.duracao_ms = Some(duracao_ms);
        let substituta = match desfecho {
            Desfecho::Valida { turnos, resumo } => {
                p.estado = EstadoPartida::Pronta;
                p.turno = Some(turnos);
                p.resumo = Some(resumo);
                None
            }
            Desfecho::Falhou { motivo, turno } => {
                p.estado = EstadoPartida::Falhou;
                p.erro = Some(motivo);
                p.turno = turno.or(p.turno);
                Some((p.indice, p.mesa, p.semente, p.oponentes.clone(), p.posicao))
            }
        };
        if let Some((de, mesa, semente, oponentes, posicao)) = substituta {
            self.enfileirar_substituta(de, mesa, semente, oponentes, posicao);
        }
        self.fechar_se_acabou();
    }

    fn enfileirar_substituta(&mut self, de: usize, mesa: usize, semente: u32, oponentes: Vec<String>, posicao: u8) {
        if self.estado != EstadoRodada::Rodando || self.substitutas >= MAX_SUBSTITUTAS {
            return;
        }
        self.substitutas += 1;
        // `substitutas` vai de 1 a MAX_SUBSTITUTAS (5): cabe em u32 sempre.
        let n = u32::try_from(self.substitutas).unwrap_or(u32::MAX);
        let indice = self.partidas.len();
        self.partidas.push(Partida {
            indice,
            estado: EstadoPartida::Esperando,
            oponentes,
            posicao,
            turno: None,
            duracao_ms: None,
            erro: None,
            substituta_de: Some(de),
            resumo: None,
            mesa,
            semente: outra_semente(semente, n),
        });
    }

    /// Fecha a rodada quando nada mais espera nem roda: `pronta` se juntou
    /// `total` válidas, `erro` se as substitutas acabaram antes disso.
    pub fn fechar_se_acabou(&mut self) {
        if self.estado != EstadoRodada::Rodando {
            return;
        }
        let pendente = self
            .partidas
            .iter()
            .any(|p| matches!(p.estado, EstadoPartida::Esperando | EstadoPartida::Rodando));
        if pendente {
            return;
        }
        let prontas = self.prontas();
        if prontas >= self.total {
            self.estado = EstadoRodada::Pronta;
            return;
        }
        // Nada pendente e faltando válidas: toda falha enfileira substituta
        // enquanto há saldo, então só se chega aqui com as substitutas gastas.
        self.estado = EstadoRodada::Erro;
        self.erro = Some(format!(
            "As {} substitutas acabaram com {prontas} de {} partidas válidas.",
            self.substitutas, self.total
        ));
    }

    /// Cancela: a rodada para de disparar, as partidas que rodam viram
    /// `falhou` e o sinal acende para quem as roda matar a JVM. As que
    /// esperavam ficam `esperando` (nunca rodaram). Rodada que já fechou não
    /// muda; devolve se cancelou agora.
    pub fn cancelar(&mut self) -> bool {
        if self.estado != EstadoRodada::Rodando {
            return false;
        }
        self.estado = EstadoRodada::Cancelada;
        self.cancelamento.store(true, Ordering::Relaxed);
        for p in self.partidas.iter_mut().filter(|p| p.estado == EstadoPartida::Rodando) {
            p.estado = EstadoPartida::Falhou;
            p.erro = Some("rodada cancelada".to_string());
        }
        true
    }
}

/// As últimas rodadas, a mais nova no fim.
#[derive(Debug, Default)]
pub struct Registro {
    rodadas: VecDeque<Rodada>,
    contador: u64,
}

impl Registro {
    pub fn alguma_rodando(&self) -> bool {
        self.rodadas.iter().any(|r| r.estado == EstadoRodada::Rodando)
    }

    /// Um id novo, único no processo. `carimbo` (ms desde a época, de quem
    /// chama) só o torna diferente entre reinícios do servidor.
    pub fn novo_id(&mut self, carimbo: u64) -> String {
        self.contador = self.contador.wrapping_add(1);
        format!("lab-{carimbo:x}-{}", self.contador)
    }

    /// Guarda a rodada, descartando as mais velhas que não rodam até sobrar
    /// lugar para [`RODADAS_GUARDADAS`].
    pub fn inserir(&mut self, rodada: Rodada) {
        while self.rodadas.len() >= RODADAS_GUARDADAS {
            match self.rodadas.iter().position(|r| r.estado != EstadoRodada::Rodando) {
                Some(velha) => {
                    self.rodadas.remove(velha);
                }
                None => break,
            }
        }
        self.rodadas.push_back(rodada);
    }

    pub fn rodada(&self, id: &str) -> Option<&Rodada> {
        self.rodadas.iter().find(|r| r.id == id)
    }

    pub fn rodada_mut(&mut self, id: &str) -> Option<&mut Rodada> {
        self.rodadas.iter_mut().find(|r| r.id == id)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn resumo() -> ResumoPartida {
        ResumoPartida { winner_seat: Some(0), turns: 9, rounds: 3, seats: Vec::new() }
    }

    fn mesas(sementes: &[u32]) -> Vec<MesaDoLab> {
        sementes
            .iter()
            .map(|s| MesaDoLab { oponentes: vec!["A".into(), "B".into(), "C".into()], posicao: 1, semente: *s })
            .collect()
    }

    #[test]
    fn proxima_respeita_paralelas_e_a_ordem() {
        let mut r = Rodada::nova("r".into(), &mesas(&[10, 11, 12]), 2);
        assert_eq!(r.proxima(), Some(Vez { indice: 0, mesa: 0, semente: 10 }));
        assert_eq!(r.proxima(), Some(Vez { indice: 1, mesa: 1, semente: 11 }));
        assert_eq!(r.proxima(), None, "teto de 2 paralelas");
        r.marcar_turno(0, 4);
        assert_eq!(r.partidas[0].turno, Some(4));
        r.concluir(0, Desfecho::Valida { turnos: 9, resumo: resumo() }, 1_000);
        assert_eq!(r.partidas[0].estado, EstadoPartida::Pronta);
        assert_eq!(r.partidas[0].turno, Some(9));
        assert_eq!(r.proxima(), Some(Vez { indice: 2, mesa: 2, semente: 12 }));
        r.concluir(1, Desfecho::Valida { turnos: 7, resumo: resumo() }, 1_000);
        assert_eq!(r.estado, EstadoRodada::Rodando);
        r.concluir(2, Desfecho::Valida { turnos: 8, resumo: resumo() }, 1_000);
        assert_eq!(r.estado, EstadoRodada::Pronta);
        assert_eq!(r.proxima(), None);
    }

    #[test]
    fn falha_enfileira_substituta_na_mesma_mesa_com_outra_semente() {
        let mut r = Rodada::nova("r".into(), &mesas(&[10, 11]), 2);
        r.proxima();
        r.proxima();
        r.marcar_turno(1, 30);
        r.concluir(1, Desfecho::falhou("travou", None), 900_000);
        let falha = &r.partidas[1];
        assert_eq!(falha.estado, EstadoPartida::Falhou);
        assert_eq!(falha.erro.as_deref(), Some("travou"));
        assert_eq!(falha.turno, Some(30), "o turno ao vivo fica quando a falha não diz outro");
        assert_eq!(r.partidas.len(), 3);
        let sub = &r.partidas[2];
        assert_eq!((sub.indice, sub.mesa, sub.substituta_de), (2, 1, Some(1)));
        assert_eq!(sub.semente, outra_semente(11, 1));
        assert_ne!(sub.semente, 11);
        assert_eq!(sub.estado, EstadoPartida::Esperando);
        assert_eq!(r.proxima().map(|v| v.indice), Some(2));
        r.concluir(0, Desfecho::Valida { turnos: 9, resumo: resumo() }, 1);
        r.concluir(2, Desfecho::Valida { turnos: 9, resumo: resumo() }, 1);
        assert_eq!(r.estado, EstadoRodada::Pronta, "2 válidas de 2 pedidas");
    }

    #[test]
    fn substitutas_param_em_cinco_e_a_rodada_fecha_em_erro() {
        let mut r = Rodada::nova("r".into(), &mesas(&[1]), 1);
        let mut rodadas = 0;
        while let Some(vez) = r.proxima() {
            rodadas += 1;
            r.concluir(vez.indice, Desfecho::falhou("sempre falha", None), 5);
        }
        assert_eq!(rodadas, 1 + MAX_SUBSTITUTAS);
        assert_eq!(r.partidas.len(), 1 + MAX_SUBSTITUTAS);
        assert_eq!(r.estado, EstadoRodada::Erro);
        assert_eq!(r.erro.as_deref(), Some("As 5 substitutas acabaram com 0 de 1 partidas válidas."));
        // A cadeia: cada substituta aponta para a falha que a gerou.
        let cadeia: Vec<Option<usize>> = r.partidas.iter().map(|p| p.substituta_de).collect();
        assert_eq!(cadeia, vec![None, Some(0), Some(1), Some(2), Some(3), Some(4)]);
    }

    #[test]
    fn rodada_em_erro_manda_o_motivo_no_json() {
        // Mesa 0 vale; a mesa 1 falha sempre, até as substitutas acabarem.
        let mut r = Rodada::nova("r".into(), &mesas(&[1, 2]), 1);
        let vez = r.proxima().unwrap();
        r.concluir(vez.indice, Desfecho::Valida { turnos: 9, resumo: resumo() }, 1);
        while let Some(vez) = r.proxima() {
            r.concluir(vez.indice, Desfecho::falhou("sempre falha", None), 1);
        }
        assert_eq!(r.estado, EstadoRodada::Erro);
        let json = serde_json::to_value(&r).unwrap();
        let motivo = json["erro"].as_str().unwrap_or_else(|| panic!("rodada em erro sem motivo: {json}"));
        assert!(motivo.contains("1 de 2"), "quantas válidas de quantas pedidas: {motivo}");
        assert!(motivo.contains(&MAX_SUBSTITUTAS.to_string()), "quantas substitutas tentou: {motivo}");
    }

    #[test]
    fn rodada_cancelada_ou_pronta_nao_tem_motivo_de_erro() {
        let mut r = Rodada::nova("r".into(), &mesas(&[1, 2]), 1);
        r.proxima();
        r.cancelar();
        assert_eq!(serde_json::to_value(&r).unwrap()["erro"], serde_json::Value::Null);
        let vazia = Rodada::nova("v".into(), &[], 1);
        assert_eq!(serde_json::to_value(&vazia).unwrap()["erro"], serde_json::Value::Null);
    }

    #[test]
    fn cancelar_marca_as_que_rodam_e_ignora_o_fim_atrasado() {
        let mut r = Rodada::nova("r".into(), &mesas(&[1, 2, 3]), 2);
        r.proxima();
        r.proxima();
        let sinal = r.cancelamento();
        assert!(r.cancelar());
        assert!(sinal.load(Ordering::Relaxed), "quem roda vê o sinal");
        assert_eq!(r.estado, EstadoRodada::Cancelada);
        assert_eq!(r.partidas[0].estado, EstadoPartida::Falhou);
        assert_eq!(r.partidas[2].estado, EstadoPartida::Esperando);
        assert_eq!(r.proxima(), None);
        // A JVM morreu depois: o fim não ressuscita a partida nem a rodada.
        r.concluir(0, Desfecho::Valida { turnos: 3, resumo: resumo() }, 1);
        r.concluir(1, Desfecho::falhou("canal fechado", None), 1);
        assert_eq!(r.partidas[0].estado, EstadoPartida::Falhou);
        assert_eq!(r.partidas.len(), 3, "cancelada não enfileira substituta");
        assert_eq!(r.estado, EstadoRodada::Cancelada);
        assert!(!r.cancelar(), "cancelar duas vezes não muda nada");
    }

    #[test]
    fn indice_fora_da_lista_e_paralelas_zero_nao_quebram() {
        let mut r = Rodada::nova("r".into(), &mesas(&[1]), 0);
        r.marcar_turno(99, 1);
        r.concluir(99, Desfecho::falhou("x", None), 1);
        assert_eq!(r.proxima().map(|v| v.indice), Some(0), "paralelas 0 vira 1");
        assert_eq!(r.proxima(), None);
        let vazia = Rodada::nova("v".into(), &[], 2);
        assert_eq!(vazia.estado, EstadoRodada::Pronta, "zero mesas: nada a esperar");
    }

    #[test]
    fn avaliar_fim_separa_valida_de_falha() {
        assert_eq!(avaliar_fim(9, Some("ok"), Some(resumo())), Desfecho::Valida { turnos: 9, resumo: resumo() });
        let Desfecho::Falhou { motivo, turno } = avaliar_fim(40, Some("prazo"), Some(resumo())) else {
            panic!("prazo tem de reprovar");
        };
        assert!(motivo.contains("prazo"), "{motivo}");
        assert_eq!(turno, Some(40));
        assert!(matches!(avaliar_fim(9, Some("erro: npe"), Some(resumo())), Desfecho::Falhou { .. }));
        assert!(matches!(avaliar_fim(9, Some("ok"), None), Desfecho::Falhou { .. }));
        assert!(matches!(avaliar_fim(9, None, None), Desfecho::Falhou { .. }));
        // Status ausente com resumo: nada reprova.
        assert!(matches!(avaliar_fim(9, None, Some(resumo())), Desfecho::Valida { .. }));
    }

    #[test]
    fn outra_semente_nunca_repete_nem_nas_bordas() {
        for semente in [0u32, 1, 12_345, u32::MAX] {
            let mut vistas = std::collections::BTreeSet::from([semente]);
            for n in 1..=u32::try_from(MAX_SUBSTITUTAS).unwrap() {
                assert!(vistas.insert(outra_semente(semente, n)), "semente {semente}, n {n} repetiu");
            }
        }
    }

    #[test]
    fn registro_guarda_as_ultimas_cinco_e_sabe_se_alguma_roda() {
        let mut reg = Registro::default();
        let a = reg.novo_id(1);
        let b = reg.novo_id(1);
        assert_ne!(a, b);
        reg.inserir(Rodada::nova("roda".into(), &mesas(&[1]), 1));
        assert!(reg.alguma_rodando());
        for i in 0..6 {
            reg.inserir(Rodada::nova(format!("vazia-{i}"), &[], 1));
        }
        assert_eq!(reg.rodadas.len(), RODADAS_GUARDADAS);
        assert!(reg.rodada("roda").is_some(), "a que roda nunca é descartada");
        assert!(reg.rodada("vazia-0").is_none() && reg.rodada("vazia-5").is_some());
        reg.rodada_mut("roda").unwrap().cancelar();
        assert!(!reg.alguma_rodando());
    }

    #[test]
    fn json_tem_os_nomes_do_contrato() {
        let mut r = Rodada::nova("lab-1".into(), &mesas(&[7]), 3);
        r.proxima();
        r.concluir(0, Desfecho::Valida { turnos: 9, resumo: resumo() }, 1_234);
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["id"], "lab-1");
        assert_eq!(json["estado"], "pronta");
        assert_eq!(json["total"], 1);
        let p = &json["partidas"][0];
        assert_eq!(p["estado"], "pronta");
        assert_eq!(p["oponentes"], serde_json::json!(["A", "B", "C"]));
        assert_eq!(p["posicao"], 1);
        assert_eq!(p["turno"], 9);
        assert_eq!(p["duracaoMs"], 1_234);
        assert_eq!(p["erro"], serde_json::Value::Null);
        assert_eq!(p["substitutaDe"], serde_json::Value::Null);
        assert_eq!(p["resumo"]["winnerSeat"], 0);
        let chaves: Vec<&str> = p.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(chaves.len(), 9, "nada além do contrato (semente e mesa ficam fora): {chaves:?}");
        assert_eq!(json["erro"], serde_json::Value::Null, "rodada pronta não tem motivo de erro");
        assert_eq!(json.as_object().unwrap().len(), 5);
    }
}

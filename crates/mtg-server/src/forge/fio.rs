//! O fio entre o `mtg-server` e a ponte Java do Forge (`tools/forge-ponte`).
//!
//! Uma linha JSON por mensagem, UTF-8, terminada em `'\n'` (seção 4.3 do
//! plano `data/ponte-forge/plano-motor-forge.md`). O estado e os eventos são
//! os MESMOS tipos de `mtg_core::view`: a ponte já traduz o Forge para o nosso
//! contrato, e o lado Rust só embrulha em `ServerFrame` sem reinterpretar.
//!
//! Campo a mais numa linha (`seed`, `winner`, `status` do `done`, por
//! exemplo) é ignorado de propósito: a ponte pode ganhar informação sem
//! quebrar o servidor. Tipo de linha desconhecido, ao contrário, é erro: o
//! Rust não sabe o que fazer com ele, e engolir em silêncio esconderia uma
//! pergunta ao jogador que nunca seria respondida.
//!
//! Na outra direção ([`ComandoPonte`], stdin da JVM) vão o `start` com os
//! baralhos por nome e as respostas do humano (Fase 2, `fase0-ponte.md`
//! seção 7). Os ids de carta e de jogador são os MESMOS nos dois sentidos: a
//! ponte põe no `view` e nas opções o id do Forge e o índice do assento, e o
//! cliente devolve exatamente esses números — não há tabela de tradução.
use mtg_core::event::{Defender, Step};
use mtg_core::ids::ObjectId;
use mtg_core::state::GameOutcome;
use mtg_core::view::{GameView, MatchEvent};
use serde::{Deserialize, Serialize};

use crate::human::Resposta;
use crate::protocol::{ChoiceOption, DetalheDaPergunta, DivisaoDeDanoDeCombate, ResumoPartida, ServerFrame};

/// Quantos nomes de carta desconhecida entram na mensagem da tela. O resto
/// vira "e mais N": um baralho inteiro de nomes errados não pode virar uma
/// caixa de erro do tamanho da tela.
const MAX_CARTAS_NA_TELA: usize = 15;

/// Uma linha que a ponte Java escreve no stdout.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum QuadroPonte {
    /// O `FModel` subiu e a JVM está pronta. Só handshake: não vai ao cliente.
    Ready(InfoReady),
    /// A partida foi montada. `players` são os nomes por assento do lobby.
    Init { players: Vec<String>, view: GameView },
    /// Os eventos desde o último quadro, com o `view` completo depois deles.
    Events { events: Vec<MatchEvent>, view: GameView },
    /// Uma pergunta ao humano. A partida no Forge fica parada até a resposta
    /// (ou até o prazo, quando a ponte escolhe `defaultIndex` sozinha).
    Ask(PerguntaPonte),
    /// A resposta à pergunta `seq` não valeu; a pergunta continua aberta.
    Rejected { seq: u64, message: String },
    /// Aviso sem pergunta: prazo estourado, `reveal`, primitiva sem tradução.
    Notice {
        player: usize,
        message: String,
        /// As cartas reveladas (vazio no aviso de sempre).
        #[serde(default)]
        cards: Vec<mtg_core::view::CardView>,
    },
    /// Fim da partida.
    Done(FimDaPartida),
    /// A ponte recusou o pedido ou caiu de um jeito que ela mesma percebeu.
    /// `unknown_cards` vem quando o `start` cita carta que o Forge não tem.
    Error {
        message: String,
        #[serde(default)]
        unknown_cards: Option<Vec<String>>,
    },
}

/// O `ask` da ponte. `options` é o `ChoiceOption` do nosso protocolo, já com
/// rótulo, `objects` (ids do `view`) e `players` (assento).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerguntaPonte {
    pub seq: u64,
    pub player: usize,
    pub prompt: String,
    /// `priority`, `targets`, `attack`... Vai à mesa no `Choice`: é por ele
    /// que a pergunta de alvo do Forge abre o modo de alvo sozinha.
    #[serde(default)]
    pub kind: Option<String>,
    pub options: Vec<ChoiceOption>,
    pub timeout_ms: u64,
    /// O que a ponte escolhe sozinha quando o prazo acaba. Só log.
    #[serde(default)]
    pub default_index: Option<usize>,
    /// Só no `kind` `divideCombatDamage`: o que a mesa precisa para o
    /// painel de divisão do dano de combate. Vai ao `Choice` sem mudança (em
    /// `Box` pelo mesmo motivo de lá: grande e raro, ver `ServerFrame::Choice`).
    #[serde(default)]
    pub combat_damage: Option<Box<DivisaoDeDanoDeCombate>>,
    /// Só no `pickMany`: a faixa de quantos itens a resposta pode ter
    /// (`GuiPonte.escolherVarios`, Londres, seleção do Forge). Vai ao `Choice`
    /// como veio. Ausente quando a ponte não sabe; valor fora de `u32` (a
    /// ponte nunca manda negativo) também vira ausente, em vez de derrubar a
    /// pergunta inteira — e com ela a partida — por um rótulo de contagem.
    #[serde(default, deserialize_with = "faixa_opcional")]
    pub min: Option<u32>,
    #[serde(default, deserialize_with = "faixa_opcional")]
    pub max: Option<u32>,
    /// Fase 3: `divide`, `order` ou `mana`, quando a pergunta tem painel
    /// próprio na mesa. Vai ao `Choice` como veio.
    #[serde(flatten)]
    pub detalhe: DetalheDaPergunta,
}

/// `min`/`max` do `ask`: o `Integer` do Java quando cabe em `u32`; ausente,
/// `null`, negativo ou grande demais viram `None` (ver `PerguntaPonte::min`).
fn faixa_opcional<'de, D>(d: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let bruto: Option<i64> = Option::deserialize(d)?;
    Ok(bruto.and_then(|v| u32::try_from(v).ok()))
}

/// O que a ponte informa ao ficar pronta. Tudo opcional menos o que o
/// servidor de fato usa: um campo informativo nulo não pode derrubar a mesa.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoReady {
    /// Commit do Forge contra o qual a ponte foi compilada (`FORGE_VERSION`).
    pub forge_commit: Option<String>,
    /// Commit que o clone do Forge tem agora (`.git/HEAD`).
    pub forge_commit_real: Option<String>,
    /// Cartas únicas que o Forge carregou.
    pub cards: u32,
    /// Quanto o `FModel.initialize` levou, em ms.
    pub init_ms: u64,
    pub java: Option<String>,
    pub heap_max_mb: Option<u64>,
    /// Versão da ponte.
    pub ponte: Option<String>,
}

/// O quadro `done`. `seed`, `winner` e `status` são extras da ponte, só para
/// log: o cliente recebe exatamente o `ServerFrame::Done` do motor MTGPRO.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FimDaPartida {
    pub outcome: GameOutcome,
    pub turns: u32,
    pub duration_ms: u64,
    /// `long` no Java: com sinal, por isso não é `u64`.
    pub seed: Option<i64>,
    pub winner: Option<String>,
    /// `ok`, `prazo`, `interrompido`, `erro: ...` ou `falhas de traducao: ...`.
    pub status: Option<String>,
    /// O resumo da partida (ponte do commit 2186b44 em diante). Ausente em
    /// ponte antiga; malformado também vira ausente ([`resumo_tolerante`]).
    #[serde(default, deserialize_with = "resumo_tolerante")]
    pub summary: Option<ResumoPartida>,
}

/// O `summary` do `done`, ou `None` se não veio ou não casa com o tipo.
///
/// Tolerante de propósito: o resumo é estatística do Laboratório, e o `done`
/// é o fim de TODA partida do Forge. Um campo novo ou um número fora da faixa
/// no resumo não pode virar "a ponte mandou linha inválida" e matar a mesa de
/// quem está jogando.
fn resumo_tolerante<'de, D>(d: D) -> Result<Option<ResumoPartida>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let bruto: Option<serde_json::Value> = Option::deserialize(d)?;
    Ok(bruto.and_then(|valor| match serde_json::from_value::<ResumoPartida>(valor) {
        Ok(resumo) => Some(resumo),
        Err(err) => {
            tracing::warn!(%err, "o summary do done não casa com ResumoPartida; descartado");
            None
        }
    }))
}

impl QuadroPonte {
    /// Lê uma linha do fio.
    ///
    /// Apara `'\r'` e `'\n'` do fim: o `println` do Java no Windows emite
    /// `\r\n` (medido na Fase 0), e um checkout com `autocrlf` faz o mesmo
    /// com as fixtures. Só o fim da linha — `\r` no meio de uma string JSON
    /// já vem escapado pela ponte, e cru seria JSON inválido de qualquer jeito.
    pub fn ler(linha: &str) -> Result<QuadroPonte, serde_json::Error> {
        serde_json::from_str(linha.trim_end_matches(['\r', '\n']))
    }

    /// O frame que vai ao cliente, ou `None` para o que é só handshake.
    ///
    /// `seed` vem do `start` do cliente: o `init` do motor MTGPRO devolve a
    /// semente pedida, e a mesa usa esse campo do mesmo jeito nos dois motores.
    pub fn para_frame(self, seed: u64) -> Option<ServerFrame> {
        match self {
            QuadroPonte::Ready(_) => None,
            QuadroPonte::Init { players, view } => Some(ServerFrame::Init { view, players, seed }),
            QuadroPonte::Events { events, view } => Some(ServerFrame::Events { events, view }),
            // `defaultIndex` fica no servidor (só log). `kind` vai: a escolha
            // de alvo do Forge é uma pergunta própria, e a mesa abre o modo de
            // alvo por ele (ver `ServerFrame::Choice::kind`).
            QuadroPonte::Ask(p) => Some(ServerFrame::Choice {
                seq: p.seq,
                player: p.player,
                prompt: p.prompt,
                options: p.options,
                timeout_ms: p.timeout_ms,
                kind: p.kind,
                combat_damage: p.combat_damage,
                min: p.min,
                max: p.max,
                detalhe: p.detalhe,
            }),
            QuadroPonte::Rejected { seq, message } => Some(ServerFrame::Rejected { seq, message }),
            QuadroPonte::Notice { player, message, cards } => Some(ServerFrame::Notice { player, message, cards }),
            QuadroPonte::Done(fim) => Some(ServerFrame::Done {
                outcome: fim.outcome,
                turns: fim.turns,
                duration_ms: fim.duration_ms,
                summary: fim.summary,
                status: fim.status,
            }),
            QuadroPonte::Error { unknown_cards: Some(cartas), .. } if !cartas.is_empty() => {
                Some(ServerFrame::Error { message: tela_de_cartas_desconhecidas(&cartas) })
            }
            QuadroPonte::Error { message, .. } => {
                Some(ServerFrame::Error { message: format!("motor do Forge: {message}") })
            }
        }
    }
}

/// A mensagem da tela para um baralho com carta que o Forge não conhece:
/// quantas são, os nomes (até [`MAX_CARTAS_NA_TELA`]) e o que fazer.
pub fn tela_de_cartas_desconhecidas(cartas: &[String]) -> String {
    let mostradas: Vec<&str> = cartas.iter().take(MAX_CARTAS_NA_TELA).map(String::as_str).collect();
    let resto = cartas.len().saturating_sub(MAX_CARTAS_NA_TELA);
    let cauda = if resto > 0 { format!(" e mais {resto}") } else { String::new() };
    format!(
        "O motor do Forge não conhece {} carta(s) deste baralho: {}{cauda}. \
         Confira o nome (em inglês) ou jogue no motor MTGPRO.",
        cartas.len(),
        mostradas.join(", ")
    )
}

// ---------------------------------------------------------------------------
// stdin: o que o servidor manda à ponte
// ---------------------------------------------------------------------------

/// Uma linha que o servidor escreve no stdin da JVM.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ComandoPonte {
    /// Sobe a partida. Uma JVM, uma partida: a ponte recusa um segundo.
    Start(StartPonte),
    /// Índice na lista `options` da pergunta `seq`.
    Answer { seq: u64, index: usize },
    /// Ataque par a par: `(atacante, defensor)`.
    Attack { seq: u64, assignments: Vec<(ObjectId, Defender)> },
    /// Bloqueio par a par: `(bloqueador, atacante)`.
    Block { seq: u64, assignments: Vec<(ObjectId, ObjectId)> },
    /// Desistência do humano, a qualquer momento.
    Concede,
    /// Parada por passo. A ponte aceita e guarda; o efeito é da Fase 3.
    ArmStop { step: Step, armed: bool },
    /// A divisão do dano de combate: `(bloqueador, dano)` e o que vai ao
    /// defensor. Quem confere a regra é a ponte (`DivisaoDeCombate.java`).
    AssignCombatDamage { seq: u64, assignments: Vec<(ObjectId, u32)>, to_defender: u32 },
    /// Fase 3: a divisão da mesa, uma quantia por alvo de `divide.targets`.
    Divide { seq: u64, amounts: Vec<u32> },
    /// Fase 3: a ordem da mesa, índices de `order.items` por grupo.
    Order { seq: u64, top: Vec<usize>, bottom: Vec<usize> },
}

impl From<Resposta> for ComandoPonte {
    fn from(resposta: Resposta) -> ComandoPonte {
        match resposta {
            Resposta::Escolha { seq, index } => ComandoPonte::Answer { seq, index },
            Resposta::Ataque { seq, assignments } => ComandoPonte::Attack { seq, assignments },
            Resposta::Bloqueio { seq, assignments } => ComandoPonte::Block { seq, assignments },
            Resposta::Conceder => ComandoPonte::Concede,
            Resposta::ArmarParada { passo, armar } => ComandoPonte::ArmStop { step: passo, armed: armar },
            Resposta::DanoDeCombate { seq, assignments, to_defender } => {
                ComandoPonte::AssignCombatDamage { seq, assignments, to_defender }
            }
            Resposta::Divisao { seq, quantias } => ComandoPonte::Divide { seq, amounts: quantias },
            Resposta::Ordem { seq, topo, fundo } => ComandoPonte::Order { seq, top: topo, bottom: fundo },
        }
    }
}

impl ComandoPonte {
    /// A linha JSON, sem o `'\n'`.
    pub fn linha(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

/// O `start` da Fase 2 (`PedidoDePartida.java`).
///
/// `Deserialize` existe só para o teste ler a fixture `quadro-start.json` e
/// provar que a forma é a mesma que o lado Java confere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartPonte {
    /// `constructed` ou `commander` (este, só na Fase 4).
    pub format: String,
    /// `long` no Java; ver `mesa::semente_java`.
    pub seed: i64,
    /// Prazo de cada pergunta ao humano. Estourou: a ponte escolhe o padrão
    /// seguro e manda `notice`.
    pub timeout_ms: u64,
    /// Teto da partida inteira; estourou, empate com `status: "prazo"`.
    pub match_timeout_s: u32,
    /// `0`/`1` (assento), `espectador` ou `onisciente`. Ausente = o assento
    /// humano, ou espectador sem humano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observer: Option<String>,
    pub seats: Vec<AssentoPonte>,
    /// Segundos que a IA tem para escolher cada jogada. Ausente = o padrão do
    /// Forge (5 s); o Laboratório manda mais (`laboratorio::motor::TEMPO_DA_IA_S`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_timeout_s: Option<u32>,
}

/// Um assento do `start`. A ordem dos assentos é a ordem dos `PlayerId`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssentoPonte {
    pub name: String,
    pub human: bool,
    /// Perfil da IA do Forge (`Default`, `Cautious`, `Reckless`,
    /// `Experimental`). Só em assento de bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_profile: Option<String>,
    pub cards: Vec<LinhaPonte>,
    #[serde(default)]
    pub sideboard: Vec<LinhaPonte>,
    #[serde(default)]
    pub commanders: Vec<String>,
}

/// Uma linha de baralho: nome em inglês, como o Forge e a arte esperam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinhaPonte {
    pub name: String,
    pub count: u32,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ids::PlayerId;
    use std::collections::BTreeSet;

    /// As fixtures são as MESMAS que o lado Java grava e confere
    /// (`ContratoJsonTest`). Ler daqui, e não de uma cópia, é o que faz uma
    /// mudança de formato num lado quebrar o teste do outro.
    macro_rules! contrato {
        ($arquivo:literal) => {
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../tools/forge-ponte/src/test/resources/contrato/",
                $arquivo
            ))
        };
    }

    #[test]
    fn ready_desserializa_com_os_campos_do_handshake() {
        let QuadroPonte::Ready(info) = QuadroPonte::ler(contrato!("quadro-ready.json")).unwrap() else {
            panic!("quadro-ready.json não virou Ready");
        };
        assert_eq!(info.cards, 33563);
        assert_eq!(info.init_ms, 5235);
        assert_eq!(info.forge_commit.as_deref(), Some("3a025afacf8f1c522ea528ff9bdeaf6e8324abfe"));
        assert_eq!(info.heap_max_mb, Some(768));
    }

    #[test]
    fn init_traz_nomes_por_assento_e_view() {
        let quadro = QuadroPonte::ler(contrato!("quadro-init.json")).unwrap();
        let QuadroPonte::Init { ref players, ref view } = quadro else {
            panic!("quadro-init.json não virou Init");
        };
        assert_eq!(players.len(), 2);
        assert_eq!(view.players.len(), 2);
        let Some(ServerFrame::Init { seed, players, .. }) = quadro.para_frame(42) else {
            panic!("Init da ponte não virou ServerFrame::Init");
        };
        assert_eq!(seed, 42, "o init devolve a semente do start do cliente");
        assert_eq!(players.len(), 2);
    }

    #[test]
    fn events_cobre_as_vinte_e_quatro_variantes() {
        let QuadroPonte::Events { events, .. } = QuadroPonte::ler(contrato!("quadro-events.json")).unwrap()
        else {
            panic!("quadro-events.json não virou Events");
        };
        let variantes: BTreeSet<String> = events
            .iter()
            .map(|e| {
                let v = serde_json::to_value(e).unwrap();
                v["type"].as_str().unwrap().to_string()
            })
            .collect();
        assert_eq!(variantes.len(), 24, "variantes vistas: {variantes:?}");
    }

    /// "Sem reinterpretar" medido: o que o servidor reserializa para o
    /// cliente é o mesmo JSON que a ponte escreveu. Campo da ponte que o tipo
    /// Rust não conhece, ou que ele reescreve, apareceria aqui como diferença.
    #[test]
    fn events_reserializa_identico_ao_que_a_ponte_escreveu() {
        let bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-events.json")).unwrap();
        let QuadroPonte::Events { events, view } = QuadroPonte::ler(contrato!("quadro-events.json")).unwrap()
        else {
            panic!("quadro-events.json não virou Events");
        };
        assert_eq!(serde_json::to_value(&events).unwrap(), bruto["events"]);
        assert_eq!(serde_json::to_value(&view).unwrap(), bruto["view"]);
    }

    /// Permanente em fase segue na lista do campo, só marcado; maldição presa
    /// a jogador chega com o assento amaldiçoado e sem carta hospedeira. Ponte
    /// antiga, sem os dois campos, continua desserializando.
    #[test]
    fn carta_em_fase_e_maldicao_em_jogador_chegam_ao_view() {
        let QuadroPonte::Init { view, .. } = QuadroPonte::ler(contrato!("quadro-init.json")).unwrap() else {
            panic!("quadro-init.json não virou Init");
        };
        let carta = |id: u32| view.cards.iter().find(|c| c.id == ObjectId(id)).unwrap();
        assert!(carta(40).phased_out, "Chandra em fase");
        assert!(view.battlefield[1].contains(&ObjectId(40)), "em fase continua no campo");
        assert!(!carta(31).phased_out);
        assert_eq!(carta(42).enchanted_player, Some(PlayerId(1)));
        assert_eq!(carta(42).attached_to, None);
        assert_eq!(carta(31).enchanted_player, None);

        let mut bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-init.json")).unwrap();
        for c in bruto["view"]["cards"].as_array_mut().unwrap() {
            let c = c.as_object_mut().unwrap();
            c.remove("phasedOut");
            c.remove("enchantedPlayer");
        }
        let QuadroPonte::Init { view, .. } = QuadroPonte::ler(&bruto.to_string()).unwrap() else {
            panic!("init sem os campos novos não virou Init");
        };
        assert!(view.cards.iter().all(|c| !c.phased_out && c.enchanted_player.is_none()));
    }

    /// Delver transformado chega marcado e com a frente em `other_face`; o
    /// morph do próprio observador traz a face real à parte. O servidor
    /// reserializa para a mesa com as mesmas chaves, e ponte antiga sem os
    /// campos continua desserializando.
    #[test]
    fn outra_face_transformada_e_face_real_chegam_ao_view() {
        let QuadroPonte::Init { view, .. } = QuadroPonte::ler(contrato!("quadro-init.json")).unwrap() else {
            panic!("quadro-init.json não virou Init");
        };
        let carta = |id: u32| view.cards.iter().find(|c| c.id == ObjectId(id)).unwrap();
        let delver = carta(43);
        assert!(delver.transformed);
        let frente = delver.other_face.as_ref().expect("a frente do Delver");
        assert_eq!(frente.name.as_deref(), Some("Delver of Secrets"));
        assert_eq!((frente.power, frente.toughness), (Some(1), Some(1)));
        assert!(delver.real_face.is_none());

        let morph = carta(44);
        assert!(morph.face_down && !morph.transformed && morph.other_face.is_none());
        let real = morph.real_face.as_ref().expect("a face real do morph");
        assert_eq!(real.name.as_deref(), Some("Den Protector"));
        assert_eq!(real.mana_cost.as_deref(), Some("{1}{G}"));

        let json = serde_json::to_value(delver).unwrap();
        assert_eq!(json["otherFace"]["artKey"], "Delver of Secrets");
        assert_eq!(json["transformed"], true);

        let mut bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-init.json")).unwrap();
        for c in bruto["view"]["cards"].as_array_mut().unwrap() {
            let c = c.as_object_mut().unwrap();
            c.remove("otherFace");
            c.remove("transformed");
            c.remove("realFace");
        }
        let QuadroPonte::Init { view, .. } = QuadroPonte::ler(&bruto.to_string()).unwrap() else {
            panic!("init sem os campos novos não virou Init");
        };
        assert!(view.cards.iter().all(|c| !c.transformed && c.other_face.is_none() && c.real_face.is_none()));
    }

    /// Marcadores do jogador além do veneno, a carta que exilou esta e as
    /// escolhas ao entrar chegam ao view e voltam à mesa com as mesmas chaves;
    /// ponte antiga sem os campos continua desserializando.
    #[test]
    fn marcadores_do_jogador_exilio_e_escolhas_chegam_ao_view() {
        let QuadroPonte::Init { view, .. } = QuadroPonte::ler(contrato!("quadro-init.json")).unwrap() else {
            panic!("quadro-init.json não virou Init");
        };
        assert_eq!(view.players[1].counters, vec![("Energy".to_string(), 2), ("Poison".to_string(), 3)]);
        assert!(view.players[0].counters.is_empty());
        let carta = |id: u32| view.cards.iter().find(|c| c.id == ObjectId(id)).unwrap();
        assert_eq!(carta(21).exiled_with, Some(ObjectId(45)));
        assert_eq!(carta(45).exiled_with, None);
        assert_eq!(carta(46).chosen_type.as_deref(), Some("Ogre"));
        assert_eq!(carta(47).chosen_player, Some(PlayerId(1)));
        assert_eq!(carta(48).named_cards, vec!["Sol Ring".to_string()]);
        assert_eq!(carta(48).chosen_colors, vec!["green".to_string()]);
        assert!(carta(46).named_cards.is_empty() && carta(46).chosen_player.is_none());

        let json = serde_json::to_value(carta(21)).unwrap();
        assert_eq!(json["exiledWith"], 45);
        assert_eq!(serde_json::to_value(&view.players[1]).unwrap()["counters"][0][0], "Energy");

        let mut bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-init.json")).unwrap();
        for p in bruto["view"]["players"].as_array_mut().unwrap() {
            p.as_object_mut().unwrap().remove("counters");
        }
        for c in bruto["view"]["cards"].as_array_mut().unwrap() {
            let c = c.as_object_mut().unwrap();
            for chave in ["exiledWith", "chosenType", "chosenColors", "namedCards", "chosenPlayer"] {
                c.remove(chave);
            }
        }
        let QuadroPonte::Init { view, .. } = QuadroPonte::ler(&bruto.to_string()).unwrap() else {
            panic!("init sem os campos novos não virou Init");
        };
        assert!(view.players.iter().all(|p| p.counters.is_empty()));
        assert!(view.cards.iter().all(|c| c.exiled_with.is_none()
            && c.chosen_type.is_none()
            && c.chosen_colors.is_empty()
            && c.named_cards.is_empty()
            && c.chosen_player.is_none()));
    }

    #[test]
    fn done_de_vitoria_e_de_empate() {
        let Some(ServerFrame::Done { outcome, turns, duration_ms, summary, status }) =
            QuadroPonte::ler(contrato!("quadro-done-vitoria.json")).unwrap().para_frame(1)
        else {
            panic!("done de vitória não virou ServerFrame::Done");
        };
        assert_eq!(outcome, GameOutcome::Winner(PlayerId(1)));
        assert_eq!((turns, duration_ms), (32, 7016));
        // Ponte antiga, sem `summary`: o frame segue igual e sem o campo.
        assert!(summary.is_none());
        let frame = ServerFrame::Done { outcome, turns, duration_ms, summary, status };
        let json = serde_json::to_value(&frame).unwrap();
        assert!(json.get("summary").is_none(), "summary ausente não vai ao JSON: {json}");
        assert!(json.get("status").is_none(), "status nunca vai ao cliente: {json}");

        let QuadroPonte::Done(fim) = QuadroPonte::ler(contrato!("quadro-done-empate.json")).unwrap() else {
            panic!("done de empate não virou Done");
        };
        assert_eq!(fim.outcome, GameOutcome::Draw);
        assert_eq!(fim.status.as_deref(), Some("prazo"));
        assert!(fim.winner.is_none(), "winner null tem de virar None, não erro");
    }

    /// O golden do resumo (`quadro-done-resumo.json`, o mesmo que o Java
    /// confere) chega tipado e sai no `Done` com os MESMOS nomes de campo:
    /// o JSON do `summary` que vai ao cliente é igual ao da ponte.
    #[test]
    fn done_com_resumo_repassa_o_summary_igual_ao_da_ponte() {
        let bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-done-resumo.json")).unwrap();
        let Some(ServerFrame::Done { summary: Some(resumo), status, .. }) =
            QuadroPonte::ler(contrato!("quadro-done-resumo.json")).unwrap().para_frame(5)
        else {
            panic!("done com resumo não trouxe o summary");
        };
        assert_eq!(status.as_deref(), Some("ok"));
        assert_eq!(resumo.winner_seat, Some(2));
        assert_eq!(resumo.seats.len(), 4);
        assert_eq!(resumo.seats[0].final_life, -2);
        assert_eq!(resumo.seats[2].commander_cast_turns, vec![5]);
        assert_eq!(serde_json::to_value(&resumo).unwrap(), bruto["summary"]);
        let voltas: Vec<_> = resumo.seats.iter().map(|s| s.loss_round).collect();
        assert_eq!(voltas, vec![Some(2), Some(2), None, Some(1)]);
    }

    /// Resumo de ponte antiga, sem `lossRound`, continua valendo: o campo
    /// vira `None` e o web cai na conta antiga.
    #[test]
    fn resumo_sem_loss_round_de_ponte_antiga_ainda_vale() {
        let mut bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-done-resumo.json")).unwrap();
        for assento in bruto["summary"]["seats"].as_array_mut().unwrap() {
            assento.as_object_mut().unwrap().remove("lossRound");
        }
        let QuadroPonte::Done(fim) = QuadroPonte::ler(&bruto.to_string()).unwrap() else {
            panic!("done sem lossRound não virou Done");
        };
        let resumo = fim.summary.expect("resumo sem lossRound tem de continuar valendo");
        assert!(resumo.seats.iter().all(|s| s.loss_round.is_none()));
    }

    /// Resumo que não casa com o tipo vira ausente, e o `done` continua
    /// valendo: é o fim da partida de quem está jogando.
    #[test]
    fn resumo_malformado_nao_derruba_o_done() {
        let mut bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-done-resumo.json")).unwrap();
        bruto["summary"]["turns"] = serde_json::json!("muitos");
        let QuadroPonte::Done(fim) = QuadroPonte::ler(&bruto.to_string()).unwrap() else {
            panic!("done com resumo malformado não virou Done");
        };
        assert!(fim.summary.is_none());
        assert_eq!(fim.turns, 27);

        bruto["summary"] = serde_json::Value::Null;
        let QuadroPonte::Done(fim) = QuadroPonte::ler(&bruto.to_string()).unwrap() else {
            panic!("done com summary null não virou Done");
        };
        assert!(fim.summary.is_none());
    }

    #[test]
    fn error_da_ponte_vira_error_do_servidor() {
        let Some(ServerFrame::Error { message }) =
            QuadroPonte::ler(contrato!("quadro-error.json")).unwrap().para_frame(0)
        else {
            panic!("error da ponte não virou ServerFrame::Error");
        };
        assert!(message.starts_with("motor do Forge: falta --assets"), "{message}");
    }

    /// As duas partidas reais: toda linha desserializa, na ordem do contrato
    /// (ready, init, events..., done), com vencedor. As fixtures saem do
    /// checkout com `\r\n` quando o git converte fim de linha — o mesmo que o
    /// `println` do Java faria —, então isto também prova que o `\r` é aparado.
    #[test]
    fn partidas_reais_desserializam_linha_a_linha() {
        for (nome, texto, vencedor) in [
            ("seed1-espectador", contrato!("autoteste-seed1-espectador.jsonl"), 1u8),
            ("seed3-assento0", contrato!("autoteste-seed3-assento0.jsonl"), 0u8),
        ] {
            let quadros: Vec<QuadroPonte> = texto
                .split('\n')
                .filter(|l| !l.trim().is_empty())
                .map(|l| QuadroPonte::ler(l).unwrap_or_else(|e| panic!("{nome}: linha não desserializa: {e}")))
                .collect();
            assert!(quadros.len() >= 4, "{nome}: só {} quadros", quadros.len());
            assert!(matches!(quadros[0], QuadroPonte::Ready(_)), "{nome}: 1º quadro não é ready");
            assert!(matches!(quadros[1], QuadroPonte::Init { .. }), "{nome}: 2º quadro não é init");
            let meio = &quadros[2..quadros.len() - 1];
            assert!(meio.iter().all(|q| matches!(q, QuadroPonte::Events { .. })), "{nome}: meio fora de ordem");
            let Some(QuadroPonte::Done(fim)) = quadros.last() else {
                panic!("{nome}: último quadro não é done");
            };
            assert_eq!(fim.outcome, GameOutcome::Winner(PlayerId(vencedor)), "{nome}");
        }
    }

    #[test]
    fn linha_fora_do_contrato_e_erro_e_nao_padrao() {
        // `ask` sem opções nem prazo: o Rust não pode fingir que entendeu
        // uma pergunta que não saberia mostrar.
        assert!(QuadroPonte::ler(r#"{"type":"ask","seq":1}"#).is_err());
        assert!(QuadroPonte::ler(r#"{"type":"pergunta","seq":1}"#).is_err(), "tipo desconhecido");
        assert!(QuadroPonte::ler("").is_err());
        assert!(QuadroPonte::ler("\r\n").is_err());
        assert!(QuadroPonte::ler("Exception in thread \"main\"").is_err());
        assert!(QuadroPonte::ler(r#"{"type":"done","outcome":"Draw"}"#).is_err(), "done sem turns");
    }

    #[test]
    fn ready_e_so_handshake() {
        let q = QuadroPonte::ler(r#"{"type":"ready","cards":1,"initMs":2,"forgeCommit":null}"#).unwrap();
        assert!(q.para_frame(0).is_none());
    }

    // -----------------------------------------------------------------
    // Fase 2: perguntas, respostas e o `start`
    // -----------------------------------------------------------------

    const ASKS: [(&str, &str); 12] = [
        ("alvos", contrato!("quadro-ask-alvos.json")),
        ("atacantes", contrato!("quadro-ask-atacantes.json")),
        ("bloqueadores", contrato!("quadro-ask-bloqueadores.json")),
        ("confirmar", contrato!("quadro-ask-confirmar.json")),
        ("escolher-um", contrato!("quadro-ask-escolher-um.json")),
        ("escolher-varios", contrato!("quadro-ask-escolher-varios.json")),
        ("londres", contrato!("quadro-ask-londres.json")),
        ("mulligan", contrato!("quadro-ask-mulligan.json")),
        ("numero", contrato!("quadro-ask-numero.json")),
        ("ordenar", contrato!("quadro-ask-ordenar.json")),
        ("pagar", contrato!("quadro-ask-pagar.json")),
        ("prioridade", contrato!("quadro-ask-prioridade.json")),
    ];

    /// Cada `ask` vira o `Choice` da mesa com o MESMO seq, assento, prompt,
    /// prazo e opções — reserializadas idênticas ao que a ponte escreveu, que
    /// é o que garante que o `PromptPanel` da web não precisa mudar.
    #[test]
    fn as_doze_perguntas_viram_choice_sem_reinterpretar() {
        let mut kinds = BTreeSet::new();
        for (nome, texto) in ASKS {
            let bruto: serde_json::Value = serde_json::from_str(texto).unwrap();
            let QuadroPonte::Ask(p) = QuadroPonte::ler(texto).unwrap_or_else(|e| panic!("{nome}: {e}")) else {
                panic!("{nome}: não virou Ask");
            };
            assert!(!p.options.is_empty(), "{nome}: sem opções");
            kinds.insert(p.kind.clone().unwrap());
            let default_index = p.default_index;
            let Some(ServerFrame::Choice { seq, player, prompt, options, timeout_ms, kind, detalhe, .. }) =
                QuadroPonte::Ask(p).para_frame(0)
            else {
                panic!("{nome}: Ask não virou Choice");
            };
            assert!(detalhe.e_vazio(), "{nome}: pergunta de sempre não ganha detalhe");
            assert_eq!(serde_json::json!(kind), bruto["kind"], "{nome}: o tipo vai à mesa");
            assert_eq!(serde_json::json!(seq), bruto["seq"], "{nome}");
            assert_eq!(serde_json::json!(player), bruto["player"], "{nome}");
            assert_eq!(serde_json::json!(prompt), bruto["prompt"], "{nome}");
            assert_eq!(serde_json::json!(timeout_ms), bruto["timeoutMs"], "{nome}");
            assert_eq!(serde_json::to_value(&options).unwrap(), bruto["options"], "{nome}");
            assert_eq!(serde_json::json!(default_index), bruto["defaultIndex"], "{nome}");
            for (i, o) in options.iter().enumerate() {
                assert_eq!(o.index, i, "{nome}: índices em ordem, a mesa responde pela posição");
            }
        }
        // Os 11 kinds da tabela da seção 7 (Londres é `pickMany`).
        assert_eq!(kinds.len(), 11, "kinds vistos: {kinds:?}");
    }

    /// Os prompts que ligam o modo de combate da mesa (`ForgeMatch.tsx`)
    /// têm de chegar com o texto exato.
    #[test]
    fn prompts_de_combate_sao_os_que_a_mesa_reconhece() {
        for (texto, esperado) in [
            (contrato!("quadro-ask-atacantes.json"), "Declarar atacantes"),
            (contrato!("quadro-ask-bloqueadores.json"), "Declarar bloqueadores"),
        ] {
            let Some(ServerFrame::Choice { prompt, .. }) = QuadroPonte::ler(texto).unwrap().para_frame(0) else {
                panic!("não virou Choice");
            };
            assert_eq!(prompt, esperado);
        }
    }

    /// Defeitos achados jogando contra a IA do Forge (12/10/2026), na forma do
    /// fio: o `PromptPanel` tira dos botões toda opção com `objects`, e o
    /// botão grande (o Enter) é a primeira que sobra.
    ///
    /// - Mulligan: "Ficar com a mão" vinha com as 7 cartas em `objects` e o
    ///   botão grande virava "Mulligan". No motor MTGPRO as duas vêm vazias.
    /// - Alvo: "Alvo: você" vinha com `objects` vazio e virava o botão grande
    ///   (Enter = dano em você). No MTGPRO a opção de alvo começa pela FONTE
    ///   em `objects` e o jogador vai em `players`; só o cancelar fica sem
    ///   nada, e o `kind` "targets" chega à mesa para ela abrir o modo de alvo.
    #[test]
    fn mulligan_e_alvo_chegam_no_formato_do_mtgpro() {
        let Some(ServerFrame::Choice { options, .. }) =
            QuadroPonte::ler(contrato!("quadro-ask-mulligan.json")).unwrap().para_frame(0)
        else {
            panic!("mulligan não virou Choice");
        };
        assert_eq!(options.len(), 2);
        for o in &options {
            assert!(o.objects.is_empty() && o.players.is_empty(), "mulligan com carta/jogador: {o:?}");
        }
        assert_eq!(options[0].label, "Ficar com a mão", "a primeira opção sem carta é a de ficar");

        let Some(ServerFrame::Choice { options, kind, prompt, .. }) =
            QuadroPonte::ler(contrato!("quadro-ask-alvos.json")).unwrap().para_frame(0)
        else {
            panic!("alvos não virou Choice");
        };
        assert_eq!(kind.as_deref(), Some("targets"));
        assert!(!prompt.contains("Select"), "a instrução vem em português: {prompt}");
        let fonte = options[0].objects.first().copied().expect("a opção de alvo começa pela fonte");
        let (alvos, botoes): (Vec<_>, Vec<_>) = options.iter().partition(|o| o.label.starts_with("Alvo"));
        assert!(alvos.len() >= 2, "{options:?}");
        for o in &alvos {
            assert_eq!(o.objects.first(), Some(&fonte), "fonte primeiro: {o:?}");
            assert!(o.objects.len() > 1 || !o.players.is_empty(), "alvo sem alvo: {o:?}");
        }
        assert!(alvos.iter().any(|o| !o.players.is_empty()), "há alvo de jogador na fixture");
        assert_eq!(botoes.len(), 1, "só o cancelar fica fora dos alvos: {botoes:?}");
        assert!(botoes[0].objects.is_empty() && botoes[0].players.is_empty());
    }

    /// Defeito 4: duas Mountains na mão, uma opção "Jogar Mountain" com as
    /// duas em `objects` (a dobra de `human.rs::dobrar_opcoes`).
    #[test]
    fn cartas_iguais_na_mao_dobram_com_todos_os_objetos() {
        let Some(ServerFrame::Choice { options, .. }) =
            QuadroPonte::ler(contrato!("quadro-ask-prioridade.json")).unwrap().para_frame(0)
        else {
            panic!("prioridade não virou Choice");
        };
        let montanhas: Vec<_> = options.iter().filter(|o| o.label == "Jogar Mountain").collect();
        assert_eq!(montanhas.len(), 1, "uma opção só por rótulo");
        assert!(montanhas[0].objects.len() >= 2, "as Mountains da mão acendem todas: {:?}", montanhas[0]);
    }

    /// As perguntas de duas partidas reais (humano roteirizado x IA): todas
    /// desserializam, com seq crescente, e o arquivo fecha com o `done`.
    #[test]
    fn perguntas_reais_dos_roteiros_desserializam() {
        for (nome, texto, minimo) in [
            ("humano", contrato!("roteiro-humano-asks.jsonl"), 40usize),
            ("dialogos", contrato!("roteiro-dialogos-asks.jsonl"), 49),
        ] {
            let quadros: Vec<QuadroPonte> = texto
                .split('\n')
                .filter(|l| !l.trim().is_empty())
                .map(|l| QuadroPonte::ler(l).unwrap_or_else(|e| panic!("{nome}: {e}: {l}")))
                .collect();
            let Some((QuadroPonte::Done(_), perguntas)) = quadros.split_last() else {
                panic!("{nome}: a última linha não é done");
            };
            let mut anterior = 0u64;
            for q in perguntas {
                let QuadroPonte::Ask(p) = q else { panic!("{nome}: linha do meio não é ask: {q:?}") };
                assert!(p.seq > anterior, "{nome}: seq {} depois de {anterior}", p.seq);
                anterior = p.seq;
            }
            assert!(perguntas.len() >= minimo, "{nome}: só {} perguntas", perguntas.len());
        }
    }

    #[test]
    fn rejected_e_notice_viram_os_frames_da_mesa() {
        let Some(ServerFrame::Rejected { seq, message }) =
            QuadroPonte::ler(contrato!("quadro-rejected.json")).unwrap().para_frame(0)
        else {
            panic!("rejected não virou Rejected");
        };
        assert_eq!(seq, 18);
        assert!(message.contains("não pode atacar"), "{message}");

        let Some(ServerFrame::Notice { player, message, .. }) =
            QuadroPonte::ler(contrato!("quadro-notice.json")).unwrap().para_frame(0)
        else {
            panic!("notice não virou Notice");
        };
        assert_eq!(player, 0);
        assert!(message.contains("prazo"), "{message}");
    }

    #[test]
    fn error_com_cartas_desconhecidas_lista_as_cartas_na_tela() {
        let quadro = QuadroPonte::ler(contrato!("quadro-error-cartas.json")).unwrap();
        let QuadroPonte::Error { unknown_cards: Some(ref cartas), .. } = quadro else {
            panic!("quadro-error-cartas.json sem unknownCards");
        };
        assert_eq!(cartas, &["Cartao Que Nao Existe", "Raio Falso"]);
        let Some(ServerFrame::Error { message }) = quadro.para_frame(0) else {
            panic!("não virou Error");
        };
        assert!(message.contains("2 carta(s)"), "{message}");
        assert!(message.contains("Cartao Que Nao Existe, Raio Falso"), "{message}");
    }

    #[test]
    fn lista_longa_de_cartas_desconhecidas_e_cortada() {
        let cartas: Vec<String> = (0..40).map(|i| format!("Carta {i}")).collect();
        let tela = tela_de_cartas_desconhecidas(&cartas);
        assert!(tela.contains("40 carta(s)") && tela.contains("Carta 14") && !tela.contains("Carta 15,"), "{tela}");
        assert!(tela.contains("e mais 25"), "{tela}");
        // Borda: lista vazia não quebra (a ponte nunca manda, mas o tipo deixa).
        assert!(tela_de_cartas_desconhecidas(&[]).contains("0 carta(s)"));
        // `unknownCards: []` cai na mensagem genérica, não numa lista vazia.
        let vazio = QuadroPonte::ler(r#"{"type":"error","message":"x","unknownCards":[]}"#).unwrap();
        assert!(matches!(vazio.para_frame(0), Some(ServerFrame::Error { message }) if message == "motor do Forge: x"));
    }

    /// O que o servidor escreve no stdin é o MESMO JSON das fixtures que o
    /// lado Java lê no `ContratoPerguntasTest`.
    #[test]
    fn respostas_saem_como_as_fixtures_de_answer() {
        let casos = [
            (Resposta::Escolha { seq: 6, index: 2 }, contrato!("quadro-answer-indice.json")),
            (
                Resposta::Ataque {
                    seq: 18,
                    assignments: vec![
                        (ObjectId(58), Defender::Player(mtg_core::ids::PlayerId(1))),
                        (ObjectId(57), Defender::Player(mtg_core::ids::PlayerId(1))),
                    ],
                },
                contrato!("quadro-answer-ataque.json"),
            ),
            (
                Resposta::Bloqueio { seq: 22, assignments: vec![(ObjectId(13), ObjectId(82))] },
                contrato!("quadro-answer-bloqueio.json"),
            ),
            (Resposta::Conceder, contrato!("quadro-answer-conceder.json")),
        ];
        for (resposta, fixture) in casos {
            let linha = ComandoPonte::from(resposta).linha().unwrap();
            assert!(!linha.contains('\n'), "uma linha só: {linha}");
            let escrito: serde_json::Value = serde_json::from_str(&linha).unwrap();
            let esperado: serde_json::Value = serde_json::from_str(fixture).unwrap();
            assert_eq!(escrito, esperado);
        }
        let parada = ComandoPonte::from(Resposta::ArmarParada { passo: Step::Upkeep, armar: true });
        assert_eq!(parada.linha().unwrap(), r#"{"type":"armStop","step":"Upkeep","armed":true}"#);
    }

    // -----------------------------------------------------------------
    // Fase 4: Commander e mesa de 4
    // -----------------------------------------------------------------

    /// Ataque numa mesa de 4: cada opção diz contra quem, o defensor jogador
    /// vem em `players` e o planeswalker NÃO entra em `objects` (a mesa usa a
    /// união dos `objects` como "quem pode atacar"). A volta par a par leva
    /// jogador e planeswalker no mesmo `attack`.
    #[test]
    fn ataque_da_mesa_de_quatro_nomeia_o_defensor_e_volta_par_a_par() {
        let Some(ServerFrame::Choice { prompt, options, kind, .. }) =
            QuadroPonte::ler(contrato!("quadro-ask-atacantes-mesa4.json")).unwrap().para_frame(0)
        else {
            panic!("ataque da mesa de 4 não virou Choice");
        };
        assert_eq!(prompt, "Declarar atacantes", "a mesa liga o modo de combate por este texto");
        assert_eq!(kind.as_deref(), Some("attack"));
        let atacantes: BTreeSet<ObjectId> =
            options.iter().flat_map(|o| o.objects.iter().copied()).map(ObjectId).collect();
        assert_eq!(atacantes, BTreeSet::from([ObjectId(212), ObjectId(230)]), "só criatura em objects");
        for o in options.iter().skip(1) {
            assert!(o.label.starts_with("Atacar "), "{o:?}");
            match o.players.as_slice() {
                [assento] => assert!(o.label.contains(&format!("Forge {}", assento + 1)), "rótulo e assento batem: {o:?}"),
                [] => assert!(o.label.starts_with("Atacar Chandra"), "sem jogador só o planeswalker: {o:?}"),
                _ => panic!("um defensor por opção: {o:?}"),
            }
        }

        let resposta = Resposta::Ataque {
            seq: 14,
            assignments: vec![
                (ObjectId(212), Defender::Player(PlayerId(2))),
                (ObjectId(230), Defender::Planeswalker(ObjectId(311))),
                (ObjectId(231), Defender::Player(PlayerId(3))),
            ],
        };
        let escrito: serde_json::Value = serde_json::from_str(&ComandoPonte::from(resposta).linha().unwrap()).unwrap();
        let esperado: serde_json::Value = serde_json::from_str(contrato!("quadro-answer-ataque-mesa4.json")).unwrap();
        assert_eq!(escrito, esperado);
    }

    /// "Devolver o comandante à zona de comando?" chega em português, com o
    /// Sim como padrão do prazo (o Não perderia o comandante).
    #[test]
    fn devolver_o_comandante_e_confirm_com_sim_padrao() {
        let QuadroPonte::Ask(p) = QuadroPonte::ler(contrato!("quadro-ask-zona-de-comando.json")).unwrap() else {
            panic!("não virou Ask");
        };
        assert_eq!(p.kind.as_deref(), Some("confirm"));
        assert!(p.prompt.contains("zona de comando"), "{}", p.prompt);
        let padrao = p.default_index.and_then(|i| p.options.get(i)).map(|o| o.label.as_str());
        assert_eq!(padrao, Some("Sim"));
    }

    /// As perguntas de uma partida real de Commander (humano no assento 1 x 3
    /// IAs): todas desserializam, vão ao assento 1 com seq crescente, e o
    /// ataque espalha por mais de um oponente.
    #[test]
    fn perguntas_reais_do_commander_de_quatro() {
        let quadros: Vec<QuadroPonte> = contrato!("roteiro-commander-asks.jsonl")
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .map(|l| QuadroPonte::ler(l).unwrap_or_else(|e| panic!("{e}: {l}")))
            .collect();
        let Some((QuadroPonte::Done(fim), perguntas)) = quadros.split_last() else {
            panic!("a última linha não é done");
        };
        assert!(matches!(fim.outcome, GameOutcome::Winner(_)));
        let mut anterior = 0u64;
        let mut defensores: BTreeSet<usize> = BTreeSet::new();
        for q in perguntas {
            let QuadroPonte::Ask(p) = q else { panic!("linha do meio não é ask: {q:?}") };
            assert_eq!(p.player, 1, "o humano é o assento 1");
            assert!(p.seq > anterior);
            anterior = p.seq;
            if p.kind.as_deref() == Some("attack") {
                defensores.extend(p.options.iter().flat_map(|o| o.players.iter().copied()));
            }
        }
        assert!(defensores.len() >= 2, "ataque contra um oponente só: {defensores:?}");
        assert!(!defensores.contains(&1), "o humano não ataca a si mesmo");
        assert!(perguntas.len() >= 100, "só {} perguntas", perguntas.len());
    }

    /// Trecho real de Commander de 4 visto pelo humano (assento 1): os quatro
    /// assentos do começo ao fim, vida 40, comandante na zona de comando,
    /// imposto em mana, a volta à zona de comando, um eliminado no meio da
    /// partida com o assento riscado, e nenhuma mão alheia aberta.
    #[test]
    fn trecho_real_de_commander_de_quatro() {
        let quadros: Vec<QuadroPonte> = contrato!("commander-mesa4-trecho.jsonl")
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .map(|l| QuadroPonte::ler(l).unwrap())
            .collect();
        let QuadroPonte::Init { players, view } = &quadros[1] else { panic!("2º quadro não é init") };
        assert_eq!(players.len(), 4);
        assert!(view.players.iter().all(|p| p.life == 40), "Commander começa com 40");

        let (mut eliminado_no_meio, mut imposto, mut volta) = (false, false, false);
        for q in &quadros {
            let QuadroPonte::Events { events, view } = q else { continue };
            assert_eq!(view.players.len(), 4, "quem saiu continua no view");
            assert_eq!(view.command.len(), 4);
            for c in &view.cards {
                if c.zone == mtg_core::zone::ZoneKind::Hand && c.owner != PlayerId(1) {
                    assert!(c.name.is_none(), "mão de outro assento aberta para o humano: {c:?}");
                }
                if c.is_commander {
                    let taxa = c.commander_tax.unwrap();
                    assert_eq!(taxa % 2, 0, "imposto é mana, {{2}} por lançamento");
                    imposto |= taxa > 0;
                } else {
                    assert!(c.commander_tax.is_none());
                }
            }
            for e in events {
                match e {
                    MatchEvent::CardMoved { to: mtg_core::zone::ZoneKind::Command, .. } => volta = true,
                    MatchEvent::PlayerLost { player, reason } => {
                        assert!(view.players[usize::from(player.0)].has_lost, "{player:?} perdeu e não está riscado");
                        assert!(!reason.is_empty());
                        eliminado_no_meio |= view.outcome == GameOutcome::Ongoing;
                    }
                    _ => {}
                }
            }
        }
        assert!(eliminado_no_meio, "nenhum PlayerLost com a partida seguindo");
        assert!(imposto, "nenhum comandante com imposto");
        assert!(volta, "nenhum comandante voltou à zona de comando");
        assert!(matches!(quadros.last(), Some(QuadroPonte::Done(_))));
    }

    /// O `start` da fixture desserializa no tipo Rust e volta ao mesmo JSON —
    /// com a única diferença permitida: `sideboard`/`commanders` vazios saem
    /// sempre, e a fixture omite no assento do bot.
    #[test]
    fn start_tem_a_forma_da_fixture() {
        let bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-start.json")).unwrap();
        let start: StartPonte = serde_json::from_value(bruto.clone()).unwrap();
        assert_eq!(start.format, "constructed");
        assert_eq!(start.seats.len(), 2);
        assert!(start.seats[0].human && start.seats[0].ai_profile.is_none());
        assert_eq!(start.seats[1].ai_profile.as_deref(), Some("Default"));
        let total: u32 = start.seats[0].cards.iter().map(|l| l.count).sum();
        assert_eq!(total, 60);

        let mut escrito: serde_json::Value =
            serde_json::from_str(&ComandoPonte::Start(start).linha().unwrap()).unwrap();
        let bot = &mut escrito["seats"][1];
        assert_eq!(bot["sideboard"], serde_json::json!([]));
        assert_eq!(bot["commanders"], serde_json::json!([]));
        let obj = bot.as_object_mut().unwrap();
        obj.remove("sideboard");
        obj.remove("commanders");
        assert_eq!(escrito, bruto);
    }

    /// A divisão do dano de combate: o `combatDamage` do ask chega ao
    /// `Choice` sem reinterpretar (reserializa idêntico), as perguntas de
    /// sempre continuam sem o campo, e a resposta do painel sai no stdin
    /// como a fixture que o `DivisaoDeCombateTest.java` lê.
    #[test]
    fn divisao_de_dano_vai_ao_choice_e_volta_como_assign_combat_damage() {
        let bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-ask-dividir-dano.json")).unwrap();
        let Some(frame) = QuadroPonte::ler(contrato!("quadro-ask-dividir-dano.json")).unwrap().para_frame(0) else {
            panic!("o ask de divisão não virou frame");
        };
        let ServerFrame::Choice { ref kind, ref combat_damage, ref options, .. } = frame else {
            panic!("o ask de divisão não virou Choice");
        };
        assert_eq!(kind.as_deref(), Some("divideCombatDamage"));
        assert_eq!(options.len(), 1, "a distribuição padrão continua como opção 0");
        let divisao = combat_damage.as_ref().expect("o Choice leva a divisão");
        assert_eq!(divisao.damage, 7);
        assert_eq!(divisao.defender, Some(Defender::Player(PlayerId(1))));
        assert_eq!(divisao.blockers.iter().map(|b| (b.id, b.lethal)).collect::<Vec<_>>(), [(ObjectId(221), 2), (ObjectId(222), 3)]);
        let saiu = serde_json::to_value(&frame).unwrap();
        assert_eq!(saiu["combatDamage"], bruto["combatDamage"], "o campo vai à mesa como a ponte escreveu");
        assert_eq!(saiu["type"], "choice");

        // Um ask comum não ganha o campo nem como `null`.
        let comum = QuadroPonte::ler(contrato!("quadro-ask-prioridade.json")).unwrap().para_frame(0).unwrap();
        assert!(serde_json::to_value(&comum).unwrap().get("combatDamage").is_none());

        let resposta = Resposta::DanoDeCombate {
            seq: 31,
            assignments: vec![(ObjectId(221), 3), (ObjectId(222), 3)],
            to_defender: 1,
        };
        let escrito: serde_json::Value = serde_json::from_str(&ComandoPonte::from(resposta).linha().unwrap()).unwrap();
        let esperado: serde_json::Value = serde_json::from_str(contrato!("quadro-answer-dividir-dano.json")).unwrap();
        assert_eq!(escrito, esperado);

        // O frame do cliente tem a mesma forma: a mesa manda exatamente isto.
        use crate::protocol::ClientMessage;
        let msg: ClientMessage = serde_json::from_str(contrato!("quadro-answer-dividir-dano.json")).unwrap();
        assert!(
            matches!(msg, ClientMessage::AssignCombatDamage { seq: 31, ref assignments, to_defender: 1 } if assignments.len() == 2),
            "{msg:?}"
        );
        let sem_defensor: ClientMessage =
            serde_json::from_str(r#"{"type":"assignCombatDamage","seq":2,"assignments":[]}"#).unwrap();
        assert!(matches!(sem_defensor, ClientMessage::AssignCombatDamage { to_defender: 0, .. }));
        // Borda: dano negativo não desserializa (u32): nunca chega à ponte.
        assert!(
            serde_json::from_str::<ClientMessage>(r#"{"type":"assignCombatDamage","seq":2,"assignments":[[1,-1]]}"#)
                .is_err()
        );
    }

    /// "Escolhidas X de N": a faixa do `pickMany` (fixture que o
    /// `ContratoPerguntasTest.java` grava) vai ao `Choice` como veio — o JSON
    /// da mesa é o da ponte com `type` trocado e sem `defaultIndex`. As
    /// perguntas sem faixa continuam sem os campos, nem como `null`.
    #[test]
    fn faixa_do_escolher_varios_vai_a_mesa() {
        let texto = contrato!("quadro-ask-escolher-varios-faixa.json");
        let mut esperado: serde_json::Value = serde_json::from_str(texto).unwrap();
        let frame = QuadroPonte::ler(texto).unwrap().para_frame(0).unwrap();
        let ServerFrame::Choice { min, max, kind, .. } = &frame else {
            panic!("o pickMany com faixa não virou Choice");
        };
        assert_eq!((*min, *max, kind.as_deref()), (Some(1), Some(2), Some("pickMany")));
        let obj = esperado.as_object_mut().unwrap();
        obj.insert("type".into(), "choice".into());
        obj.remove("defaultIndex");
        let saiu = serde_json::to_value(&frame).unwrap();
        assert_eq!((saiu["min"].clone(), saiu["max"].clone()), (serde_json::json!(1), serde_json::json!(2)));
        assert_eq!(saiu, esperado);

        for (nome, texto) in ASKS {
            let saiu = serde_json::to_value(QuadroPonte::ler(texto).unwrap().para_frame(0).unwrap()).unwrap();
            assert!(saiu.get("min").is_none() && saiu.get("max").is_none(), "{nome}: {saiu}");
        }
    }

    /// Borda da faixa: zero é faixa; `null`, negativo e maior que `u32` viram
    /// ausência sem derrubar a pergunta (a ponte nunca manda, mas o tipo do
    /// Java deixa) — a partida não pode morrer por um rótulo de contagem.
    #[test]
    fn faixa_fora_de_u32_vira_ausente_sem_derrubar_a_pergunta() {
        for (bruto, esperado) in [("0", Some(0)), ("7", Some(7)), ("null", None), ("-1", None), ("4294967296", None)] {
            let linha = format!(
                r#"{{"type":"ask","seq":1,"player":0,"prompt":"p","kind":"pickMany","options":[{{"index":0,"label":"a","objects":[],"players":[]}}],"timeoutMs":1,"min":{bruto},"max":{bruto}}}"#
            );
            let QuadroPonte::Ask(p) = QuadroPonte::ler(&linha).unwrap_or_else(|e| panic!("{bruto}: {e}")) else {
                panic!("{bruto}: não virou Ask");
            };
            assert_eq!((p.min, p.max), (esperado, esperado), "{bruto}");
        }
        // Só um lado.
        let linha = r#"{"type":"ask","seq":1,"player":0,"prompt":"p","options":[],"timeoutMs":1,"max":3}"#;
        let QuadroPonte::Ask(p) = QuadroPonte::ler(linha).unwrap() else { panic!("não virou Ask") };
        assert_eq!((p.min, p.max), (None, Some(3)));
    }

    /// EF-CARTAS-FORA-DA-MESA: a carta do grimório do tutor não está no
    /// `view`, e sem ela a mesa só tinha o nome para um botão. O `cards` do
    /// `ask` (golden do `ContratoPerguntasTest.java`) vai ao `Choice` inteiro;
    /// as perguntas de sempre continuam sem o campo.
    #[test]
    fn cartas_fora_da_mesa_vao_ao_choice() {
        let frame = QuadroPonte::ler(contrato!("quadro-ask-grimorio.json")).unwrap().para_frame(0).unwrap();
        let ServerFrame::Choice { detalhe, .. } = &frame else {
            panic!("o ask do grimório não virou Choice");
        };
        let nomes: Vec<(u32, Option<&str>)> = detalhe.cards.iter().map(|c| (c.id.0, c.name.as_deref())).collect();
        assert_eq!(nomes, vec![(60, Some("Sol Ring")), (61, Some("Command Tower"))]);
        let saiu = serde_json::to_value(&frame).unwrap();
        assert_eq!(saiu["cards"][0]["zone"], "Library", "{saiu}");

        for (nome, texto) in ASKS {
            let saiu = serde_json::to_value(QuadroPonte::ler(texto).unwrap().para_frame(0).unwrap()).unwrap();
            assert!(saiu.get("cards").is_none(), "{nome}: {saiu}");
        }
    }

    /// O `notice` de revelar (Dark Confidant, Telepathy) leva as cartas para a
    /// mesa mostrar; o aviso de sempre continua só com o texto.
    #[test]
    fn notice_de_revelar_leva_as_cartas() {
        let frame = QuadroPonte::ler(contrato!("quadro-notice-revelar.json")).unwrap().para_frame(0).unwrap();
        let ServerFrame::Notice { player, cards, .. } = &frame else {
            panic!("o notice de revelar não virou Notice");
        };
        assert_eq!(*player, 0);
        assert_eq!(cards.iter().map(|c| c.name.as_deref()).collect::<Vec<_>>(), vec![Some("Lightning Bolt")]);

        let comum = QuadroPonte::ler(contrato!("quadro-notice.json")).unwrap().para_frame(0).unwrap();
        assert!(serde_json::to_value(&comum).unwrap().get("cards").is_none());
    }
}

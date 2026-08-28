//! `mesa-manual` — a mesa de Commander cujas decisões vêm de FORA por texto,
//! não de um bot pré-pronto.
//!
//! # Por que isto existe
//!
//! `HumanAgent` (`human.rs`) já resolve o problema de deixar alguém de fora
//! do motor decidir: `Agent::decide` bloqueia esperando um `Resposta` chegar
//! pelo canal. O único caminho que hoje entrega esse canal a alguém é
//! `routes.rs`, que fala WebSocket. Este binário é o SEGUNDO caminho — texto
//! puro em stdin/stdout — para o mesmo mecanismo, sem inventar um segundo
//! motor de partida: quem roda a mesa continua sendo `sim::run_table_blocking`
//! (`sim.rs`), e quem decide pelo assento manual continua sendo o
//! `HumanAgent` de sempre, com a mesma reserva-por-timeout que ele já tinha.
//!
//! # O protocolo, linha a linha
//!
//! Cada linha que este binário IMPRIME em stdout é `"FRAME "` seguido do JSON
//! de um `protocol::ServerFrame` — o MESMO tipo que `/ws/match` manda para o
//! navegador (`docs/ENGINE_CONTRACT.md`, "Protocolo de rede"). Nenhum
//! protocolo novo: um agente que já sabe ler o frame do WebSocket sabe ler
//! esta saída.
//!
//! Cada linha que este binário LÊ de stdin (só quando há um assento manual)
//! é o JSON de um `protocol::ClientMessage` — de novo, o mesmo tipo que o
//! cliente WebSocket manda. Só quatro variantes fazem sentido aqui:
//!
//! ```text
//! {"type":"choice","seq":3,"index":1}
//! {"type":"declareAttack","seq":7,"assignments":[[101,{"Player":0}]]}
//! {"type":"declareBlock","seq":9,"assignments":[[201,301]]}
//! {"type":"armStop","seat":0,"step":"DeclareAttackers","armed":true}
//! ```
//!
//! `index` em `choice` é o campo `index` do `ChoiceOption` escolhido — **não**
//! a posição dele na lista `options`. `dobrar_opcoes` (`human.rs`) pode
//! remover duplicatas e deixar buracos, então a posição no array e o `index`
//! do item nem sempre coincidem.
//!
//! Linhas vazias são ignoradas. Uma linha que não desserializa vira um aviso
//! em stderr (`LOG {"evento":"linha_invalida",...}`) e é descartada — entrada
//! de agente é hostil como qualquer entrada de cliente, e um JSON quebrado não
//! pode derrubar a partida dos outros assentos.
//!
//! Linhas que começam com `"LOG "` (em vez de `"FRAME "`) são deste binário,
//! não do motor: roster inicial, eco de cada resposta que este processo
//! encaminhou, avisos. Existem para provar quem decidiu cada jogada — ver a
//! seção seguinte.
//!
//! # A prova (e o limite honesto dela)
//!
//! Para o assento manual a prova é completa: o `FRAME` de `Choice` que o
//! motor mandou (cardápio inteiro, com `seq`) e o `LOG` de
//! `"resposta_enviada"` que este binário grava no INSTANTE em que encaminha a
//! resposta ao canal (índice ou atribuição de combate escolhida). As duas
//! linhas juntas mostram cardápio oferecido e escolha feita, para aquele
//! assento, sempre.
//!
//! Para um assento bot a prova é mais fraca, e isto é deliberado, não
//! esquecido: o `Agent` de bot (`SeededBot`, `mtg-ai`) nunca manda `Choice`
//! nenhum — só `HumanAgent` faz isso (`is_human() == true`). O cardápio que um
//! bot viu e o índice que ele escolheu são internos a `Game::run()` e não
//! atravessam canal nenhum, bot nenhum. O que SOBRA como prova, e que este
//! binário garante, é: (1) o `LOG` de `"elenco"`, gravado ANTES da primeira
//! decisão, rotulando cada assento como `"manual"` ou `"bot"` (com o tipo de
//! bot); e (2) o `FRAME` de `Events`, que carrega os `MatchEvent`s de cada
//! ação de fato aplicada ao jogo, atribuídos ao jogador que agiu — o que
//! aconteceu, mesmo sem o cardápio que motivou. Expor o cardápio de um bot
//! exigiria mudar `bot.rs`/`sim.rs`/`mtg-ai`, fora dos arquivos desta tarefa.
//!
//! # Por que só UM assento pode ser manual de verdade
//!
//! `sim::run_table_blocking` recebe `humano: Option<LigacaoHumana>` — um
//! `Option`, não uma lista. É a assinatura de hoje, em `sim.rs`, fora dos
//! arquivos que esta tarefa autoriza a tocar. Pedir mais de um assento
//! `"manual"` não falha: o primeiro pedido vira o assento manual de verdade
//! (ligado ao canal, lido de stdin); os demais viram bot rotulado — nunca
//! silenciosamente, sempre com um `LOG` de aviso explicando por quê. Ver
//! `escolher_assento_manual`.
//!
//! # Encerramento sem trava
//!
//! Cada pergunta ao assento manual já tem prazo por si só —
//! `human::LIMITE_PADRAO` (120s), com a `reserva` (bot) decidindo se ninguém
//! respondeu a tempo. Isto é herdado de `human.rs`, não reimplementado aqui:
//! fechar stdin (EOF) derruba o `Sender` do lado do agente, e
//! `std::sync::mpsc::Receiver::recv_timeout` devolve `Disconnected` na hora
//! (não espera os 120s inteiros) — a reserva assume de imediato. Turnos e
//! decisões totais da PARTIDA continuam limitados por `GameConfig::max_turns`/
//! `max_decisions` (`TableRequest::config`, em `sim.rs`), então a mesa termina
//! sozinha mesmo que ninguém nunca responda nada.
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::mpsc as std_mpsc;
use std::sync::Arc;
use std::thread;

use mtg_cards::Format;
use mtg_core::card::CardDatabase;
use mtg_core::ids::CardDefId;
use mtg_core::view::Observer;
use mtg_server::catalog::{self, DeckInfo};
use mtg_server::human::{LigacaoHumana, Resposta};
use mtg_server::protocol::{ClientMessage, Perspective, ServerFrame};
use mtg_server::sim::{Seat, TableRequest, MAX_SEATS, MIN_SEATS};
use serde_json::json;
use tracing_subscriber::EnvFilter;

/// Bot que assume por um assento pedido como `"manual"` quando ele NÃO é o
/// único que este processo consegue ligar de verdade ao canal (ver o
/// comentário grande no topo do arquivo). Também é a reserva padrão do
/// assento manual de verdade, quando o token não pede outra com `manual:nome`.
const BOT_RESERVA_PADRAO: &str = "heuristic";

fn main() {
    // `warn` por padrão: os avisos de `human.rs` (resposta atrasada, mana
    // perdida em silêncio, humano não respondeu) são exatamente o "motivo
    // explícito" que a tarefa pede quando a reserva assume — e eles só
    // aparecem se algum subscriber estiver instalado. `RUST_LOG=info` mostra
    // mais.
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")))
        .with_writer(io::stderr)
        .init();

    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("erro: {msg}\n\n{}", Args::uso());
            std::process::exit(2);
        }
    };

    let (db, decks_catalogo) = match catalog::load() {
        Ok(v) => v,
        Err(err) => {
            eprintln!("erro: catálogo não carregou: {err}");
            std::process::exit(1);
        }
    };

    let mut seats = Vec::with_capacity(args.decks.len());
    for (indice, token_deck) in args.decks.iter().enumerate() {
        match resolver_deck(token_deck, &db, &decks_catalogo) {
            Ok(resolvido) => {
                let mut seat = Seat::new(resolvido.nome, resolvido.biblioteca);
                seat.commander = resolvido.comandante;
                seats.push(seat);
            }
            Err(msg) => {
                eprintln!("erro: assento {indice} (deck '{token_deck}'): {msg}");
                std::process::exit(1);
            }
        }
    }

    let pedidos: Vec<AssentoPedido> = args.assentos.iter().map(|s| parse_assento(s)).collect();
    let assento_manual = escolher_assento_manual(&pedidos);
    for (seat, pedido) in seats.iter_mut().zip(pedidos.iter()) {
        seat.bot = pedido.bot.clone();
    }

    let observer = args.observer.unwrap_or_else(|| match assento_manual {
        Some(indice) => Perspective::for_seat(indice).observer(),
        None => Observer::Spectator,
    });

    log_evento(json!({
        "evento": "elenco",
        "formato": args.formato.slug(),
        "seed": args.seed,
        "observer": observer,
        "assentos": seats.iter().enumerate().map(|(indice, seat)| {
            let manual = Some(indice) == assento_manual;
            json!({
                "assento": indice,
                "nome": seat.name,
                "modo": if manual { "manual" } else { "bot" },
                "bot": seat.bot,
                "papel_do_bot": if manual { "reserva (decide só se o manual não responder)" } else { "decide sozinho" },
            })
        }).collect::<Vec<_>>(),
    }));

    let req = TableRequest { seats, format: args.formato, seed: args.seed, observer };
    if let Err(err) = req.validate() {
        eprintln!("erro: {err}");
        std::process::exit(1);
    }

    let (resp_tx, ligacao) = match assento_manual {
        Some(indice) => {
            let (resp_tx, resp_rx) = std_mpsc::channel::<Resposta>();
            (Some(resp_tx), Some(LigacaoHumana { assento: indice, respostas: resp_rx }))
        }
        None => (None, None),
    };

    let (tx, mut rx) = tokio::sync::mpsc::channel::<ServerFrame>(64);
    let db = Arc::new(db);
    let mesa = thread::spawn(move || {
        mtg_server::sim::run_table_blocking(db, req, tx, ligacao);
    });

    if let (Some(indice), Some(resp_tx)) = (assento_manual, resp_tx) {
        thread::spawn(move || ler_stdin_e_encaminhar(indice, resp_tx));
    }

    let mut outcome_final = None;
    while let Some(frame) = rx.blocking_recv() {
        if let ServerFrame::Done { outcome, .. } = &frame {
            outcome_final = Some(*outcome);
        }
        imprimir_frame(&frame);
    }

    // O canal só fecha depois que `run_table_blocking` devolve (o `tx` que ele
    // segura foi o último a cair), então a thread já terminou — `join` aqui
    // não deveria bloquear de verdade. Cobrimos o erro mesmo assim: pânico
    // dentro de `spawn_blocking`-equivalente não pode virar pânico silencioso
    // deste binário.
    if mesa.join().is_err() {
        log_evento(json!({"evento": "mesa_entrou_em_panico"}));
        std::process::exit(1);
    }

    match outcome_final {
        Some(outcome) => log_evento(json!({"evento": "fim", "outcome": outcome})),
        None => log_evento(json!({"evento": "fim", "outcome": null, "aviso": "sem ServerFrame::Done — a mesa terminou sem transmitir o resultado"})),
    }
}

/// Lê `ClientMessage` de stdin, uma linha por mensagem, e encaminha ao motor
/// como `Resposta`. Roda numa thread própria porque o laço principal está
/// ocupado lendo `ServerFrame` do outro lado — as duas direções do protocolo
/// não podem compartilhar uma única thread bloqueante.
fn ler_stdin_e_encaminhar(assento: usize, resp_tx: std_mpsc::Sender<Resposta>) {
    for linha in io::stdin().lock().lines() {
        let Ok(linha) = linha else { break };
        let linha = linha.trim();
        if linha.is_empty() {
            continue;
        }
        let mensagem = match serde_json::from_str::<ClientMessage>(linha) {
            Ok(m) => m,
            Err(err) => {
                log_evento(json!({"evento": "linha_invalida", "assento": assento, "erro": err.to_string()}));
                continue;
            }
        };
        let Some(resposta) = converter_mensagem(mensagem, assento) else { continue };
        log_resposta_enviada(assento, &resposta);
        if resp_tx.send(resposta).is_err() {
            // A mesa já terminou (o `HumanAgent` — e o canal dele — não
            // existe mais). Nada mais a encaminhar.
            break;
        }
    }
    log_evento(json!({"evento": "entrada_stdin_fechada", "assento": assento}));
}

/// Traduz o `ClientMessage` que o agente mandou na `Resposta` que
/// `HumanAgent` entende. `None` quando a mensagem não é resposta nenhuma
/// (start/pause/resume/step, que não fazem sentido aqui — a mesa já está
/// rodando sozinha) ou quando é um `armStop` para o assento errado.
fn converter_mensagem(msg: ClientMessage, assento_manual: usize) -> Option<Resposta> {
    match msg {
        ClientMessage::Choice { seq, index } => Some(Resposta::Escolha { seq, index }),
        ClientMessage::DeclareAttack { seq, assignments } => {
            Some(Resposta::Ataque { seq, assignments })
        }
        ClientMessage::DeclareBlock { seq, assignments } => {
            Some(Resposta::Bloqueio { seq, assignments })
        }
        ClientMessage::ArmStop { seat, step, armed } => {
            if seat != assento_manual {
                // Mesma guarda que `routes.rs` aplica no caminho WebSocket
                // (defeito 11 de `human.rs`): um cliente só arma parada no
                // PRÓPRIO assento. Aqui só existe um assento manual, então
                // qualquer outro valor é o agente errando o próprio número.
                log_evento(json!({
                    "evento": "arm_stop_recusado",
                    "pedido_para_assento": seat,
                    "assento_manual": assento_manual,
                }));
                return None;
            }
            Some(Resposta::ArmarParada { passo: step, armar: armed })
        }
        ClientMessage::Start { .. } | ClientMessage::Pause | ClientMessage::Resume | ClientMessage::Step => {
            log_evento(json!({
                "evento": "mensagem_ignorada",
                "motivo": "mesa-manual não usa start/pause/resume/step — a mesa já está rodando sozinha",
            }));
            None
        }
    }
}

fn log_resposta_enviada(assento: usize, resposta: &Resposta) {
    let corpo = match resposta {
        Resposta::Escolha { seq, index } => json!({"tipo": "escolha", "seq": seq, "index": index}),
        Resposta::Ataque { seq, assignments } => {
            json!({"tipo": "ataque", "seq": seq, "assignments": assignments})
        }
        Resposta::Bloqueio { seq, assignments } => {
            json!({"tipo": "bloqueio", "seq": seq, "assignments": assignments})
        }
        Resposta::ArmarParada { passo, armar } => {
            json!({"tipo": "armar_parada", "passo": passo, "armar": armar})
        }
    };
    log_evento(json!({"evento": "resposta_enviada", "assento": assento, "modo": "manual", "corpo": corpo}));
}

/// Uma linha de log DESTE binário — nunca do motor. Prefixo `LOG ` para um
/// leitor separar de `FRAME ` sem precisar desserializar as duas coisas para
/// descobrir qual é qual.
///
/// `unwrap_or_else` no lugar de `expect`: nenhum dos valores que este binário
/// loga tem NaN, chave não-string ou ciclo — não deveria falhar nunca — mas
/// se falhar mesmo assim, um log vazio é preferível a um pânico dentro de uma
/// função de log (regra 3: nada de pânico escondido fora de teste).
fn log_evento(valor: serde_json::Value) {
    let linha = serde_json::to_string(&valor).unwrap_or_else(|_| "{}".to_string());
    println!("LOG {linha}");
    let _ = io::stdout().flush();
}

fn imprimir_frame(frame: &ServerFrame) {
    match serde_json::to_string(frame) {
        Ok(linha) => println!("FRAME {linha}"),
        Err(err) => log_evento(json!({"evento": "frame_nao_serializou", "erro": err.to_string()})),
    }
    let _ = io::stdout().flush();
}

// ---------------------------------------------------------------------------
// Assentos: "manual" ou o nome de um bot, e qual dos dois vira o de verdade
// ---------------------------------------------------------------------------

/// Um token de `--assentos` já decomposto: quer ser manual ou não, e qual bot
/// usar — como o bot pedido (`"heuristic"`) quando não é manual, ou como a
/// RESERVA do humano (`"manual"` ou `"manual:greedy"`) quando é.
struct AssentoPedido {
    manual: bool,
    bot: String,
}

/// Decompõe um token de `--assentos`. `"manual"` sozinho usa
/// `BOT_RESERVA_PADRAO` como reserva; `"manual:<bot>"` escolhe a reserva.
/// Qualquer outra coisa é um nome de bot cru — desconhecido cai no padrão do
/// servidor dentro de `SeededBot::with_kind` (`bot.rs`), então não há entrada
/// inválida aqui, só entrada ignorada mais adiante.
fn parse_assento(token: &str) -> AssentoPedido {
    let (cabeca, resto) = match token.split_once(':') {
        Some((a, b)) => (a, Some(b)),
        None => (token, None),
    };
    if cabeca.eq_ignore_ascii_case("manual") {
        AssentoPedido { manual: true, bot: resto.unwrap_or(BOT_RESERVA_PADRAO).to_string() }
    } else {
        AssentoPedido { manual: false, bot: token.to_string() }
    }
}

/// Qual assento pedido como `"manual"` vira o manual de VERDADE — ligado ao
/// canal, lido de stdin. `sim::run_table_blocking` só aceita `Option<
/// LigacaoHumana>` (um só), então só o PRIMEIRO pedido ganha; os demais
/// (se houver) ficam registrados como bot na hora de montar os assentos —
/// nunca em silêncio: `main` já logou (`elenco`) o resultado real, e aqui
/// avisamos o motivo.
fn escolher_assento_manual(pedidos: &[AssentoPedido]) -> Option<usize> {
    let manuais: Vec<usize> =
        pedidos.iter().enumerate().filter(|(_, p)| p.manual).map(|(i, _)| i).collect();
    if manuais.len() > 1 {
        log_evento(json!({
            "evento": "aviso_multiplos_manuais_pedidos",
            "pedidos": manuais,
            "assento_manual_de_verdade": manuais[0],
            "motivo": "sim::run_table_blocking aceita um único `Option<LigacaoHumana>`; \
                       os demais assentos pedidos como manual viram bot rotulado (ver `elenco`)",
        }));
    }
    manuais.first().copied()
}

// ---------------------------------------------------------------------------
// Decks: id/nome do catálogo embutido, ou caminho de um arquivo de decklist
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct DeckResolvido {
    nome: String,
    biblioteca: Vec<CardDefId>,
    comandante: Option<CardDefId>,
}

/// `token` é um caminho de arquivo existente (decklist em texto, ver
/// `ler_decklist`) ou o id/nome de um deck do catálogo embutido
/// (`catalog::load`, os mesmos que `/api/decks` lista). Arquivo sempre vence
/// quando os dois colidem — um deck do catálogo nunca se chama igual a um
/// caminho de arquivo válido no disco de quem roda o comando.
fn resolver_deck(
    token: &str,
    db: &CardDatabase,
    catalogo: &[DeckInfo],
) -> Result<DeckResolvido, String> {
    let caminho = Path::new(token);
    if caminho.is_file() {
        return ler_decklist(caminho, token, db);
    }
    catalogo
        .iter()
        .find(|d| d.id.eq_ignore_ascii_case(token) || d.name.eq_ignore_ascii_case(token))
        .map(|d| DeckResolvido {
            nome: d.name.clone(),
            biblioteca: d.cards.clone(),
            comandante: d.commander_id,
        })
        .ok_or_else(|| {
            let ids: Vec<&str> = catalogo.iter().map(|d| d.id.as_str()).collect();
            format!("não é um arquivo existente nem um deck do catálogo (ids conhecidos: {})", ids.join(", "))
        })
}

/// Decklist em texto simples: uma carta por linha, `"N Nome"` ou `"NxNome"`
/// ou só `"Nome"` (quantidade 1). `#` inicia comentário; linha em branco é
/// ignorada. `Commander: Nome` (sem diferenciar caixa) declara o comandante —
/// ele SAI da biblioteca, exatamente como `catalog::DeckInfo::cards` também
/// não inclui o comandante (CR 903.6).
///
/// Falha ALTO na primeira carta que o catálogo não conhece, com arquivo e
/// número da linha — igual ao princípio de `catalog::load`: uma carta errada
/// escondida em silêncio vira "por que meu deck tem 98 cartas" três telas
/// depois, bem mais longe da causa.
fn ler_decklist(caminho: &Path, token: &str, db: &CardDatabase) -> Result<DeckResolvido, String> {
    let texto =
        std::fs::read_to_string(caminho).map_err(|err| format!("não consegui ler {}: {err}", caminho.display()))?;
    let nome = caminho.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| token.to_string());

    let mut biblioteca = Vec::new();
    let mut comandante = None;
    for (numero, bruta) in texto.lines().enumerate() {
        let linha = bruta.trim();
        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }
        if let Some(resto) = strip_prefixo_comandante(linha) {
            let nome_carta = resto.trim();
            let id = db.id_by_name(nome_carta).ok_or_else(|| {
                format!("{}:{}: comandante '{nome_carta}' não existe no catálogo", caminho.display(), numero + 1)
            })?;
            comandante = Some(id);
            continue;
        }
        let (quantidade, nome_carta) = separar_quantidade(linha);
        let id = db.id_by_name(nome_carta).ok_or_else(|| {
            format!("{}:{}: carta '{nome_carta}' não existe no catálogo", caminho.display(), numero + 1)
        })?;
        for _ in 0..quantidade {
            biblioteca.push(id);
        }
    }
    Ok(DeckResolvido { nome, biblioteca, comandante })
}

/// `Some(resto)` quando a linha começa com `"commander:"`/`"comandante:"`,
/// sem diferenciar caixa. Usa `to_ascii_lowercase` (que preserva o tamanho em
/// BYTES de cada caractere — só letras ASCII mudam, e mudam 1 byte por 1
/// byte) para achar o prefixo, e depois `str::get` — nunca indexação direta —
/// para cortar `linha`: mesmo que a suposição acima estivesse errada, `get`
/// devolve `None` em vez de entrar em pânico no meio de um caractere
/// multibyte.
fn strip_prefixo_comandante(linha: &str) -> Option<&str> {
    let baixo = linha.to_ascii_lowercase();
    for prefixo in ["commander:", "comandante:"] {
        if baixo.starts_with(prefixo) {
            return linha.get(prefixo.len()..);
        }
    }
    None
}

/// `"4 Mountain"`, `"4x Mountain"` ou só `"Mountain"` (quantidade 1).
fn separar_quantidade(linha: &str) -> (u32, &str) {
    if let Some((cabeca, resto)) = linha.split_once(char::is_whitespace) {
        let cabeca = cabeca.trim_end_matches(['x', 'X']);
        if let Ok(quantidade) = cabeca.parse::<u32>() {
            return (quantidade.max(1), resto.trim());
        }
    }
    (1, linha)
}

// ---------------------------------------------------------------------------
// Argumentos de linha de comando
// ---------------------------------------------------------------------------

struct Args {
    decks: Vec<String>,
    assentos: Vec<String>,
    seed: u64,
    formato: Format,
    observer: Option<Observer>,
}

impl Args {
    fn uso() -> &'static str {
        "uso: mesa-manual --decks <d1,d2,...> --assentos <manual|manual:bot|nome-do-bot,...> \
         --seed <n> [--formato commander] [--observer spectator|omniscient|<assento>]\n\n\
         cada item de --decks é um caminho de arquivo de decklist OU o id/nome de um deck \
         do catálogo embutido (mesmos de /api/decks).\n\
         --decks e --assentos precisam ter o mesmo tamanho, entre 2 e 4."
    }

    fn parse(it: impl Iterator<Item = String>) -> Result<Args, String> {
        let mut it = it.peekable();
        let mut decks = None;
        let mut assentos = None;
        let mut seed = None;
        let mut formato = Format::Commander;
        let mut observer = None;

        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--decks" => decks = Some(valor(&mut it, "--decks")?),
                "--assentos" => assentos = Some(valor(&mut it, "--assentos")?),
                "--seed" => {
                    let v = valor(&mut it, "--seed")?;
                    seed = Some(v.parse::<u64>().map_err(|_| format!("--seed precisa de um número, veio '{v}'"))?);
                }
                "--formato" => {
                    let v = valor(&mut it, "--formato")?;
                    formato = Format::from_slug(&v).ok_or_else(|| format!("formato desconhecido: '{v}'"))?;
                }
                "--observer" => {
                    let v = valor(&mut it, "--observer")?;
                    observer = Some(parse_observer(&v)?);
                }
                "--help" | "-h" => {
                    println!("{}", Args::uso());
                    std::process::exit(0);
                }
                other => return Err(format!("argumento desconhecido: {other}")),
            }
        }

        let decks = separar_lista(&decks.ok_or("--decks é obrigatório")?);
        let assentos = separar_lista(&assentos.ok_or("--assentos é obrigatório")?);
        let seed = seed.ok_or("--seed é obrigatório")?;

        if decks.len() != assentos.len() {
            return Err(format!(
                "--decks tem {} entrada(s) e --assentos tem {}; precisam ser iguais",
                decks.len(),
                assentos.len()
            ));
        }
        if !(MIN_SEATS..=MAX_SEATS).contains(&decks.len()) {
            return Err(format!("mesa pede de {MIN_SEATS} a {MAX_SEATS} assentos; veio com {}", decks.len()));
        }

        Ok(Args { decks, assentos, seed, formato, observer })
    }
}

fn valor(it: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    it.next().ok_or_else(|| format!("{flag} precisa de um valor"))
}

fn separar_lista(bruto: &str) -> Vec<String> {
    bruto.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn parse_observer(v: &str) -> Result<Observer, String> {
    match v.to_ascii_lowercase().as_str() {
        "spectator" | "espectador" => Ok(Observer::Spectator),
        "omniscient" | "onisciente" => Ok(Observer::Omniscient),
        outro => outro
            .parse::<usize>()
            .map(|indice| Perspective::for_seat(indice).observer())
            .map_err(|_| format!("observer inválido: '{v}' (use spectator, omniscient ou um índice de assento)")),
    }
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste é idiomático: o teste PRECISA explodir quando
    // a premissa falha. O atributo é interno ao módulo de teste, e não do
    // arquivo, para o código de produção acima seguir coberto pelo lint —
    // mesmo padrão do resto do crate (`human.rs`, `sim.rs`, `catalog.rs`).
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::event::{Defender, Step};
    use mtg_core::ids::{ObjectId, PlayerId};

    #[test]
    fn quantidade_aceita_numero_x_ou_nada() {
        assert_eq!(separar_quantidade("4 Mountain"), (4, "Mountain"));
        assert_eq!(separar_quantidade("4x Mountain"), (4, "Mountain"));
        assert_eq!(separar_quantidade("4X Mountain"), (4, "Mountain"));
        assert_eq!(separar_quantidade("Sol Ring"), (1, "Sol Ring"));
        // Borda: quantidade zero não pode zerar a carta da lista — "0 Sol
        // Ring" ainda é UMA linha pedindo a carta, não uma forma de excluir.
        assert_eq!(separar_quantidade("0 Sol Ring"), (1, "Sol Ring"));
    }

    #[test]
    fn comandante_ignora_caixa_e_nao_mexe_em_linha_comum() {
        assert_eq!(strip_prefixo_comandante("Commander: Emmara"), Some(" Emmara"));
        assert_eq!(strip_prefixo_comandante("comandante: Emmara"), Some(" Emmara"));
        assert_eq!(strip_prefixo_comandante("COMANDANTE:Emmara"), Some("Emmara"));
        assert_eq!(strip_prefixo_comandante("Sol Ring"), None);
        // Borda: string vazia não pode fazer `starts_with`/`get` entrar em
        // pânico.
        assert_eq!(strip_prefixo_comandante(""), None);
    }

    #[test]
    fn assento_manual_sozinho_usa_reserva_padrao_e_com_dois_pontos_escolhe() {
        let a = parse_assento("manual");
        assert!(a.manual);
        assert_eq!(a.bot, BOT_RESERVA_PADRAO);

        let b = parse_assento("manual:greedy");
        assert!(b.manual);
        assert_eq!(b.bot, "greedy");

        let c = parse_assento("heuristic");
        assert!(!c.manual);
        assert_eq!(c.bot, "heuristic");
    }

    #[test]
    fn so_o_primeiro_manual_pedido_vira_manual_de_verdade() {
        let pedidos = vec![
            parse_assento("heuristic"),
            parse_assento("manual"),
            parse_assento("manual"),
            parse_assento("random"),
        ];
        assert_eq!(escolher_assento_manual(&pedidos), Some(1));

        // Borda: ninguém pediu manual — mesa 100% bot é uma mesa válida.
        let so_bots = vec![parse_assento("heuristic"), parse_assento("random")];
        assert_eq!(escolher_assento_manual(&so_bots), None);
    }

    #[test]
    fn deck_desconhecido_nao_e_arquivo_nem_catalogo() {
        let db = CardDatabase::default();
        let erro = resolver_deck("isto-nao-existe-em-lugar-nenhum", &db, &[]).unwrap_err();
        assert!(erro.contains("não é um arquivo"), "mensagem devia explicar o motivo: {erro}");
    }

    #[test]
    fn decklist_de_arquivo_falha_alto_na_primeira_carta_desconhecida() {
        // Catálogo vazio de propósito: TODA carta é desconhecida, então o
        // primeiro nome já derruba a carga — é a borda que o formato do
        // arquivo permite (nome errado) e o caminho feliz nunca exercita.
        let db = CardDatabase::default();
        let caminho = std::env::temp_dir().join("mesa-manual-teste-decklist.txt");
        std::fs::write(&caminho, "Commander: Alguém Lendário\n4 Mountain\nSol Ring\n")
            .expect("escrever arquivo temporário de teste");

        let erro = resolver_deck(caminho.to_str().expect("caminho utf-8"), &db, &[]).unwrap_err();
        let _ = std::fs::remove_file(&caminho);

        assert!(erro.contains("Alguém Lendário"), "erro devia citar a carta que falhou: {erro}");
        assert!(erro.contains(":1:"), "erro devia citar a linha 1 (o comandante): {erro}");
    }

    #[test]
    fn observer_aceita_palavra_ou_indice_de_assento() {
        assert_eq!(parse_observer("spectator"), Ok(Observer::Spectator));
        assert_eq!(parse_observer("Omniscient"), Ok(Observer::Omniscient));
        assert_eq!(parse_observer("0"), Ok(Observer::Player(PlayerId(0))));
        assert!(parse_observer("não-é-nada-disso").is_err());
    }

    #[test]
    fn conversao_de_mensagem_cobre_escolha_combate_e_recusa_de_arm_stop_alheio() {
        assert!(matches!(
            converter_mensagem(ClientMessage::Choice { seq: 1, index: 2 }, 0),
            Some(Resposta::Escolha { seq: 1, index: 2 })
        ));

        let ataque = ClientMessage::DeclareAttack {
            seq: 5,
            assignments: vec![(ObjectId(10), Defender::Player(PlayerId(1)))],
        };
        assert!(matches!(converter_mensagem(ataque, 0), Some(Resposta::Ataque { seq: 5, .. })));

        // Borda: `armStop` pedido para o assento de OUTRO jogador é recusado,
        // não aplicado ao assento manual por engano.
        //
        // `Resposta` não deriva `PartialEq` (`human.rs`, fora dos arquivos
        // desta tarefa), então a comparação é por `matches!`/`is_none`, não
        // por `assert_eq!`.
        let arm_stop_alheio = ClientMessage::ArmStop { seat: 3, step: Step::DeclareAttackers, armed: true };
        assert!(converter_mensagem(arm_stop_alheio, 0).is_none());

        let arm_stop_proprio = ClientMessage::ArmStop { seat: 0, step: Step::DeclareAttackers, armed: true };
        assert!(matches!(
            converter_mensagem(arm_stop_proprio, 0),
            Some(Resposta::ArmarParada { armar: true, .. })
        ));

        assert!(converter_mensagem(ClientMessage::Pause, 0).is_none());
    }
}

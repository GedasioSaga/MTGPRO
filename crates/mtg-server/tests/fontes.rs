#![allow(clippy::unwrap_used, clippy::expect_used)]
//! EDHREC e MTGJSON sem internet: os parsers contra JSON real cortado
//! (`tests/fixtures/fontes/`, baixado em 02/12/2026) e o serviço (cópia
//! fresca → rede → cópia velha) com um buscador falso.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mtg_server::fontes::edhrec::{self, CartaPopular};
use mtg_server::fontes::mtgjson::{self, Arquivo};
use mtg_server::fontes::rede::{Buscador, FalhaDeFonte, PaginaEdhrec, Recurso};
use mtg_server::fontes::slug::Slug;
use mtg_server::fontes::{cache, CartaComQuantidade, FalhaDoPedido, Fontes};

const KRENKO: &str = include_str!("fixtures/fontes/edhrec-comandante-krenko.json");
const KRENKO_MEDIO: &str = include_str!("fixtures/fontes/edhrec-deck-medio-krenko.json");
const PARCEIROS: &str = include_str!("fixtures/fontes/edhrec-comandante-parceiros.json");
const REDIRECIONA: &str = include_str!("fixtures/fontes/edhrec-redirecionamento.json");
const LISTA: &str = include_str!("fixtures/fontes/mtgjson-decklist.json");
const JUMP_SCARE: &str = include_str!("fixtures/fontes/mtgjson-deck-jumpscare.json");
const FEDERATION: &str = include_str!("fixtures/fontes/mtgjson-deck-federation.json");

const DIA: u64 = 86_400;
/// 2026-12-02T00:00:00Z
const AGORA: u64 = 1_796_169_600;

fn slug(texto: &str) -> Slug {
    Slug::novo(texto).unwrap()
}

fn pagina(json: &str) -> serde_json::Value {
    edhrec::ler(json.as_bytes()).unwrap()
}

fn carta<'a>(cartas: &'a [CartaPopular], nome: &str) -> &'a CartaPopular {
    cartas.iter().find(|c| c.nome == nome).unwrap_or_else(|| panic!("{nome} não está na lista"))
}

fn quantidade(cartas: &[CartaComQuantidade], nome: &str) -> Option<u32> {
    cartas.iter().find(|c| c.nome == nome).map(|c| c.quantidade)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

// ---------------------------------------------------------------------------
// Parsers, com JSON real
// ---------------------------------------------------------------------------

#[test]
fn comandante_krenko_tem_inclusao_sinergia_e_categoria() {
    let krenko = slug("krenko-mob-boss");
    let p = edhrec::interpretar_comandante(&pagina(KRENKO), &krenko, "krenko").unwrap();
    assert_eq!(p.comandante, "Krenko, Mob Boss");
    assert_eq!(p.slug, "krenko-mob-boss");
    assert_eq!(p.decks, Some(45_515));

    let naked = carta(&p.cartas, "The Naked Time");
    assert_eq!(naked.categoria, "New Cards");
    assert!(perto(naked.inclusao, 25.0 / 3033.0), "{}", naked.inclusao);
    assert!(perto(naked.sinergia.unwrap(), -0.000_889_228_237_775_789_2));

    let warchief = carta(&p.cartas, "Goblin Warchief");
    assert_eq!(warchief.categoria, "Top Cards");
    assert!(perto(warchief.inclusao, 39_815.0 / 45_515.0));

    // MDFC em duas seções: aparece uma vez, na primeira.
    assert_eq!(p.cartas.iter().filter(|c| c.nome == "Valakut Awakening").count(), 1);
    assert_eq!(carta(&p.cartas, "Valakut Awakening").categoria, "Instants");
    assert_eq!(carta(&p.cartas, "Mountain").categoria, "Lands");
    // 2 + 2 + 2 + 3 + 3 linhas, menos o Valakut repetido.
    assert_eq!(p.cartas.len(), 11);
    assert!(p.cartas.iter().all(|c| (0.0..=1.0).contains(&c.inclusao)));
}

#[test]
fn deck_medio_krenko_soma_as_cartas_sem_o_comandante() {
    let d = edhrec::interpretar_deck_medio(&pagina(KRENKO_MEDIO), "krenko").unwrap();
    assert_eq!(d.comandante, "Krenko, Mob Boss");
    assert_eq!(quantidade(&d.cartas, "Mountain"), Some(30));
    assert_eq!(quantidade(&d.cartas, "Battle Cry Goblin"), Some(1));
    assert_eq!(quantidade(&d.cartas, "Krenko, Mob Boss"), None);
    // Fixture: 6 terrenos (35 cópias) + 3 criaturas + 2 mágicas instantâneas.
    assert_eq!(d.cartas.len(), 11);
    assert_eq!(d.cartas.iter().map(|c| c.quantidade).sum::<u32>(), 40);
}

#[test]
fn par_de_parceiros_usa_o_nome_do_edhrec() {
    let par = slug("thrasios-triton-hero-tymna-the-weaver");
    let p = edhrec::interpretar_comandante(&pagina(PARCEIROS), &par, "x").unwrap();
    assert_eq!(p.comandante, "Thrasios, Triton Hero // Tymna the Weaver");
    assert_eq!(p.decks, Some(11_607));
    assert_eq!(p.cartas.len(), 2);
}

#[test]
fn redirecionamento_so_vale_na_mesma_pasta() {
    let r = pagina(REDIRECIONA);
    assert_eq!(
        edhrec::redirecionamento(&r, PaginaEdhrec::Comandante),
        Some(Some(slug("thrasios-triton-hero-tymna-the-weaver")))
    );
    assert_eq!(edhrec::redirecionamento(&r, PaginaEdhrec::DeckMedio), Some(None));
    assert_eq!(edhrec::redirecionamento(&pagina(KRENKO), PaginaEdhrec::Comandante), None);
    let fora = pagina(r#"{"redirect": "https://outro-host.com/commanders/x"}"#);
    assert_eq!(edhrec::redirecionamento(&fora, PaginaEdhrec::Comandante), Some(None));
}

#[test]
fn lista_de_precons_so_commander_e_mais_recentes_primeiro() {
    let lista = mtgjson::interpretar_lista(LISTA.as_bytes()).unwrap();
    let arquivos: Vec<&str> = lista.decks.iter().map(|d| d.arquivo.como_str()).collect();
    assert_eq!(
        arquivos,
        [
            "FederationFleet_TRC",
            "FederationFleetCollectorSEdition_TRC",
            "KlingonFury_TRC",
            "JumpScare_DSC",
            "CovenCounters_MIC",
        ]
    );
    let primeiro = &lista.decks[0];
    assert_eq!(primeiro.nome, "Federation Fleet");
    assert_eq!(primeiro.colecao, "TRC");
    assert_eq!(primeiro.data, "2026-11-13");
}

#[test]
fn precon_com_dupla_face_traz_o_nome_completo() {
    let arquivo = Arquivo::novo("JumpScare_DSC").unwrap();
    let d = mtgjson::interpretar_deck(JUMP_SCARE.as_bytes(), &arquivo).unwrap();
    assert_eq!(d.nome, "Jump Scare!");
    assert_eq!(d.comandantes, ["Zimone, Mystery Unraveler"]);
    assert_eq!(quantidade(&d.cartas, "Experimental Lab // Staff Room"), Some(1));
    assert_eq!(quantidade(&d.cartas, "Beanstalk Giant // Fertile Footsteps"), Some(1));
    assert_eq!(d.cartas.len(), 5);
}

#[test]
fn precon_soma_o_basico_listado_em_duas_linhas() {
    let arquivo = Arquivo::novo("FederationFleet_TRC").unwrap();
    let d = mtgjson::interpretar_deck(FEDERATION.as_bytes(), &arquivo).unwrap();
    assert_eq!(d.comandantes, ["Jean-Luc Picard, Luminary"]);
    assert_eq!(quantidade(&d.cartas, "Island"), Some(5));
    assert_eq!(quantidade(&d.cartas, "Plains"), Some(4));
    assert_eq!(d.cartas.len(), 4);
}

// ---------------------------------------------------------------------------
// Bordas: campo faltando, tipo errado, formato mudado
// ---------------------------------------------------------------------------

#[test]
fn comandante_tolera_campo_faltando_e_tipo_errado() {
    let json = r#"{"container": {"json_dict": {
        "card": {"name": "X", "num_decks": "muitos"},
        "cardlists": [
            {"cardviews": [
                {"name": "A", "num_decks": 5},
                {"name": null},
                {"synergy": 0.5},
                {"name": "B", "num_decks": 10, "potential_decks": 0, "synergy": 7}
            ]},
            {"header": "Lands", "cardviews": "não é lista"},
            "nem é objeto"
        ]}}}"#;
    let p = edhrec::interpretar_comandante(&pagina(json), &slug("x"), "x").unwrap();
    assert_eq!(p.decks, None);
    assert_eq!(p.cartas.len(), 2);
    let a = carta(&p.cartas, "A");
    assert_eq!((a.inclusao, a.sinergia, a.categoria.as_str()), (0.0, None, "Outras"));
    let b = carta(&p.cartas, "B");
    assert_eq!((b.inclusao, b.sinergia), (0.0, Some(1.0)));

    // Sem `container.json_dict`, o formato mudou: é erro, não lista vazia.
    assert!(edhrec::interpretar_comandante(&pagina("{}"), &slug("x"), "x").is_err());
    assert!(edhrec::interpretar_comandante(&pagina("[1, 2]"), &slug("x"), "x").is_err());
    assert!(edhrec::ler(b"<?xml version=\"1.0\"?><Error/>").is_err());
    assert!(edhrec::ler(b"").is_err());
}

#[test]
fn deck_medio_sem_deck_cards_le_o_rotulo() {
    let json = r#"{"deck": {"commander": ["K"]}, "container": {"json_dict": {"cardlists": [
        {"cardviews": [{"name": "Mountain", "label": "30 Mountain"}, {"name": "K", "label": "K"},
                       {"name": "Sol Ring", "label": "Sol Ring"}]}]}}}"#;
    let d = edhrec::interpretar_deck_medio(&pagina(json), "pedido").unwrap();
    assert_eq!(d.comandante, "K");
    assert_eq!(quantidade(&d.cartas, "Mountain"), Some(30));
    assert_eq!(quantidade(&d.cartas, "Sol Ring"), Some(1));
    assert_eq!(quantidade(&d.cartas, "K"), None);
    assert!(edhrec::interpretar_deck_medio(&pagina(r#"{"header": "x"}"#), "x").is_err());
}

#[test]
fn deck_do_mtgjson_tolera_linha_estranha() {
    let arquivo = Arquivo::novo("Teste_X").unwrap();
    let json = r#"{"data": {"commander": [], "displayCommander": [{"name": "Cmd"}],
        "mainBoard": [
            {"name": "Sem Count"},
            {"name": "Negativa", "count": -1},
            {"faceName": "Só a Face", "count": 2},
            {"name": "A // B", "faceName": "A", "side": "a", "count": 1},
            {"name": "A // B", "faceName": "B", "side": "b", "count": 1},
            {"name": "", "count": 4},
            7
        ]}}"#;
    let d = mtgjson::interpretar_deck(json.as_bytes(), &arquivo).unwrap();
    assert_eq!(d.nome, "Teste_X");
    assert_eq!(d.comandantes, ["Cmd"]);
    assert_eq!(quantidade(&d.cartas, "Sem Count"), Some(1));
    assert_eq!(quantidade(&d.cartas, "Negativa"), None);
    assert_eq!(quantidade(&d.cartas, "Só a Face"), Some(2));
    assert_eq!(quantidade(&d.cartas, "A // B"), Some(1));
    assert_eq!(d.cartas.len(), 3);

    assert!(mtgjson::interpretar_deck(br#"{"data": {"mainBoard": []}}"#, &arquivo).is_err());
    assert!(mtgjson::interpretar_deck(b"{}", &arquivo).is_err());
    assert!(mtgjson::interpretar_lista(br#"{"data": "x"}"#).is_err());
    assert!(mtgjson::interpretar_lista(br#"{"data": [{"type": "Theme Deck", "fileName": "A"}]}"#).is_err());
    // fileName com ponto ou barra não entra na lista (não vira URL nem caminho).
    let lista = mtgjson::interpretar_lista(
        br#"{"data": [{"type": "Commander Deck", "fileName": "../x"},
                      {"type": "Commander Deck", "fileName": "Bom_ABC"}]}"#,
    )
    .unwrap();
    assert_eq!(lista.decks.len(), 1);
    assert_eq!(lista.decks[0].nome, "Bom_ABC");
    assert_eq!(lista.decks[0].data, "");
}

// ---------------------------------------------------------------------------
// Serviço: cópia fresca, rede, cópia velha
// ---------------------------------------------------------------------------

/// Buscador falso: responde pelo URL; `offline` derruba tudo.
#[derive(Default)]
struct Falso {
    respostas: HashMap<String, Vec<u8>>,
    offline: AtomicBool,
    chamadas: Mutex<Vec<String>>,
}

impl Falso {
    fn com(mut self, url: &str, corpo: &str) -> Falso {
        self.respostas.insert(url.to_string(), corpo.as_bytes().to_vec());
        self
    }

    fn chamadas(&self) -> Vec<String> {
        self.chamadas.lock().unwrap().clone()
    }
}

impl Buscador for Falso {
    fn buscar(&self, recurso: &Recurso) -> Result<Vec<u8>, FalhaDeFonte> {
        let url = recurso.url();
        self.chamadas.lock().unwrap().push(url.clone());
        if self.offline.load(Ordering::SeqCst) {
            return Err(FalhaDeFonte::Indisponivel("rede caiu (teste)".to_string()));
        }
        self.respostas.get(&url).cloned().ok_or(FalhaDeFonte::NaoEncontrado)
    }
}

const URL_KRENKO: &str = "https://json.edhrec.com/pages/commanders/krenko-mob-boss.json";
const URL_KRENKO_MEDIO: &str = "https://json.edhrec.com/pages/average-decks/krenko-mob-boss.json";
const URL_LISTA: &str = "https://mtgjson.com/api/v5/DeckList.json";
const URL_FEDERATION: &str = "https://mtgjson.com/api/v5/decks/FederationFleet_TRC.json";

/// Pasta temporária própria do teste, apagada no começo e no fim.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        let dir = std::env::temp_dir().join(format!("mtgpro-fontes-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Pasta(dir)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fontes(pasta: &Pasta, falso: &Arc<Falso>) -> Fontes {
    Fontes::nova(pasta.0.clone(), Arc::clone(falso) as Arc<dyn Buscador>)
}

#[test]
fn baixa_uma_vez_e_depois_serve_da_copia() {
    let pasta = Pasta::nova("fresca");
    let falso = Arc::new(Falso::default().com(URL_KRENKO, KRENKO));
    let f = fontes(&pasta, &falso);

    let primeira = f.comandante("Krenko, Mob Boss", AGORA).unwrap();
    assert!(!primeira.da_cache);
    assert_eq!(primeira.atualizado_em, "2026-12-02T00:00:00Z");
    assert!(pasta.0.join("edhrec").join("commanders").join("krenko-mob-boss.json").is_file());

    let segunda = f.comandante("  krenko,   MOB boss ", AGORA + 6 * DIA).unwrap();
    assert!(segunda.da_cache);
    assert_eq!(segunda.atualizado_em, "2026-12-02T00:00:00Z");
    assert_eq!(segunda.dados, primeira.dados);
    assert_eq!(falso.chamadas(), [URL_KRENKO]);
}

#[test]
fn copia_vencida_rebaixa_e_sem_rede_serve_a_velha() {
    let pasta = Pasta::nova("velha");
    let falso = Arc::new(Falso::default().com(URL_KRENKO_MEDIO, KRENKO_MEDIO));
    let f = fontes(&pasta, &falso);
    f.deck_medio("Krenko, Mob Boss", AGORA).unwrap();

    // 8 dias depois, com rede: baixa de novo.
    let nova = f.deck_medio("Krenko, Mob Boss", AGORA + 8 * DIA).unwrap();
    assert!(!nova.da_cache);
    assert_eq!(falso.chamadas().len(), 2);

    // 16 dias depois, sem rede: a cópia de 8 dias atrás, marcada como cache.
    falso.offline.store(true, Ordering::SeqCst);
    let velha = f.deck_medio("Krenko, Mob Boss", AGORA + 16 * DIA).unwrap();
    assert!(velha.da_cache);
    assert_eq!(velha.atualizado_em, cache::iso8601(AGORA + 8 * DIA));
    assert_eq!(quantidade(&velha.dados.cartas, "Mountain"), Some(30));
}

#[test]
fn sem_rede_e_sem_copia_e_503_com_mensagem() {
    let pasta = Pasta::nova("sem-rede");
    let falso = Arc::new(Falso::default());
    falso.offline.store(true, Ordering::SeqCst);
    let f = fontes(&pasta, &falso);

    match f.comandante("Krenko, Mob Boss", AGORA) {
        Err(FalhaDoPedido::SemRede(m)) => {
            assert!(m.contains("Sem conexão com o EDHREC"), "{m}");
            assert!(m.contains("rede caiu (teste)"), "{m}");
        }
        outro => panic!("esperava SemRede, veio {outro:?}"),
    }
    assert!(matches!(f.precons(AGORA), Err(FalhaDoPedido::SemRede(_))));
    assert!(matches!(f.precon("FederationFleet_TRC", AGORA), Err(FalhaDoPedido::SemRede(_))));
}

#[test]
fn comandante_que_nao_existe_e_404_e_nome_invalido_e_400_sem_rede() {
    let pasta = Pasta::nova("404");
    let falso = Arc::new(Falso::default());
    let f = fontes(&pasta, &falso);

    match f.comandante("Ninguém Desse Nome", AGORA) {
        Err(FalhaDoPedido::NaoEncontrado(m)) => assert!(m.contains("ninguem-desse-nome"), "{m}"),
        outro => panic!("esperava NaoEncontrado, veio {outro:?}"),
    }
    assert_eq!(falso.chamadas().len(), 1);

    for ruim in ["", "   ", "&&& ,,,", &"a".repeat(301)] {
        assert!(matches!(f.comandante(ruim, AGORA), Err(FalhaDoPedido::Invalido(_))), "{ruim:?}");
        assert!(matches!(f.deck_medio(ruim, AGORA), Err(FalhaDoPedido::Invalido(_))), "{ruim:?}");
    }
    assert_eq!(falso.chamadas().len(), 1, "nome inválido não pode ir à rede");
}

#[test]
fn dupla_face_tenta_o_par_e_cai_na_frente() {
    let pasta = Pasta::nova("dupla-face");
    let url_frente = "https://json.edhrec.com/pages/commanders/esika-god-of-the-tree.json";
    let falso = Arc::new(Falso::default().com(url_frente, KRENKO));
    let f = fontes(&pasta, &falso);

    let p = f.comandante("Esika, God of the Tree // The Prismatic Bridge", AGORA).unwrap();
    assert_eq!(p.dados.slug, "esika-god-of-the-tree");
    assert_eq!(
        falso.chamadas(),
        [
            "https://json.edhrec.com/pages/commanders/esika-god-of-the-tree-the-prismatic-bridge.json",
            url_frente
        ]
    );
    // Depois, a cópia da frente atende sem rede.
    falso.offline.store(true, Ordering::SeqCst);
    assert!(f.comandante("Esika, God of the Tree // The Prismatic Bridge", AGORA).unwrap().da_cache);
}

#[test]
fn segue_um_redirecionamento_e_nao_entra_em_laco() {
    let pasta = Pasta::nova("redireciona");
    let url_par = "https://json.edhrec.com/pages/commanders/thrasios-triton-hero-tymna-the-weaver.json";
    let falso = Arc::new(Falso::default().com(URL_KRENKO, REDIRECIONA).com(url_par, PARCEIROS));
    let f = fontes(&pasta, &falso);

    let p = f.comandante("Krenko, Mob Boss", AGORA).unwrap();
    assert_eq!(p.dados.slug, "thrasios-triton-hero-tymna-the-weaver");
    assert_eq!(p.dados.comandante, "Thrasios, Triton Hero // Tymna the Weaver");
    assert_eq!(falso.chamadas(), [URL_KRENKO, url_par]);

    // Página que redireciona para si mesma: 404, sem laço.
    let pasta = Pasta::nova("laco");
    let laco = r#"{"redirect": "/commanders/krenko-mob-boss"}"#;
    let falso = Arc::new(Falso::default().com(URL_KRENKO, laco));
    let f = fontes(&pasta, &falso);
    assert!(matches!(f.comandante("Krenko, Mob Boss", AGORA), Err(FalhaDoPedido::NaoEncontrado(_))));
    assert_eq!(falso.chamadas().len(), 1);
}

#[test]
fn precon_so_baixa_arquivo_que_esta_na_lista() {
    let pasta = Pasta::nova("precon");
    let falso = Arc::new(Falso::default().com(URL_LISTA, LISTA).com(URL_FEDERATION, FEDERATION));
    let f = fontes(&pasta, &falso);

    let lista = f.precons(AGORA).unwrap();
    assert!(!lista.da_cache);
    assert_eq!(lista.dados.decks.len(), 5);

    let deck = f.precon("FederationFleet_TRC", AGORA).unwrap();
    assert_eq!(deck.dados.nome, "Federation Fleet");
    assert_eq!(falso.chamadas(), [URL_LISTA, URL_FEDERATION], "a lista veio da cópia");

    // Na lista, mas não é de Commander; fora da lista; e texto que não é nome de arquivo.
    assert!(matches!(f.precon("ArcanisSGuile_10E", AGORA), Err(FalhaDoPedido::NaoEncontrado(_))));
    assert!(matches!(f.precon("NaoExiste_XYZ", AGORA), Err(FalhaDoPedido::NaoEncontrado(_))));
    for ruim in ["", "../DeckList", "a.json", "a/b", "Dandân_SLD", &"A".repeat(121)] {
        assert!(matches!(f.precon(ruim, AGORA), Err(FalhaDoPedido::Invalido(_))), "{ruim:?}");
    }
    assert_eq!(falso.chamadas().len(), 2, "nenhum desses pode ir à rede");
}

#[test]
fn copia_corrompida_e_ignorada_e_falha_de_gravacao_nao_derruba() {
    let pasta = Pasta::nova("corrompida");
    let falso = Arc::new(Falso::default().com(URL_LISTA, LISTA));
    let f = fontes(&pasta, &falso);
    let arquivo = Recurso::ListaDePrecons.copia_em(&pasta.0);
    std::fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
    std::fs::write(&arquivo, b"{ isto nao e json").unwrap();

    let lista = f.precons(AGORA).unwrap();
    assert!(!lista.da_cache);
    assert_eq!(falso.chamadas().len(), 1);

    // Raiz do cache é um ARQUIVO: gravar falha, o pedido continua valendo.
    let pasta = Pasta::nova("raiz-arquivo");
    std::fs::write(&pasta.0, b"x").unwrap();
    let falso = Arc::new(Falso::default().com(URL_LISTA, LISTA));
    let f = fontes(&pasta, &falso);
    assert!(!f.precons(AGORA).unwrap().da_cache);
    let _ = std::fs::remove_file(&pasta.0);
}

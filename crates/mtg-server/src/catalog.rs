//! Carga do catálogo de cartas e dos decks jogáveis.
//!
//! A fonte é `mtg-cards`: os scripts em `cards/*.lua` viram `CardDatabase`, e
//! as listas de `mtg_cards::decks()` viram `DeckInfo`. Este módulo não define
//! carta nenhuma — se definisse, o servidor teria uma segunda verdade sobre o
//! que existe no jogo, e as duas divergiriam na primeira carta nova.
//!
//! `mtg-cards` resolve sozinho de onde ler (variável `MTG_CARDS_DIR`, o
//! diretório `cards/` do repositório, ou a cópia embutida no binário), então o
//! servidor roda tanto do checkout quanto de um binário solto.
use std::collections::HashSet;
use std::path::PathBuf;

use mtg_cards::{DeckList, Format};
use mtg_core::card::CardDatabase;
use mtg_core::ids::CardDefId;
use mtg_db::CardStore;
use mtg_format::ScryfallLegality;


/// Deck jogável: id estável (usado pelo cliente em `start`), metadados para
/// a UI e a lista de cartas na proporção em que entram na biblioteca.
pub struct DeckInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub colors: Vec<String>,
    /// Cartas que começam na biblioteca. Num deck de Commander são 99: o
    /// comandante começa na zona de comando (CR 903.6) e não entra aqui.
    pub cards: Vec<CardDefId>,
    /// Formato para o qual a lista foi montada. Não é o formato da partida —
    /// o cliente pode pedir a mesma lista em outro, e aí ela é revalidada.
    pub format: Format,
    /// CR 903.3 — nome do comandante declarado pela lista, se houver.
    pub commander: Option<String>,
    pub commander_id: Option<CardDefId>,
    /// A lista declarada, guardada inteira porque validar legalidade exige os
    /// NOMES das cartas (é assim que `mtg-format` consulta o Scryfall), e a
    /// expansão em `cards` já perdeu essa informação.
    pub list: DeckList,
}

/// Carrega catálogo e decks. Falha alto: subir o servidor com catálogo vazio
/// só adiaria o erro para o primeiro `start` do cliente, longe da causa.
pub fn load() -> Result<(CardDatabase, Vec<DeckInfo>), mtg_cards::LoadError> {
    let db = mtg_cards::build_database()?;

    let mut decks = Vec::new();
    for list in mtg_cards::all_decks() {
        // `expand` devolve `None` quando a lista cita carta fora do catálogo.
        // Pular em silêncio esconderia erro de digitação na lista, então o
        // deck inválido derruba a carga junto com o resto.
        let Some(cards) = list.expand(&db) else {
            return Err(mtg_cards::LoadError::Empty);
        };
        // Comandante citado e inexistente no catálogo é erro de lista, e some
        // silenciosamente se virar `None` — a carga inteira cai junto.
        let commander_id = match &list.commander {
            Some(name) => match db.id_by_name(name) {
                Some(id) => Some(id),
                None => return Err(mtg_cards::LoadError::Empty),
            },
            None => None,
        };
        decks.push(DeckInfo {
            id: slug(&list.name),
            name: list.name.clone(),
            description: list.description.clone(),
            colors: list.colors.iter().map(|c| c.letter().to_string()).collect(),
            cards,
            format: list.format,
            commander: list.commander.clone(),
            commander_id,
            list,
        });
    }

    Ok((db, decks))
}

/// Onde o catálogo amplo (Scryfall) vive. A resolução mora em `mtg-db`, e não
/// aqui, porque o `mtg-import` precisa da MESMA resposta — quando cada binário
/// tinha o seu padrão, a importação gravava num arquivo que o servidor nunca
/// abria. `:memory:` roda sem tocar disco (teste, sandbox).
pub fn db_path() -> PathBuf {
    mtg_db::default_db_path()
}

/// Índice de legalidade real (banimento e rotação do Scryfall), lido do mesmo
/// banco do catálogo.
///
/// `None` quando o banco não existe, não abre ou não tem nenhuma linha com
/// `legalities`. Isso é deliberado e o chamador precisa tratar: o índice
/// responde "ilegal" para toda carta que não conhece, então um índice vazio
/// reprovaria todo deck em todo formato e ninguém conseguiria iniciar partida.
pub fn load_legality(lua: &CardDatabase) -> Option<ScryfallLegality> {
    let path = db_path();
    if path.as_os_str() == ":memory:" || !path.is_file() {
        tracing::warn!(path = %path.display(), "sem banco do Scryfall — legalidade cai na estrutural");
        return None;
    }
    match ScryfallLegality::from_sqlite(&path) {
        Ok(index) if index.is_empty() => {
            tracing::warn!("banco sem coluna `legalities` preenchida — legalidade cai na estrutural");
            None
        }
        Ok(index) => {
            // Cartas curadas em Lua entram como conhecidas: o bulk descarta a
            // impressão digital-only de algumas delas, e sem isto reprovariam.
            let index = index.with_curated(lua);
            tracing::info!(
                cards = index.len(),
                curated = index.curated_len(),
                "índice de legalidade carregado"
            );
            Some(index)
        }
        Err(err) => {
            tracing::warn!(%err, "falha ao ler legalidade — caindo na validação estrutural");
            None
        }
    }
}

/// Abre o SQLite do catálogo, migra e semeia as cartas curadas em Lua.
///
/// Nunca derruba o servidor: sem banco em disco cai para um banco em memória,
/// e sem nem isso devolve `None` e as rotas de catálogo respondem 503. Perder
/// a navegação por 35 mil cartas é ruim; não subir a partida por causa disso
/// é pior, porque `/ws/match` não depende deste banco em nada.
pub fn open_store(lua: &CardDatabase) -> Option<CardStore> {
    let path = db_path();
    let store = if path.as_os_str() == ":memory:" {
        CardStore::open_in_memory()
    } else {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(err) = std::fs::create_dir_all(parent) {
                    tracing::warn!(%err, path = %parent.display(), "não deu para criar o diretório do banco");
                }
            }
        }
        CardStore::open(&path)
    };

    let store = match store {
        Ok(s) => s,
        Err(err) => {
            tracing::warn!(%err, path = %path.display(), "banco do catálogo indisponível — caindo para memória");
            match CardStore::open_in_memory() {
                Ok(s) => s,
                Err(err) => {
                    tracing::error!(%err, "SQLite em memória também falhou — catálogo desligado");
                    return None;
                }
            }
        }
    };

    // Semear DEPOIS do import é a ordem real e é segura: `seed_from` só toca a
    // linha de mesmo nome, nunca apaga o resto. Ver o comentário em
    // `mtg_db::CardStore::seed_from` para a regra de colisão de nome.
    match store.seed_from(lua) {
        Ok(n) => tracing::info!(cards = n, "catálogo curado semeado no SQLite"),
        Err(err) => tracing::warn!(%err, "falha ao semear o catálogo curado"),
    }

    // O número REAL do banco, não o das cartas curadas. Enquanto o servidor só
    // logava as 174 de Lua, uma importação gravada no arquivo errado passava
    // despercebida — o log dizia o mesmo com 174 e com 32.798 cartas.
    match store.stats() {
        Ok(stats) => tracing::info!(
            total = stats.total,
            playable = stats.playable,
            unsupported = stats.unsupported,
            sets = stats.by_set.len(),
            path = %path.display(),
            "catálogo SQLite pronto"
        ),
        Err(err) => tracing::warn!(%err, "não deu para contar o catálogo no SQLite"),
    }
    Some(store)
}

/// O catálogo que a MESA usa para jogar: as cartas curadas em Lua mais tudo
/// que o importador marcou `playable` no SQLite (`CardStore::load_playable`).
///
/// `load()` (acima) devolve só o Lua — a curadoria manual, hoje umas duas
/// centenas de cartas. O Editor de Deck e o navegador de cartas do
/// front-end enxergam um catálogo bem maior, o do SQLite (`open_store`),
/// com milhares de cartas que o importador conseguiu compilar para o motor.
/// Sem esta fusão, um baralho montado ali com uma dessas cartas "não existe
/// no catálogo" para a mesa — mesmo sendo jogável — porque `state.db`
/// nunca tinha ouvido falar dela. É o mesmo defeito que os binários de
/// desenvolvimento `mesa-manual` e `validar-decks` já contornam cada um com
/// a própria cópia desta função; esta é a versão que o SERVIDOR usa.
///
/// Em colisão de nome a curada em Lua vence: é a versão escrita e conferida
/// à mão. Nunca falha alto — sem SQLite disponível, ou com `load_playable`
/// indisponível, a mesa continua rodando só com o Lua, exatamente como hoje.
///
/// Ids ficam estáveis para quem já tinha um `CardDefId` calculado contra o
/// `lua` original: `reindex` numera pela posição no vetor, as cartas curadas
/// continuam sendo as primeiras (mesma ordem relativa) e só as vindas do
/// SQLite são anexadas depois — nenhum id que já existia muda de carta.
pub fn catalogo_de_partida(lua: CardDatabase) -> CardDatabase {
    let Some(store) = open_store(&lua) else {
        return lua;
    };
    let Ok(do_banco) = store.load_playable() else {
        return lua;
    };
    merge_catalog(lua, do_banco)
}

/// A fusão em si, separada de `catalogo_de_partida` só pelo I/O do SQLite —
/// a lógica de mesclar dois `CardDatabase` é pura, e testá-la não deve
/// depender de abrir banco nenhum (o resto do arquivo já tem um teste que
/// mexe em `MTG_DB_PATH`, e dois testes mexendo na mesma variável global é
/// corrida entre threads de teste, não cobertura a mais).
///
/// As faces alternativas das duas origens (`lua.faces` e `do_banco.faces`,
/// carta de transformar/dividida/MDFC/aventura) são preservadas pelo MESMO
/// caminho que `mtg_db::build_database` usa: presas pela POSIÇÃO no vetor
/// final antes do `reindex`, e só ligadas ao id definitivo (`set_faces`)
/// depois dele. `CardDatabase::new(cards)` sozinho zera `faces` — era isto
/// que fazia toda carta de duas faces jogável perder a face de trás para
/// sempre ao entrar na mesa, sem erro nem log (`CardDatabase::face` cai de
/// volta na face 0 em silêncio).
fn merge_catalog(lua: CardDatabase, do_banco: CardDatabase) -> CardDatabase {
    // (posição no vetor final, faces) — presos ANTES do `reindex` abaixo,
    // porque é ele quem decide o id definitivo de cada carta.
    let mut faces_por_posicao: Vec<(usize, mtg_core::card::FaceSet)> = Vec::new();
    let mut cards = lua.cards;
    for (posicao, carta) in cards.iter().enumerate() {
        if let Some(set) = lua.faces.get(&carta.id) {
            faces_por_posicao.push((posicao, set.clone()));
        }
    }
    let ja_tem: HashSet<String> = cards.iter().map(|c| c.name.to_ascii_lowercase()).collect();
    for carta in do_banco.cards {
        if !ja_tem.contains(&carta.name.to_ascii_lowercase()) {
            if let Some(set) = do_banco.faces.get(&carta.id) {
                faces_por_posicao.push((cards.len(), set.clone()));
            }
            cards.push(carta);
        }
    }

    let mut db = CardDatabase::new(cards);
    db.reindex();
    for (posicao, set) in faces_por_posicao {
        let Some(id) = db.cards.get(posicao).map(|c| c.id) else { continue };
        db.set_faces(id, set.layout, set.alternates);
    }
    db
}

/// Id de URL a partir do nome: minúsculas, sem acento comum ao português e com
/// hífen no lugar de qualquer coisa que não seja letra ou dígito.
fn slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_dash = true; // evita hífen inicial
    for ch in name.chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' | 'É' | 'Ê' | 'È' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            other => other,
        };
        if mapped.is_ascii_alphanumeric() {
            out.push(mapped.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::{CardDef, CardDefId, CardType, FaceLayout, ManaCost, Rarity, TypeLine};

    /// Criatura mínima só com o que `merge_catalog` observa (nome e id) —
    /// os testes deste módulo não jogam a carta, só checam se ela sobrevive
    /// à fusão do catálogo.
    fn creature(name: &str) -> CardDef {
        let mut type_line = TypeLine::default();
        type_line.types.push(CardType::Creature);
        CardDef {
            id: CardDefId(0),
            name: name.to_string(),
            mana_cost: ManaCost::FREE,
            type_line,
            color_override: None,
            power: Some(1),
            toughness: Some(1),
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: "1".to_string(),
            artist: None,
            art_key: None,
        }
    }

    /// Achado 2 (revisão da ponte deckList): `catalogo_de_partida` fundia
    /// Lua + SQLite com `CardDatabase::new(cards)`, que zera `faces` — toda
    /// carta de duas faces jogável perdia a face de trás em silêncio.
    /// Reverter `merge_catalog` para esse caminho (tirar o
    /// `faces_por_posicao`/`set_faces` e usar só `CardDatabase::new(cards);
    /// db.reindex(); db`) faz este teste falhar — confirmado manualmente
    /// antes deste commit, e desfeito depois de confirmar.
    #[test]
    fn merge_catalog_preserva_faces_das_duas_origens() {
        // Carta jogável do SQLite com duas faces — o cenário do achado.
        let mut do_banco = CardDatabase::new(vec![creature("Fé // Chama")]);
        do_banco.reindex();
        let fisica = do_banco.cards[0].id;
        do_banco.set_faces(fisica, FaceLayout::ModalDfc, vec![creature("Fé"), creature("Chama")]);

        // Catálogo curado, sem essa carta — ela só existe no SQLite.
        let mut lua = CardDatabase::new(vec![creature("Floresta Ancestral")]);
        lua.reindex();

        let combinado = merge_catalog(lua, do_banco);

        let id = combinado
            .id_by_name("Fé // Chama")
            .expect("carta física entrou no catálogo combinado");
        assert_eq!(combinado.layout(id), FaceLayout::ModalDfc, "layout perdido na fusão");
        assert_eq!(
            combinado.face(id, 2).map(|f| f.name.clone()),
            Some("Chama".to_string()),
            "segunda face inacessível depois da fusão — exatamente o achado 2"
        );
    }

    #[test]
    fn slug_normaliza_nome() {
        assert_eq!(slug("Goblin Onslaught"), "goblin-onslaught");
        assert_eq!(slug("Chamado da Floresta"), "chamado-da-floresta");
        assert_eq!(slug("Açaí   Verde!"), "acai-verde");
        assert_eq!(slug("  x  "), "x");
    }

    #[test]
    fn catalogo_real_carrega_com_decks_completos() {
        let (db, decks) = match load() {
            Ok(v) => v,
            Err(err) => panic!("catálogo não carregou: {err}"),
        };
        assert!(!db.cards.is_empty(), "catálogo sem cartas");
        assert!(!decks.is_empty(), "nenhum deck jogável");
        let mut commanders = 0usize;
        for d in &decks {
            assert!(!d.id.is_empty(), "deck '{}' sem id", d.name);
            // CR 903.5a — as 100 de Commander contam o comandante, que fica na
            // zona de comando; a biblioteca tem 99.
            let esperado = if d.format == Format::Commander { 99 } else { 60 };
            assert_eq!(d.cards.len(), esperado, "deck '{}' tem tamanho errado", d.name);
            if d.format == Format::Commander {
                commanders += 1;
                assert!(d.commander_id.is_some(), "deck '{}' sem comandante", d.name);
            }
            for id in &d.cards {
                assert!(db.get(*id).is_some(), "deck '{}' cita id inexistente", d.name);
            }
        }
        assert!(commanders >= 2, "catálogo sem decks de Commander suficientes para a mesa");
        // Ids têm de ser únicos: o cliente escolhe deck por id.
        let mut ids: Vec<&str> = decks.iter().map(|d| d.id.as_str()).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), total, "ids de deck duplicados");
    }
}

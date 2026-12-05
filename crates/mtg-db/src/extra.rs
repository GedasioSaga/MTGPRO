//! Catálogo extra: as cartas dos sets que o Scryfall lançou depois do
//! instalador (`%LOCALAPPDATA%\mtgpro\catalogo-extra.db`, escrito pelo
//! `mtg-server`).
//!
//! Mesmo schema do catálogo ([`CardStore::migrate`]) mais `extra_meta`, uma
//! linha por set. Fica fora da cópia de trabalho de propósito: a cópia é
//! refeita do banco do instalador a cada versão do app, e o extra é reaplicado
//! nela a cada abertura ([`CardStore::aplicar_extra`]). Assim o extra
//! sobrevive à troca de versão sem que o instalador precise saber dele.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rusqlite::params;

use crate::{CardStore, DbError};

/// Uma linha de `extra_meta`: o set, o ambiente do Forge que o julgou e o
/// veredito dele (`aceita`, `recusada` ou `pendente`; quem decide os valores
/// é o `mtg-server`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetExtra {
    /// Em maiúsculas, como em `printings`.
    pub set_code: String,
    pub ambiente: Option<String>,
    pub forge_status: String,
}

/// Quantas linhas a reaplicação pôs na cópia de trabalho. Zero numa
/// reaplicação repetida: o que já estava lá fica.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtraAplicado {
    pub cartas: usize,
    pub impressoes: usize,
}

impl CardStore {
    /// Cria `extra_meta`. Idempotente; só o banco extra precisa dela.
    pub fn migrar_extra(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS extra_meta (
                set_code     TEXT PRIMARY KEY,
                ambiente     TEXT,
                forge_status TEXT NOT NULL
            );",
        )?;
        Ok(())
    }

    /// Os sets que este banco tem, em maiúsculas: os das cartas e os das
    /// impressões. `cards.set_code` sozinho não basta, porque ali fica só a
    /// impressão que o Scryfall escolheu para representar a carta.
    pub fn sets_presentes(&self) -> Result<BTreeSet<String>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT UPPER(set_code) FROM cards WHERE set_code <> ''
             UNION SELECT UPPER(set_code) FROM printings WHERE set_code <> ''",
        )?;
        let linhas = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut sets = BTreeSet::new();
        for set in linhas {
            sets.insert(set?);
        }
        Ok(sets)
    }

    /// As linhas de `extra_meta`, por set.
    pub fn sets_extra(&self) -> Result<Vec<SetExtra>, DbError> {
        let mut stmt =
            self.conn.prepare("SELECT set_code, ambiente, forge_status FROM extra_meta ORDER BY set_code")?;
        let linhas = stmt.query_map([], |row| {
            Ok(SetExtra { set_code: row.get(0)?, ambiente: row.get(1)?, forge_status: row.get(2)? })
        })?;
        let mut sets = Vec::new();
        for set in linhas {
            sets.push(set?);
        }
        Ok(sets)
    }

    /// Grava (ou troca) a linha do set.
    pub fn gravar_set_extra(&self, set: &SetExtra) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO extra_meta (set_code, ambiente, forge_status) VALUES (?1, ?2, ?3)
             ON CONFLICT(set_code) DO UPDATE SET
                ambiente = excluded.ambiente,
                forge_status = excluded.forge_status",
            params![set.set_code, set.ambiente, set.forge_status],
        )?;
        Ok(())
    }

    /// Os nomes das cartas de cada set, com o set em maiúsculas.
    pub fn nomes_por_set(&self) -> Result<BTreeMap<String, Vec<String>>, DbError> {
        let mut stmt = self.conn.prepare("SELECT UPPER(set_code), name FROM cards ORDER BY name")?;
        let linhas = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        let mut por_set: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for linha in linhas {
            let (set, nome) = linha?;
            por_set.entry(set).or_default().push(nome);
        }
        Ok(por_set)
    }

    /// Tira deste banco (o extra) tudo dos `sets` dados: cartas, impressões e
    /// `extra_meta`. Devolve os sets que estavam aqui e saíram.
    pub fn limpar_sets_extra(&self, sets: &BTreeSet<String>) -> Result<Vec<String>, DbError> {
        let mut aqui = self.sets_presentes()?;
        aqui.extend(self.sets_extra()?.into_iter().map(|s| s.set_code.to_uppercase()));
        let alvos: Vec<String> = aqui.intersection(sets).cloned().collect();
        if alvos.is_empty() {
            return Ok(alvos);
        }
        let tx = self.conn.unchecked_transaction()?;
        for set in &alvos {
            for sql in [
                "DELETE FROM cards WHERE UPPER(set_code) = ?1",
                "DELETE FROM printings WHERE UPPER(set_code) = ?1",
                "DELETE FROM extra_meta WHERE UPPER(set_code) = ?1",
            ] {
                tx.execute(sql, params![set])?;
            }
        }
        tx.commit()?;
        Ok(alvos)
    }

    /// Copia as cartas e as impressões do banco `extra` para este (a cópia de
    /// trabalho), sem trocar nada que já esteja aqui: carta com o mesmo nome
    /// ou `oracle_id` e impressão com o mesmo id ficam como estão — a base do
    /// instalador e a carta curada em Lua ganham sempre. Repetir não duplica.
    ///
    /// `extra` ausente não é erro: nada a aplicar, e nenhum arquivo criado (o
    /// `ATTACH` do SQLite criaria um vazio).
    pub fn aplicar_extra(&self, extra: &Path) -> Result<ExtraAplicado, DbError> {
        if !extra.is_file() {
            return Ok(ExtraAplicado::default());
        }
        let caminho = extra.to_str().ok_or_else(|| DbError::Caminho(extra.display().to_string()))?;
        self.conn.execute("ATTACH DATABASE ?1 AS extra", params![caminho])?;
        let copiado = self.copiar_do_extra();
        // O DETACH vem sempre, mesmo depois de erro: a conexão segue em uso.
        let solto = self.conn.execute_batch("DETACH DATABASE extra");
        let aplicado = copiado?;
        solto?;
        Ok(aplicado)
    }

    fn copiar_do_extra(&self) -> Result<ExtraAplicado, DbError> {
        let colunas_cartas = self.colunas_em_comum("cards")?;
        let colunas_impressoes = self.colunas_em_comum("printings")?;
        let tx = self.conn.unchecked_transaction()?;
        let mut aplicado = ExtraAplicado::default();
        if !colunas_cartas.is_empty() {
            aplicado.cartas = tx.execute(
                &format!("INSERT OR IGNORE INTO main.cards ({colunas_cartas}) SELECT {colunas_cartas} FROM extra.cards"),
                [],
            )?;
        }
        if !colunas_impressoes.is_empty() {
            aplicado.impressoes = tx.execute(
                &format!(
                    "INSERT OR IGNORE INTO main.printings ({colunas_impressoes}) \
                     SELECT {colunas_impressoes} FROM extra.printings"
                ),
                [],
            )?;
        }
        tx.commit()?;
        Ok(aplicado)
    }

    /// As colunas de `tabela` que existem aqui e no extra, menos o `id`
    /// (cada banco numera o seu). Lida dos dois esquemas em vez de uma lista
    /// fixa: coluna nova em `migrate` passa sem ninguém lembrar daqui.
    fn colunas_em_comum(&self, tabela: &str) -> Result<String, DbError> {
        let mut stmt = self.conn.prepare("SELECT name FROM pragma_table_info(?1, 'extra')")?;
        let linhas = stmt.query_map(params![tabela], |row| row.get::<_, String>(0))?;
        let mut do_extra = BTreeSet::new();
        for coluna in linhas {
            do_extra.insert(coluna?);
        }
        // Os nomes saem do `PRAGMA` deste banco, que só tem as colunas que o
        // `migrate` cria: nenhum vem do arquivo extra.
        let colunas: Vec<String> = self
            .column_names(tabela)?
            .into_iter()
            .filter(|c| c != "id" && do_extra.contains(c))
            .map(|c| format!("\"{c}\""))
            .collect();
        Ok(colunas.join(", "))
    }
}

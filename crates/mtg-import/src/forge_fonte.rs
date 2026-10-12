//! Fonte Forge: os scripts de carta do clone do Forge, num índice ÚNICO.
//!
//! Medido na Fase 0 (`data/ponte-forge/fase0-tradutor.md`): abrir os ~35 mil
//! `.txt` a frio leva 236–390 s (custo por arquivo aberto, não do disco nem do
//! OneDrive), e o mesmo conteúdo num arquivo só lê em 0,1 s. Por isso o sync
//! nunca lê o clone direto depois da primeira vez: lê um arquivo concatenado
//! em `%LOCALAPPDATA%\mtgpro\` (fora do OneDrive e fora de `data/`), chaveado
//! pelo commit do Forge. Commit novo (ou clone com outro conjunto de
//! tokenscripts) = índice regerado, com aviso em voz alta, porque é a única
//! vez que o sync fica minutos mais lento.
//!
//! Só leitura do clone: nada aqui escreve nele.
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::ImportError;

/// Primeira linha do arquivo de índice. Mudar o formato = mudar esta linha.
pub const VERSAO_INDICE: &str = "MTGPRO-FORGE-INDICE 1";
const CARDSFOLDER: &str = "forge-gui/res/cardsfolder";
const TOKENSCRIPTS: &str = "forge-gui/res/tokenscripts";

/// De onde o índice veio nesta carga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origem {
    /// Lido do arquivo único (caminho quente).
    Cache,
    /// Gerado agora a partir do clone (caminho frio), e gravado.
    Gerado { motivo: String },
    /// Lido do clone sem gravar: commit desconhecido, ou sem lugar para o cache.
    SemCache { motivo: String },
}

pub struct ForgeIndice {
    pub dir: PathBuf,
    /// HEAD do clone, ou "desconhecido".
    pub commit: String,
    /// `(caminho relativo ao clone, texto)`, ordenado pelo caminho.
    arquivos: Vec<(String, String)>,
    por_nome: HashMap<String, usize>,
    fichas: HashMap<String, usize>,
}

pub struct Carga {
    pub indice: ForgeIndice,
    pub origem: Origem,
    pub segundos: f64,
}

impl ForgeIndice {
    /// Carrega o índice de `dir`, usando/gravando `cache` quando dá.
    /// `aviso` recebe as linhas que o usuário precisa ver (geração fria).
    pub fn carregar(dir: &Path, cache: Option<&Path>, mut aviso: impl FnMut(&str)) -> Result<Carga, ImportError> {
        let inicio = Instant::now();
        let commit = commit_do_forge(dir);
        let chave = Chave::de(dir, commit.as_deref())?;
        let origem = match (cache, commit.as_deref()) {
            (Some(arquivo), Some(_)) => match ler_cache(arquivo, &chave) {
                Some(arquivos) => {
                    return Ok(Carga {
                        indice: ForgeIndice::de_arquivos(dir, chave.commit.clone(), arquivos),
                        origem: Origem::Cache,
                        segundos: inicio.elapsed().as_secs_f64(),
                    });
                }
                None if arquivo.is_file() => Origem::Gerado { motivo: "índice de outro commit ou ilegível".into() },
                None => Origem::Gerado { motivo: "primeira vez neste commit".into() },
            },
            (None, _) => Origem::SemCache { motivo: "sem pasta para o índice (LOCALAPPDATA ausente)".into() },
            (_, None) => Origem::SemCache { motivo: "commit do Forge desconhecido: índice não é confiável".into() },
        };
        aviso(&format!(
            "gerando o índice do Forge a partir de {} ({}); leitura fria de ~35 mil arquivos, pode levar minutos",
            dir.display(),
            match &origem {
                Origem::Gerado { motivo } | Origem::SemCache { motivo } => motivo.as_str(),
                Origem::Cache => "",
            }
        ));
        let arquivos = ler_clone(dir, &mut aviso)?;
        if let (Origem::Gerado { .. }, Some(arquivo)) = (&origem, cache) {
            gravar_cache(arquivo, &chave, &arquivos)?;
            aviso(&format!("índice do Forge gravado em {}", arquivo.display()));
        }
        Ok(Carga {
            indice: ForgeIndice::de_arquivos(dir, chave.commit.clone(), arquivos),
            origem,
            segundos: inicio.elapsed().as_secs_f64(),
        })
    }

    /// Índice a partir de textos já em memória (teste e geração).
    pub fn de_arquivos(dir: &Path, commit: String, mut arquivos: Vec<(String, String)>) -> ForgeIndice {
        arquivos.sort_by(|a, b| a.0.cmp(&b.0));
        let mut por_nome: HashMap<String, usize> = HashMap::new();
        let mut fichas: HashMap<String, usize> = HashMap::new();
        let mut outras_faces: Vec<(String, usize)> = Vec::new();
        for (i, (rel, texto)) in arquivos.iter().enumerate() {
            if let Some(ficha) = rel.strip_prefix(TOKENSCRIPTS).and_then(|r| r.strip_prefix('/')) {
                fichas.insert(ficha.trim_end_matches(".txt").to_string(), i);
                continue;
            }
            let nomes = nomes_das_faces(texto);
            let Some(primeiro) = nomes.first() else { continue };
            // Mesma ordem do `cruzar.py` da Fase 0: "Face1 // Face2", face 1, e
            // só depois as outras faces (prioridade menor).
            for chave in [nomes.join(" // "), primeiro.clone()] {
                por_nome.entry(normalizar_nome(&chave)).or_insert(i);
            }
            for outro in &nomes[1..] {
                outras_faces.push((normalizar_nome(outro), i));
            }
        }
        for (k, i) in outras_faces {
            por_nome.entry(k).or_insert(i);
        }
        ForgeIndice { dir: dir.to_path_buf(), commit, arquivos, por_nome, fichas }
    }

    /// Script da carta, pelo nome do catálogo ("Fire // Ice" ou "Fire").
    pub fn script(&self, nome: &str) -> Option<&str> {
        let i = self
            .por_nome
            .get(&normalizar_nome(nome))
            .or_else(|| nome.split(" // ").next().and_then(|f| self.por_nome.get(&normalizar_nome(f))))?;
        self.arquivos.get(*i).map(|(_, t)| t.as_str())
    }

    /// Script de ficha pelo nome do tokenscript (`w_1_1_soldier`).
    pub fn ficha(&self, nome: &str) -> Option<&str> {
        self.fichas.get(nome).and_then(|i| self.arquivos.get(*i)).map(|(_, t)| t.as_str())
    }

    pub fn total_cartas(&self) -> usize {
        self.arquivos.len().saturating_sub(self.fichas.len())
    }

    pub fn total_fichas(&self) -> usize {
        self.fichas.len()
    }

    /// Nome de cada face e de cada carta inteira ("A // B") dos scripts de
    /// carta (fichas fora) — o vocabulário da varredura do Java.
    pub fn nomes_de_scripts(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (rel, texto) in &self.arquivos {
            if rel.starts_with(TOKENSCRIPTS) {
                continue;
            }
            let nomes: Vec<String> = nomes_das_faces(texto).into_iter().filter(|n| !n.is_empty()).collect();
            if nomes.len() > 1 {
                out.push(nomes.join(" // "));
            }
            out.extend(nomes);
        }
        out
    }
}

/// O tradutor lê o corpo das fichas (`TokenScript$`) daqui.
impl mtg_forge_ir::ficha::FonteFichas for ForgeIndice {
    fn ficha(&self, nome: &str) -> Option<&str> {
        ForgeIndice::ficha(self, nome)
    }
}

/// Nomes das faces de um script (`Name:` de cada bloco entre `ALTERNATE`).
fn nomes_das_faces(texto: &str) -> Vec<String> {
    let mut nomes = Vec::new();
    let mut atual: Option<String> = None;
    for linha in texto.lines() {
        let l = linha.trim();
        if l == "ALTERNATE" {
            nomes.push(atual.take().unwrap_or_default());
            continue;
        }
        if atual.is_none() {
            if let Some(n) = l.strip_prefix("Name:") {
                atual = Some(n.trim().to_string());
            }
        }
    }
    nomes.push(atual.unwrap_or_default());
    nomes
}

/// Nome comparável: sem acento, minúsculo, apóstrofo curvo vira reto, espaço
/// colapsado. Igual ao `norm()` do `cruzar.py` (NFKD + casefold) para os
/// caracteres que aparecem em nome de carta, sem dependência nova.
pub fn normalizar_nome(nome: &str) -> String {
    // Grupos (letras acentuadas, base): uma tabela por base não desalinha como
    // duas strings paralelas desalinhariam.
    const GRUPOS: &[(&str, char)] = &[
        ("àáâãäåāăą", 'a'),
        ("çćĉċč", 'c'),
        ("ď", 'd'),
        ("èéêëēĕėęě", 'e'),
        ("ĝğġģ", 'g'),
        ("ĥ", 'h'),
        ("ìíîïĩīĭį", 'i'),
        ("ĵ", 'j'),
        ("ķ", 'k'),
        ("ĺļľ", 'l'),
        ("ñńņň", 'n'),
        ("òóôõöōŏő", 'o'),
        ("ŕŗř", 'r'),
        ("śŝşš", 's'),
        ("ţť", 't'),
        ("ùúûüũūŭůűų", 'u'),
        ("ŵ", 'w'),
        ("ýÿŷ", 'y'),
        ("źżž", 'z'),
    ];
    let minusculo: String = nome
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '\u{2019}' | '\u{2018}' => '\'',
            outro => GRUPOS.iter().find(|(letras, _)| letras.contains(outro)).map_or(outro, |(_, base)| *base),
        })
        .collect();
    minusculo.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// HEAD do clone (`git rev-parse HEAD`). `None` quando o git não responde.
pub fn commit_do_forge(dir: &Path) -> Option<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(["rev-parse", "HEAD"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit())).then_some(s)
}

/// `%LOCALAPPDATA%\mtgpro\forge-indice.txt` — fora do OneDrive e de `data/`.
pub fn caminho_cache_padrao() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("mtgpro").join("forge-indice.txt"))
}

/// O que torna um índice válido para este clone.
#[derive(Debug, PartialEq, Eq)]
struct Chave {
    commit: String,
    dir: String,
    /// Mudar o sparse-checkout (ex.: `add tokenscripts`) não muda o HEAD; a
    /// contagem de fichas pega o caso que importa.
    tokenscripts: usize,
}

impl Chave {
    fn de(dir: &Path, commit: Option<&str>) -> Result<Chave, ImportError> {
        let pasta = dir.join(CARDSFOLDER);
        if !pasta.is_dir() {
            return Err(ImportError::Forge(format!("{} não é um clone do Forge (falta {CARDSFOLDER})", dir.display())));
        }
        let tokenscripts = fs::read_dir(dir.join(TOKENSCRIPTS)).map(|it| it.count()).unwrap_or(0);
        let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()).display().to_string();
        Ok(Chave { commit: commit.unwrap_or("desconhecido").to_string(), dir, tokenscripts })
    }

    fn cabecalho(&self, arquivos: usize) -> String {
        format!(
            "{VERSAO_INDICE}\ncommit {}\ndir {}\ntokenscripts {}\narquivos {arquivos}\n",
            self.commit, self.dir, self.tokenscripts
        )
    }
}

fn ler_cache(arquivo: &Path, chave: &Chave) -> Option<Vec<(String, String)>> {
    let texto = fs::read_to_string(arquivo).ok()?;
    let mut resto = texto.as_str();
    let mut linha = || -> Option<&str> {
        let (l, depois) = resto.split_once('\n')?;
        resto = depois;
        Some(l)
    };
    if linha()? != VERSAO_INDICE {
        return None;
    }
    let lida = Chave {
        commit: linha()?.strip_prefix("commit ")?.to_string(),
        dir: linha()?.strip_prefix("dir ")?.to_string(),
        tokenscripts: linha()?.strip_prefix("tokenscripts ")?.parse().ok()?,
    };
    if lida != *chave {
        return None;
    }
    let total: usize = linha()?.strip_prefix("arquivos ")?.parse().ok()?;
    let mut out = Vec::with_capacity(total);
    for _ in 0..total {
        let (cab, depois) = resto.split_once('\n')?;
        let (rel, tamanho) = cab.split_once('\t')?;
        let tamanho: usize = tamanho.parse().ok()?;
        let conteudo = depois.get(..tamanho)?;
        resto = depois.get(tamanho..)?.strip_prefix('\n')?;
        out.push((rel.to_string(), conteudo.to_string()));
    }
    resto.is_empty().then_some(out)
}

fn gravar_cache(arquivo: &Path, chave: &Chave, arquivos: &[(String, String)]) -> Result<(), ImportError> {
    let io = |p: &Path| {
        let p = p.display().to_string();
        move |e| ImportError::Io { path: p, source: e }
    };
    if let Some(pasta) = arquivo.parent() {
        fs::create_dir_all(pasta).map_err(io(pasta))?;
    }
    // Grava ao lado e renomeia: uma geração interrompida não deixa índice
    // truncado no lugar do bom.
    let tmp = arquivo.with_extension("tmp");
    {
        let mut f = std::io::BufWriter::new(fs::File::create(&tmp).map_err(io(&tmp))?);
        f.write_all(chave.cabecalho(arquivos.len()).as_bytes()).map_err(io(&tmp))?;
        for (rel, texto) in arquivos {
            write!(f, "{rel}\t{}\n{texto}\n", texto.len()).map_err(io(&tmp))?;
        }
        f.flush().map_err(io(&tmp))?;
    }
    fs::rename(&tmp, arquivo).map_err(io(arquivo))
}

/// Lê todos os `.txt` de cardsfolder e tokenscripts (o caminho frio).
fn ler_clone(dir: &Path, aviso: &mut impl FnMut(&str)) -> Result<Vec<(String, String)>, ImportError> {
    let mut caminhos = Vec::new();
    for sub in [CARDSFOLDER, TOKENSCRIPTS] {
        let raiz = dir.join(sub);
        if raiz.is_dir() {
            listar(&raiz, &mut caminhos)?;
        }
    }
    let total = caminhos.len();
    let mut out = Vec::with_capacity(total);
    let inicio = Instant::now();
    for (n, p) in caminhos.into_iter().enumerate() {
        let bytes = fs::read(&p).map_err(|e| ImportError::Io { path: p.display().to_string(), source: e })?;
        let rel = p.strip_prefix(dir).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        out.push((rel, String::from_utf8_lossy(&bytes).into_owned()));
        if (n + 1) % 5_000 == 0 {
            aviso(&format!("    {} de {total} arquivos ({:.0}s)", n + 1, inicio.elapsed().as_secs_f64()));
        }
    }
    Ok(out)
}

fn listar(pasta: &Path, out: &mut Vec<PathBuf>) -> Result<(), ImportError> {
    let it = fs::read_dir(pasta).map_err(|e| ImportError::Io { path: pasta.display().to_string(), source: e })?;
    for entrada in it {
        let entrada = entrada.map_err(|e| ImportError::Io { path: pasta.display().to_string(), source: e })?;
        let p = entrada.path();
        if p.is_dir() {
            listar(&p, out)?;
        } else if p.extension().is_some_and(|e| e == "txt") {
            out.push(p);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn pasta_temporaria(rotulo: &str) -> PathBuf {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("mtgpro-forge-teste-{rotulo}-{}-{n}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn clone_falso(raiz: &Path) {
        let cartas = raiz.join(CARDSFOLDER).join("a");
        fs::create_dir_all(&cartas).unwrap();
        fs::create_dir_all(raiz.join(TOKENSCRIPTS)).unwrap();
        fs::write(cartas.join("arvore_inventada.txt"), "Name:Árvore Inventada\nTypes:Creature\n").unwrap();
        fs::write(
            cartas.join("fogo_gelo.txt"),
            "Name:Fogo Inventado\nTypes:Instant\nALTERNATE\nName:Gelo Inventado\nTypes:Instant\n",
        )
        .unwrap();
        fs::write(raiz.join(TOKENSCRIPTS).join("w_1_1_inventado.txt"), "Name:Soldado\n").unwrap();
    }

    #[test]
    fn nome_normalizado_como_no_python() {
        assert_eq!(normalizar_nome("Lim-Dûl the  Necromancer"), "lim-dul the necromancer");
        assert_eq!(normalizar_nome("Aesthir Glider’s"), "aesthir glider's");
        assert_eq!(normalizar_nome("JÖTUN Grunt"), "jotun grunt");
        assert_eq!(normalizar_nome("Séance"), "seance");
        // Uma letra de cada grupo, para a tabela não desalinhar em silêncio.
        assert_eq!(normalizar_nome("ÀÇĎÉĜĤÍĴĶĹÑÓŔŠŤÙŴÝŽ"), "acdeghijklnorstuwyz");
        assert_eq!(normalizar_nome("ùúûüũūŭůűų"), "uuuuuuuuuu");
    }

    #[test]
    fn busca_por_carta_inteira_face_e_outra_face() {
        let raiz = pasta_temporaria("busca");
        clone_falso(&raiz);
        let carga = ForgeIndice::carregar(&raiz, None, |_| {}).unwrap();
        let i = &carga.indice;
        assert_eq!(i.total_cartas(), 2);
        assert_eq!(i.total_fichas(), 1);
        assert!(i.script("arvore inventada").is_some(), "acento e caixa não importam");
        assert!(i.script("Fogo Inventado // Gelo Inventado").is_some());
        assert!(i.script("Fogo Inventado").is_some());
        assert!(i.script("Gelo Inventado").is_some(), "outra face acha com prioridade menor");
        assert!(i.script("Carta Que Não Existe").is_none());
        assert!(i.ficha("w_1_1_inventado").is_some());
        assert!(matches!(carga.origem, Origem::SemCache { .. }), "sem caminho de cache não grava");
        let nomes = i.nomes_de_scripts();
        for n in ["Árvore Inventada", "Fogo Inventado // Gelo Inventado", "Fogo Inventado", "Gelo Inventado"] {
            assert!(nomes.iter().any(|x| x == n), "faltou {n}: {nomes:?}");
        }
        assert!(!nomes.iter().any(|x| x == "Soldado"), "ficha não é nome de carta");
        fs::remove_dir_all(&raiz).unwrap();
    }

    #[test]
    fn clone_ausente_falha_com_mensagem_e_nao_entra_em_panico() {
        let base = pasta_temporaria("ausente");
        let raiz = base.join("nao-existe");
        let Err(e) = ForgeIndice::carregar(&raiz, Some(&base.join("indice.txt")), |_| {}) else {
            panic!("pasta que não existe não é clone")
        };
        assert!(e.to_string().contains("não é um clone do Forge"), "{e}");
        assert!(!base.join("indice.txt").exists(), "clone ausente não grava índice");
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn cache_faz_ida_e_volta_e_rejeita_outra_chave() {
        let raiz = pasta_temporaria("cache");
        clone_falso(&raiz);
        let chave = Chave::de(&raiz, Some("abc1234")).unwrap();
        let arquivos = ler_clone(&raiz, &mut |_| {}).unwrap();
        let arquivo = raiz.join("indice.txt");
        gravar_cache(&arquivo, &chave, &arquivos).unwrap();
        let lidos = ler_cache(&arquivo, &chave).expect("mesma chave lê de volta");
        assert_eq!(lidos, arquivos);
        let outra = Chave { commit: "def5678".into(), ..Chave::de(&raiz, Some("x")).unwrap() };
        assert!(ler_cache(&arquivo, &outra).is_none(), "commit novo invalida o índice");
        // Índice truncado (geração interrompida) não é aceito pela metade.
        let texto = fs::read_to_string(&arquivo).unwrap();
        fs::write(&arquivo, &texto[..texto.len() - 5]).unwrap();
        assert!(ler_cache(&arquivo, &chave).is_none());
        fs::remove_dir_all(&raiz).unwrap();
    }

    #[test]
    fn pasta_que_nao_e_clone_falha_com_mensagem() {
        let raiz = pasta_temporaria("vazio");
        let Err(e) = ForgeIndice::carregar(&raiz, None, |_| {}) else { panic!("pasta vazia não é clone") };
        assert!(e.to_string().contains("não é um clone do Forge"));
        fs::remove_dir_all(&raiz).unwrap();
    }
}

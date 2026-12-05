# App desktop (Tauri)

O mesmo cliente web, empacotado como programa. Nada de regra de jogo mora aqui:
`web/src-tauri` é só o hospedeiro que abre a janela e sobe o servidor.

## Como rodar

```bash
# Desenvolvimento web (dois processos, como sempre foi)
cargo run -p mtg-server                 # http://127.0.0.1:8787
cd web && npm run dev                   # http://localhost:5173, com proxy para o servidor

# App desktop, a partir do repositório
cd web && npm run build                 # precisa existir web/dist
node scripts/recursos-forge.cjs --vazias   # uma vez: pastas jre/forge-res/forge-meta vazias para compilar
cd web/src-tauri && cargo run

# Instalador Windows (.exe NSIS), assinado para o updater
node scripts/publicar-versao.cjs --sem-jar   # ou sem --sem-jar para refazer o forge-ponte.jar
```

`npx tauri build` direto também gera o instalador, mas sem
`TAURI_SIGNING_PRIVATE_KEY` o `createUpdaterArtifacts` falha: use o script.

## Instalador

NSIS **por usuário** (`installMode: currentUser`): instala em
`%LOCALAPPDATA%\MTGPRO`, sem pedir administrador. A tela final do instalador
traz "Criar atalho na Área de Trabalho" marcado (mecanismo padrão do NSIS do
Tauri, que usa a pasta Área de Trabalho do Windows, inclusive a redirecionada
para o OneDrive). Nas atualizações em modo `passive` o atalho é mantido.

O que vai junto, por `bundle.resources`:

| No repositório | No app instalado | Para quê |
|---|---|---|
| `web/dist` | `web-dist/` | a interface |
| `tools/forge-ponte/target/forge-ponte.jar` | `forge/forge-ponte.jar` | a ponte do Forge; o app define `MTG_FORGE_JAR` |
| `data/catalog.db` | `dados/catalog.db` | o catálogo do Scryfall (modelo da cópia de trabalho) |
| (gerado) jlink do Temurin 17 | `jre/` | o Java da ponte: o app não depende de Java na máquina |
| (gerado) res mínima do clone do Forge | `forge/res-base/` | a base dos ambientes do Forge (cartas, edições, tokens) |
| (gerado) `res-manifest.json` do commit do Forge | `forge/meta/` | a diferença com o Forge oficial (cartas novas) |

O jar e o banco passam antes por `web/src-tauri/target/recursos/` (é de lá que
o `bundle.resources` lê). Motivo: com o `mtg-server` rodando, o `makensis` não
consegue abrir o `data/catalog.db` ("failed opening file"), e copiar o arquivo
não basta porque ele é WAL (as últimas escritas moram no `-wal`). O script tira
uma foto consistente com `VACUUM INTO` numa conexão só de leitura (`node:sqlite`,
Node 22.13+), confere com `integrity_check` e copia o jar. Por isso
`cargo build`/`cargo run` em `web/src-tauri` pede essa pasta: rode o script
uma vez antes.

O build.rs do `tauri-build` confere cada caminho de `bundle.resources` também
em `tauri dev`, `cargo build`, `cargo test` e `cargo clippy`, e para com
"resource path doesn't exist" se faltar um. `jre/`, `forge-res/` e
`forge-meta/` só o publicar completo gera (JDK de 190 MB, clone do Forge no
`FORGE_VERSION`, jar compilado). Para só compilar, `node
scripts/recursos-forge.cjs --vazias` cria as que faltam, vazias (pasta vazia o
`tauri-build` aceita; a que já existe fica como está). O app de dev sai sem
Java nem res do pacote e cai no Java e no clone da máquina. O publicar apaga e
refaz as três e para se alguma sair vazia: a pasta do `--vazias` nunca vai num
instalador.

### Java e res do Forge no pacote (`scripts/recursos-forge.cjs`)

- **`jre/`**: jlink do **Temurin 17.0.21.1+2** (Windows x64, versão fixa no
  script). O JDK é baixado uma vez do release oficial do Adoptium para
  `%LOCALAPPDATA%\mtgpro\tools\temurin-17` (fora do repo), com o sha256
  conferido antes de abrir o zip. Módulos: os do plano (o que o `jdeps` do
  `forge-ponte.jar` pediu, mais `jdk.crypto.ec` e `jdk.zipfs`) somados ao que o
  `jdeps` pedir no build. Sai com `--strip-debug --compress=2`, ~45 MB em disco,
  e com a pasta `legal/` (GPLv2 com Classpath Exception). Para trocar de versão:
  `TEMURIN.versao`, `url` e `sha256` juntos.
- **`forge/res-base/`**: sai do clone do Forge (`MTG_FORGE_DIR` ou
  `%LOCALAPPDATA%\mtgpro\forge`), que precisa estar no commit de
  `tools/forge-ponte/FORGE_VERSION`. O `tools/forge-ponte/forge-patches/` é
  **obrigatório**: sem `aplicar.cjs` e `manifesto.json`, ou com o
  `forgeCommit` do manifesto diferente do `FORGE_VERSION`, o publicar para.
  O `aplicar.cjs --verificar` roda antes (patch faltando ou pela metade para
  o build), e qualquer arquivo do pacote que difira do commit no clone (mudado,
  novo, ignorado pelo `.gitignore` ou apagado) e não esteja no `manifesto.json`
  também para: seria uma edição sem revisão no instalador assinado. Mudança
  fora do pacote (`skins/`, `cardnames-*`) não conta. Conteúdo:
  - `cardsfolder/cardsfolder.zip`: todo `.txt` do cardsfolder (com
    `rebalanced/` e `upcoming/`, como o `mkzip.sh` do Forge), do working tree,
    então os patches de IA vão junto. Zip reprodutível (ordem e data fixas). O
    Forge lê o zip sozinho; a contagem bate com o clone (33.563 cartas no `ready`);
  - `editions`, `tokenscripts`, `formats`, `blockdata`, `defaults`, `ai`,
    `lists`, `setlookup` e `languages/*.properties` (sem `cardnames-*`);
  - `MARCA.json`: `{v:1, appVersao, forgeCodigo, scriptsAte, patches:{caminho:sha256}, aceitas:[], recusadas:[]}`,
    na raiz da `res-base`. O app copia a `res-base` para `ambientes\<id>\res\`
    **sem** o `MARCA.json`, e ele vai para `ambientes\<id>\MARCA.json`.
- **`forge/meta/res-manifest.json`** (de `target/recursos/forge-meta/`, fora da
  `res-base` para não cair no `res\` do ambiente):
  `{v:1, commit, blobs:{caminho:sha1}, subarvores:{caminho:sha1}}`, do
  `git ls-tree` do commit. Caminhos relativos à `res`: `"."` é a própria `res`
  e as demais chaves começam por uma pasta da res mínima (nunca `forge-gui`).
  É o hash do git, o mesmo que a API do GitHub devolve. O app o leva para
  `%LOCALAPPDATA%\mtgpro\forge\res-manifest.json`.

Testes: `node --test "scripts/*.test.cjs"` (clone de mentira, sem rede).

Até o lado do app usar estas pastas, ele ainda procura os assets e o Java
pelo padrão de sempre. Os assets: `MTG_FORGE_ASSETS`,
`MTG_FORGE_DIR\forge-gui`, `%LOCALAPPDATA%\mtgpro\forge\forge-gui`. O Java é o
primeiro, nesta ordem, que roda e é 17 ou mais novo: `MTG_JAVA` (sozinho),
`JAVA_HOME`, `PATH`, e os `jdk-17*` de `C:\Program Files\Java` e
`C:\Program Files\Eclipse Adoptium` — um `JAVA_HOME` de sistema num Java 8 não
esconde o JDK 17 instalado. Faltando qualquer peça, o lobby mostra o Forge
indisponível com o motivo (`GET /api/engines`), por exemplo "Java 17 ou mais
novo não encontrado (Java 8 em ...)" ou "clone do Forge não encontrado
(procurei ...)".

## Atualização automática

O app procura versão nova **ao abrir** (em silêncio) e pelo botão **Procurar
atualização** no rodapé do menu. Achando, o menu mostra "Versão X pronta" com
**Atualizar agora** / **Depois**. Fora do exe (navegador, `npm run dev`) nada
disso aparece.

- Endpoint: `https://github.com/GedasioSaga/MTGPRO/releases/latest/download/latest.json`
  (`plugins.updater` em `tauri.conf.json`). Release sem `latest.json`, ou rascunho,
  deixa os apps em silêncio: não quebram, só não atualizam.
- O pacote só é aceito se a assinatura bater com a `pubkey` do `tauri.conf.json`.
  A chave privada mora em `%USERPROFILE%\.tauri\mtgpro.key` (sem senha), **fora
  do repo**. Perder a chave = nenhum app instalado aceita mais atualização
  (reinstalação manual). Guarde uma cópia de segurança.
- **Nunca no meio de uma partida.** Baixar e instalar são dois passos: o
  download corre enquanto a pessoa mexe no menu; instalar (que fecha o app) só
  acontece com o menu na tela. Se a pessoa entrar num Duelo durante o download,
  a versão fica baixada e o aviso "Versão X baixada — Instalar agora" volta
  quando o menu voltar.
- O instalador roda em modo `passive` (só a barra de progresso) e reabre o app.

### Por que a página não fala com o plugin direto

A janela carrega `http://127.0.0.1:<porta>`, que para o Tauri é conteúdo
**remoto**. Em vez de dar à página as permissões do plugin `updater` numa
capability `remote` para `http://127.0.0.1:*` (qualquer porta do loopback, com
as opções que o JS do plugin aceita — inclusive `allowDowngrades`), o app expõe
**três comandos próprios** (`web/src-tauri/src/atualizacao.rs`):
`atualizacao_procurar`, `atualizacao_baixar`, `atualizacao_instalar`, sem
parâmetro nenhum vindo da página além do canal de progresso. A capability é
criada em tempo de execução (`app.add_capability`) para a **porta exata** desta
execução e só para a janela `main`. Os comandos ainda recusam outra janela.
O lado web está em `web/src/atualizacao/` (lógica pura testada com
`node --experimental-strip-types --test web/src/atualizacao/logica.test.ts`) e
`web/src/components/menu/` (aviso e botão).

### Publicar uma versão

O repo é público: cada envio é decisão do usuário, versão a versão.

1. Suba a versão em `web/src-tauri/tauri.conf.json` **e** em
   `web/src-tauri/Cargo.toml` (as duas iguais). Commit e `git push`.
2. Escreva as notas (o que muda para quem joga) num arquivo, por exemplo
   `notas-0.3.0.md` fora do repo.
3. Rascunho (builda, confere a assinatura, roda a guarda do repo público e
   cria a release como **rascunho**, invisível para os apps):
   `node scripts/publicar-versao.cjs --rascunho --notas notas-0.3.0.md`
4. Confira o rascunho no GitHub (Releases). Se quiser, baixe o setup dele e
   teste numa máquina.
5. Publicar (não builda; confere que o rascunho tem setup, `.sig` e
   `latest.json` desta versão e o marca como "latest"):
   `node scripts/publicar-versao.cjs --publicar`

A guarda do repo público (passo 3) recusa: arquivo rastreado com nome de
segredo (`.env`, `.key`, `.pem`, `.pfx`, `.p12`, `.dpapi`), conteúdo de chave
privada do `tauri signer` rastreado, e achado do `gitleaks` nos commits desde
a última tag (regras padrão menos dois falsos positivos medidos, em
`scripts/gitleaks-publicar.toml`: a sintaxe `API:Nome/Param` dos scripts do
Forge e a chave de exemplo da RFC 6455 nos testes do WebSocket). Para rodar só
a guarda, sem buildar nem enviar nada:
`node -e "require('./scripts/publicar-versao.cjs').conferirRepoPublico()"`.

## O desenho, e por que este e não o outro

A janela aponta para `http://127.0.0.1:<porta>`, servida pelo **nosso próprio
axum**, em vez de carregar os assets pelo protocolo `tauri://`.

Consequência: interface, API REST e WebSocket ficam todos na **mesma origem**.
Nenhuma regra de CORS entra na história, e existe **um só caminho de execução em
produção** — idêntico ao que rodar `mtg-server` sozinho já faz hoje.

A alternativa considerada era servir os assets de `tauri://localhost` e chamar a
API em `http://127.0.0.1`. Ela exigiria afrouxar o CORS do servidor para um
esquema que só o desktop usa (`routes.rs` hoje libera apenas origens
`http://localhost:` e `http://127.0.0.1:`), e criaria um segundo modelo de
origem para manter em pé. Custo permanente para economizar uma cópia dos assets.

O servidor roda **dentro do processo da janela**, no runtime que o Tauri já
mantém (`tauri::async_runtime`). Fechar a janela encerra o processo e o servidor
junto — não há processo filho para supervisionar nem porta órfã depois de um
crash.

O socket é ligado **antes** de a janela abrir. É o que garante que a primeira
requisição da página não chegue a um servidor que ainda não subiu, e é a única
forma de saber a porta quando ela é escolhida pelo sistema.

## Porta

Tenta `8787` (a mesma do `mtg-server` avulso, para que log e instruções valham
nos dois). Ocupada — normalmente porque há um servidor de desenvolvimento
rodando —, cai para porta efêmera em vez de se recusar a abrir.

Isso só funciona porque o cliente usa **caminho relativo**: `net/api.ts` define
`API_BASE = ''` e o WebSocket deriva de `window.location`. Porta fixa escrita no
cliente estaria errada toda vez que a preferida estivesse ocupada.

> Antes de 19/08/2026 o cliente chamava `http://localhost:8787` absoluto e o
> proxy do Vite apontava para `127.0.0.1:8080`. O proxy nunca funcionou e
> ninguém notou, porque nada o usava. Ao migrar para origem relativa o proxy
> virou o caminho real em desenvolvimento, e a porta foi corrigida junto.

## Onde o frontend é encontrado

`mtg-server` lê `MTG_WEB_DIST`; sem a variável, procura `web/dist` relativo ao
diretório de trabalho.

O app instalado não tem a raiz do repositório por diretório de trabalho, então o
`setup` resolve a pasta e exporta a variável antes de subir o servidor. A ordem
de busca é:

1. pasta de recursos do bundle (`resources` em `tauri.conf.json` copia
   `../dist` para `web-dist`)
2. `web/dist` do repositório — é o que permite `cargo run` direto, sem empacotar

Sem nenhuma das duas, a janela abre vazia e o log diz exatamente isso, em vez de
falhar em silêncio.

## Workspace separado, de propósito

`web/src-tauri/Cargo.toml` declara `[workspace]` próprio. O crate arrasta `wry`,
`webview2-com` e a árvore `windows`, que somam minutos de compilação; deixá-lo
fora do workspace da raiz mantém `cargo test --workspace` do motor no tempo que
ele tem hoje (~113s para 504 testes).

O preço é recompilar `mtg-core` e companhia no target dir deste crate. Pago uma
vez, e não no caminho de quem mexe no motor.

## Banco do Scryfall

Desde a 0.2.0, `data/catalog.db` (~163 MB) **vai** no instalador, como
`dados/catalog.db`: o app instalado precisa jogar sem o repositório. Ordem de
busca: `MTG_DB_PATH` → banco embutido → `data/catalog.db` do repositório →
`%APPDATA%\com.mtgpro.desktop\catalog.db`.

O banco embutido **não** é aberto na pasta de instalação. Ele é o modelo de uma
cópia de trabalho em `%LOCALAPPDATA%\com.mtgpro.desktop\catalog.db`
(`web/src-tauri/src/recursos.rs`), refeita quando a versão do app ou o arquivo
embutido mudam. Motivo: o banco é WAL e o servidor escreve nele ao subir; o
updater encerra o app com `process::exit`, sem fechar o SQLite, e um `-wal`
velho ao lado de um `.db` novo trocado pelo instalador seria aplicado em cima
dele. A cópia apaga o `-wal`/`-shm` do banco anterior antes de entrar.

Sem banco nenhum o app roda com o catálogo curado em Lua (embutido no binário
por `mtg-cards`) e a legalidade cai para `CatalogLegality`, que valida tamanho,
cópias, singleton, identidade de cor e raridade, mas **não banimento** — o
mesmo degrade que `mtg-server` já faz hoje, documentado em `AppState::violations`.

## Ícone

`web/src-tauri/icons/source.svg` é a fonte; os demais arquivos saem de
`npx tauri icon`. É um **placeholder**: reaproveita o raio de `public/favicon.svg`
recolorido com o dourado do tema (`#f0b23f`, de `design/tokens.ts`).

O rasterizador do `tauri icon` não entende `color(display-p3 …)` e converte para
preto — por isso `source.svg` usa só hexadecimal. Se um dia o ícone for
redesenhado, manter essa restrição.

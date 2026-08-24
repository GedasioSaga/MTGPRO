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
cd web/src-tauri && cargo run

# Instalador Windows (.exe NSIS)
cd web && npx tauri build
```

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

`data/catalog.db` tem 84 MB e **não** vai no instalador: é dado de terceiro que
muda todo dia. Sem ele o app roda com o catálogo curado em Lua (embutido no
binário por `mtg-cards`) e a legalidade cai para `CatalogLegality`, que valida
tamanho, cópias, singleton, identidade de cor e raridade, mas **não banimento** —
o mesmo degrade que `mtg-server` já faz hoje, documentado em `AppState::violations`.

Para apontar o app para um banco existente, use `MTG_DB_PATH`.

## Ícone

`web/src-tauri/icons/source.svg` é a fonte; os demais arquivos saem de
`npx tauri icon`. É um **placeholder**: reaproveita o raio de `public/favicon.svg`
recolorido com o dourado do tema (`#f0b23f`, de `design/tokens.ts`).

O rasterizador do `tauri icon` não entende `color(display-p3 …)` e converte para
preto — por isso `source.svg` usa só hexadecimal. Se um dia o ícone for
redesenhado, manter essa restrição.

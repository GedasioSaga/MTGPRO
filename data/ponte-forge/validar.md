# `--validar`: o Forge diz quais cartas novas ficam (04/12/2026)

Passo 4 do plano "MTGPRO autossuficiente". Codigo: `tools/forge-ponte/src/main/java/mtgpro/ponte/Validar.java` e
`Fumaca.java`; teste: `ValidarTest` (fixtures em `src/test/resources/validar/`). Quem consome: o
`atualiza_cartas::validar` do `mtg-server`, que sobe a ponte num processo proprio por lote (o `FModel` e unico por JVM).

## Chamada

```
java -Xmx768m -Djava.awt.headless=true -Dfile.encoding=UTF-8 -jar forge-ponte.jar \
     --assets <staging>/forge-gui --validar --novas <lista.txt> --saida <saida.json> [--fumaca 90] [--seed 1]
```

- `--assets`: o staging montado no molde do ambiente (`res/cardsfolder/cardsfolder.zip` da base, os scripts novos
  soltos na `res`, `forge.profile.properties` com userDir/cacheDir fora do `%APPDATA%\Forge`). Mesma checagem do
  `Principal.validarAssets`: sem isso, exit 2 e nenhum JSON.
- `--novas`: UTF-8, um caminho por linha, relativo a `res` e com barra normal:
  `cardsfolder/m/x.txt`, `tokenscripts/y.txt`, `editions/Z.txt`. Linha em branco e linha com `#` sao ignoradas.
- `--saida`: o JSON abaixo; gravado em `<saida>.tmp` e trocado por rename (quem le nunca ve meio arquivo).
- `--fumaca SEGUNDOS`: liga a partida de fumaca (abaixo). Sem ela, `"fumaca": null`.
- `--seed N`: semente da fumaca (padrao 1). Mesma semente, mesmo lote = mesmas partidas.
- O stdout (fio) fica vazio; o stderr leva o log do Forge e um bloco `[ponte] FALHA` por excecao.

## Codigo de saida

| exit | quando | JSON |
|---|---|---|
| 0 | validou, mesmo com recusadas | `ok: true` |
| 2 | erro de uso: falta `--novas`/`--saida`, lista ilegivel, `--assets` invalido, `--fumaca` nao numerico, ou nao conseguiu gravar a saida | nenhum |
| 3 | lote recusado: o `FModel.initialize` falhou (edicao quebrada, script que o leitor do Forge nem le), ou subiu sem carregar um script que o leitor nao le (com mais de um nucleo o Forge engole a excecao e descarta a parte inteira) | `ok: false` |

Qualquer outro exit (JVM morta, falta de memoria) = trate como lote recusado sem JSON.

## JSON (`v` = 1)

```json
{
  "v": 1,
  "ok": true,
  "lote": null,
  "forge": "3a025afacf8f1c522ea528ff9bdeaf6e8324abfe",
  "cartasNaBase": 33563,
  "aceitas":   [{"arquivo": "cardsfolder/m/x.txt", "nome": "X", "set": "FRA", "tipo": "carta"}],
  "recusadas": [{"arquivo": "cardsfolder/m/y.txt", "nome": "Y", "set": "FRA", "tipo": "carta",
                 "motivo": "palavra-chave desconhecida: Florpwalk"}],
  "edicoes":   [{"arquivo": "editions/Reality Fracture.txt", "codigo": "FRA", "nome": "Reality Fracture"}],
  "fumaca": {"segundos": 90, "semente": 1, "partidas": 3, "turnos": 41, "ms": 5120, "excecoes": 1,
             "jogadas": ["X"], "status": "ok"}
}
```

- Todos os campos sempre presentes (null quando nao ha valor).
- `ok`/`lote`: `lote` e o motivo da recusa do lote inteiro (comeca com `o Forge nao subiu: ` ou
  `o Forge nao leu o lote: `), null quando `ok`.
  Com `ok: false`, `aceitas` e `edicoes` vem vazias e `recusadas` traz so os scripts que o leitor de cartas do
  Forge nao consegue ler (`o Forge nao leu o script: ...`): tire-os e valide de novo; se vier vazia, o culpado e
  edicao ou token e o lote todo espera atualizacao do app.
- `forge`: o commit do Forge do ambiente (`.git` do clone ou `forgeCodigo` do `MARCA.json`); pode ser null.
- `cartasNaBase`: cartas unicas no banco do Forge depois de subir (o mesmo `cards` do `ready`, com as novas).
- `aceitas`/`recusadas`: uma entrada por script de `cardsfolder/` e `tokenscripts/` da lista, na ordem da lista
  (a recusa da fumaca vai para o fim). `tipo`: `carta` ou `token`. `nome`: o nome do Forge (DFC/split vem com
  `//`), ou o `Name:` do script quando o Forge nao carregou; null se o script nao tem `Name:`. `set`: o codigo da
  edicao NOVA da lista que traz a carta; senao a edicao que o Forge deu; null para token e para carta sem edicao.
  Caminho absoluto, com `..` ou de outra pasta tem `tipo` null (o tipo sai do caminho resolvido, nao do prefixo).
  As recusas em cadeia por token recusado (`token inexistente: X (recusado neste lote)`) tambem vao para o fim.
- `edicoes`: as edicoes da lista que o Forge carregou com o codigo e o nome do arquivo. A edicao da lista que nao
  entra vai para `recusadas` com `tipo` `edicao`, `nome` o `Name=` e `set` o `Code=`; edicao quebrada ainda
  derruba o lote (exit 3).
- `motivo`: uma linha, ate ~400 caracteres. Comeca sempre com um destes prefixos (o Rust pode agrupar por eles):

| prefixo | regra |
|---|---|
| `caminho fora de cardsfolder, editions e tokenscripts` | caminho absoluto, com `..`, sem `.txt` ou de outra pasta |
| `arquivo ilegivel: ` | o arquivo da lista nao existe ou nao abre |
| `script sem Name` | carta sem linha `Name:` |
| `nome ja existe na base: ` | outro script da base (zip ou solto fora da lista) tem o mesmo `Name:`; o Forge trocaria a carta antiga em silencio |
| `arquivo ja existe na base: ` | a base tem um script com o mesmo nome de arquivo em outra pasta; o Forge desduplica pelo nome do arquivo |
| `palavra-chave desconhecida: ` | `K:` que cai em `Keyword.UNDEFINED` e cuja cabeca (antes do `:`) nenhuma carta da base usa |
| `token inexistente: ` | valor de `TokenScript$` sem arquivo em `tokenscripts` (nem novo) e que nenhuma carta da base usa; com ` (recusado neste lote)` no fim, o token e novo mas foi recusado (em cadeia: token aceito que cria token recusado tambem cai) |
| `o Forge nao carregou a carta` / `o Forge nao carregou o token` | o script nao entrou no banco do Forge |
| `habilidade invalida: ` | excecao ao criar a carta e montar gatilhos/substituicoes: `ApiType`, `TriggerType`, `StaticAbilityMode` desconhecidos, SVar de `Execute$`/`ReplaceWith$` faltando |
| `o Forge reclamou do script: ` | o Forge escreveu no stdout/stderr enquanto criava a carta (ex.: `SubAbility 'X' not found`) |
| `codigo de edicao ja existe: ` | edicao nova com o `Code=` de uma edicao da base (`res/editions` fora da lista) ou de outra edicao do lote; o Forge so troca a chave da repetida e segue |
| `o Forge nao carregou a edicao` | edicao da lista sem `Code=`, fora do primeiro nivel de `editions/`, ou cujo codigo no Forge aponta para outro `Name=` |
| `excecao na partida de fumaca: ` | a carta lancou excecao numa partida de fumaca |
| `o Forge nao leu o script: ` | so com `ok: false`: o leitor de cartas lancou excecao (no initialize, ou depois dele num script que nao entrou no banco) |

## Partida de fumaca (`--fumaca SEGUNDOS`)

- Partidas IA x IA (perfil `Default`), `Constructed`, com as cartas aceitas na checagem estatica que ainda nao foram
  jogadas: cada jogador leva uma fatia diferente de ate 23 delas (dando a volta na lista), ate 4 copias de cada nos
  23 lugares e 17 basicos na proporcao das cores. Plano, esquema, vanguarda, conspiracao, masmorra, atracao e
  engenhoca ficam fora do baralho (passam so pela checagem estatica). Cada partida tem no maximo 45 s.
- So terrenos basicos alem das novas: a excecao sempre cai numa carta nova. Culpa: o nome da carta no texto da
  excecao; senao a carta nova na pilha; senao a ultima carta nova conjurada, resolvida ou que entrou no campo.
- A culpada sai do baralho, vira recusada (`excecao na partida de fumaca: `) e a partida seguinte roda sem ela.
- Para quando todas as cartas foram jogadas (conjuradas, resolvidas ou entraram no campo), quando o prazo acaba ou
  quando nao sobra carta. A semente da partida `i` e `seed + i`.
- `fumaca.status`: `ok` (todas jogadas); `prazo` (o tempo acabou antes; nao e erro); `sem-cartas` (nada para
  jogar); `excecao sem culpada: ...` (para na hora; nenhuma carta recusada por ela).
- `fumaca.jogadas`: as cartas novas que de fato foram jogadas. Carta aceita fora dessa lista passou so pela checagem
  estatica.
- So rode sem partida do usuario: a fumaca usa CPU cheia e ate 768 MB de heap.

## Medicao com sets reais (04/12/2026)

Forge `3a025afa`, ponte `target/forge-ponte.jar`, Java 17.0.12, `-Xmx768m`. Staging montado como o orquestrador vai
montar: res minima (`res-minima.md`), `cardsfolder.zip` com o cardsfolder do clone MENOS as cartas que so existem em
Reality Fracture, Reality Fracture Commander, Star Trek e Star Trek Commander (33.690 no zip), essas 395 soltas e as 4
edicoes na lista.

| | resultado |
|---|---|
| exit | 0, `ok: true`, `cartasNaBase` 33.563 (= o clone) |
| checagem estatica | 395 aceitas, **0 recusadas** (nenhum falso positivo nas cartas reais), ~6 s com o initialize |
| `--fumaca 90 --seed 1`, um baralho com as 395 | 7 partidas, 75/395 jogadas: a IA so compra ~20 cartas por partida |
| `--fumaca 90 --seed 1`, fatias por jogador (o atual) | 45 partidas, 1.220 turnos, **373/395 jogadas**, 0 excecoes, `status: prazo`, 96 s no total |

Fixtures (`ValidarTest`, base de 6 cartas no zip, ~3-9 s cada): carta valida aceita; `K:Florpwalk`,
`AB$ Florpificar` e `TokenScript$ mtgpro_token_que_nao_existe` recusadas com motivo; edicao sem `Date=` derruba o
initialize (exit 3, `lote` "o Forge nao subiu: NullPointerException ..."); token novo aceito e usado por carta nova;
script novo com `Name:Grizzly Bears` recusado; token novo com `K:Florpwalk` recusado e a carta que o cria recusada em
cadeia; `SETCOLORID:abc` ao lado da valida da exit 3 (`lote` "o Forge nao leu o lote") com so o ilegivel em
`recusadas`; `editions/../cardsfolder/...` e `cardsfolder/../lists/...` recusados como caminho fora (`tipo` null);
edicao nova com `Code=DOM` recusada (`codigo de edicao ja existe: DOM`); `SVar:X:Number$Florp` num gatilho de entrada passa na estatica e e
recusado pela fumaca (`NumberFormatException: For input string: "Florp"`), com a partida seguinte jogando o resto.

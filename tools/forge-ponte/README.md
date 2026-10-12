# forge-ponte

Ponte Java entre o `mtg-server` e o motor do [Forge](https://github.com/Card-Forge/forge):
sobe o Forge sem tela, roda a partida e traduz estado e eventos para o nosso
`GameView`/`MatchEvent` (`crates/mtg-core/src/view.rs`), uma linha JSON por mensagem no stdout.
Plano: `data/ponte-forge/plano-motor-forge.md`. Medições: `data/ponte-forge/fase0-ponte.md`.

## Licença

**Esta pasta (`tools/forge-ponte/`) é GPL-3.0** (`LICENSE`), porque compila e roda contra o
Forge, que é GPL-3.0. O resto do repositório MTGPRO não muda de licença. Nenhuma linha de
fonte do Forge está aqui: a ponte depende dos jars dele instalados no `~/.m2`.

## Pré-requisitos

- JDK 17 (`C:\Program Files\Java\jdk-17`) e Maven 3.9 (a Fase 0 usou
  `%LOCALAPPDATA%\mtgpro\tools\apache-maven-3.9.16`, chamado pelo caminho completo).
- Os 4 módulos do Forge (`forge-core`, `forge-game`, `forge-ai`, `forge-gui`) no `~/.m2`,
  no commit de `FORGE_VERSION`. Comandos em `fase0-ponte.md`, seção 2.
- `forge-gui/forge.profile.properties` no clone do Forge com `userDir` e `cacheDir` fora do
  `%APPDATA%\Forge`. Sem ele a ponte recusa subir (o Forge cairia no perfil do Forge desktop).

## Compilar e testar (Git Bash)

```bash
export JAVA_HOME="/c/Program Files/Java/jdk-17"
M=/c/Users/gedasio.filho/AppData/Local/mtgpro/tools/apache-maven-3.9.16/bin/mvn
$M -B -f tools/forge-ponte/pom.xml package   # roda os testes e gera target/forge-ponte.jar
$M -B -f tools/forge-ponte/pom.xml test      # só os testes de contrato
```

## Rodar

```bash
java -Xmx768m -Djava.awt.headless=true -Dsun.stderr.encoding=UTF-8 \
  -jar tools/forge-ponte/target/forge-ponte.jar \
  --assets C:/Users/gedasio.filho/AppData/Local/mtgpro/forge/forge-gui \
  --selftest --seed 1 [--observador espectador|onisciente|0..3] [--prazo 600]
```

Sem `--selftest` a ponte emite `ready` e lê comandos do stdin, um JSON por linha: `start` sobe a
partida (humano x IA do Forge), as respostas do humano voltam por `answer`/`attack`/`block`/`concede`,
e o EOF do stdin encerra a JVM. `--roteiro roteiros/humano-vermelho-x-ia-verde.jsonl` joga uma partida
inteira com um humano simulado, sem o Rust (sai 0 se terminou e exercitou mulligan, terreno, conjurar,
atacar, bloquear e alvo). Formatos, tipos de pergunta e medidas: `fase0-ponte.md`, seção 7.

## O fio, stdin (Rust para Java)

| `type` | Campos |
|---|---|
| `start` | `format` (`constructed`/`commander`), `seed`, `timeoutMs`, `matchTimeoutS`, `observer`, `seats[{name, human, aiProfile, cards[{name,count}], sideboard[...], commanders[]}]` |
| `answer` (ou `choice`) | `seq`, `index` |
| `attack` | `seq`, `assignments[[objectId, {"Player":n} \| {"Planeswalker":id} \| {"Battle":id}]]` |
| `block` | `seq`, `assignments[[bloqueador, atacante]]` |
| `concede` | — |
| `armStop` | `step`, `armed` (aceito; efeito na Fase 3) |

## O fio, stdout (Java para Rust, UTF-8, uma linha por mensagem, `\n`)

| `type` | Campos |
|---|---|
| `ready` | `forgeCommit`, `forgeCommitReal`, `cards`, `initMs`, `java`, `heapMaxMb`, `ponte` |
| `init` | `players` (nomes por assento), `view` (`GameView`) |
| `events` | `events` (`MatchEvent[]`), `view` |
| `ask` | `seq`, `player`, `prompt`, `kind`, `options` (`ChoiceOption[]`), `timeoutMs`, `defaultIndex` |
| `rejected` | `seq`, `message` (a pergunta continua aberta) |
| `notice` | `player`, `message` |
| `done` | `outcome` (`GameOutcome`), `turns`, `durationMs`; extras: `seed`, `winner`, `status` |
| `error` | `message`; `unknownCards` quando o `start` traz carta que o Forge não conhece |

Tudo que o Forge imprime vai para o stderr.

## Fixtures de contrato

`src/test/resources/contrato/` tem o JSON exato de cada tipo de linha (`quadro-*.json`, inclusive
um `quadro-ask-*.json` por tipo de pergunta), o que o Rust deve mandar (`quadro-answer-*.json`,
`quadro-start.json`) e trechos reais do `--selftest` (`autoteste-*.jsonl`) e do `--roteiro`
(`roteiro-*-asks.jsonl`). O lado Rust reusa esses arquivos para provar que desserializam nos tipos
de `mtg_core::view`/`protocol.rs`. Depois de mudar o formato de propósito:
`mvn test -Dtest=ContratoJsonTest+ContratoPerguntasTest -Dcontrato.regravar=true`.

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

## Commander e mesa de 3-4 (Fase 4)

`start` aceita de 2 a 4 assentos (no máximo 1 humano) em `constructed` ou `commander`. Em
`commander` cada assento leva `commanders` (o nome do comandante; o Forge monta
`GameType.Commander` com `RegisteredPlayer.forCommander`: vida 40 e o comandante na zona de
comando). Identidade de cor, singleton e banidas são as do Forge (`DeckFormat.Commander`): baralho
fora da regra joga assim mesmo e o humano recebe um `notice` dizendo o que o Forge achou.

O que a ponte traduz a mais numa mesa de 4:

- `PlayerLost` **na hora** em que alguém sai da mesa (o Forge não tem evento para isso; a ponte vê
  o `hasLost` virar), com o motivo do modelo; os 4 assentos ficam no `view` até o fim.
- `commanderTax` em mana (`{2}` por lançamento anterior, como o `commander::cast_tax` do motor
  MTGPRO), `commanderDamage` por comandante, zona de comando por assento.
- Ataque: todo rótulo diz contra quem ("Atacar Forge 3 com X"; no duelo segue "Atacar com X"), e o
  defensor jogador vai em `players`; o `attack` par a par aceita `{"Player":n}` e
  `{"Planeswalker":id}` por criatura.
- "Devolver o comandante à zona de comando?" (CR 903.9a/b) chega como `confirm` em português, com
  **Sim** como padrão do prazo.
- Dano de combate com vários bloqueadores ou com atropelar (`assignCombatDamage`) vira a pergunta
  `divideCombatDamage`: o `ask` leva `combatDamage` (atacante, dano, bloqueadores com o letal de
  cada um — 1 com toque mortal —, o defensor quando a sobra pode ir a ele e a divisão padrão), a
  mesa responde `assignCombatDamage` e a ponte confere pela regra do Forge (`DivisaoDeCombate`):
  divisão ilegal volta `rejected` com o motivo. A opção 0 e o prazo aplicam a padrão.
- Mulligan: a pergunta do Londres é a decisão (devolver as N = ficar; "Mulligan de novo"), e a
  confirmação "Ficar com esta mão?" que o Forge faz depois dela sai respondida pela ponte.
- O desfazer do Forge fica desligado (D7): ele copiava o jogo inteiro antes de cada prioridade do
  humano. Medido no roteiro de Commander abaixo: pico de RSS 1.027 → 738 MB, vivo no fim 383 → 295 MB.

Roteiro: `--roteiro roteiros/commander-humano-x-3-ia.jsonl` (humano no assento 1 com Adeliz contra
3 IAs; exige terreno, conjurar, alvo, atacar e ataque espalhado por mais de um oponente).

## Mana na prioridade e cenário fixo (02/12/2026)

- A prioridade traz `Gerar mana com <carta>: <habilidade>` (a carta em `objects`), como clicar no
  terreno no Forge de mesa: a mana vai ao pool. Só mana não faz a ponte perguntar (segue sozinha como
  antes). Habilidade de mana com custo de mana pede o pagamento como qualquer custo.
- O `payMana` com fonte que não paga por enjoo de invocação diz o motivo no prompt
  (`(não paga: Leaden Myr entrou neste turno ...)`) e em `mana.unavailable`
  (`[{label, objects, reason}]`, só presente quando há alguma).
- `start` aceita `scenario` (só teste): linhas do `GameState` do Forge (`humanbattlefield=...`,
  `activephase=UPKEEP`...), aplicadas depois do mulligan. `--roteiro roteiros/cascading-cataracts.jsonl`
  usa isso para o relato do Cascading Cataracts e sai 0 só com as duas Dreadmaws no campo.

## O fio, stdin (Rust para Java)

| `type` | Campos |
|---|---|
| `start` | `format` (`constructed`/`commander`), `seed`, `timeoutMs`, `matchTimeoutS`, `observer`, `seats[{name, human, aiProfile, cards[{name,count}], sideboard[...], commanders[]}]` |
| `answer` (ou `choice`) | `seq`, `index` |
| `attack` | `seq`, `assignments[[objectId, {"Player":n} \| {"Planeswalker":id} \| {"Battle":id}]]` |
| `block` | `seq`, `assignments[[bloqueador, atacante]]` |
| `concede` | — |
| `armStop` | `step`, `armed` (aceito; efeito na Fase 3) |
| `assignCombatDamage` | `seq`, `assignments[[bloqueador, dano]]`, `toDefender` (resposta ao `divideCombatDamage`) |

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
(`roteiro-*-asks.jsonl`). Fase 4: `quadro-ask-atacantes-mesa4.json`,
`quadro-ask-zona-de-comando.json`, `quadro-answer-ataque-mesa4.json`, e da partida real de
Commander de 4 `roteiro-commander-asks.jsonl` (todas as perguntas) e `commander-mesa4-trecho.jsonl`
(init, comandantes na zona de comando, volta à zona, imposto, eliminação no meio e o fim). O lado Rust reusa esses arquivos para provar que desserializam nos tipos
de `mtg_core::view`/`protocol.rs`. Depois de mudar o formato de propósito:
`mvn test -Dtest=ContratoJsonTest+ContratoPerguntasTest -Dcontrato.regravar=true`.

## Patches de carta do Forge: ensinar a IA (`forge-patches/`, 02/12/2026)

O Forge marca com `AI:RemoveDeck:All` as cartas que a IA dele não sabe jogar; além de tirá-las dos
baralhos gerados, o `AiController` **descarta** as habilidades delas na hora de escolher o que jogar
(contramágica e mana ficam de fora desse filtro). `forge-patches/res/` guarda o script inteiro de cada
carta ensinada (caminho relativo a `forge-gui/res/`), `manifesto.json` o sha256 do original no commit de
`FORGE_VERSION`. O jogo lê os scripts do clone em tempo de execução: aplicar vale na próxima partida,
sem recompilar nada.

```bash
node tools/forge-ponte/forge-patches/aplicar.cjs              # aplica (idempotente)
node tools/forge-ponte/forge-patches/aplicar.cjs --verificar  # sai 1 se algum não está aplicado
node tools/forge-ponte/forge-patches/aplicar.cjs --reverter   # volta ao original do commit (git show)
```

Só escreve por cima do original exato do commit (ou do próprio patch): se o Forge mudar a carta, o script
para com `DIVERGE` e o patch tem de ser refeito. Nada foi enviado ao Forge (upstream).

| Carta | Por que a IA não usava | Mudança (só script) |
|---|---|---|
| Swan Song | contramágica não passa pelo filtro, então já era usada, inclusive contra cantrip de 1 (dá 2/2 voador ao oponente) | `AILogic$ MinCMC.2` (lógica que o `CounterAi` já tem) e sem `RemoveDeck` |
| Command Beacon | habilidade filtrada pelo `RemoveDeck`; sem ele a IA sacrificaria o terreno mesmo sem imposto | `AILogic$ AnyMainPhase` + `AICheckSVar$ CommanderCasts`/`AISVarCompare$ GE1` (`Count$TotalCommanderCastFromCommandZone`): só com imposto >= 2 |
| Cabal Coffers | nenhuma: o `ComputerUtilMana` já usa mana de filtro com ganho líquido (`isFilterManaAbility`); a marca é antiga | só tirar o `RemoveDeck` |
| Gemstone Caverns | a abertura já funcionava; a mana de qualquer cor ficava numa sub-habilidade que a IA não enxerga | a habilidade única virou duas, exclusivas pelo marcador de sorte (`CheckSVar` como restrição de ativação, padrão de Mox Jasper/Mirrex); mesma regra |

| Nesting Grounds | habilidade filtrada pelo `RemoveDeck` | `AILogic$ MoveCounter` (lógica que o `PumpAi` já tem) e sem `RemoveDeck`. **Sem medição** (0.2.6, 05/12/2026) |
| Toxic Deluge | habilidade filtrada pelo `RemoveDeck` | `IsCurse$ True` e sem `RemoveDeck`. **Sem medição** (0.2.6, 05/12/2026) |

Toxic Deluge e Nesting Grounds entraram só com script, a pedido do usuário, e o jogo bom pede código
em `forge-ai`: escolher quanto de vida pagar no X (o `PumpAllAi` decide com o X ainda em 0, então a IA
provavelmente não conjura) e mover marcador de tipo qualquer. Medição antes -> depois com as mesmas sementes:
`forge-patches/medir/` (`gera.cjs` monta partidas IA x IA e cenários fixos, `lote.cjs` roda no máximo 2
JVMs, `analisa.cjs` conta oportunidades, usos e usos ruins pelo log do Forge reconstruído dos `logTail`).

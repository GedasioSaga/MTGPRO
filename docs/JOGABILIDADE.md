# Jogabilidade — o que o Forge tem e o MTGPRO não

**Escrito em:** 2026-08-27
**Bar:** `forge-gui-desktop` (Java, clone real lido linha a linha) + `docs/ref/forge/interface-overview.png`
**Método:** os nove defeitos vieram do dono do projeto jogando. Cada um foi
reproduzido ao vivo com `olho.js` antes de qualquer linha ser escrita.

---

## A frase que resume tudo

**O motor entrega decisões prontas; o Forge entrega ferramentas de decisão.**

`crates/mtg-core/src/action.rs:1-5` é explícito:

> *"O motor nunca pergunta nada de forma implícita: ele expõe uma `Request`
> pendente e enumera as `Action` legais para ela."*

Isso é a coisa certa para um bot: `(GameStateView, &[Action]) -> Action` é uma
assinatura limpa e testável, e é o que fez 864 testes existirem. Para um humano
é a coisa errada, e por um motivo simples: **um humano não escolhe entre
resultados, ele constrói o resultado**. Ninguém pensa "quero a opção 37 —
atacar com Goblin Piker e Goblin Chieftain no jogador 2 e Furnace Whelp no
jogador 3". Pensa "esse ataca aquele", três vezes.

O Forge resolve isso com uma pilha de `Input` (`forge-gui/src/main/java/forge/
gamemodes/match/input/`, 22 classes). Cada `Input` é um **modo de coleta**: ele
trava a UI, realça o que é clicável, acumula cliques, e só então produz uma
decisão completa para o motor.

```
Forge:   clique → estado parcial → clique → estado parcial → OK → Action
MTGPRO:  Action pronta ┐
         Action pronta ├→ lista de botões de texto → clique único
         Action pronta ┘
```

As duas pontas produzem a mesma `Action`. A diferença é quem monta.

---

## Os nove defeitos, com a causa

### 1. Cópias idênticas: só a primeira fica jogável

**Reproduzido:** mão com quatro Islands, `Island<JC> Island Island Island` — a
primeira realçada e clicável, as três seguintes mortas.

`crates/mtg-server/src/human.rs:186-196` dobra ações de rótulo igual para não
mostrar três botões lendo "Jogar Island". A dobra está certa — três botões
idênticos são ruído. O erro é que a opção sobrevivente carrega o `objects` **só
da primeira** ação dobrada, e `objects` é exatamente o que o cliente usa para
decidir qual carta acende (`ForgeMatch.tsx:linkChoiceToObjects`).

Resultado: a decisão que o servidor tomou por bom motivo (não repetir o texto)
vazou para uma segunda decisão que ninguém tomou (não acender as cartas).

**No Forge não existe** porque não há dobra: cada carta da mão é consultada
individualmente por `isSelectable`, e o realce é por carta, não por opção.

### 2. Hover no campo abre popup; devia alimentar o painel

`CardFace.tsx:73` traz `detailOnHover = true` por padrão. `Hand.tsx:159` passa
`false` explicitamente e alimenta o painel lateral. `CardPanel.tsx:124-131`
**não passa nada**, então o campo herda o popup.

O Forge não tem popup nenhum: `VPicture.java:46` é um painel dockável fixo, e
até o texto do prompt, ao receber o mouse, escreve nele
(`VPrompt.java:106-113`). Um lugar só para "a carta que estou olhando".

### 3. Controles de velocidade num trilho flutuante

`hud/PlaybackBar.tsx` é um overlay que se abre no hover, no canto. O Forge põe
tudo que é controle de sessão no **dock** (`VDock.java`), em ícones de 30px, e
o dock é dockável como qualquer painel.

### 4. Barra de navegação do app dentro do duelo

`ForgeMatch.tsx:509` renderiza `MenuBar` com abas Início / Editor / Perfil /
Ajustes. Durante uma partida essas abas estão desabilitadas — ocupam 39px de
altura para não fazer nada. O Forge não tem barra de app na tela de partida;
`concede` é um botão do dock.

### 5. Aba arrastada para fora não volta

`dockGeometry.ts:423-441` (`fillGap`): quando a última aba sai de uma célula, a
célula é **removida do array** e a área absorvida por um vizinho. Como o alvo
de soltar é o retângulo de uma célula existente (`Dock.tsx:377-382`), a célula
que sumiu deixa de ser alvo — e não há como devolver a aba para onde ela estava.

O Forge nunca fica sem alvo porque toda célula tem uma barra de abas visível
que aceita soltar, e o layout tem "restore default" no menu do dock.

### 6. Não dá para saber de quem é a vez

A trilha de fases acende no assento ativo (`PhaseTrack.tsx:89`) — correto, e
copiado do Forge. Mas é a *única* pista, ela é vertical, tem 12 chips de três
letras, e as duas trilhas ficam lado a lado. O `PromptPanel` diz `Priority:` e
`Turn:` em texto de 11px, no meio de outras quatro linhas.

O Forge tem a mesma trilha, mas: horizontal, embaixo do campo de cada jogador,
e a diferença de cor entre `CLR_PHASE_ACTIVE_ENABLED` e o resto é forte
(`PhaseLabel.java:164-188`).

### 7. Alvo de mágica não é escolhível clicando no alvo

`cast.rs:1639-1648` gera **uma `CastSpell` por combinação de alvo**. Lightning
Bolt com quatro alvos possíveis = quatro ações distintas, cada uma já com o
alvo dentro. Isso é informação completa, e chega ao cliente.

O cliente joga essa informação fora: `PromptPanel.tsx:97` filtra da lista de
texto toda opção com `objects.length > 0`, e o único caminho que sobra é clicar
na carta e receber um menuzinho de texto (`Hand.tsx:164-182`) com quatro linhas
lendo "Conjurar Lightning Bolt em Goblin Piker", "…em jogador 2", etc.

**O que falta é o modo.** `InputSelectTargets.java:50-81` mostra o que o Forge
faz no clique da carta: chama `setSelectables` nos alvos legais, realça, e
espera clique **no alvo**. `addTarget` (`:403-422`) acumula, e ao completar
`hasAllTargets()` fecha sozinho. Cancelar (`:152-156`) limpa tudo.

Nós já temos a informação para fazer isso sem tocar no motor: a união dos
`objects` das opções daquela carta **é** a lista de alvos legais.

### 8. Terreno não pode ser tapado à mão

`cast.rs:1662` — `collect_activation_actions` itera só `activated_abilities`,
que filtra `Ability::Activated` e descarta `Ability::Mana` (`card.rs:368-380`).
Mana é resolvida sozinha na hora de pagar, por `solve_mana` (`cast.rs:1018`).

Para um bot isso é ótimo. Para um humano, **a Mountain nunca é clicável** — e
tapar terreno antes de conjurar é gesto básico de Magic. Pior: sem mana
flutuante o jogador não tem como responder a um gatilho segurando mana.

`InputPayMana.java:82-111` é o contraste: clique no terreno ativa a habilidade
na hora; o botão "Auto" (`:375-387`) é *opcional* e roda o mesmo solver da IA.
Nós temos o solver; falta o clique.

### 9. Ataque não é montado, é escolhido de um cardápio

`combat.rs:454-536` (`attack_options`) enumera até `MAX_COMBAT_OPTIONS = 60`
combinações por heurística: todos contra cada defensor, alguns espalhamentos
round-robin, alguns subconjuntos. É uma amostra boa **para um bot**. Para um
humano é um cardápio: a combinação que ele quer pode simplesmente não estar
listada, e as que estão chegam como texto ("Atacar com Goblin Piker, Furnace
Whelp").

`InputAttack.java:169-315`: clique no defensor troca o `currentDefender`,
clique na criatura declara ataque contra ele, clique direito desfaz. Três
oponentes e seis criaturas é a mesma quantidade de cliques que um oponente e
uma criatura — não há explosão combinatória porque nada é enumerado.

O bloqueio tem o mesmo formato (`InputBlock.java:115-172`) e o mesmo buraco do
nosso lado: `combat.rs:695-721` documenta que espalhamento com K≥3 atacantes
não é enumerado.

---

## O que precisa existir

Três camadas, em ordem de custo:

| # | Camada | Toca o motor? | Resolve |
|---|---|---|---|
| A | Realce e foco corretos | não | 1, 2 |
| B | Chrome da partida (dock, abas, vez) | não | 3, 4, 5, 6 |
| C | Modos de coleta (`Input` portado) | 8 e 9 sim; 7 não | 7, 8, 9 |

A camada C é a que muda o jogo, e ela se divide de novo:

- **7 (alvo)** sai de graça: as opções já vêm todas, só falta o cliente parar
  de tratá-las como cardápio e passar a tratá-las como *índice de alvos*.
- **8 (mana manual)** precisa de `Action` nova no motor, exposta só para
  assento humano — o bot não deve ver, senão a busca dele passa a considerar
  tapar terreno à toa.
- **9 (ataque livre)** precisa que a legalidade deixe de ser "está na lista" e
  passe a ser "é válido", para uma `Action::Attack` montada no cliente. É a
  mudança mais profunda e a que mais precisa de teste.

---

## O que NÃO copiar do Forge

Nem tudo lá é bom, e copiar sem pensar é como o projeto perde tempo:

- **Menu de habilidades por clique direito** (`CMatchUI.java:1015-1074`) só
  existe porque o Swing não tem lugar melhor. Nosso menuzinho de desempate já
  cobre o caso.
- **`FPref` com dezenas de chaves de yield** (`YieldController.java:46-65`) é
  vinte anos de acumulação. O nosso `Cena` (`human.rs:82-104`) já resolve o
  caso comum com uma estrutura de quatro campos.
- **Bandas (banding)** (`InputAttack.java:194-215`) é mecânica de 1993 que
  quase nenhum baralho usa. Não é prioridade.

---

## Mais dois fios cortados, achados na varredura

Não estavam na lista do dono do projeto porque **não parecem defeito**: o botão
está lá, o ícone está lá, o clique responde. Só não faz nada. É o mesmo formato
do defeito 1 — a informação chega e alguém no meio do caminho não a passa
adiante.

### 10. Clicar no cemitério não abre o cemitério

`view.rs:115-121` — o `GameView` manda `graveyards`, `exiles` e `command` com o
**conteúdo inteiro**, não só a contagem. `PlayerDetailsPanel.tsx:122,142` já tem
`onClick={() => onOpenZone?.(zone)}` para as sete zonas. `Field.tsx:52,64,125`
já repassa a prop.

`ForgeMatch.tsx:435-443` passa `armedStops` e `onToggleStop` ao `<Field>` e
**nunca passa `onOpenZone`**. A prop opcional fica `undefined`, o `?.` engole o
clique, e o ícone com a contagem do cemitério é um botão que não abre nada.

Custo de fechar: pequeno. Não muda protocolo — o dado já está na tela, guardado
num objeto que ninguém lê. Só falta o modal, e `CardGallery.tsx` já existe.

### 11. Armar parada numa fase não para em nada

`PhaseTrack.tsx:86` desenha o chip com `aria-pressed={armed}` e chama
`onToggleStop`. `ForgeMatch.tsx:324-331` guarda num `useState`. Fim da linha:
`grep stop crates/mtg-server/src` devolve **dois comentários** e zero código.

O jogador clica em M2 esperando que o jogo pare nele, o chip muda de cor, e o
turno passa reto. Isso é pior que não ter o botão: a UI prometeu.

Para funcionar, o dado precisa atravessar quatro pontos que hoje não existem:

| # | Onde | O que falta |
|---|---|---|
| 1 | `protocol.rs` | mensagem de cliente que não é resposta a pergunta. Hoje só existe `Choice { seq, index }`, que responde algo em aberto; parada é **estado persistente**, não resposta |
| 2 | `routes.rs:727-825` | rotear a mensagem nova para um canal próprio — o `Receiver<Resposta>` atual só carrega resposta |
| 3 | `human.rs:65-78` | `HumanAgent` guardar as paradas armadas |
| 4 | `human.rs:301-303` | `vale_perguntar` é `legal.len() > 1`. Precisa virar "ou o passo atual está armado" — é exatamente o gancho que o comentário de `:296-300` diz que existe para isso |

O comentário em `human.rs:296-300` já previu este dia com todas as letras:
*"Um sistema de stops de verdade (MTGO) deixa ele escolher as fases em que quer
ser parado mesmo sem nada ter mudado; isto é o degrau anterior, e o lugar onde
aquilo vai morar quando existir."*

### O padrão

Três defeitos desta lista (1, 10, 11) e nenhum deles é erro de lógica. Os três
são **fio cortado no meio**: o produtor produz, o consumidor consome, e a
ligação entre os dois não foi escrita. É o mesmo modo de falha que o próprio
`HANDOFF.md` cataloga para o motor, na seção sobre as rodadas 4 a 8 —
*"o ganho vem de ligar encanamento que já existe"*.

Vale como regra de busca para as próximas rodadas: **prop opcional que ninguém
passa, e estado de React que ninguém lê, são bugs até prova em contrário.**

---

## Estado em 27/08/2026, ao fim da sessão

O que foi fechado, e com que prova. Nada aqui é "parece funcionar" — cada
linha tem um número que veio de rodar.

| # | Defeito | Estado | Prova |
|---|---|---|---|
| 1 | cópias idênticas não realçam | **fechado** | `Mountain*, Island*, Island*` — as duas Islands acesas juntas; `dobrar_opcoes` une `objects` |
| 2 | hover no campo abre popup | **fechado** | popups flutuantes = 0, painel preenchido = true |
| 3 | velocidade em trilho flutuante | **fechado** | trilho fora, 14 botões no dock, velocidade visível sem hover |
| 4 | barra de navegação no duelo | **fechado** | `MenuBar.tsx` apagado; zero rótulos de navegação na tela |
| 5 | aba do dock não reencaixa | **fechado** | 8 células, todas com barra de abas, menu de restaurar padrão |
| 6 | não se sabe de quem é a vez | **fechado** | prompt a 21px com o nome do jogador da vez destacado |
| 7 | alvo não escolhível clicando | **parcial** | máquina com 10 testes verdes, ligada na tela, prompt anuncia o modo — não capturado ao vivo (ver abaixo) |
| 8 | terreno não tapa à mão | **fechado** | `tapped: false → true`, pool `[0,0,0,0,0] → [0,0,0,1,0]` |
| 9 | ataque não é montado | **aberto** | não atacado |
| 10 | cemitério não abre | **aberto** | não atacado |
| 11 | parada de fase não para | **aberto** | não atacado |

### O erro de medição que custou três rodadas

O defeito 8 foi medido como **quebrado três vezes seguidas** depois de estar
funcionando. A causa não era o código: os instrumentos liam o `aria-label` da
carta procurando a palavra "virada", e o rótulo de terreno **nunca contém essa
palavra** — traz "com enjoo de invocação". A Mountain virava de verdade, o pool
recebia `{R}`, e a medição dizia que nada acontecia.

É a mesma armadilha que o protocolo de trabalho já nomeia — *a checagem roda na
mesma representação que o juiz julga* — só que numa forma mais sorrateira: eu
não medi nem o estado nem o pixel, medi uma **terceira** representação (o texto
de acessibilidade) que ninguém prometeu manter sincronizada com as outras duas.

Correção: `prova79.js` e `diag.js` leem `CardView.tapped` e
`PlayerView.manaPool` do `GameView`. E `ForgeMatch` passou a expor
`window.__mtgpro` sob `import.meta.env.DEV` — sem isso, medir esta tela de fora
é adivinhação, porque "clique não funcionou" e "pergunta ainda não chegou" e
"modo de alvo engoliu o clique" têm o mesmo sintoma no DOM.

### Dois defeitos achados por medir, que ninguém tinha reportado

**A supressão de mana não expirava.** O anti-afogamento gravava "o jogador
recusou este cardápio" sem prazo. Com três Montanhas no campo, o cardápio
continuava idêntico turno após turno, a supressão nunca soltava, e o jogador
**perdia o tap manual pelo resto da partida**. O sintoma era indistinguível do
defeito 8 nunca ter sido corrigido. Agora o turno faz parte da chave: a recusa
vale o turno em que foi dada, ao custo de uma pergunta por turno. Trancado por
`a_recusa_de_tapar_mana_expira_no_turno_seguinte`.

**O modo de alvo era invisível.** Ao clicar numa mágica com alvo, a mesa mudava
de realce e cliques fora do alvo passavam a ser ignorados — corretamente — mas
nada na tela dizia que existia um modo, o que ele esperava, ou como sair. O
Forge escreve a instrução no prompt e troca o rótulo do botão da direita para
cancelar; agora nós também, e o OK fica desabilitado durante o modo (ativo, ele
lançaria a mágica no primeiro alvo da lista, que o jogador não escolheu).

### Por que o 7 ficou parcial

A máquina (`input/modoAlvo.ts`) tem 10 testes verdes, incluindo o caso exato do
defeito — Lightning Bolt com duas criaturas e dois jogadores vira quatro alvos
acesos — e a mágica de dois alvos que acumula clique a clique. A ligação está
na tela e o `tsc`/`build`/`oxlint` passam.

O que **não** foi provado é o fluxo ao vivo: em 40 voltas de partida
automatizada, o roteiro não alcançou uma mágica com alvo em estado de ser
lançada (as que apareceram foram Sol Ring, Goblin Piker, Titan's Strength — sem
alvo, ou sem mana para pagar). Isso é limite do instrumento, não evidência
contra o artefato — mas também não é evidência a favor, e a diferença importa.

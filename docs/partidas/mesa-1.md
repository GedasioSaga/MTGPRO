# Mesa 1 — Commander 1x4, quatro assentos manuais (seed 101)

Comando usado (log e respostas em `target/partidas/m1/`, fora do git):

```
cargo run -q -p mtg-server --bin mesa-manual -- \
  --decks "data/decks-gerados/01-jazal-goldmane.txt,data/decks-gerados/04-kamahl-pit-fighter.txt,data/decks-gerados/05-bristly-bill-spine-sower.txt,data/decks-gerados/07-elas-il-kor-sadistic-pilgrim.txt" \
  --assentos "manual,manual,manual,manual" \
  --seed 101 --formato commander --limite-s 1800 \
  --respostas target/partidas/m1/respostas.txt > target/partidas/m1/mesa.log 2>&1
```

Log completo: `target/partidas/m1/mesa.log` (1075 linhas). Arquivo de
respostas: `target/partidas/m1/respostas.txt` (307 linhas, uma delas
rejeitada pelo motor — ver achado #2).

## Os quatro baralhos, e por que esses

Do README de `data/decks-gerados/` (doze baralhos, mecânica dominante
diferente em cada um), escolhi:

| Assento | Baralho | Comandante | Mecânica-alvo | Por que entrou |
|---|---|---|---|---|
| 0 | `01-jazal-goldmane.txt` | Jazal Goldmane (W) | First strike + bônus de ataque em massa (`{3}{W}{W}: atacantes +X/+X`) | Único que empilha dano em duas camadas (first strike vs. normal) e tem uma ativada que só compensa dentro da janela de combate — testei isso de propósito no turno 33. |
| 1 | `04-kamahl-pit-fighter.txt` | Kamahl, Pit Fighter (R) | Dano direto repetível (`{T}: 3 de dano a qualquer alvo`) + haste | Único com dano fora de combate indo direto na cara ou em criatura — exercita perda de vida por fonte não-combate e destruição de comandante por dano direto. |
| 2 | `05-bristly-bill-spine-sower.txt` | Bristly Bill, Spine Sower (G) | Landfall (`+1/+1` ao entrar terreno) + duplicação de marcadores | Único com gatilho de landfall e contador acumulativo — mecânica que nenhum outro baralho da mesa toca. |
| 3 | `07-elas-il-kor-sadistic-pilgrim.txt` | Elas il-Kor, Sadistic Pilgrim (WB) | Deathtouch + ganho de vida ao ETB + dreno ao morrer outra criatura | Único com gatilhos de morte/ETB e deathtouch — território de "aristocratas" que os outros três não cobrem. |

Cobertura resultante: 4 identidades de cor diferentes (W, R, G, WB), e quatro
janelas de decisão distintas (ativada em combate, ativada fora de combate,
gatilho de landfall, gatilho de morte/ETB) sem mecânica repetida.

## Números da partida

- **Turnos alcançados:** 35 (chegando ao upkeep do turno 35), partida
  **não terminou** — foi interrompida por orçamento de sessão com 3 dos 4
  jogadores ainda vivos (`outcome: "Ongoing"`).
- **Decisões manuais:** 306 respostas aceitas pelo motor (uma linha, a
  106ª tentativa de declarar ataque, foi rejeitada por erro de sintaxe meu
  — ver achado #2 — e reenviada corrigida logo em seguida).
- **Decisões por bot de reserva (estouro de `--limite-s`):** **0**.
  Conferido com `grep -ic "reserva"` (1 ocorrência — é a linha de elenco no
  início do log, listando o papel do bot, não uma decisão real) e
  `grep -ic "não respondeu"` (0 ocorrências). A partida foi 100% manual do
  primeiro ao último turno jogado; nenhuma decisão escapou para o bot.
- **Desfecho parcial:** o assento 3 (Elas il-Kor) foi eliminado no turno 34
  (vida chegou a -3, `hasLost: true`), depois de ter recasteado o
  comandante três vezes e perdido a corrida de dano. Assento 0 (Jazal) 37
  vida, assento 1 (Kamahl) 38 vida, assento 2 (Bristly Bill) 43 vida — os
  três seguiam vivos quando o orçamento acabou.

## Achados

### 1. CARDÁPIO ERRADO — o menu de "Atacar com X" não deixa escolher qual dos 3 oponentes é atacado

Numa mesa de 4 jogadores, a opção enumerada de ataque (`{"type":"choice", ...}`)
nunca oferece "contra quem". O rótulo é sempre só "Atacar com <criatura(s)>",
sem submenu de alvo — e o motor escolhe um defensor sozinho, sem avisar qual,
até o log confirmar depois do fato.

- **Reprodução:** seed 101, assento 3, turno 12, seq 11. Prompt:
  `"Declarar atacantes"`, opções `[0] Não atacar` / `[1] Atacar com Elas
  il-Kor, Sadistic Pilgrim`. Respondi `3 {"type":"choice","seq":11,"index":1}`.
  O log resolve com `"T12 Declare Attackers: Elas il-Kor, Sadistic Pilgrim
  ataca 01-jazal-goldmane"` — o motor escolheu o assento 0 como defensor sem
  nunca ter perguntado.
- Existe um caminho alternativo fora do cardápio (`declareAttack` com
  `assignments` explícitos — documentado na minha instrução de tarefa) que
  **resolve isso de fato** quando usado corretamente (ver achado #2), mas
  **um jogador que só lê o cardápio enumerado nunca vai descobrir que dá
  para escolher o alvo** — a interface não sugere que a escolha existe.
- Gravidade: alta para uma mesa 1x3. Ataque é a decisão mais importante de
  Commander multiplayer, e o cardápio padrão a esconde.

### 2. TEXTO — a chave `player` do comando `declareAttack` é case-sensitive e falha em silêncio para quem está jogando

A minha própria instrução de tarefa documenta o formato
`{"type":"declareAttack","assignments":[[<objeto>,{"player":<id>}]]}` (chave
minúscula). O motor **rejeita** essa grafia sem avisar o jogador — só grava
no log, não reflete na tela.

- **Reprodução:** seed 101, assento 3, turno 16, seq 18. Enviei
  `3 {"type":"declareAttack","seq":18,"assignments":[[399,{"player":1}]]}`.
  O prompt seguinte repetiu **idêntico** (`seq":18` de novo), como se nada
  tivesse acontecido. Só o log revela o motivo:
  `LOG {"assento":3,"erro":"unknown variant \`player\`, expected one of
  \`Player\`, \`Planeswalker\`, \`Battle\`","evento":"linha_invalida"}`.
  Reenviando com `{"Player":1}` (maiúscula) funcionou.
- Isso empilha com o achado #1: o único caminho documentado para escolher o
  defensor tem uma armadilha de maiúscula/minúscula que quem só vê a tela
  (sem grep no log) não tem como diagnosticar — a resposta simplesmente
  "não fez nada".

### 3. TEXTO — rótulo "jogador N" (1-indexado) contra "assento N" (0-indexado) do resto da mesa gera alvo errado

Menus de habilidade que miram jogador mostram `"em jogador 1"`,
`"em jogador 2"` etc., mas o campo interno é 0-indexado
(`"jogadores":[0]`, `"jogadores":[1]`...) — o mesmo índice usado em todo o
resto do log e do `--view` como `assento 0`, `assento 1`. Essa mistura de
convenções me fez mirar o jogador errado de verdade, dentro desta própria
sessão.

- **Reprodução:** seed 101, assento 3, turno 16, seq 22. Eu queria
  descartar uma carta do assento 1 (Kamahl) com Implement of Malice, e
  escolhi a opção rotulada `"Ativar Implement of Malice (habilidade 1) em
  jogador 1"` (`objects=[334] jogadores=[0]`). O descarte seguinte pediu
  carta à mão do **assento 0** (Jazal), não do assento 1 — confirmado pelo
  próximo frame `"assento 0 — descarte cartas"`.
- Não é uma regra de Magic quebrada (o efeito atingiu *um* jogador válido),
  mas é exatamente o tipo de rótulo ambíguo que o usuário vai ler e
  interpretar errado, do jeito que eu interpretei.

### 4. Cobertura não fechada (não é achado de regra, é limite da minha partida) — landfall de Bristly Bill nunca foi de fato exercitado

O comandante do assento 2 tem como mecânica-alvo o landfall
(`+1/+1` ao entrar terreno). Nas cinco vezes em que um Forest entrou sob
controle do assento 2 nesta partida (turnos 3, 7, 11, 15, 27), conferi o
estado do campo de batalha no frame exatamente daquele evento: em **todas
as cinco**, Bristly Bill **não estava em campo** no instante em que o
terreno entrou — ele tinha acabado de ser recastado no mesmo turno, e nas
minhas jogadas o terreno sempre entrou *antes* do comandante em vez de
depois. Único marcador `+1/+1` que apareceu no jogo inteiro foi o ETB de
Shinewend (`"T9 Main 1: Shinewend entra com 1 marcador(es) PlusOnePlusOne
(CR 614)"` — grep confirma que é a única linha do tipo em 1075 linhas de
log). Não afirmo que landfall está quebrado — nunca cheguei a testar o
caso "comandante já em campo, joga terreno num turno seguinte". Isso fica
como lacuna explícita, não como bug.

## O que travou primeiro

Nada travou a mesa no sentido literal — ela nunca parou de perguntar nem
repetiu pergunta por erro dela. O que mais atrapalhou jogar de verdade foi
o achado #1 combinado com o #2: a única forma de controlar contra quem
atacar (essencial numa mesa de 4) exige abandonar o cardápio inteiro e
escrever JSON cru com uma capitalização que não está documentada de forma
óbvia. Se eu não tivesse ido direto ao log depois da minha primeira
tentativa (achado #2), teria jogado a partida inteira sem nunca escolher
quem atacar — que é exatamente o que a rodada anterior (mesa 2, mesmo
achado não documentado lá) provavelmente fez, atacando sempre o defensor
padrão do motor.

## Tempos entre resposta e pergunta seguinte

Não tenho timestamp do motor (o log não grava relógio de parede por linha),
então não posso dar um número de latência rigoroso do servidor. O que
posso reportar com honestidade: em toda a partida, entre escrever a linha
de resposta e o `pergunta-aberta.mjs` mostrar a pergunta seguinte, usei um
`sleep 1` de folga proposital antes de checar — e a pergunta seguinte
**sempre** já estava pronta nesse intervalo, nunca precisei checar duas
vezes ou esperar mais. Isso não prova latência sub-segundo do motor com
precisão, só que, com a folga que dei, nunca observei fila nem demora
perceptível — não meço isso como número porque seria inventar precisão que
não tenho.

## Regras confirmadas corretas (evidência positiva, para quem for auditar)

- **CR 903.9** (comandante morto/exilado vai para a zona de comando se o
  controlador escolher) disparou e foi respeitado **5 vezes**, conferido
  linha a linha no log: turno 10 (Bristly Bill, morto por Abrade), turno 16
  (Elas il-Kor, morta em combate bloqueando com deathtouch), turno 22
  (Elas il-Kor de novo, mesma situação — bloqueou Greater Forgeling), turno
  26 (Bristly Bill de novo, morto pelo ping de Kamahl), turno 28 (Kamahl,
  **exilado** por Consign to the Pit — confirma que 903.9 cobre saída por
  exílio, não só morte/cemitério).
- **CR 704.5g/704.5h** (dano letal / dano de toque mortal) citadas
  corretamente nas mortes por deathtouch (turno 16, turno 22).
- **CR 800.4a** (objetos e efeitos de um jogador saem da partida junto com
  ele) citada corretamente na eliminação do assento 3 no turno 34, e a
  ordem de turnos pulou corretamente o jogador eliminado (turno 35 foi
  para o assento 2, não para o assento 3 morto).
- Taxa de comandante escalou corretamente a cada recast (confirmado pelo
  custo maior de mana gasto em cada relançamento de Bristly Bill e Kamahl).
- Gatilho de sacrifício (`Implement of Malice` indo ao cemitério: compra
  carta) resolveu corretamente.

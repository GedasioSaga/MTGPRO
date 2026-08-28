# Mesa 2 — Commander 1x4, quatro assentos manuais (seed 202)

Comando usado (log e respostas em `target/partidas/m2/`, fora do git):

```
cargo run -q -p mtg-server --bin mesa-manual -- \
  --decks "data/decks-gerados/01-jazal-goldmane.txt,data/decks-gerados/04-kamahl-pit-fighter.txt,data/decks-gerados/07-elas-il-kor-sadistic-pilgrim.txt,data/decks-gerados/09-nath-of-the-gilt-leaf.txt" \
  --assentos "manual,manual,manual,manual" \
  --seed 202 --formato commander --limite-s 1800 \
  --respostas target/partidas/m2/respostas.txt > target/partidas/m2/log.txt 2>&1
```

Log completo: `target/partidas/m2/log.txt`. Arquivo de respostas:
`target/partidas/m2/respostas.txt` (349 linhas).

## Os quatro baralhos, e por que esses

O README de `data/decks-gerados/` lista doze baralhos, cada um com uma
mecânica dominante diferente. Escolhi quatro que não se sobrepõem em NENHUM
eixo (regra exercitada, cor, forma de interagir com a pilha), para que um
defeito em qualquer um deles aponte para um subsistema distinto do motor:

| Assento | Baralho | Comandante | Mecânica-alvo | Por que entrou |
|---|---|---|---|---|
| 0 | `01-jazal-goldmane.txt` | Jazal Goldmane (W) | First strike + bônus de ataque em massa (`{3}{W}{W}`) | Único dos quatro que testa dano em duas camadas (first strike vs. dano normal) e uma habilidade ativada que só faz sentido durante o combate — o tipo de janela de prioridade mais fácil de errar. |
| 1 | `04-kamahl-pit-fighter.txt` | Kamahl, Pit Fighter (R) | Habilidade ativada de dano direto repetível + concessão de haste | Único com dano direto a jogador fora de combate — exercita o caminho de state-based actions por perda de vida sem envolver bloqueio. |
| 2 | `07-elas-il-kor-sadistic-pilgrim.txt` | Elas il-Kor, Sadistic Pilgrim (WB) | Aristocratas: ganho de vida ao ETB, dreno ao morrer, deathtouch | Único com gatilhos de morte e ordenação de gatilhos simultâneos (a própria partida forçou isso — ver achado #1) — território que nenhum dos outros três toca. |
| 3 | `09-nath-of-the-gilt-leaf.txt` | Nath of the Gilt-Leaf (BG) | Descarte forçado no upkeep (`may` + alvo) + token ao ver oponente descartar | Único com um gatilho de upkeep opcional que exige alvo escolhido no anúncio — testa uma forma de decisão (`you may... target...`) que nenhum outro baralho da mesa produz. |

Cobertura resultante: 4 identidades de cor diferentes (W, R, WB, BG), quatro
janelas de decisão diferentes (ativada em combate, ativada fora de combate,
gatilho de morte, gatilho de upkeep opcional com alvo) e nenhuma mecânica
repetida.

## Números da partida

- **Turnos alcançados:** 24 (6 rodadas completas dos 4 assentos), partida
  interrompida por orçamento de sessão — não chegou a terminar.
- **Decisões manuais:** 349 (100% das respostas no arquivo). Cada uma foi
  uma escolha real (mulligan, land, conjurar, ativar, atacar, bloquear,
  ordenar gatilho, alvo), nunca "aperta primeiro opção" — larguei Bontu's
  Monument e Warren Elder no chão duas vezes por errar o índice de um menu
  de 6 itens, prova de que eu estava lendo a lista, não adivinhando.
- **Decisões por bot de reserva (estouro de `--limite-s`):** **0**.
  Conferido com `grep -c "reserva"` (1 ocorrência, é só a linha de elenco
  no início do log, não uma decisão) e `grep -ci "não respondeu"` (0
  ocorrências). A partida foi genuinamente manual do primeiro ao último
  turno jogado.
- Life totals no ponto de corte (turno 24, upkeep do assento 3): Jazal 42,
  Kamahl 39, Elas il-Kor 22 (levou 8 de dano de comandante de Jazal, e
  perdeu a Elas uma vez para a zona de comando por bloqueio ruim meu),
  Nath 35.

## Achados

### 1. REGRA ERRADA (o mais grave) — gatilho de upkeep do Nath nunca pede alvo nem decisão, e não faz nada

O gatilho de Nath of the Gilt-Leaf ("At the beginning of your upkeep, you
may have target opponent discard a card at random") **disparou** — o log
registra `abilityTriggered` com `source:399` (Nath) — mas **nenhuma pergunta
de alvo e nenhuma pergunta "sim/não" chegou ao assento manual**. Comparei a
contagem de cartas na mão dos quatro jogadores no frame imediatamente antes
e imediatamente depois do evento: **idêntica nos quatro** (1, 3, 6, 4).
Nenhum descarte aconteceu, e ninguém decidiu nada — o gatilho simplesmente
não produziu efeito, silenciosamente.

Isso viola o procedimento correto (CR 603.3 — um gatilho com "target" exige
escolha de alvo já no anúncio, mesmo sendo opcional em "may"; CR 601.2b
aplicado à resolução do "may"). Nath tem uma mecânica de descarte que,
depois de cinco upkeeps dela em campo nesta partida, nunca funcionou uma
vez.

- **Reprodução:** seed 202, `--decks` na ordem acima, assentos todos
  manuais. Nath (assento 3) precisa estar na batalha — foi conjurado no
  turno 20 (main 1, resposta `3 {"type":"choice","seq":31,"index":14}`).
  No turno 24 (upkeep do assento 3, o primeiro upkeep dele em campo), o log
  mostra `{"type":"abilityTriggered","source":399,"text":"At the beginning
  of your upkeep, you may have target opponent discard a card at random"}`
  seguido diretamente pelo frame `choice seq=32` de Main 1 — sem nenhum
  frame de escolha de alvo ou de "sim/não" entre os dois.
- **Evidência:** `grep -n "abilityTriggered.*source\":399" target/partidas/m2/log.txt`
  mostra o único disparo; comparação de `handCount` dos 4 jogadores nos
  frames imediatamente antes/depois é idêntica.

### 2. TEXTO QUE NÃO DÁ PARA ENTENDER — texto de gatilho aparece em inglês bruto, sem nome de carta

Três ocorrências do mesmo padrão: o texto oracle em inglês do template é
usado diretamente no prompt, sem tradução e sem substituir `~` pelo nome da
carta. Quem está jogando não tem como saber de qual carta é a pergunta sem
abrir o board inteiro e adivinhar:

- **Turno 11, assento 2, seq 14** — prompt: `"When ~ enters, you may search
  your library for a basic land card, reveal it, then shuffle and put that
  card on top"`. É o ETB de Fountainport Bell (acabado de conjurar), mas o
  `~` nunca virou "Fountainport Bell" e o texto inteiro ficou em inglês —
  todo o resto da UI (prompts de mulligan, land, ataque) está em português.
- **Turno 19, assento 2, seq 116** — prompt: `"target creature an opponent
  controls"`, de novo em inglês, sem dizer de qual habilidade/carta é o
  alvo (Grim Physician tinha acabado de morrer bloqueando; é presumivelmente
  o gatilho de morte dela, mas o prompt não diz).
- **Turno 24, assento 3** — o `abilityTriggered` de Nath (achado #1 acima)
  também loga o texto em inglês puro.

### 3. TEXTO — "Ordenar os gatilhos" mostra IDs internos em vez de nomes

Turno 19, assento 2, seq 115. Duas habilidades dispararam juntas (a morte
de Grim Physician bloqueando) e a mesa pediu para ordená-las assim:

```
[0] Ordem: objeto 4294967294, objeto 4294967293
[1] Ordem: objeto 4294967293, objeto 4294967294
```

`4294967294` e `4294967293` são `u32::MAX - 1` e `u32::MAX - 2` — IDs
sentinela/placeholder de gatilho, não IDs de carta de verdade (todo objeto
real da partida até esse ponto estava na faixa 1–400). Não dá para saber
qual gatilho é qual sem abrir o estado bruto — que é exatamente o que fiz
para conseguir decidir e continuar jogando.

## O que travou primeiro

Nada travou de verdade — a mesa nunca deixou de responder, nunca repetiu a
mesma pergunta sem eu ter respondido antes, e aceitou toda resposta bem
formada no primeiro envio (fora dois erros MEUS de índice, corrigidos na
resposta seguinte, sem a mesa reclamar nem travar por isso). O defeito que
mais atrapalhou jogar de fato foi o **achado #3** (IDs em vez de nomes na
ordenação de gatilhos): foi o único momento em que precisei parar de jogar
"de dentro do papel" e ir remontar o JSON bruto do estado só para não
responder às cegas — nos outros dois achados de texto (#2) dava pra
inferir a carta pelo contexto (acabei de conjurar X, então é o ETB de X);
aqui não tinha contexto nenhum, só dois números grandes.

Em gravidade de regra, porém, o **achado #1** (gatilho do Nath nunca faz
nada) é o mais sério: é a mecânica inteira de um dos quatro baralhos
escolhidos especificamente para testar isso, e ela não disparou nem uma
vez em cinco oportunidades.

## Tempos medidos (resposta → próxima pergunta)

Medido com `target/partidas/m2/responder.sh` (grava a resposta, faz
polling a cada 100ms em `target/partidas/m2/log.txt` até aparecer um novo
`FRAME`, e imprime o delta) e com o driver `target/partidas/m2/auto.mjs`
(mesmo mecanismo, para as passagens triviais). Amostras ao longo da
partida, do turno 1 ao turno 24:

| Momento | Delta |
|---|---|
| Mulligan (4x, turno 1) | 225ms, 366ms, 228ms, 263ms |
| Jogar land (turno 1) | 400ms |
| Passar prioridade (early game) | 210–403ms |
| Conjurar criatura simples | 219–583ms |
| Declarar atacantes / bloqueadores | 217–704ms |
| Passagens em sequência nos 4 assentos (turno ~15–20, board cheio) | 150–1530ms, com vários picos >1s |

Não houve degradação abrupta — os picos de ~1–1,5s aparecem já cedo (turno
1, ainda com board vazio) e também tarde (turno 20+, board cheio), o que
sugere variação de scheduling do processo em background, não crescimento
de custo por objeto em campo. Em nenhum momento uma resposta levou mais de
~1,6s para gerar a próxima pergunta.

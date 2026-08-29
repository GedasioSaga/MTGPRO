# Sondagem da interface web — botão por botão contra `docs/mapa-da-mesa.md`

Levantado em 28/08/2026, worktree `jogabilidade-forge`. Servidor (`mtg-server`,
release) + cliente Vite (`web`, porta 5173) subidos localmente; mesa exercitada
via Playwright (browser real, sem mock). Partida real: Commander 1x4, assento 1
(Conclave of Emmara, WG) sob meu controle, três bots heurísticos nos outros
assentos, seed `854095326`.

## Como o ambiente foi levantado (e por que isso já é um achado)

`cargo run -p mtg-server` **não subiu** de forma confiável: outro workflow
compilava o mesmo `target/` em paralelo (dezenas de processos `cargo`/`rustc`
simultâneos, confirmados via `tasklist`), e por duas vezes o `mtg-server.exe`
que eu tinha acabado de subir **morreu sozinho, sem panic no log**, poucos
segundos depois de responder `200` em `/api/stats` — coerente com o outro
processo de build tentando relincar o mesmo caminho de binário. A correção que
funcionou: copiar o `.exe` já compilado para fora de `target/` com outro nome
(`mtg-sonda/mtg-server-sonda.exe`) e rodar dali. Isso não é defeito da
interface, mas registra que **medir esta mesa exige isolar o binário do
workflow de build concorrente** — quem repetir este teste no mesmo tipo de
ambiente vai bater na mesma armadilha.

A primeira consequência prática: quando o servidor caiu no meio da primeira
tentativa de partida, **o cliente não avisou** — ele silenciosamente caiu para
a partida de demonstração embutida (a mesma que `README.md` descreve como
fallback offline) e eu só percebi porque o *log* do console do browser tinha
8 erros de WebSocket/502. Isso está fora dos 27 controles mapeados, mas é
grave o bastante para entrar na lista final.

## Tabela — cada controle do mapa, testado

| # | Controle (mapa) | Resultado | Evidência |
|---|---|---|---|
| 1 | Botão OK do PromptPanel (rótulo dinâmico) | **Funciona** | Testado em três rótulos diferentes: "Ficar com a mão" (mulligan), "OK" genérico (passar prioridade em Upkeep/Draw/Main1/Declare Attackers) |
| 2 | Botão direito — Mulligan / Cancel / End Turn | **Funciona** | "Mulligan" tomado de propósito (mão de 0 terrenos) → nova mão de 7 com 2 terrenos; "End Turn" testado em Declare Attackers: arma ("Clique de novo para confirmar"), 2º clique confirma |
| 3 | Lista rolável de opções | **Não exercitado** | Nenhuma decisão da minha partida ofereceu 3+ opções sem carta (só binárias e cliques de carta). Não é falha — não surgiu a situação |
| 4 | Clique numa carta da mão | **Funciona** | Land drop (Forest, Plains — rótulo "Jogar X"), conjurar sem alvo (Elvish Mystic — rótulo "Conjurar X") |
| 5 | Clique numa carta do campo | **Funciona, mas expõe bug de regra** | Ver achado nº 1 abaixo — ativar habilidade de mana de uma criatura funcionou mesmo com "enjoo de invocação" |
| 6 | Clique no avatar/vida de jogador | **Não exercitado** | Nenhuma mágica com alvo de jogador chegou à minha mão dentro da janela testada |
| 7 | Confirmar ataque / Não atacar | **Não exercitado** | Meu único bicho (Elvish Mystic) foi exilado por Swords to Plowshares antes de sobreviver ao enjoo de invocação; Kalonian Tusker do oponente ainda estava com enjoo quando encerrei a sondagem |
| 8 | Confirmar bloqueio / Não bloquear | **Não exercitado** | Mesma razão — nenhum combate real aconteceu na janela testada |
| 9 | Instrução de combate / cancelDisabled | **Não observado diretamente** | Consequência de #7/#8 |
| 10 | Modo de alvo + Esc cancela | **Não exercitado** | Nenhuma mágica com alvo (Oblivion Ring, Swords) chegou à minha mão nesta tentativa |
| 11/25 | Chip de fase (arma/desarma parada) | **Funciona** | Clique direto no chip "M2" alterna para "parada armada" e volta; o efeito é visível nos DOIS painéis de trilha de fase (meu e do oponente ativo), não só no meu |
| 26 | Modal "Yield Settings" (12 checkboxes) | **Funciona** | Abre, 12 checkboxes presentes batendo com o mapa, toggle de "Declare Attackers" replica exatamente o chip da trilha de fase (mesmo estado, dois controles) |
| 27 | Ícone de zona → modal | **Funciona — E CONTRADIZ o mapa** | Ver achado nº 2 abaixo: a Zona de Comando **tem** ícone e modal agora |
| 28 | Fechar/Esc/clique fora do ZoneModal | **Funciona** | Botão "Fechar" do modal de Zona de Comando fecha corretamente |
| 29 | Dock — End Turn | **Funciona** | Arma com "Clique de novo para confirmar"; 2º clique ativa o modo skip — mas ver nota: não ultrapassa uma parada armada, correto |
| 30 | Dock — Concede | **Confirma o mapa: NÃO despacha Action::Concede** | Ver achado nº 3 abaixo |
| 31 | Dock — Offer Draw | **Existe, mas sem confirmação visível** | Clique aceito (botão ficou habilitado antes do clique), porém nenhuma linha no Log, nenhum toast — não dá para saber se o pedido de empate chegou a algum lugar |
| 32 | Dock — Targeting Arcs (off/mouseover/on) | **Funciona** | off → mouseover confirmado por texto do botão |
| 33 | Dock — View Deck List | **Funciona, mas nome engana** | Abre "Catálogo de cartas" com as 33.518 cartas do banco INTEIRO, paginado (1.397 páginas), não o meu baralho de 99. Fecha por botão "Voltar" (não "Fechar") |
| 34 | Dock — Auto-Pass (toggle) | **Funciona** | Liga/desliga confirmado pelo estado `pressed` |
| 35 | Dock — Auto Yields & Triggers (toggle) | **Liga/desliga funcionava; o COMPORTAMENTO estava errado, corrigido 29/08/2026** | Ligado, respondia "Não" a TODO `ConfirmOptional` do motor — recusava em silêncio qualquer gatilho "you may", inclusive a mecânica inteira de baralhos como Nath of the Gilt-Leaf (achado do debugador, commit `31a612c`). Corrigido em `ForgeMatch.tsx`: o toggle agora só passa prioridade quando `findPassOption` acha a opção, nunca decide um `ConfirmOptional` pelo jogador |
| 36 | Dock — Alpha Strike | **Não pôde ser exercitado a fundo** | Continua desabilitado mesmo já dentro de Declare Attackers, porque eu não tinha nenhuma criatura apta a atacar — comportamento correto para o caso, mas não testei com atacante disponível |
| 37 | Dock — Macro Record / Macro Play | **Funciona** | Grava 1 escolha (um "OK"), para de gravar, "Macro Play" passa de desabilitado para "Reproduz 1 escolha(s) gravada(s)" |
| 38 | Mulligan — Ficar com a mão / Mulligan | **Funciona** | Testado nos dois braços: mantive uma mão boa, mulliganei uma mão de 0 terrenos |
| 39 | Mulligan de Londres — devolver N cartas | **Funciona, exatamente como o mapa descreve** | Caiu no clique de carta comum (rótulo "Devolver X ao fundo"), não na lista genérica — clique em "Grizzly Bears" bottomou a carta e o contador de mão caiu de 7 para 6 |

## Achados fora da tabela numerada

### 1. REGRA ERRADA — enjoo de invocação não impede habilidade de mana de criatura (viola CR 302.6)

**Passo a passo:** Turno 1, Main 1, conjurei Elvish Mystic (sem haste). No
mesmo turno, cliquei no próprio Elvish Mystic no campo ("Ativar Elvish Mystic
(mana)"). A habilidade ativou e adicionou {G} ao pool.

CR 302.6: *"A creature's activated ability with the tap symbol or the untap
symbol in its activation cost can't be activated unless the creature has been
under its controller's control continuously since their most recent turn
began."* Elvish Mystic não tem haste — não deveria poder usar `{T}: Add {G}`
no turno em que entrou.

Confirmado pelo Log da própria partida, todas as linhas no mesmo turno:

```
T1 Main 1: lança Elvish Mystic
T1 Main 1: Elvish Mystic resolve
T1 Main 1: Elvish Mystic produz mana
```

O texto acessível do botão até avisava corretamente do estado
("Elvish Mystic, ... com enjoo de invocação") — a UI SABE que a criatura está
doente, só não IMPEDE a ação. Isso não é só bug de interface: é o motor
(`mtg-core`) aceitando uma ação ilegal que a UI ofereceu sem checar.

**Achado secundário de texto:** o rótulo acessível "com enjoo de invocação"
também aparece em **terrenos** recém-jogados (ex.: "Forest, ..., com enjoo de
invocação"). Terrenos nunca têm enjoo de invocação (CR 302.6 só fala de
criaturas) — e, de fato, tapar o terreno para mana funcionou normalmente no
mesmo turno. Aqui o texto está errado mas a AÇÃO está certa; no caso do
Elvish Mystic acima é o oposto: o texto está certo e a ação é que está errada.

### 2. O mapa está desatualizado num ponto: a Zona de Comando agora TEM modal

`docs/mapa-da-mesa.md`, item 5 da seção "Controle que NÃO existe", afirma que
a Zona de Comando não tem ícone nem modal em `PlayerDetailsPanel.tsx`. Isso
**não é mais verdade**: cliquei no botão "Zona de comando: 1" do meu próprio
painel de campo e abriu um dialog "Zona de comando de Conclave of Emmara" com
a carta de Emmara, Soul of the Accord dentro, e "Fechar" funcionou. Ou o mapa
foi escrito antes dessa mudança entrar no HEAD, ou alguém corrigiu o item 5
no mesmo dia em que o mapa foi datado (28/08/2026) — de qualquer forma, quem
for atualizar o mapa deve promover este item de "não existe" para "existe,
funciona".

### 3. Dock — Concede: confirma o mapa, com prova do lado do servidor

Cliquei "Concede" duas vezes (arma → "Clique de novo para abandonar a
partida" → confirma). O resultado: **volta direto para o menu principal**,
sem tela de "você desistiu", sem placar, sem nada. Do lado do servidor
(`mtg-sonda/server.log`), a prova de que isso é só uma queda de conexão, não
uma concessão de verdade:

```
WARN mtg_server::human: humano desconectado antes da pergunta; a reserva decide
WARN mtg_server::sim: descartando eventos: cliente WS desconectado
```

Exatamente o que o mapa previu: `Action::Concede` do motor nunca é
despachado. A simulação continua rodando com o bot de reserva jogando pelo
meu assento, e o log do servidor não distingue isso de qualquer outra queda de
WebSocket.

### 4. Timeout silencioso: o mapa também acerta aqui, com repro concreto

Durante a sondagem, o relógio da minha janela de prioridade (padrão da mesa
web, bem mais curto que os 1800s usados no harness de CLI) estourou duas
vezes enquanto eu inspecionava modais (Zona de Comando, Yield Settings,
Catálogo de cartas). Nas duas vezes, o único aviso veio **depois**, como texto
substituindo o rótulo do botão OK: `"Tempo esgotado — um bot decidiu por
você e a partida seguiu"`. Não existe nenhum sinal ANTES do estouro (cor
mudando, piscar, aviso sonoro) além do contador numérico de segundos que já
está sempre visível — exatamente o gap que o item 6 do mapa descreve, agora
com reprodução real em vez de só teoria.

### 5. Queda de conexão → fallback offline silencioso (achado novo, fora do mapa)

Na primeira tentativa (antes de eu isolar o binário do servidor do build
concorrente), o `mtg-server` caiu no meio da partida. O cliente **não mostrou
nenhum erro visível na tela** — ele continuou desenhando um tabuleiro,
avançando turnos e aceitando meus cliques, só que era a partida de
demonstração embutida do cliente (2 bots, "Goblin Onslaught" vs "Selesnya
Valor", turno 9 já em andamento), não a minha mesa de 4 configurada. Só
descobri overlendo o console do navegador: 8 erros (`WebSocket ... failed`,
`502 Bad Gateway` em `/api/cards/lookup`). Depois que subi o servidor de
novo, o cliente **não voltou** para a partida real sozinho — tive que recarregar
a página e reconfigurar a mesa do zero. Um jogador real, sem acesso ao
console do navegador, não teria como saber que passou a jogar contra um
tabuleiro de mentira.

## O que impede mais um humano de jogar de verdade — em ordem de dano

1. **Concede não concede** (achado 3). Sem essa saída limpa, "desistir" e
   "internet caiu" são a mesma coisa para o motor — inaceitável numa mesa que
   promete Commander 1x3 jogável, onde desistência de um assento muda o jogo
   inteiro dos outros três.
2. **Queda de conexão cai para demo offline sem aviso** (achado 5). Pior que
   travar: o jogador continua jogando, só que contra nada — decisões reais
   sendo gastas numa simulação que não vale nada, e nenhuma UI diz isso.
3. **Enjoo de invocação não bloqueia habilidade de mana** (achado 1). É bug de
   regra que muda resultado de partida (mana extra turno 1 é gigantesco em
   Commander), não só cosmético — e o motor deveria ter pego isso na
   validação de ação, não só a UI.
4. **Timeout silencioso** (achado 4) — já era conhecido, confirmado de novo.
   Numa mesa que serve para HUMANO jogar, um relógio que não avisa antes de
   expirar é o tipo de coisa que faz o jogador perder decisões de combate por
   estar lendo o texto de uma carta.
5. **Sem confirmação de Offer Draw** (item 31) — pequeno, mas junta com o
   ponto 1: a mesa é ruim em avisar quando uma ação social/administrativa
   (empate, concessão) realmente saiu do cliente.
6. **"View Deck List" não mostra o deck** (item 33) — nome do botão promete
   uma coisa (ver MEU baralho) e entrega outra (catálogo de 33 mil cartas
   alheias). Confunde, não trava.
7. Combate, alvo em jogador, e modo de alvo com Esc **não foram exercitados**
   nesta sessão — a mão que recebi não trouxe mágica de alvo a tempo, e meu
   único bicho morreu antes de atacar. Isto não é "funciona" nem "não
   funciona": é lacuna de cobertura desta sondagem, registrada com honestidade
   em vez de inventada.

## O que eu não consegui verificar

- Itens 3, 6, 7, 8, 9, 10 da tabela (lista rolável genérica, alvo em jogador,
  ataque/bloqueio, texto de combate, Esc no modo de alvo) — a mão de cartas
  que recebi ao longo da sessão não criou a situação certa antes do tempo
  disponível se esgotar. Não infira "funciona" nem "não funciona" a partir
  disso.
- Se o Offer Draw efetivamente chega ao motor (Action::OfferDraw) — só dá
  para inferir pela ausência de log, o que é evidência fraca.
- Zonas de Cemitério/Exílio/Biblioteca abertas individualmente (só testei a
  Zona de Comando, que era o caso que contradizia o mapa).

# Barra visual — Mesa de duelo (porte do Forge desktop)

**Reescrito em 27/08.** A versão anterior deste documento descrevia uma mesa de
dois tapetes com costura central — esse layout foi apagado no commit `b7cd543`
(21 arquivos, `BoardLayout`/`TableLayout`/`Playmat`/`ArenaFrame`/`PhaseTrack`
antigos, 4.294 linhas). A mesa que existe hoje é outra coisa: um porte fiel do
**Forge desktop** (`github.com/Card-Forge/forge`, `forge-gui-desktop`, Swing),
de Java para TypeScript, com movimento mais fluido como única diferença
deliberada. Decisão do usuário em 27/08 — ver `HANDOFF.md`, seção "Evidência —
a mesa virou a tela do Forge desktop".

## A bar

Referência: `docs/ref/forge/interface-overview.png` (1716×1183, tela de
partida do Forge desktop, 3 jogadores), mais os recortes
`_crop-avatar-stats-fases.png`, `_crop-campo-oponente.png`,
`_crop-card-detail.png`, `_crop-prompt-dock.png`, `_crop-abas-campo.png` na
mesma pasta. Substitui `arena-ixalan-board.png` e `mtgo-*`, que valiam para o
layout antigo e não valem mais — o produto de comparação mudou.

`docs/diagrams/mesa-de-duelo-forge.html` é o desenho em escala das oito
células abaixo, derivado direto de `layout.ts` — é a fonte para "onde cada
coisa fica", não uma reinterpretação.

O gauntlet cego contra essa bar terminou em **vitória confirmada por swap**
(dois juízes, ordem invertida, ambos já haviam votado contra o projeto em
rodadas anteriores). Ledger e os dois gaps fechados por medição — densidade de
ficha e ausência de seta de combate — estão em `HANDOFF.md`, não repetidos
aqui.

## Estrutura: dock em oito células, por fração

`web/src/components/forge/layout.ts` transcreve
`forge-gui/res/defaults/match.xml` célula a célula. As frações são da área de
conteúdo (abaixo da barra de menu, `MENU_BAR_H`) e as células são
**contíguas** — o `x+w` de uma é o `x` da vizinha, sem margem entre elas; a
faixa que parece margem é a alça de redimensionamento (`DOCK.BORDER_T`, 5px)
desenhada DENTRO de cada célula.

| Célula | Retângulo (frações de x, y, w, h) | Abas |
|---|---|---|
| `c-reports` | 0.0, 0.0, 0.2, 0.617 | Stack · Combat · Log · Dependencies |
| `c-dock` | 0.0, 0.617, 0.2, 0.115 | Dock (botões) |
| `c-message` | 0.0, 0.732, 0.2, 0.268 | Prompt · Dev Mode |
| `c-field-top` | 0.2, 0.0, 0.6, 0.364 | Campo do(s) oponente(s) |
| `c-hand` | 0.2, 0.732, 0.6, 0.268 | Mão do jogador local |
| `c-detail` | 0.8, 0.0, 0.2, 0.466 | Detalhe da carta |
| `c-field-bottom` | 0.2, 0.364, 0.6, 0.368 | Campo do jogador local |
| `c-picture` | 0.8, 0.466, 0.2, 0.534 | Arte da carta |

`layoutIsSound` valida em tempo real que a soma das áreas dá 1 e que nenhuma
célula sobrepõe outra — um buraco na conta não vira erro no console, vira
retângulo preto no meio da tela, então o portão existe para pegar isso antes.

**Mesa de 3 e 4: os oponentes extras entram como ABA na mesma célula do
primeiro oponente**, nunca abrindo célula nova — é o padrão do próprio Forge
(`seatLayout`, mimetizando `VMatchUI.assignExtraFieldsToCells`). O assento 0
(jogador local) fica sempre sozinho em `c-field-bottom`. O rótulo da aba seguo
o Forge: `"<nome> Field"`, e o oponente cujo campo mudou desde a última vez
que foi olhado ganha `"(N new)"` — sem isso, jogar de 3-4 com oponentes em aba
seria jogar às cegas quanto ao que aconteceu fora da aba visível.

## Comportamento do dock

`web/src/components/forge/dock/Dock.tsx` (geometria pura em
`dockGeometry.ts`, sem depender de React): arrastar a borda de uma célula move
junto toda célula que compartilha aquela aresta; arrastar uma aba (ou a alça
do cabeçalho) perto da borda de outra célula **divide**; soltar no meio
**funde** como aba nova; esvaziar uma célula fecha o buraco expandindo um
vizinho. Estado persiste em `localStorage` (`mtgpro.dock.v1`), sanitizado na
leitura como qualquer entrada hostil — pode vir de uma versão anterior do
dock ou de edição manual.

A única liberdade deliberada em relação ao Forge original é a **animação**:
pedida explicitamente pelo usuário, curva de saída `[0.32, 0.72, 0, 1]`
(decelera sem quicar), sem equivalente no Swing original.

## Os nove painéis

Vivem nas células laterais (`web/src/components/forge/panels/`, barril em
`index.ts`):

| Painel | O que mostra |
|---|---|
| `PromptPanel` | A pergunta corrente do motor — fonte grande (21px), é a maior do skin |
| `DockPanel` | Botões de ação (concede, próxima fase, etc.) |
| `StackPanel` | A pilha, título `"Stack : N"` |
| `CombatPanel` | Atacantes/bloqueadores declarados, título `"Combat : N"` |
| `LogPanel` | Log de partida, com **miniatura embutida** quando a linha cita uma carta por `ObjectId` — resolve o gap que `spelltable-commander.png` apontava (histórico com miniatura lê melhor que log de texto puro) |
| `CardDetailPanel` | Texto de oráculo da carta selecionada |
| `CardPicturePanel` | Arte grande da carta selecionada |
| `DevPanel` | Ferramentas de desenvolvimento |
| `DependenciesPanel` | Dependências de habilidade (o que precisa do quê para resolver) |

## Campo do jogador — proporções

`FIELD` em `skin.ts`, de restrições MigLayout `!` (travadas) do Forge
original — exatas, não sugestão:

| Fração | Valor |
|---|---|
| Coluna lateral (avatar + detalhes) | `SIDE_W` 0.1 |
| Faixa da trilha de fases | `PHASE_W` 0.05 |
| Campo de batalha | `TABLE_W` 0.85 |
| Avatar dentro da coluna lateral | `AVATAR_H` 0.35 |
| Painel de detalhes dentro da coluna | `DETAILS_H` 0.64 |

`LIFE_BAR_H` é fixa em 20px sob o retrato; `PlayerDetailsPanel` tem
`DETAIL_ROWS` = 7 linhas de altura igual (zona e contagem de mana).

**Retrato procedural** (`field/avatarIdentity.ts`): não existe PNG de perfil
— por regra do projeto (arte nunca entra no repo) — então o avatar é gerado
por hash determinístico do NOME do assento sobre as sete cores de mana já
calibradas (WUBRGC+M). Mesmo nome, mesmo retrato sempre.

## Trilha de fases — 12 degraus, 4 estados

`field/PhaseTrack.tsx`, vertical, à direita do avatar/detalhes
(`toolbox/special/PhaseIndicator.java` no original). Quatro cores, não duas,
porque cruzam duas perguntas independentes: "é a fase de AGORA" (`view.step`,
igual para os dois lados da mesa) × "ESTE assento armou parada nela":

| Estado | Cor (`SKIN.PHASE_*`) |
|---|---|
| Fase atual, com parada armada | `PHASE_ACTIVE_ENABLED` `#FFDD4A` — o amarelo que salta na tela |
| Fase atual, sem parada | `PHASE_ACTIVE_DISABLED` `#FFDC97` |
| Outra fase, com parada armada | `PHASE_INACTIVE_ENABLED` `#3CABC7` |
| Outra fase, sem parada (estado comum) | `PHASE_INACTIVE_DISABLED` `#504C49` |

A trilha **não inverte** com o espelhamento do campo do oponente — lê sempre
de cima para baixo na mesma ordem, como no Forge original, para não obrigar
reaprender a trilha ao olhar para o lado do adversário. Cada `Field` (local e
cada oponente) tem sua própria instância; o realce deslizante da fase atual
não migra entre trilhas.

## O campo de batalha e a carta

`CARD` em `skin.ts`: a largura da carta é a variável livre, tudo o resto
deriva dela (`ASPECT_RATIO` = 3.5/2.5 = 1.4; virada gira 90°; canto
arredondado em 10% da largura, nunca menos que 4px). O campo resolve a
largura por **busca binária** entre `WIDTH_MIN` (50) e `WIDTH_MAX` (300)
procurando a maior que ainda encaixa todas as linhas na área visível — é por
isso que a carta nunca fica com tamanho estranho, ao custo de não ter um
valor fixo para citar aqui.

`PLAY_AREA`: `GUTTER_X`/`GUTTER_Y` = 5px, folga extra de 4% da largura da
carta entre colunas, 6% da altura entre linhas. Pilha desloca 12% em cada
eixo por carta, profundidade de 1 a 10, padrão 4.

`HAND_AREA`: gutter 5px, sobreposição vertical de 10% da largura por carta,
teto de cobertura de 50% — nunca mais da metade de uma carta da mão fica
coberta pela próxima.

## Setas de combate

Arco translúcido por atacante (`TargetArrows`, em `components/board/`, fora
deste pacote mas consumido por `ForgeMatch.tsx`). O skin do Forge define as
três cores de seta (`COMBAT_TARGETING_ARROW`, `NORMAL_TARGETING_ARROW`,
`PWATTK_TARGETING_ARROW`) com **alfa 0** — o pixel existe e é transparente no
sprite original, então o Forge cai num padrão de código para elas. A cor
usada de fato vem de `TARGETING_ARROW_FALLBACK`, medida no próprio
screenshot de referência: combate laranja saturado `#E2761B`, normal ciano
`#3CABC7`, planeswalker magenta `#C74EDB`.

## Paleta — medida, não escolhida

`skin.ts` lê pixels de coordenadas fixas de `sprite_icons.png`
(`FSkin.Colors`), cada valor conferido duas vezes (Pillow no sprite +
amostragem do screenshot oficial) e as duas leituras bateram. **Alfa importa**:
três cores não são opacas no sprite, e tratar como opaco muda a tela inteira.

| Uso | Cor | Alfa |
|---|---|---|
| Fundo de painel | `THEME` `#1A1A1A` | 224/255 — deixa a textura do fundo passar por baixo |
| Borda de célula | `BORDERS` `#FFFFFF` | 99/255 — fio de luz, não linha branca |
| Linha alternada (log, detalhes) | `ZEBRA` `#213D49` | opaco |
| Hover | `HOVER` `#4E626A` | opaco |
| Aba ativa | `ACTIVE` `#437991` | opaco |
| Aba inativa | `INACTIVE` `#383838` | opaco |
| Texto | `TEXT` `#FFFFFF` | opaco |
| Véu de modal | `OVERLAY` `#000000` | 172/255 |

## Tipografia

O Forge embute `font1.ttf` — **Samsung Sharp Sans Medium**, fonte proprietária
da Samsung — que não entra no repo: não é do Forge para redistribuir, e a
licença não acompanha a GPL da origem. A substituta é **Jost** (SIL OFL,
Google Fonts): geométrica da mesma família de desenho — terminações retas,
`a` de andar único, `t` sem cauda — que é o que faz o texto do Forge parecer
o que parece. Pilha completa:
`'Jost', 'Century Gothic', 'URW Gothic', 'Questrial', system-ui, sans-serif`.

| Uso | px |
|---|---|
| Padrão | 12 |
| Prompt | 21 |
| Nome da carta | 13 |
| Poder/resistência | 13 |
| Dano marcado | 15 |
| Identificador da carta | 11 |
| Rótulo de detalhe (zona/mana) | 14 |

## Símbolos de mana — especificação de forma

Seção preservada da versão anterior: continua verdade, é especificação de
forma, não descrição do layout que mudou. `docs/reference-mana-symbols.png`
fixa as cinco cores oficiais e seus glifos:

| Cor | Glifo | Fundo | Símbolo |
|---|---|---|---|
| Branco `{W}` | sol de raios curvos com anel central | creme/amarelo dourado | branco |
| Azul `{U}` | gota d'água | azul médio | branco |
| Preto `{B}` | caveira estilizada | roxo escuro | branco |
| Vermelho `{R}` | chama em espiral | vermelho carmesim | branco |
| Verde `{G}` | árvore com copa e raízes | verde floresta | branco |

Todos: círculo pleno, glifo branco vazado, sem contorno externo. Genérico é
círculo cinza com o número. Híbrido é o círculo dividido na diagonal com as
duas cores e os dois glifos reduzidos.

## O que ficou para trás

- **Tapete por assento** (`PlaymatPicker`/`playmatStore`): existia para a
  mesa antiga de dois tapetes e nunca ganhou equivalente na tela do Forge, que
  não desenha tapete nenhum. Removido — ver `HANDOFF.md`.
- **Régua de fases colapsada de 13 para 7 marcos na costura central**: era
  solução para o layout de dois tapetes, que não existe mais. A trilha atual
  (acima) não colapsa — mostra os 12 passos e resolve o mesmo problema
  (vocabulário de ferramenta de replay) por outro caminho: cor em vez de
  abreviação truncada.

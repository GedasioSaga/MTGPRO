# Redesign moderno — especificação (aprovada em 11/10/2026)

Fonte da verdade visual: arquivo Figma "MTGPRO — Fim de partida"
(https://www.figma.com/design/HyflEBJEtVTT918GjvdTDa), páginas "Menu e
Configurações" e "Demais telas". O Figma está sem cota de leitura pela
integração neste mês, então as capturas dos mocks ficam aqui, fora do repo
(contêm arte da Wizards e não entram no git):

    C:\Users\gedasio.filho\.claude\projects\C--Users-gedasio-filho-OneDrive---Vertis-Capital--rea-de-Trabalho-Tudo-Jogo-Magic\32bda5bb-19d3-4dfb-b7c8-cfc74b580874\tool-results\

| Tela | Captura do mock |
|---|---|
| Menu | `mcp-plugin_figma_figma-blob-1791769236677-h8gcxr.png` |
| Configurações | `mcp-plugin_figma_figma-blob-1791769215039-zucwri.png` |
| Duelo (lobby) | `mcp-plugin_figma_figma-blob-1791769595252-bm7iax.png` |
| Editor de Deck | `mcp-plugin_figma_figma-blob-1791769757436-8m61ag.png` |
| Perfil | `mcp-plugin_figma_figma-blob-1791769757653-gie6uk.png` |
| Mesa (layout Forge, visual novo) | `mcp-plugin_figma_figma-blob-1791769757323-ejq235.png` |
| Fim de partida (já implementada) | `mcp-plugin_figma_figma-blob-1791768450139-85u46h.png` |

Defeitos conhecidos DOS MOCKS, que não vão para o código:
- Perfil: "Apagar histórico" sobreposto ao painel "Por formato" — no código,
  "Últimas partidas" vem inteiro abaixo dos dois painéis.
- Mesa: a seta laranja de ataque aponta para o vazio — no código ela aponta
  para o retrato do defensor, como já faz hoje. A carta virada não sobrepõe
  outra (o empacotador do campo já resolve isso).
- Menu: o rodapé diz "MTGPRO · motor Rust" (o "v0.9" do mock foi inventado).

## Direção (decisões do usuário)

- Tom **moderno escuro**: Jost em tudo (inclusive títulos — sai o Cinzel),
  painéis de vidro escuro, acento ciano, cores de mana como acento, pouco
  ornamento, nenhuma textura de metal/feltro como fundo de tela.
- **Fundo vivo procedural**: aurora escura com as cinco cores de mana (manchas
  grandes e desfocadas se movendo devagar). Nunca uma imagem esticada.
- **Arte nunca ampliada**: o teto do Scryfall é 745x1040 (`png`) e 488x680
  (`normal`); arte local chega a 960x1200. Carta aparece no tamanho nativo ou
  menor. Fundo de tela inteira é sempre procedural.
- **Animação rica fora da partida** (menu, config, lobby, editor, perfil):
  entrada em cascata, parallax com o mouse, carta que inclina em 3D no hover,
  brasas subindo, vitrine que troca de carta.
- **Na mesa, só animação simples e extremamente fluida**: o que importa é
  velocidade e ritmo. Só `transform`/`opacity`, curtas (até ~180 ms), nada de
  blur animado, nada de `backdrop-filter` em área grande, nada de parallax.
- **Movimento reduzido** (sistema ou preferência "Movimento: Reduzido"): tudo
  vira fade curto, sem deslocamento. Preferência "Partículas e brasas"
  desligada: nenhuma brasa em lugar nenhum.

## Tokens (valores do Figma)

| Token | Valor |
|---|---|
| Fundo base | `#08080d` |
| Vidro (painel) | branco 4,5% de opacidade; forte 7%; borda branca 10%; raio 16 (itens 12-14, botões 10, seletor 10/7, pílula 999) |
| Ciano (primário) | gradiente vertical `#3fc9ef` → `#1ca7dc`; texto/ícone ciano claro `#7fdcf5` |
| Mana | W `#f5ecd3`, U `#3d8fd6`, B `#7b5ea7`, R `#e8604f`, G `#3fae6a` |
| Vitória / Derrota | `#f2d27a` / `#e8604f` |
| Texto | branco 100 / 85-90 / 60-70 / 45-55 / 40 % conforme hierarquia |
| Sombra de painel | `0 24px 60px rgba(0,0,0,.55)` |
| Curvas | ease-out `cubic-bezier(0.23,1,0.32,1)`; ease-in-out `cubic-bezier(0.77,0,0.175,1)` |
| Durações | press 160 ms, hover 160-200 ms, entrada 240-320 ms, cascata 50 ms entre itens |
| Tipografia | Jost: título de tela 34 SemiBold; marca MTGPRO 76 Bold; seção 18-22 SemiBold; item 15-17 Medium; apoio 12-14 Regular; rótulo caixa-alta 11-12 Medium com espaçamento 0,12-0,18em |

## Componentes compartilhados (base)

Vivem em `web/src/design/moderno/` (criados ANTES das telas; as telas só
consomem): fundo de aurora, brasas, painel de vidro, botão (primário,
secundário, perigo), seletor segmentado, cabeçalho de tela (pílula "← Menu" +
título + subtítulo + slot à direita), pílula/chip, pontos de mana, carta de
vitrine (imagem nativa + inclinação 3D no hover), gancho de parallax.

## Por tela

- **Menu**: aurora + brasas; à direita vitrine com 3 cartas reais em leque
  (central maior), troca a cada 8 s com crossfade, legenda com nome e artista,
  pontos de posição; à esquerda marca MTGPRO, "Simulador de duelos", menu
  com realce de vidro deslizante e barra em gradiente; rodapé com números
  reais. Navegação por teclado e fluxo de "Sair" intactos.
- **Configurações**: cabeçalho com "← Menu" e "Restaurar padrões";
  categorias à esquerda (Imagem 4 opções, Movimento 2, Simulação 1); opções
  da categoria no centro com seletores; prévia ao vivo à direita (mini-mesa
  com cartas, ficha, brasas e vinheta que reage às opções). As 7 opções de
  hoje continuam todas.
- **Duelo (lobby)**: formatos à esquerda com contador; assentos lado a lado
  (para 3-4 assentos, grade); baralho escolhido com miniatura, "Você joga
  aqui", nível do bot; grade de baralhos com pontos de mana e contorno no
  escolhido; à direita jogadores, semente, velocidade, explorar cartas;
  "Iniciar duelo" grande em ciano. Toda a lógica atual (validação, baralhos
  do editor, contagem por formato, erros do servidor) intacta.
- **Editor de Deck**: barra com nome e formato; catálogo (busca, cores
  redondas, Todas/Jogáveis/Sem regras, linhas com miniatura e custo, + e SB,
  paginação); baralho agrupado por tipo com quantidade; carta em foco e
  análise (contagem, problemas, curva em barras ciano, contagem por tipo,
  identidade de cor). Modais (Meus baralhos, Texto, Troca de arte) no estilo.
- **Perfil**: quatro números grandes; por baralho com barras; por formato em
  cartões; últimas partidas com selo Vitória/Derrota e vencedor destacado;
  apagar histórico; estado vazio.
- **Mesa**: MESMO layout e proporções do Forge (`forge/layout.ts`), mesmas
  âncoras `data-*` (setas, efeitos, testes). Visual: painéis escuros
  translúcidos (sem blur), abas em pílula, trilha de fases com a fase atual em
  ciano, contorno dourado em quem tem a vez, botões em ciano, Jost.
  Animação só simples e fluida. A tela de fim de partida e a de embarque
  passam a usar os componentes da base.

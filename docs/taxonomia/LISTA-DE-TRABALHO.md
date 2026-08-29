# Lista de trabalho — o que destravar, em que ordem

Fonte: medição própria em `C:/Users/gedasio.filho/.claude/jobs/8d9a5030/tmp/r8.db`
(bulk `oracle_cards` 2026-08-24, 33.518 cartas, 10.324 jogáveis, 23.194 não).
Todos os números abaixo foram recontados por mim. Ver "Aviso sobre a procedência"
no fim: quatro dos cinco relatórios não existem em disco.

## Critério de ordenação

Ordenado por **cartas ÷ esforço**, onde esforço = (nº de regras distintas que a
família exige) + (custo de partida: 0 se IR e motor já leem; 15 se falta variante
pequena de IR; 40 se falta tipo de IR mais leitor novo no motor; 150 se falta
subsistema de estado em `mtg-core`).

O nº de regras não é estimativa: é `count(distinct unsupported_reason)` dentro da
família. Uma família de 466 cartas espalhada em 162 motivos distintos custa 162
regras e paga 2,9 cartas por regra — vale menos que uma de 162 cartas em 15
motivos, que paga 10,8.

## A tabela

| # | capacidade | cartas | cartas/regra | precisa de motor? | arquivo do compilador | armadilha em uma linha |
|---|---|---|---|---|---|---|
| 1 | Não desvira no untap / untap opcional | 162 | 10,8 | Não — `StaticModRuntime::DoesNotUntap` existe (`ir.rs:1070`); só a variante opcional pede decisão | `compile/static_ability.rs` | "doesn't untap" e "may choose not to untap" têm texto parecido e são capacidades diferentes; compilar as duas com a mesma regra tira a escolha do jogador todo turno |
| 2 | Olhar o topo da biblioteca e escolher | 129 | 10,8 | Variante pequena de IR — `Effect::Scry` decide topo ou fundo, não põe carta na mão | `compile/effect.rs` | 100% desta família está no balde não reconhecido; "look at the top N" e "reveal the top N" produzem informação pública diferente e não podem virar o mesmo efeito |
| 3 | Escolha livre de valor (cor, tipo, nome) | 124 | 6,9 | Variante pequena de IR — não existe `ChooseColor`/`ChooseCreatureType`; `ChooseFromZone` é outra coisa | `compile/effect_player.rs` | a escolha tem de ficar presa ao OBJETO, não ao efeito: Sol Grail escolhe uma vez na entrada e guarda pela vida, Cheering Fanatic re-escolhe a cada ativação |
| 4 | **Selector: sintagma de objeto não reconhecido** | **2079** | 3,0 | Não | `compile/selector.rs` | maior massa do catálogo e 685 motivos distintos; 427 cartas são anáfora ("it", "that creature", "those creatures") que precisa de resolução de referente, não de vocabulário novo |
| 5 | Restrição de combate (não ataca / não bloqueia) | 466 | 2,9 | Não — cinco variantes já em `ir.rs:1061-1065` | `compile/static_ability.rs` | quase toda frase traz cláusula "unless/as long as" acoplada; reconhecer só o "can't attack" e aplicar incondicional trava a criatura em metade dos jogos em que ela poderia atacar |
| 6 | Marcador (counter) nomeado | 82 | 2,7 | Não | `compile/counters.rs` | a rodada 4 já removeu um `other => Named(other)` que fazia marcador virar nome que o motor nunca lia — a carta compilava e mentia; não reintroduzir o salvo-conduto |
| 7 | Efeito de substituição "would" | 170 | 2,6 | Variante pequena de IR, tabela já existe | `compile/replacement.rs` | CR 616: dois replacements no mesmo evento são ordenados pelo jogador afetado; tratar como "if" comum dá resultado que depende da ordem do código, não da escolha |
| 8 | Mana que só pode ser gasto num propósito | 103 | 2,2 | Sim — `AddManaRestricted` restringe COR, não uso; o motor precisa checar no pagamento | `compile/cost.rs` | o mana marcado vive no pool, não num bool global; dois manas restritos diferentes ao mesmo tempo fazem um custo genérico aceitar pagamento ilegal |
| 9 | **Gatilho não reconhecido** | **1641** | 2,0 | Não | `compile/trigger.rs` | segunda maior massa, 817 motivos distintos; os 14 maiores agrupamentos somam só 988 das 1641 — não existe "o gatilho grande" a escrever |
| 10 | Quantidade / qualificador dinâmico | 610 | 1,9 | Não | `compile/amount.rs` | "that much"/"that many" (60 cartas) são anáfora, não quantidade — caem no mesmo defeito do item 4 e devem ser feitas junto, não separado |
| 11 | Dado / cara-ou-coroa | 108 | 1,7 | Sim — nenhum `Effect` produz aleatório observável | `compile/effect.rs` | resultado aleatório precisa ser reproduzível em teste (semente), senão nenhum teste de motor desta família é estável |
| 12 | Carta alvo no cemitério | 118 | 1,6 | Não | `compile/search.rs` | "target creature card" no cemitério e na biblioteca usam sintagmas idênticos com zonas diferentes; errar a zona compila e joga errado sem falhar |
| 13 | Corpo de ficha que `TokenSpec` não descreve | 416 | 1,6 | Variante pequena de IR — falta P/T variável (`*/*`) | `compile/token_body.rs` | 250 motivos distintos para 416 cartas; a maior sub-família ("for each", 52) é P/T calculado, que não é corpo de ficha e sim quantidade — atacar como ficha não resolve |
| 14 | Proteção generalizada | 133 | 1,3 | Sim — `Keyword::Protection(Color)` é enum de cor fechado | `compile/keyword.rs` | 89 motivos para 133 cartas, a pior razão da lista; quem só olhar o enum de cor vai mapear "protection from Dragons" para uma cor qualquer só para compilar algo |
| 15 | Custo não representável | 125 | 1,2 | Sim — híbrido, Phyrexiano, {Q} e custo de vida não têm símbolo | `compile/cost.rs` | 90 motivos para 125 cartas; cada palavra de custo de set recente (blight, behold, waterbend) é uma regra própria e o catálogo cresce mais rápido que a lista |
| 16 | Layout `prepare` / `flip` / `meld` | 112 | 0,9 | Sim — mudança de mecânica, não de texto | `compile/faces.rs` | 4 regras para 112 cartas é a melhor razão bruta da lista e mesmo assim fica em 16º pelo custo de motor; `flip` NÃO é `transform` — há uma face física só, e tratar como DFC quebra zonas |
| 17 | Cópia dinâmica de objeto | 42 | 0,7 | Sim — `TokenSpec` é ficha literal | `compile/effect_object.rs` | "create token copy" e "becomes a copy" são operações diferentes; a segunda precisa desfazer no fim do turno e a primeira não |
| 18 | Subjogos (Ring, Iniciativa, Masmorra, Atração) | 93 | 0,6 | Sim — quatro subsistemas de estado em `mtg-core` | `mtg-core` antes de `compile/` | não há risco de compilar errado, há risco de compilar VAZIO: o efeito não faz nada, a carta parece jogável e o bot ignora vantagem real |
| 19 | Tipos não-padrão (Stickers, Conspiracy, Hero) | 99 | — | Decisão de produto antes de engenharia | — | 33 cartas por regra é a melhor razão do catálogo inteiro e ainda assim é a pior linha da lista: são formatos que o simulador talvez nunca precise suportar |

Reordenação que isto força: a lista do relatório `cauda-longa.md` põe **restrição de
combate em 1º por ter 466 cartas**. Ela cai para 5º aqui. 466 cartas em 162 motivos
distintos custa 162 regras. As 162 cartas de "não desvira" custam 15.

## A pergunta: famílias grandes escondidas, ou cauda irredutível?

**As dez maiores capacidades somam 1.552 cartas — 14,3% das 10.861.** Abaixo de 30%.

E o número honesto é pior. Dessas 1.552, apenas **259 estão de fato dentro do balde
das 10.861** — as outras são cartas que uma regra de cobertura JÁ reconhece e que já
estavam nomeadas na tabela de prioridade de `ORACLE_COVERAGE.md`. Medido família a
família:

| família nomeada | cartas | dentro do balde |
|---|---|---|
| restrição de combate | 466 | 21 |
| não desvira | 162 | 12 |
| proteção | 133 | 0 |
| escolha de valor | 124 | 3 |
| substituição "would" | 170 | 0 |
| layout multi-face | 112 | 112 |
| cópia dinâmica | 42 | 9 |
| mana com propósito | 103 | 0 |
| subjogos | 93 | 3 |
| tipos não-padrão | 99 | 99 |
| **total** | **1.504** | **259 (4,5% do balde)** |

Então, em voz alta:

> **O caminho para 20.000 cartas NÃO passa por achar famílias grandes escondidas.**
> As dez maiores capacidades que cinco analistas conseguiram nomear cobrem 14,3%
> das 10.861 — e cobrem 4,5% do balde que elas deviam explicar.

### O que passa, então

Não é palpite: sai da medição do próprio balde.

**1. O balde concentra — mas em CAMADAS de parser, não em capacidades de carta.**
Classificando as 5.783 cartas não reconhecidas de hoje pela primeira palavra do
motivo (que é o sub-parser que desistiu):

| camada | cartas | % do balde | arquivo |
|---|---|---|---|
| gatilho | 1.641 | 28,4% | `trigger.rs` |
| substantivo + objeto | 2.079 | 36,0% | `selector.rs` |
| quantidade + qualificador | 610 | 10,5% | `amount.rs` |
| corpo de ficha | 416 | 7,2% | `token_body.rs` |
| **quatro arquivos** | **4.746** | **82,1%** | |

Quatro arquivos respondem por 82% do balde. Isso é acionável — mas é uma resposta de
ENDEREÇO, não de alavanca: dentro de cada arquivo a cauda continua atomizada (2,0 a
3,0 cartas por regra). Você sabe onde trabalhar; não existe conserto que destrave mil
cartas de uma vez.

**2. Há um defeito transversal real, e é anáfora.** 427 cartas do balde travam num
motivo cujo conteúdo é "it", "that", "that creature", "that much", "those creatures",
"that player" — referência a um objeto nomeado na frase anterior. Isso não é
vocabulário faltando: é resolução de referente ausente, e aparece espalhada por
`selector.rs`, `amount.rs`, `effect_object.rs` e `counters.rs` ao mesmo tempo. É o
único item desta análise que é alavanca de verdade, porque uma implementação serve as
quatro camadas. `counters.rs:985` já tem um teste chamado
`resolve_anafora_da_frase_anterior` — existe precedente local para copiar.

**3. Outras 237 cartas travam num motivo de UMA palavra funcional** — `substantivo
'you'` (115), `'as'` (71), `'and'` (58). Nenhuma dessas é substantivo. O parser
recebeu um pedaço de frase. `split_sentences` (`compile/text.rs:131`) corta apenas em
`". "` — qualquer texto que separe orações de outro jeito chega picado.

**4. O instrumento de medida está cego a partir da 6ª palavra, e isso importa.**
`trim_for_reason` (`compile/text.rs:122`) guarda **as 6 primeiras palavras** do texto
que falhou. **47,9% do balde (2.770 cartas) está exatamente no teto de 6 palavras** —
ou seja, motivos diferentes colapsam no mesmo rótulo. Consequência direta: os 2.529
"motivos distintos" do balde são um **piso**, não a contagem real. A cauda é no mínimo
tão fragmentada quanto medida, provavelmente mais. Toda a taxonomia que os cinco
analistas construíram passou por essa lente com perda.

## A aposta se paga?

Aritmética do ledger `docs/gauntlet-cartas-20k.jsonl`, sem suavizar:

| rodada | delta | custo |
|---|---|---|
| 1 | +470 | 18 agentes, 4,06M tokens |
| 2 | 0 | 14 agentes, 2,64M tokens, cota estourou |
| 2-resgate | +182 | manual |
| 3 | +312 | interrompida |
| 4 | +175 | 16 agentes, 3,5M tokens |
| 5 | +211 | |
| 6 | +190 | 12 de 15 agentes morreram na cota |
| 7 | +70 | 16 agentes, 3,32M tokens |
| 8 | 0 | abortada em 16 min |

De 8.709 para 10.320: **+1.611 em nove rodadas**, média +179. A tendência é de queda
(470 → 211 → 190 → 70), que é exatamente o que se espera de quem consome primeiro as
famílias densas e depois entra na cauda.

Faltam **9.680 cartas** para a bar de 20.000. A +179/rodada são **54 rodadas**. A
~3,3M tokens de subagente por rodada, ~**178M tokens**.

E há um multiplicador que o ledger já mediu: na rodada 1, 470 cartas ficaram jogáveis
e **526 apenas trocaram de bloqueio**. Eficiência ~47%. Para 9.680 cartas jogáveis é
preciso resolver o bloqueio de ~20.600 — contra uma cauda que paga 2 a 3 cartas por
regra. Isso é da ordem de **7.000 a 10.000 regras distintas**.

A bar de 20.000 não é inatingível por falta de ideia. É inatingível no orçamento atual
porque o trabalho é linear no número de regras e o catálogo não tem concentração que
quebre essa linearidade. As saídas honestas são renegociar a bar (20.000 é 60% de
33.518; 15.000 é 45% e fica a ~26 rodadas) ou mudar o método de produção de regra —
não a ordem de ataque.

## Aviso sobre a procedência

**Quatro dos cinco relatórios não existem em `docs/taxonomia/`.** Só `cauda-longa.md`
foi escrito. O analista de `aura-e-equipamento` reportou o motivo no próprio veredito:
a sessão de subagente era read-only e `Write` não estava disponível. Os números 966
(condicional), 1614 (aura/equipamento), 495 (entrada) e 244 (topo) chegaram apenas
como texto de veredito e **não são verificáveis**.

Por isso toda a tabela acima foi remedida por mim direto no `r8.db`, e onde a minha
medição diverge do relatório que existe, ela prevalece:

- `cauda-longa.md` reporta 175 em "não desvira"; eu meço 162 nas mesmas duas cláusulas.
- reporta 164 em proteção; eu meço 133.
- reporta 108 em cópia dinâmica; eu meço 42 — o `like '%copy of%'` do relatório
  captura também "copy of target spell", que é outra família.
- reporta 92 em mana com propósito; eu meço 103.
- reporta o escopo como 23.194 (todo o não-jogável) quando a rodada pediu as 10.861
  não reconhecidas. As duas populações têm comportamento diferente, e foi por isso
  que as dez famílias dele explicam só 4,5% do balde.

Uma discrepância que fica em aberto: `ORACLE_COVERAGE.md:94` fixa o balde em 10.861
sobre um snapshot com 3.831 jogáveis. No `r8.db` de hoje (10.324 jogáveis) o mesmo
recorte — `playable=0 AND unsupported_pattern IS NULL` — dá **5.783**. As
porcentagens sobre "10.861" acima usam o número que a rodada pediu; as porcentagens
sobre "o balde" usam 5.783, que é o estado real. Regerar `ORACLE_COVERAGE.md` antes
da próxima rodada eliminaria a ambiguidade.

Reprodução de qualquer linha da tabela:

```
python -c "import sqlite3;c=sqlite3.connect('file:C:/Users/gedasio.filho/.claude/jobs/8d9a5030/tmp/r8.db?mode=ro',uri=True);print(c.execute('select count(*),count(distinct unsupported_reason) from cards where playable=0 and unsupported_reason like \"gatilho%\"').fetchone())"
```

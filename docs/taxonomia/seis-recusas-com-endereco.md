# As seis recusas com endereço da rodada 13

A rodada 13 mirou ~505 cartas e entregou **+62**. A diferença não é fracasso: o
agente da peça 1 recusou seis subalvos **por escrito, lendo código**, porque
cada um exigia arquivo fora do escopo declarado da peça. Recusa com endereço
vale mais que tentativa que compila e não faz nada — foi exatamente assim que a
rodada 10 produziu `mark_trigger_body` inerte.

Este documento é o alvo da rodada 14. Todos os endereços vêm do relatório do
agente, que os leu; nenhum é suposição.

**Total: ~300 cartas.**

## 1. `changeling` — 65 cartas (CR 702.73a)

Precisa de uma lista canônica de TODOS os tipos de criatura em
`types.rs`/`layers.rs`. A única lista que existe no repo é `SUBTYPES`
(`mtg-import/compile/selector.rs`), e ela **mistura** tipo de criatura com tipo
de encantamento, feitiço e artefato — `Aura` e `Arcane` estão lá dentro. Além
disso `mtg-core` não pode depender de `mtg-import`.

Extrair a sublista certa de cabeça é alucinar vocabulário. Um lorde de tribo
contando `Aura` como criatura é carta jogando **errado**, que é pior que carta
ausente.

**O que a peça precisa levar:** a lista canônica como dado verificável, não
digitada de memória.

## 2. `this spell can't be countered` — 52 cartas

`CantBeCountered` não existe em lugar nenhum do motor. A aplicação entraria em
`engine/stack.rs::counter_item` (~linha 1113) ou em `resolve.rs`, onde
`Effect::CounterSpell` resolve.

## 3. `~ attacks each combat if able` — 52 cartas

**Não é a sexta restrição barata do mesmo mecanismo.** O próprio
`compile/keyword.rs:72-79` já documenta a decisão de deixar de fora: isto é
**obrigação**, não restrição.

Exige duas coisas fora do compilador:
- `engine/combat.rs` tem de **rejeitar** a declaração de atacantes que omitiu a
  criatura obrigada
- `mtg-ai` tem de saber disso **antes** de propor a jogada, senão o bot propõe
  ilegal e o motor recusa — laço, como o de
  [`laco-de-lancamento-revertido.md`](../partidas/laco-de-lancamento-revertido.md)

## 4. `enchant player` — 46 cartas

`state.rs:114` — `ObjectState.attached_to` é `Option<ObjectId>` e não aponta
para jogador. É mudança de IR, como a missão da rodada 13 já previa.

## 5. `infect` — 43 cartas (CR 702.90b)

**Metade já existe:** `CounterKind::Poison` (`types.rs:93`) e a derrota por 10
marcadores (`sba.rs:133`, `sba.rs:559`, `event.rs:102`).

**Falta:** `Keyword::Infect` em `ir.rs` e o redirecionamento de dano-vira-veneno
em `engine/damage.rs`.

O agente **não aceitou a palavra-chave sem o motor**, e essa é a decisão certa:
`infect` reconhecida sem redirecionamento de dano é criatura que bate e não
envenena — carta jogável mentindo.

## 6. `you may look at the top card of your library any time` — 42 cartas

`Observer::can_see_library` (`view.rs:230`) está fixo em "só `Omniscient`". O
jogador **nunca** vê a própria biblioteca hoje, então a habilidade não teria
efeito observável nenhum sem mudar `view.rs`/`viewgen.rs`. Sem efeito
observável não há teste que prove estado.

A suposição de que "you may play the top card of your library" já existiria
**não se confirmou**: é 1 carta na amostra e está `playable=0`.

## Como montar a rodada 14 a partir disto

Cada item acima é uma **costura inteira** — texto, IR e execução — e é assim que
a peça tem de ser fatiada. Fatiar por arquivo foi o que produziu mecanismo
inerte nas rodadas 10 e 13.

Ordem por custo crescente:

1. **(2)** `can't be countered` — um ponto de aplicação, bem localizado
2. **(5)** `infect` — metade pronta e testada, falta `ir.rs` + `damage.rs`
3. **(1)** `changeling` — barato em código, caro em conseguir a lista certa
4. **(4)** `enchant player` — mudança de IR, alcance conhecido
5. **(6)** `look at top any time` — mexe em observador, muda o que a tela mostra
6. **(3)** `attacks each combat if able` — o mais caro: motor de combate + IA

# O laço de lançamento revertido

Achado jogando, em 29/08/2026, na primeira mesa rodada com o binário release da
rodada 13. Nenhum dos 1.481 testes do workspace pega isto, porque não é um
resultado errado — é um resultado **certo repetido para sempre**.

## O número

`mesa-manual`, semente 101, quatro assentos
(`heuristic,heuristic,greedy,random`), decks 01/11/05/12, formato Commander,
`--observer omniscient`. Partida completa, exit 0, 47 segundos.

| Movimento de zona | Vezes |
|---|---|
| `Hand -> Stack` | **20.024** |
| `Stack -> Hand` | **19.995** |
| `Library -> Hand` | 134 |
| `Stack -> Battlefield` | 29 |
| `Hand -> Battlefield` | 28 |

E o resto da partida, para escala:

| Evento | Vezes |
|---|---|
| `cardMoved` | 40.297 |
| `cardDrawn` | 70 |
| `spellCast` | 35 |
| `attackersDeclared` | 18 |
| `turnStart` | 50 |

A diferença entre `Hand -> Stack` (20.024) e `Stack -> Hand` (19.995) é 29 —
exatamente o total de `Stack -> Battlefield`. Ou seja: **de 20.024 tentativas de
lançar, 29 completaram.** As outras 19.995 subiram para a pilha e voltaram.

Uma carta só responde por elas: `card=149`, dono do assento 1
(`11-radha-heir-to-keld`). Todas as outras 29 cartas do laço aparecem
exatamente uma vez — lançamentos normais.

## O motivo, dito pelo próprio motor

    19995  lançamento revertido: custo não pago

`engine/cast.rs:2359-2362`, CR 601.2h. O log existe e está correto; o problema
é que ninguém o estava lendo.

## Por que o laço não termina

O enumerador de ações e o executor fazem a MESMA pergunta por caminhos
diferentes, e discordam:

| | Enumerador (`cast.rs:1678-1689`) | Executor (`cast.rs:2352-2362`) |
|---|---|---|
| custo | `spell_face_cost` + `spell_full_cost` | as mesmas duas |
| pergunta | `can_pay_from(...)` | `pay_cost_from(..., &mana_plan)` |
| mana | `solve_mana(...).is_some()` | resolve de novo, na hora de pagar |

`can_pay_from` responde "existe um jeito de pagar". `pay_cost_from` tenta pagar
e falha. Como a prova de existência continua verdadeira na volta, a ação é
oferecida de novo, o agente a escolhe de novo, e o ciclo não tem fim natural —
só o teto de turnos.

`mana_plan` está descartado como causa: é `Vec::new()` em TODOS os pontos de
construção (`cast.rs:1712`, `cast.rs:1792`, `human.rs:1278,1712,2251`), então o
executor não está seguindo um plano ruim do agente — ele resolve sozinho.

O que separa as duas resoluções é um `turn::move_object(game, object,
ZoneId::STACK)` em `cast.rs:2328`: entre a pergunta do enumerador e a do
executor, a carta MUDA DE ZONA. Qualquer parte do custo que dependa da zona,
do estado do objeto ou do que ele deixou de ser enquanto estava na mão é
candidata. **Isto ainda não está provado** e é o próximo passo.

## Por que 19.995 ocorrências não dizem qual carta é

`revert_cast` registra o motivo sem o nome:

```rust
game.state.push_log("lançamento revertido: custo não pago", Some(player));
```

O caminho vizinho, de alvo ilegal, tem o mesmo buraco. Comparar com o caminho
de sucesso, três linhas abaixo, que já resolve o nome:

```rust
let name = game.card_name(object);
game.state.push_log(format!("lança {name}"), Some(player));
```

**Primeiro passo do conserto é este**, e vale por si: uma falha que não se
identifica custou uma investigação inteira para não chegar ao nome da carta.
Com o nome no log, uma única repetição da semente 101 fecha o diagnóstico.

## Impacto

A partida não trava nem quebra — ela **passa fome**. Cinquenta turnos com 4
jogadores produziram 18 declarações de ataque e 24 danos a jogador, e o
resultado foi empate. Não é equilíbrio: é o motor gastando praticamente toda
decisão numa ação que nunca completa.

Para quem joga pela tela, o sintoma provável é lentidão e um oponente que
"não faz nada" — não uma mensagem de erro.

## Como reproduzir

```
./target/release/mesa-manual.exe \
  --decks data/decks-gerados/01-jazal-goldmane.txt,data/decks-gerados/11-radha-heir-to-keld.txt,data/decks-gerados/05-bristly-bill-spine-sower.txt,data/decks-gerados/12-karrthus-tyrant-of-jund.txt \
  --assentos heuristic,heuristic,greedy,random \
  --seed 101 --formato commander --observer omniscient > mesa101.out

grep -c "revertido" mesa101.out     # esperado hoje: 19995
```

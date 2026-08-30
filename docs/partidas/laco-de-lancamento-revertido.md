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

## A carta, e o culpado

Depois de pôr o nome no log (ver a seção seguinte) e repetir a MESMA semente:

    159931 lançamento revertido: custo não pago (Mirkwood Spider)

`Mirkwood Spider`, custo **`{G}`** — um símbolo só, num deck RG. Isso elimina
híbrido, phyrexiano, X e redução: a discordância é do mecanismo básico.

O culpado é a única permanente com `StaticMod::CostIncrease` nos 12 decks
gerados:

> **God-Pharaoh's Statue** — "Spells your opponents cast cost {2} more to cast."

## O laço, passo a passo

Não são duas implementações discordando. `pay_cost_from` **chama
`can_pay_from`** antes de pagar (`cast.rs:884`):

```rust
pub fn pay_cost_from(...) -> Result<(), ActionError> {
    if !can_pay_from(game, player, source, cost, x) {
        return Err(ActionError::CannotPay(describe_cost(cost)));
    }
```

É a mesma função respondendo diferente para o mesmo custo. O que muda entre as
duas chamadas é uma linha: `turn::move_object(game, object, ZoneId::STACK)`
(`cast.rs:2328`).

O caminho do preço:

    spell_face_cost                       cast.rs:1332
      cost_delta(game, object, _)         cast.rs:1377
        StaticMod::CostIncrease(v, filter)
          query::matches_filter(game, object, filter, &ctx)   cast.rs:1397

`matches_filter` avalia o objeto **na zona em que ele está agora**:

| | zona da aranha | filtro `Spells your opponents cast` | `cost_delta` | custo |
|---|---|---|---|---|
| Enumerador (`cast.rs:1678-1689`) | Mão | **não casa** — carta na mão não é mágica | 0 | `{G}` |
| Executor (`cast.rs:2352-2362`) | Pilha | **casa** | +2 | `{2}{G}` |

Com `{G}` disponível, o primeiro diz pagável e o segundo diz que não. Reverte,
nada no jogo mudou, e a ação volta ao cardápio idêntica. Repete até o teto de
turnos.

**CR 601.2f — o custo total é determinado com a mágica na pilha.** Ou seja: o
executor está certo e o enumerador está errado. O defeito não é "o pagamento
falhou"; é **o cardápio anunciar um preço que não é o preço**.

`mana_plan` está descartado como causa: é `Vec::new()` em TODOS os pontos de
construção (`cast.rs:1712`, `cast.rs:1792`, `human.rs:1278,1712,2251`).

## O conserto

O enumerador tem de cotar o preço como CR 601.2f manda — com a mágica na pilha.
Três caminhos, em ordem de preferência:

1. **Cotar como-se-na-pilha na enumeração.** `cost_delta` (ou o `matches_filter`
   que ele usa) precisa saber avaliar "este objeto, se fosse mágica na pilha".
   É o conserto certo, e o mais invasivo: mexe na semântica de filtro.
2. **Carregar o preço cotado até o pagamento.** O executor usaria o custo que o
   enumerador calculou. **Errado** — viola CR 601.2f e faria a Estátua não
   cobrar.
3. **Guarda de vivacidade no agente**: não reoferecer ação que acabou de falhar
   com o estado inalterado. Não conserta o preço, mas impede que QUALQUER
   discordância futura vire laço de 20 mil iterações. Vale junto com (1), nunca
   sozinho.

## Por que 19.995 ocorrências não diziam qual carta era

`revert_cast` registrava o motivo sem o nome, nos dois caminhos:

```rust
game.state.push_log("lançamento revertido: custo não pago", Some(player));
```

Enquanto o caminho de sucesso, três linhas abaixo, já resolvia `card_name`.
Corrigido em 29/08/2026: o nome é resolvido ANTES de reverter (depois dela o
objeto já mudou de zona) e entra nas duas linhas. Uma única repetição da
semente 101 passou a fechar o diagnóstico que antes não fechava.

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

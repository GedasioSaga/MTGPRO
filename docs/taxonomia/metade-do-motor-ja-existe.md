# A metade do motor já existe, falta a metade de autoria

Levantado na rodada 12 (29/08/2026), por um agente que entregou **zero commits**
e este documento. Todos os endereços foram lidos no código, não supostos.

O padrão se repete: o motor **já sabe executar** a capacidade, e o que falta é o
lado de autoria — a variante do enum que o compilador emitiria, ou o `EvalCtx`
que carrega o valor até lá. É a mesma forma do `mark_trigger_body`, que estava
pronto e sem chamador e rendeu **+85 cartas** quando a única linha foi ligada.

## 1. `StaticMod::DoesNotUntap` — o mais barato dos quatro

~43 cartas. Waterknot, Locked in the Cemetery, Bonds of Quicksilver, Shackles,
Apathy — Auras com "enchanted creature doesn't untap during its controller's
untap step".

| Peça | Onde | Estado |
|---|---|---|
| leitura no passo de desvirar | `mtg-core/src/engine/turn.rs:486,501` | **existe** |
| característica | `mtg-core/src/engine/mod.rs:139` (`does_not_untap`) | **existe** |
| conversão em camadas | `mtg-core/src/engine/layers.rs:633` (`StaticModRuntime::DoesNotUntap`) | **existe** |
| variante de autoria | `mtg-core/src/card.rs:199-246` (`enum StaticMod`) | **FALTA** |
| regra de parágrafo | `compile/static_ability.rs` (`STATIC_RULES`) | **FALTA** |

A própria ferramenta de cobertura do projeto já documenta isto:
`crates/mtg-oracle/src/coverage.rs:512` diz literalmente *falta
`StaticMod::DoesNotUntap` — existe em `StaticModRuntime`, não na de autoria*.

## 2. `enters with X counters` — o valor existe e se perde no caminho

~80 cartas. Benevolent Hydra, Magma Pummeler, Marketback Walker, Astral
Cornucopia, Apocalypse Hydra.

O X **chega** até a resolução da mágica: `engine/stack.rs:637-641` monta
`EvalCtx { x: item.x_value, .. }` e passa para `resolve_spell`, que em
`stack.rs:720` chama `turn::move_object(game, object, ZoneId::BATTLEFIELD)`.

E se perde exatamente aqui:

    turn::move_object            turn.rs:870
      move_object_inner
        replacement::entering_battlefield   engine/replacement.rs:222
          plan_entry
            apply_one                       engine/replacement.rs:349-393
              ReplacementEvent::EntersWithCounters
                EvalCtx::for_source(...)    engine/replacement.rs:388

`EvalCtx::for_source` (`engine/query.rs:44-47`) só preenche `source` e
`controller`; `x` fica no `Default`, que é **0**.

Consequência de "consertar" só o compilador: toda carta desta forma entraria com
**zero marcadores, sempre, em silêncio**. `compile/replacement.rs:237-239` já
recusa X de propósito, com o comentário certo — uma sessão anterior chegou à
mesma conclusão.

## 3. `As ~ enters, choose a color` — a escolha não tem quem a escreva

~93 cartas. `Chosen::Color(Color)` **existe** em `mtg-core/src/state.rs:73-86`, e
o comentário da própria struct diz que *`Color` e `CardName` ainda não têm quem
os escreva: só `CreatureType` chega aqui*.

Falta `ReplacementEvent::AsEntersChooseColor` em `card.rs` e uma `choose_color`
em `engine/replacement.rs` (existem `choose_creature_type` e `choose_riot`).

**Mas construir só isso rende ZERO cartas.** Das 20 lidas por completo (Utopia
Sprawl, Caged Sun, Gauntlet of Power, Floating Shield, Coldsteel Heart, Alloy
Golem, Shifting Sky, Prism Ring, Diamond Knight…), **20 de 20** usam "the chosen
color" numa **segunda frase** — habilidade de mana, proteção, anthem por cor,
gatilho de conjuração ou troca de cor. Essas leituras moram em `activated.rs`,
`static_ability.rs` e `trigger.rs`.

Quem atacar isto tem de levar as duas metades, ou repete a armadilha da rodada
10: mecanismo correto, verde, com zero chamador.

## 4. `You may choose not to untap ~` — sem apoio nenhum

~42 cartas. Tawnos's Coffin, Giant Oyster, Amber Prison, Frightshroud Courier.

`untap_permanent` (`turn.rs:485-520`) é **100% determinístico** hoje — marcador
de Stun, congelado, `does_not_untap` — e não tem nenhuma chamada a `game.ask`.
Isto pede uma pergunta nova por turno no passo de desvirar, que é mudança de
protocolo, não de compilador. É o mais caro dos quatro.

## Ordem recomendada

1. **(1)**, por ser quase só a variante de autoria e ter a peça de execução
   pronta e testada
2. **(2)**, engine de verdade mas com o caminho inteiro já mapeado acima
3. **(4)**, porque exige pergunta nova
4. **(3)** por último, e só com as duas metades na mesma peça

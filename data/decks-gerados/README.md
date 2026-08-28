# Acervo de baralhos de teste (Commander)

Doze baralhos gerados por `node tools/gerar-decks-commander.mjs` contra
`data/catalog.db` (9859 cartas jogáveis), escolhidos a dedo dentre um lote de
40 (`--seed=1 --count=40 --offline`) para cobrir identidade de cor, custo de
comandante e — o que mais importa para testar o motor — mecânica dominante
diferente em cada um. Ver `tools/analisar-deck.mjs` para como a mecânica de
cada candidato foi medida (regex sobre `oracle_text` do catálogo).

Todos os 12 passam `cargo run -q -p mtg-server --bin validar-decks -- data/decks-gerados/*.txt`
limpo (tamanho, singleton e identidade de cor de `mtg-format`, mais
legalidade real via índice do Scryfall — 33515 cartas, sem cair na checagem
estrutural de fallback).

| # | Arquivo | Comandante | Identidade | MV | Mecânica a exercitar |
|---|---|---|---|---|---|
| 01 | `01-jazal-goldmane.txt` | Jazal Goldmane | W | 4 | Combate: first strike + bônus de ataque em massa (`{3}{W}{W}: atacantes +X/+X`) |
| 02 | `02-sun-ce-young-conquerer.txt` | Sun Ce, Young Conquerer | U | 5 | Gatilho de entrada (bounce de criatura ao ETB) + evasão (horsemanship) |
| 03 | `03-kiku-night-s-flower.txt` | Kiku, Night's Flower | B | 2 | Habilidade ativada de remoção repetível (dano = poder do alvo) |
| 04 | `04-kamahl-pit-fighter.txt` | Kamahl, Pit Fighter | R | 6 | Habilidade ativada de dano direto repetível (pinger) + haste |
| 05 | `05-bristly-bill-spine-sower.txt` | Bristly Bill, Spine Sower | G | 2 | Marcador +1/+1 via landfall + duplicação de marcadores |
| 06 | `06-tidus-blitzball-star.txt` | Tidus, Blitzball Star | WU | 3 | Marcador ao entrar artefato + tap-down de bloqueador ao atacar |
| 07 | `07-elas-il-kor-sadistic-pilgrim.txt` | Elas il-Kor, Sadistic Pilgrim | WB | 2 | Aristocratas: ganho de vida ao ETB, dreno ao morrer, deathtouch |
| 08 | `08-ezio-blade-of-vengeance.txt` | Ezio, Blade of Vengeance | UB | 5 | Deathtouch + compra de carta em dano de combate (tribal Assassin) |
| 09 | `09-nath-of-the-gilt-leaf.txt` | Nath of the Gilt-Leaf | BG | 5 | Descarte forçado no upkeep + token quando oponente descarta |
| 10 | `10-madame-hydra.txt` | Madame Hydra | BR | 4 | Token ao conjurar (tribal Villain) + sacrifício/roubo |
| 11 | `11-radha-heir-to-keld.txt` | Radha, Heir to Keld | RG | 2 | Rampa via ataque (mana ao atacar) + habilidade de mana |
| 12 | `12-karrthus-tyrant-of-jund.txt` | Karrthus, Tyrant of Jund | BRG | 7 | Roubo em massa ao ETB (todos os Dragões) + voo/haste — bomba de topo de curva |

Cobertura de identidade: 5 mono (W, U, B, R, G), 6 bicolor (WU, WB, UB, BG,
BR, RG) e 1 tricolor (BRG). Custo de comandante de 2 a 7 de valor de mana.

## Prova de que a mesa sobe

Dois conjuntos de quatro foram rodados até o turno 1 com `mesa-manual`, os
quatro assentos manuais respondendo de verdade (nenhum "humano não
respondeu" no log — checado com `grep`):

- **Set 1** (01–04, seed 1): quatro mulligans decididos (`Ficar com a mão`
  x4) e a mesa avançou até `turno 1 · Main 1`, oferecendo a Jazal Goldmane a
  opção de jogar `Grand Coliseum` ou `Plains`.
- **Set 2** (05–08, seed 2): mesma sequência — quatro mulligans e a mesa
  chegou a `turno 1 · Main 1`, oferecendo a Bristly Bill a opção de jogar
  `Forest`.

Comando usado (idêntico para os dois, trocando `--decks` e `--seed`):

```
cargo run -q -p mtg-server --bin mesa-manual -- \
  --decks "data/decks-gerados/01-jazal-goldmane.txt,data/decks-gerados/02-sun-ce-young-conquerer.txt,data/decks-gerados/03-kiku-night-s-flower.txt,data/decks-gerados/04-kamahl-pit-fighter.txt" \
  --assentos "manual,manual,manual,manual" \
  --seed 1 --formato commander --limite-s 1800 \
  --respostas <arquivo-de-respostas> > <log>
```

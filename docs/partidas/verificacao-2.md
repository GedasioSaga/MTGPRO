# Verificação 2 — os três consertos jogados, não só testados

Duas mesas manuais de Commander 1x4 (todos os assentos manuais, decisões
automatizadas por um driver heurístico que joga terreno → ataca → conjura o
comandante, nunca tapa mana à toa e nunca propõe empate — script em
`target/partidas/v2/driver.mjs`, fora do git). Logs e respostas completos em
`target/partidas/v2/` e `target/partidas/v3/` (fora do git, citados aqui por
linha para quem quiser conferir no bruto).

- **Mesa v2** — seed 55, `11-radha-heir-to-keld, 07-elas-il-kor-sadistic-pilgrim,
  05-bristly-bill-spine-sower, 09-nath-of-the-gilt-leaf`. Foi até o fim:
  turno 55, `{"Winner":3}` (Nath). Log: `target/partidas/v2/mesa.log`.
- **Mesa v3** — seed 9001, `01-jazal-goldmane, 07-elas-il-kor-sadistic-pilgrim,
  03-kiku-night-s-flower, 04-kamahl-pit-fighter`. Interrompida no turno 37
  (`Ongoing`) depois de esgotar o que dava para tentar dentro do orçamento da
  sessão. Log: `target/partidas/v3/mesa.log`.

## 1. Concede (`b94dd7e`) — VERIFICADO E NÃO FUNCIONA

**Reprodução:** mesa v3, turno 1, assento 0 (`01-jazal-goldmane`). Com a
pergunta `seq:2` ("Sua vez de agir") ainda em aberto, mandei
`0 {"type":"concede","seat":0}` seguido da resposta normal a essa mesma
pergunta (`0 {"type":"choice","seq":2,"index":0}` — Passar):

```
mesa.log:20  FRAME choice seq=2 player=0 "Sua vez de agir"
mesa.log:21  LOG {"assento":0,"corpo":{"tipo":"conceder"},"evento":"resposta_enviada"}
mesa.log:22  LOG {"assento":0,"corpo":{"index":0,"seq":2,"tipo":"escolha"},"evento":"resposta_enviada"}
```

O log confirma que a mesa recebeu e encaminhou a concessão (não foi descartada
por entrada malformada). Mas na PRÓXIMA vez que o motor perguntou algo a esse
mesmo assento — ainda dentro do turno 1, Main 2 — ele voltou a jogar
normalmente, como se nada tivesse sido dito:

```
mesa.log:27  FRAME choice seq=3 player=0 "Sua vez de agir" (mesmas opções de sempre: Passar/Jogar terreno/Propor empate)
mesa.log:29  FRAME events ... players[0] = {life:40, hasLost:false, ...}
```

`hasLost` continuou `false` e o assento seguiu recebendo perguntas normais até
eu interromper a mesa (turno 37) — a "desistência" nunca teve efeito nenhum,
silenciosamente, exatamente o padrão que este projeto já chamou de "opção de
cardápio que a execução recusa".

**Causa, no próprio código:** `HumanAgent::decide` (`crates/mtg-server/src/
human.rs:497-501`) só transforma a concessão pendente em `Action::Concede`
quando essa ação está em `legal` para o pedido corrente:

```rust
if self.concessao_pendente {
    if let Some(concede) = legal.iter().find(|a| matches!(a, Action::Concede)) {
        self.concessao_pendente = false;
        return concede.clone();
    }
}
```

E `cast::enumerate_priority` — a ÚNICA função que monta a lista `legal` para
um assento humano em janela de prioridade (`crates/mtg-core/src/engine/
cast.rs:1528`) — **nunca** insere `Action::Concede` nessa lista; confirmado
por busca no corpo inteiro da função (zero ocorrências de `Concede`). Isto não
é uma suspeita minha: o próprio commit documenta o buraco no comentário do
segundo teste que ele adicionou (`human.rs:2311-2318`):

> "hoje `Action::Concede` NUNCA está em `legal` de verdade (`cast::
> enumerate_priority` não a enumera — ver o comentário de `concessao_pendente`)
> [...] fica pendente e dispara na PRÓXIMA chamada a `decide` deste assento em
> que `Action::Concede` finalmente aparecer"

Só que essa "próxima chamada em que aparecer" nunca chega, porque nenhum
caminho de produção jamais coloca `Action::Concede` em `legal` — os dois
testes de `concessao_pendente_*` só passam porque constroem `legal` à mão
(`let legal = [Action::PassPriority, Action::Concede];`), nunca chamando
`enumerate_priority` de verdade. O teste prova a metade de dentro
(`HumanAgent::decide` reage certo a um `legal` que já tem `Concede`); a metade
de fora — alguém colocar `Concede` em `legal` — não tem teste nenhum e não
existe no motor. `ClientMessage::Concede` chega ao servidor, vira
`Resposta::Conceder`, seta uma flag que nunca é consultada com sucesso — e a
partida segue como se o botão nunca tivesse sido clicado.

**Impacto:** qualquer jogador que clique em "Concede" no dock continua
recebendo turnos e perguntas para sempre. Os outros três nem percebem que ele
tentou sair.

## 2. CR 302.6 em habilidade de mana (`4c0fb2c`) — VERIFICADO E FUNCIONA

**Reprodução:** mesa v2, assento 0 (Radha, Heir to Keld — `{T}: Add {G}` é
habilidade de mana do PRÓPRIO comandante, sem precisar de outra carta no
baralho). Radha foi conjurada no turno 33 (primeiro turno dela com mana
suficiente). Na MESMA janela de prioridade, com ela recém-chegada ao campo
(`summoningSick: true`), o cardápio oferecido foi:

```
mesa.log:1222  seq=81 player=0 — options: Passar, várias "Conjurar ...",
               Ativar Spark Spray, Ativar Forest (mana), Ativar Mountain (mana),
               Propor empate
```

**Sem** `"Ativar Radha, Heir to Keld (mana)"` na lista — mesmo ela sendo a
única fonte de `{G}` extra em campo naquele momento e o resto do cardápio
listar toda fonte de mana disponível (Forest, Mountain). Confirmado via o
`view` do mesmo frame: `Radha, Heir to Keld` em `zone: "Battlefield"`,
`summoningSick: true`.

**Controle positivo, mesmo criatura, quatro turnos depois:** turno 37 (o
próximo turno de Radha sob controle contínuo — enjoo acabado), o cardápio
IDÊNTICO em estrutura passou a incluir a opção:

```
mesa.log:1512  seq=122 player=0 — options: ... Ativar Forest (mana),
               Ativar Mountain (mana), Ativar Radha, Heir to Keld (mana),
               Propor empate
```

`summoningSick` da mesma carta (id 396) já `false` nesse ponto. Duas medidas
na MESMA criatura, no MESMO campeonato, a única variável sendo o enjoo de
invocação: a opção de tapar por mana desaparece enquanto ele vale e reaparece
exatamente quando deixa de valer — o comportamento que CR 302.6 exige, visto
do cardápio que o humano recebe de verdade, não só do teste de unidade.

(Bônus indireto: mais tarde, no mesmo turno 37, o gatilho de ataque de Radha
apareceu como `"Whenever esta carta attacks, you may add {R}{R}"` —
`mesa.log:1548`, `seq=128` — confirmando ao vivo também a substituição de `~`
do conserto 3, ver abaixo.)

## 3. Rótulos de gatilho (`b6305d5`) — PARCIALMENTE VERIFICADO

O commit tem três partes. Duas verifiquei ao vivo; a terceira não consegui
exercitar em ~92 turnos combinados de jogo real.

- **Nome do jogador em vez de índice 1-indexado (achado 1, `mesa-1`) —
  FUNCIONA.** Toda vez que uma magia ou habilidade pedia alvo de jogador nas
  duas mesas, o rótulo trouxe o nome completo do baralho/mazo
  (`"Conjurar Spark Spray em 11-radha-heir-to-keld"`,
  `"em 07-elas-il-kor-sadistic-pilgrim"`, etc. — `mesa.log v2` em vários
  pontos ao redor da linha 1512), nunca `"jogador 1"`/`"jogador 2"`. Busquei
  literalmente o padrão antigo (`"jogador [0-9]"`) nos dois logs completos:
  zero ocorrências.

- **Substituição de `~` por "esta carta" (achado 2, `mesa-2`) — FUNCIONA.**
  Evidência direta: `mesa.log v2:1548`, prompt
  `"Whenever esta carta attacks, you may add {R}{R}"` — o `oracleText` bruto
  da carta usa `~` nesse ponto (é o padrão do template Scryfall para
  auto-referência); a tela nunca mostrou o `~` cru.

- **Numeração estável em vez de `objeto 4294967294` (achado 3, `mesa-2`) —
  NÃO CONSEGUI VERIFICAR.** Nenhuma das duas mesas produziu uma pergunta
  "Ordenar os gatilhos" — busquei `"label":"Ordem:"` nos dois logs inteiros e
  o resultado foi zero nas duas. Confirmação por eliminação: o padrão antigo
  (`objeto 4294967294`/`4294967293`) também não apareceu, porque a pergunta
  que o carregaria nunca chegou a ser feita.

  **Por que não aconteceu, e o que tentei:** a mesa v2 rodou até o fim (55
  turnos) e a v3 chegou ao turno 37 com `Elas il-Kor, Sadistic Pilgrim` (a
  criatura escolhida de propósito por ter "sempre que outra criatura sua
  morre, cada oponente perde 1 vida" — a MESMA carta cujo `dies` gerou o
  achado original) em campo o jogo inteiro nas duas mesas. O que faltou foi
  o gatilho SIMULTÂNEO: `"Ordenar os gatilhos"` só aparece quando um jogador
  controla 2+ habilidades que dispararam do MESMO evento (CR 603.3b) — por
  exemplo, duas criaturas dele morrendo na mesma etapa de dano de combate, ou
  duas criaturas entrando de uma vez pelo mesmo efeito. O driver automatizado
  joga terreno, ataca e conjura só o comandante (nunca as outras cartas da
  mão) — então nenhum dos quatro assentos, nas duas mesas, chegou a ter DUAS
  criaturas próprias morrendo ou entrando ao mesmo tempo. Forçar isso exigiria
  pilotar manualmente um bloqueio duplo (dois bloqueadores meus morrendo
  juntos no mesmo dano de combate) ou uma mágica que crie 2+ criaturas de uma
  vez — não alcancei dentro do orçamento desta sessão depois de já ter gasto
  duas mesas completas nos itens 1 e 2.

  Isto é "não consegui verificar", não "não funciona": o código
  (`lista_gatilhos`, `human.rs`) não foi exercitado por uma pergunta real
  desse tipo em nenhuma das duas partidas.

## Resumo

| Conserto | Resultado |
|---|---|
| 1. Concede (`b94dd7e`) | **NÃO FUNCIONA** — `enumerate_priority` nunca oferece `Action::Concede`; a concessão fica pendente para sempre. Reprodução: `target/partidas/v3/mesa.log:20-29`. |
| 2. CR 302.6 / enjoo em habilidade de mana (`4c0fb2c`) | **FUNCIONA** — par negativo/positivo na mesma Radha, turnos 33 e 37. `target/partidas/v2/mesa.log:1222` (ausente) e `:1512` (presente). |
| 3a. Nome do jogador, não índice | **FUNCIONA** — sem ocorrência do padrão antigo em ~92 turnos. |
| 3b. Substituição de `~` | **FUNCIONA** — `target/partidas/v2/mesa.log:1548`. |
| 3c. Numeração estável de gatilhos simultâneos | **NÃO CONSEGUI VERIFICAR** — nenhuma "Ordenar os gatilhos" ocorreu; ver reprodução sugerida acima. |

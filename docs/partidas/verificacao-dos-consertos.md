# Verificação dos consertos, jogando

Cada conserto desta frente foi medido numa partida de verdade, com semente fixa,
antes e depois. O que segue é o número, não a impressão.

## Soft-lock de flashback

`Coffin Purge` era oferecida mirando a si mesma no cemitério. O clique movia a
carta para a pilha e a trazia de volta — sem lançar, sem gastar mana, sem
mensagem — e o cardápio reaparecia idêntico.

Semente 55, quatro assentos manuais, mesmos baralhos:

| Movimento | Antes | Depois |
|---|---|---|
| `Graveyard → Stack` | 110 | 1 |
| `Stack → Exile` | 0 | 1 |
| `Hand → Battlefield` | 16 | 24 |

O `Stack → Exile: 1` corrige o diagnóstico inicial: a regra de flashback
(CR 702.34a) **sempre funcionou**. Ela nunca chegava a rodar, porque o
lançamento era revertido antes dela. E com o loop fora do caminho, 50% mais
permanentes chegaram ao campo — a partida tinha parado de gastar decisões em
nada.

Reproduzir o antigo: reverter o `options.retain(...)` em
`cast::target_combinations`. O teste
`magica_do_cemiterio_nao_se_oferece_como_proprio_alvo` falha nesse estado.

## Rótulo de ataque

Semente 77, quatro assentos manuais, seletor priorizando terreno → ataque →
mágica. **63 turnos, 35 declarações de ataque, 37 danos a jogador, um jogador
eliminado.**

16 rótulos de ataque distintos, todos nomeando o defensor:

```
Atacar: Ghitu Lavarunner → 01-jazal-goldmane
Atacar: Ghitu Lavarunner → 11-radha-heir-to-keld
Atacar: Ghitu Lavarunner → 01-jazal-goldmane, Mountain Bandit → 05-bristly-bill-spine-sower
```

Antes do conserto, esses 16 chegavam à tela como **a mesma etiqueta**, e a
escolha de contra quem atacar — a decisão mais importante do turno numa mesa de
quatro — virava sorteio. O motor sempre ofereceu as opções separadas
(`combat::attack_options`); quem as achatava era `human.rs::rotular`.

## Eliminação

No mesmo jogo, o assento 0 chegou a 0 de vida no turno 63, ficou com
`hasLost=true`, e os outros três seguiram jogando (`outcome: Ongoing`, combate
ainda resolvendo no mesmo turno). CR 104.3b e CR 800.4a valendo.

## O que ainda não foi verificado jogando

- **Concede** (`b94dd7e`): tem teste de unidade provando que uma
  `Resposta::Conceder` pendente devolve `Action::Concede` na hora, mas ninguém
  clicou no botão do dock numa partida real.
- **CR 302.6 em habilidade de mana** (`4c0fb2c`): teste de unidade cobre os três
  caminhos, sem partida.
- **Rótulos de gatilho** (`b6305d5`): validado por teste direto em
  `rotular`/`detalhe`/`perguntar`, sem ler o prompt renderizado na tela.

## Candidato medido, NÃO consertado: perguntas só-de-mana vazam

Medido na semente 123, 33 turnos, quatro assentos manuais, com o seletor
passando sempre que a única ação era tapar terreno:

**135 perguntas cujo único "ação de jogo" era ativar mana, distribuídas em 57
pares (turno, assento) — média 2,37 por turno por jogador, pior caso 5.**

O desenho pretendido é **uma por turno**: `HumanAgent::mana_only_passou_em`
lembra que o jogador recusou tapar e a recusa expira no turno seguinte. Os
testes `ativacao_manual_de_mana_nao_afoga_o_jogador_entre_passos` e
`a_recusa_de_tapar_mana_expira_no_turno_seguinte` fixam isso.

A hipótese do vazamento é que a recusa é lembrada por **cena** (o conteúdo do
cardápio), e cada terreno que tapa muda o cardápio — cena nova, pergunta nova.
Turno 31, assento 2, foram 5 perguntas.

**Por que não consertei:** a correção óbvia — tirar `ActivateManaAbility` da
contagem de `acoes_de_jogo`, como já foi feito para `OfferDraw` e `Concede` —
quebra os dois testes acima, que são deliberados e documentam a intenção de
perguntar uma vez. Trocar "uma vez por turno" por "nunca" é decisão de desenho,
não conserto de defeito, e não é minha para tomar sozinho. O caminho que
provavelmente respeita a intenção é chavear a recusa por (turno, assento) em vez
de por cena.

Reproduzir: rodar a mesa com um seletor que responda "Passar" sempre que as
únicas opções não-`Passar`/`Propor` forem `Ativar ... (mana)`, e contar as
perguntas agrupando por turno e assento.

## Concede — VERIFICADO JOGANDO, e agora funciona

Semente 91, quatro assentos manuais. O assento 0 concedeu por
`0 {"type":"concede","seat":0}` no turno 7:

| | |
|---|---|
| Opção "Conceder" no cardápio | sim |
| `hasLost` do assento 0 depois | `true` |
| Perguntas ao assento 0 depois disso | **0** |
| Outros três | seguem jogando, `outcome: Ongoing` |

CR 104.3a (conceder a qualquer momento com prioridade) e CR 800.4a (a mesa
continua sem ele).

O que faltava era `cast::enumerate_priority` nunca incluir `Action::Concede` na
lista de ações legais — `HumanAgent::decide` só converte a concessão pendente
quando a ação está lá. O teste de unidade passava porque montava a lista à mão,
com `Concede` dentro; a partida real nunca a incluía. **É o caso que justifica a
regra desta frente: teste de unidade não basta aqui.**

Duas armadilhas tratadas no conserto, as duas antecipadas por comentários que já
existiam no código:
- a ação só é oferecida ao assento **humano** — um `FirstLegalAgent` pegaria a
  primeira ação legal e encerraria a partida sozinho;
- ela fica **fora** da contagem de `acoes_de_jogo`, senão todo passo de todo
  turno viraria pergunta por causa de uma ação sempre presente.

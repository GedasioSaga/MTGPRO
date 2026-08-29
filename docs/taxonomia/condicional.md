# Taxonomia da familia condicional (frase if ...)

Banco usado (somente leitura): C:/Users/gedasio.filho/.claude/jobs/8d9a5030/tmp/r8.db.
Todas as contagens abaixo saem de select count(*) from cards where playable=0 and (...)
sobre unsupported_reason, exceto onde indicado. Consultas coladas em cada capacidade.

## Veredito

A familia nao e uma capacidade grande -- e seis, de tamanho desigual, e a linha
que separa barato de caro nao e a condicao em si, e o que ela precisa lembrar:

- Quatro capacidades (759 cartas, ~56% da amostra de 1.352 catalogadas abaixo) ja tem
  toda a expressividade necessaria no Condition/Effect de hoje -- o enum Condition
  (ir.rs:237-252) e Effect::May / Effect::Conditional (ir.rs:736,740) bastam. O
  trabalho e parser puro: reconhecer a frase e montar a arvore. Barato.
- Duas capacidades (299 cartas) pedem memoria que o motor nao guarda hoje: "isto
  aconteceu neste turno" (Raid/Revolt/Morbid -- bloqueio ja documentado e recusado de
  proposito em replacement.rs:341-349) e "esta magica foi kickada" (nenhum estado de
  lancamento sobrevive ate a resolucao). Essas sao trabalho de motor, nao de parser,
  e nenhuma quantidade de regex resolve sem a estrutura de dados nova.

Nao existe meio-termo escondido: nenhuma das seis se dissolve em cauda longa de vinte
cartas -- a menor documentada (if_that_matches, que por sua vez tem sub-formas) ainda
tem dezenas de cartas por sub-forma. A cauda longa de "condicional" mora nas ~470 cartas
restantes da familia (~1350 estimadas no prompt menos as ~880 que as seis capacidades
cobrem juntas), que sao combinacoes raras (condicao sobre metadado exotico como
"spell's power", etc.) -- nao vale a pena nomear cada uma agora.

## 1. if_you_control -- condicao de estado do campo

301 cartas (soma de "if you control" e "if you dont control").

Consulta:
select count(*) from cards where playable=0 and
 (unsupported_reason like '%if you control%' or unsupported_reason like '%if you dont control%')

Resolve com: Condition::YouControlAtLeast(u8, Filter) (ir.rs:248) e
Condition::Not(Box<Condition>) (ir.rs:251) para a negativa. Ja existe e ja e usado --
ha reconhecedor parcial em replacement.rs (funcao control_condition, citada em
replacement.rs:335-337) para o caso especial "enters with counters if you control X".
O que falta e generalizar esse mesmo parser de prefixo (you control / your opponents
control) para os lugares onde a condicao governa um Effect inteiro (gatilho condicional,
efeito estatico condicional), nao so a contagem de marcadores.

Onde mora: crates/mtg-import/src/compile/trigger.rs (gatilho: at the beginning of
your upkeep, if you control X, ...) e effect.rs/static_ability.rs para as formas em
magica e habilidade estatica. control_condition ja vive em replacement.rs e devia
virar funcao publica compartilhada (hoje e privada aquele arquivo -- conferir antes de
duplicar lexico).

Exemplos:
- Statute of Denial -- Counter target spell. If you control a blue creature, draw a card, then discard a card.
- Zegana, Utopian Speaker -- if you control another creature with a +1/+1 counter on it, draw a card.
- Errand-Rider of Gondor -- Then if you dont control a legendary creature, put a card from your hand on the bottom of your library.
- Lumengrid Drake -- Metalcraft: When this creature enters, if you control three or more artifacts, return target creature to its owners hand.
- Dispatch -- Metalcraft: If you control three or more artifacts, exile that creature.

Armadilha: "if you control another creature with X" nao e YouControlAtLeast(1,
Filter(X)) puro -- o filtro precisa EXCLUIR a propria fonte, senao a criatura conta a
si mesma e a condicao fica sempre verdadeira mesmo com zero outras copias do filtro no
campo. Segundo: "if you control exactly one creature" (Demonic Rising) nao e >= 1 nem
>= 2 -- e Condition::Compare(Count, Cmp::Eq, 1), forma diferente de YouControlAtLeast,
que so expressa "pelo menos". Confundir os dois faz a Demonic Rising criar Demonio com
dois ou mais criaturas no campo, quando a carta pede exatamente uma.

## 2. if_you_do -- retomada de acao opcional anterior

227 cartas (forma afirmativa "if you do,"; a forma "if you dont" como ramo
alternativo e separada no item 2b, e e pequena).

Consulta:
select count(*) from cards where playable=0 and unsupported_reason like '%if you do,%'

Resolve com: nenhuma condicao nova precisa existir. "You may X. If you do, Y." e
semanticamente identico a Effect::May { do_: Effect::Sequence([X, Y]), prompt }
(ir.rs:740) -- se o jogador recusa X, Y nunca acontece, porque o do_ inteiro e
opcional. O bloqueio de hoje e parser puro: a sentenca que reconhece "you may X"
(em effect.rs, trigger.rs etc.) para no ponto final e nao olha a frase seguinte para
ver se ela comeca com "if you do". E o mesmo tipo de bloqueio que merge_mode_bullets
(mod.rs:515-528) ja resolve para bala modal -- aqui precisa de um merge equivalente
para "frase de May seguida de frase que comeca com if you do".

Onde mora: o merge tem que acontecer antes de parse_effect_block/parse_permanent_paragraph
serem chamados por frase -- ou seja, em mod.rs perto de merge_mode_bullets, OU dentro
de effect.rs/trigger.rs no ponto em que a lista de sentencas de um paragrafo e
percorrida (tabela SENTENCE_RULES). A escolha certa depende de como as frases chegam
separadas hoje a essas tabelas -- nao confirmei isso lendo effect.rs/trigger.rs linha
a linha (ver Pontas soltas).

Exemplos:
- Keldon Raider -- When this creature enters, you may discard a card. If you do, draw a card.
- Rhovanion Rampager -- you may sacrifice another creature. If you do, put a number of +1/+1 counters on this creature equal to the sacrificed creatures power.
- Ragefire Hellkite -- you may sacrifice another creature. If you do, this creature gains double strike until end of turn.
- Auriok Survivors -- you may return target Equipment card from your graveyard to the battlefield. If you do, you may attach it to this creature (May dentro de May -- o segundo may aninhado no do_ do primeiro).
- Ob Nixilis, the Fallen -- you may have target player lose 3 life. If you do, put three +1/+1 counters on Ob Nixilis.

Armadilha, a mais cara do relatorio inteiro: um implementador apressado vai querer
criar Condition::DidPreviousAction ou algo parecido para representar "if you do". Nao
precisa, e criar isso e o erro: se a condicao virar um Condition avaliado depois do
May ja ter resolvido, ela precisa de um novo canal de memoria (tipo o ctx.remembered
que Effect::ChooseFromZone/RevealTopOfLibrary usam) so para "a ultima decisao de May
foi sim ou nao" -- motor novo para reimplementar o que Effect::May{do_: Sequence} ja
faz de graca. O segundo risco e o inverso, sutil: juntar o "you may" com o "if you do"
na MESMA acao errado quando a frase entre os dois pede uma escolha (ex.: "you may
sacrifice another creature. If you do, put a number of +1/+1 counters equal to the
sacrificed creatures power" -- o do_ precisa referenciar o objeto sacrificado via
ObjRef::Remembered, nao redeclarar "another creature" de novo, senao a contagem de
poder lida na segunda frase e de uma criatura diferente da que foi sacrificada de fato).

### 2b. if_you_dont como ramo alternativo (nao confundir com item 1)

Pequeno, poucas dezenas de cartas -- vale nomear para nao confundir com "if you dont
control" (item 1) nem com historico de turno (item 4).

Consulta usada (fragil, tratar numero como aproximado):
select count(*) from cards where playable=0 and
 (unsupported_reason like '%if you dont,%' or unsupported_reason like '%if you dont put%' or unsupported_reason like '%if you dont create%')
 and unsupported_reason not like '%control%'

Resolve com: depende do caso. Quando "if you dont X" e o ramo negativo de um "you may
X" simples (jogador escolheu nao fazer), e o espelho do item 2, mas o IR nao tem
May{do_, else_do}, so do_. A forma mais fiel sem tocar o ir.rs e reescrever como
Effect::Modal{choose:1, options:[("", X), ("", Y)]} quando as duas alternativas sao
mutuamente exclusivas por escolha do jogador. Quando "if you dont" depende do
RESULTADO de uma acao obrigatoria que pode falhar (nao ha alvo/carta), isso cai no
item 1, porque a condicao e de estado do campo, nao de escolha.

Exemplo:
- Courier of Comestibles -- you may search your library for a Food card... If you dont put a card into your hand this way, create a Food token (aqui "if you dont" depende do RESULTADO da busca, nao de recusa simples -- precisa saber se a busca achou carta, memoria de resultado de efeito nao coberta hoje).

Armadilha: nao tratar esta forma como sinonimo do item 1. "If you dont [verbo de acao]"
fala de uma escolha ou resultado desta MESMA resolucao; "if you dont control [filtro]"
fala do campo de batalha no momento da checagem. Um regex unico que casa "if you dont"
sem olhar o que vem depois vai jogar as duas em cima do mesmo (nao-)reconhecedor e uma
das duas vai compilar com a condicao errada.

## 3. if_that_matches -- filtro sobre objeto lembrado (that creature/land/spell)

139 cartas (exclui as sub-formas ja contadas nos itens 4 e 5 -- died this turn, was
cast, kicked, countered this way -- que tambem comecam com "if that").

Consulta:
select count(*) from cards where playable=0 and unsupported_reason like '%if that%'
 and unsupported_reason not like '%this way%'
 and unsupported_reason not like '%die this turn%'
 and unsupported_reason not like '%was cast%'
 and unsupported_reason not like '%kicked%'
 and unsupported_reason not like '%countered%'

Resolve com: Condition::Matches(ObjRef, Filter) (ir.rs:244), apontando para
ObjRef::TriggerObject (ir.rs:59, objeto que disparou o gatilho, ex.: a criatura que
morreu / a terra que entrou) ou ObjRef::Remembered(u8) (ir.rs:65, objeto de uma frase
anterior no mesmo Sequence) -- os dois ja existem. O trabalho e: (a) reconhecer "if
that X is a/an <tipo>" como Condition::Matches, e (b) garantir que o ObjRef certo ja
foi gravado por quem processou a frase anterior -- "that land" depois de "whenever a
land you control enters" precisa que o gatilho tenha guardado a terra em
TriggerObject, o que deveria valer hoje para landfall (nao confirmei lendo trigger.rs
com esse detalhe em mente -- ver Pontas soltas).

Onde mora: trigger.rs (gatilhos landfall / whenever X enters seguidos de if that ...),
effect.rs (magicas tipo "target creature... if that creature is a Goat").

Exemplos:
- Akoum Hellkite -- Landfall: this creature deals 1 damage to any target. If that land is a Mountain, this creature deals 2 damage instead.
- Guardian of Tazeem -- Landfall: If that land is an Island, that creature doesnt untap...
- Goatnap -- Gain control of target creature... If that creature is a Goat, it also gets +3/+0...
- Kaseto, Orochi Archmage -- Target creature cant be blocked this turn. If that creature is a Snake, it gets +2/+2 until end of turn.
- Oran-Rief Hydra -- Landfall: put a +1/+1 counter... If that land is a Forest, put two +1/+1 counters instead.

Armadilha: "if that land is a Mountain" filtra pelo SUBTIPO da terra que causou o
landfall -- se o reconhecedor pegar TriggerObject de um landfall generico (a land you
control entered) mas o Filter for construido olhando o texto ERRADO (o filtro do
proprio landfall, "a land you control", em vez do filtro novo "Mountain"), a carta vai
sempre bater a condicao, porque toda terra que disparou o gatilho ja casa o filtro do
gatilho por definicao. E o erro de reusar o Filter errado entre a condicao de disparo
e a condicao do "if that" -- duas coisas com o mesmo formato mas semanticas diferentes.

## 4. raid_revolt_morbid -- historico de turno (BLOQUEIO DE MOTOR, ja documentado)

135 cartas.

Consulta:
select count(*) from cards where playable=0 and
 (unsupported_reason like '%this turn,%' or unsupported_reason like '%died this turn%' or unsupported_reason like '%last turn%')

Resolve com: nada hoje. Isto ja esta escrito no proprio codigo-fonte, em
replacement.rs:341-349: Raid (se voce atacou neste turno), Revolt (se um permanente
saiu do campo sob seu controle neste turno), Morbid (se uma criatura morreu neste
turno) perguntam sobre HISTORICO DE TURNO, que nenhum Value/Selector/Condition de hoje
le -- o motor nao guarda "atacou este turno" em lugar nenhum fora do combate em
andamento (CombatState some quando a fase de combate termina). Isto e trabalho de
motor, nao de parser: precisa de um registro de eventos por turno (mortes, entradas,
saidas do campo, magicas lancadas, terrenos jogados) que sobreviva alem da fase em que
o evento aconteceu e seja zerado no inicio do turno seguinte. So depois disso existir
um Condition novo (algo como Condition::HappenedThisTurn(TurnEvent)) pode ser
adicionado e entao o parser tem o que reconhecer.

Onde mora o parser, DEPOIS que o motor tiver o registro: trigger.rs e
static_ability.rs (a maioria destas condicoes governa gatilho "at the beginning of
your end step, if ...").

Exemplos:
- Zombie Ogre -- At the beginning of your end step, if a creature died this turn, venture into the dungeon.
- Airdrop Aeronauts -- Revolt: When this creature enters, if a permanent left the battlefield under your control this turn, you gain 5 life.
- Lambholt Elder / Silverpelt Werewolf -- if no spells were cast last turn, transform this creature / if a player cast two or more spells last turn, transform this creature.
- Loafing Giant -- mill a card. If a land card was milled this way, prevent all combat damage this creature would deal this turn (nota: "this way" aqui e resultado da MESMA resolucao, nao historico de turno -- a busca ampla por "this turn," pegou esta carta por engano; conferir cada uma antes de implementar, ver Pontas soltas).
- Oath of Liliana -- At the beginning of each end step, if a planeswalker entered the battlefield under your control this turn, create a 2/2 black Zombie creature token.

Armadilha: nao tente resolver isto reaproveitando CombatState (mencionado no proprio
comentario do codigo) nem inventando um Condition::Compare sobre uma contagem que na
verdade nao existe em lugar nenhum -- nao ha Selector/Value de "objetos que morreram
este turno" para contar. Qualquer tentativa de fazer isso funcionar por cima do
Value/Filter de hoje sem estado novo vai ou nunca disparar (porque a informacao ja
sumiu) ou disparar sempre/nunca por acidente de outro campo ser reaproveitado como
proxy. Este e o balde do relatorio em que "implementar rapido" == "carta compila e
mente".

## 5. was_kicked -- memoria da decisao de lancamento (BLOQUEIO DE MOTOR)

164 cartas.

Consulta:
select count(*) from cards where playable=0 and unsupported_reason like '%kicked%'

Resolve com: nada hoje. Keyword::Kicker(Box<Cost>) (ir.rs:343) ja existe e descreve o
CUSTO adicional opcional, mas nao ha em ir.rs nenhum Condition::WasKicked nem estado de
"esta magica/objeto foi kickada" que sobreviva do lancamento ate a resolucao (busquei
Kicked / kicker_paid / WasCast / CastWith no crate mtg-core inteiro -- zero
ocorrencias). E trabalho de motor: quando o jogador escolhe pagar o custo de kicker no
momento de lancar, essa escolha precisa ficar gravada no item de pilha (ou no objeto,
para o caso "if this creature was kicked, it enters with counters" que sobrevive a
resolucao) ate o texto que pergunta por ela rodar. Depois disso existir, o parser em
effect.rs / trigger.rs / static_ability.rs reconhece "if it/this spell/that spell was
kicked" como Condition::WasKicked (ou similar) -- barato, uma vez que o estado existe.

Onde mora o parser, DEPOIS do motor: majoritariamente ability.rs / trigger.rs para
"when this creature enters, if it was kicked, ..." (ETB condicional) e effect.rs para
"if this spell was kicked, ... instead" (magica direta).

Exemplos:
- Oran-Rief Recluse -- Kicker {2}{G}. When this creature enters, if it was kicked, destroy target creature with flying.
- Skizzik -- Kicker {R}. if ~ wasnt kicked, sacrifice it (a NEGATIVA tambem aparece -- cobrir os dois sentidos).
- Kavu Primarch -- If this creature was kicked, it enters with four +1/+1 counters on it (o estado precisa sobreviver do lancamento ate a ENTRADA no campo, que ja e depois da resolucao da magica -- prova de que precisa virar propriedade do objeto, nao so do resolver efemero).
- Hallar, the Firefletcher -- Whenever you cast a spell, if that spell was kicked, put a +1/+1 counter on Hallar (aqui o observador e OUTRO permanente, entao o estado "foi kickada" tem que ser lido de fora, via ObjRef do gatilho -- nao pode ser uma variavel interna so do resolver da propria magica).
- Colossal Growth -- Target creature gets +3/+3. If this spell was kicked, instead that creature gets +4/+4 and gains trample and haste until end of turn.

Armadilha: Kavu Primarch e Hallar acima mostram por que "guardar um booleano local na
funcao que resolve a magica" NAO basta -- o estado precisa ser visivel (1) depois da
resolucao (para condicionar a entrada no campo) e (2) por OUTRO permanente observando
de fora (gatilho de terceiros). Um implementador apressado que resolver so o caso mais
comum (magica direta lendo a propria escolha, tipo Colossal Growth) vai produzir codigo
que funciona para 1 das 5 cartas de exemplo e falha silenciosamente nas outras 4 --
cada uma testando um ponto diferente de onde a informacao precisa sobreviver.

## Pontas soltas

- Nao li effect.rs/trigger.rs linha a linha para confirmar ONDE exatamente as frases de
  um paragrafo chegam separadas (por ponto final?) antes de parse_effect_block -- isso
  decide se o merge de "if you do" (item 2) entra em mod.rs perto de merge_mode_bullets
  ou dentro de cada familia. Proxima rodada deveria abrir effect.rs/trigger.rs para
  achar o ponto exato de split de sentenca antes de escrever o reconhecedor.
- A contagem do item 4 (turn-history) usa "this turn," como proxy amplo e capturou pelo
  menos um falso positivo confirmado na amostra (Loafing Giant, cujo "this way" e
  resultado da mesma resolucao, nao historico de turno) -- o numero real de cartas que
  precisam de motor novo e 135 menos essa cauda de falsos positivos; nao medi quantos
  sao. Proxima rodada deveria reamostrar com o helper amostra.py e separar manualmente
  "this turn" (historico) de "this way" (resultado da mesma frase) antes de comprometer
  orcamento de motor.
- Nao verifiquei se ObjRef::TriggerObject ja e preenchido para gatilhos de landfall
  hoje (necessario para o item 3 funcionar sem trabalho extra de motor) -- so confirmei
  que o ObjRef existe no enum, nao que o compilador de trigger.rs ja o popula para esse
  caso especifico.
- Nao contei "if_you_dont" (item 2b) com rigor -- a consulta e fragil (multiplos like
  encadeados) e pode estar sub ou super-contando; tratar o numero como "pequeno, na
  casa de poucas dezenas", nao como preciso.
- Os cerca de 470 restantes da estimativa de "~1350 condicional" do prompt (fora das
  cinco capacidades acima) nao foram amostrados -- ficam para quem quiser abrir mais
  uma fatia da cauda longa, mas o padrao observado (cada nova amostra revela mais uma
  condicao de metadado especifico, tipo "spells power" ou "creatures mana value")
  sugere que ali mora cauda de verdade, nao mais uma capacidade grande escondida.

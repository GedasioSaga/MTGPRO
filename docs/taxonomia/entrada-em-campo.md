# Taxonomia: entrada-em-campo

teste linha 1
teste linha 2 com apostrofo don't
teste com aspas duplas "abc"
teste com underscore enters_with_counters

## 1. Escolher marcador na entrada -- sintaxe fixa (JA RESOLVIDO)

Praticamente todo o nucleo "entra virada" / "entra com N marcadores de tipo
fixo" / "entra virada a menos que controle X" / "entra virada a menos que pague
vida" / "entra com marcador se controla algo" / "escolhe um tipo de criatura"
JA esta implementado e testado em compile/replacement.rs (ver
enters_tapped, enters_tapped_unless, enters_tapped_unless_pay,
enters_with_counters, enters_with_dynamic_counters,
enters_with_counters_if, enters_with_amount_counters,
as_enters_choose_creature_type, enters_tapped_and_with_counters). Nao e
capacidade faltante -- e a base sobre a qual as lacunas abaixo se apoiam.

## 2. Marcadores de +1/+1 = X pago no lancamento (enters with X counters)

Cartas: 80

    select count(*) from cards where playable=0 and unsupported_reason like '%enters with x %'

O que resolve: ReplacementEvent::EntersWithCounters(kind, Value::X) --
sintaticamente cabe, o parser so precisaria aceitar Value::X em vez de
recusar. Mas isso e ARMADILHA, nao trabalho barato: o proprio codigo
documenta a razao da recusa atual, em compile/replacement.rs linhas 236-239:

  "X sai fora: quem aplica esta substituicao avalia o valor com um contexto
  sem X, entao entra com X marcadores entraria com zero."

Confirmado em engine/query.rs linha 501 (Value::X mapeia para ctx.x) -- o
EvalCtx que chega em engine/replacement.rs::apply_one no momento da entrada
NAO carrega o X pago no lancamento do feitico que originou o permanente.
Isto e trabalho de MOTOR, nao de parser: e preciso propagar o X do momento
de cast ate o momento em que a substituicao de entrada roda (guardar no
ObjectState do objeto sendo colocado em jogo, ou no ZoneChange do evento).

Onde mora (parser, depois que o motor resolver): compile/replacement.rs,
em enters_with_counters, trocando o corte de X para aceitar Value::X.

Exemplos: Lattice Library (enters with X study counters), Benevolent
Hydra (enters with X +1/+1 counters on it), Marketback Walker (idem), The
Ruinous Wrecking Crew (idem), Fated Firepower (enters with X fire counters).

Armadilha: se alguem simplesmente remover a recusa de X no parser sem
corrigir o motor, a carta compila, conta como jogavel, e entra SEMPRE com
zero marcadores -- Benevolent Hydra vira uma criatura no P/T base e pode
morrer por regra de estado no mesmo instante em que entra. E exatamente o
padrao dos quatro incidentes que o enunciado cita: compila e mente.

## 3. Bonus condicionado a kicker pago (if ~ was kicked, it enters with...)

Cartas: 30

    select count(*) from cards where playable=0 and unsupported_reason like '%if ~ was kicked, it enters%'

O que resolve: nada. Nao existe ReplacementEvent nem Condition que leia
"foi kicado". Busquei Kicked e kicked em crates/mtg-core/src inteiro --
zero ocorrencias. ir.rs linha 343 tem Cost::Kicker(Box<Cost>) (o CUSTO
opcional existe, cobre pagar o kicker), mas nada registra DEPOIS se ele foi
pago. Isto e capacidade de MOTOR nova: um bit "kicked" precisa sobreviver
do momento de pagamento de custo ate a substituicao de entrada olhar para
ele (analogo ao que o X do item 2 precisa, mas para um booleano).

Onde mora (so depois do motor): compile/replacement.rs, novo reconhecedor
if_kicked_enters_with + nova ReplacementEvent::EntersIfKicked ou
Condition::WasKicked em card.rs.

Exemplos: Faerie Squadron, Aether Figment, Skyclave Shade, Skyclave
Sentinel, Kavu Primarch.

Armadilha: kicker MULTIPLO (algumas cartas tem dois kickers separados com
efeitos diferentes por kicker), e o boolean simples "foi kicado" nao
distingue QUAL kicker. Confundir os dois da carta que aplica o bonus errado
quando so um dos kickers foi pago.

## 4. Escolher cor na entrada (as ~ enters, choose a color)

Cartas: 52 so no padrao mais comum; a familia "escolha" inteira (cor,
oponente, palavra, numero, jogador, tipo basico, artista, Khans-or) soma
bem mais.

    select count(*) from cards where playable=0 and unsupported_reason like '%as ~ enters, choose a color%'

O que resolve: parcialmente. ReplacementEvent::AsEntersChooseCreatureType
(card.rs linhas 294-307) e o precedente EXATO -- mesma familia de "escolha
na entrada, guardada para leitura por outra habilidade" -- mas e especifico
de TIPO DE CRIATURA. Nao ha AsEntersChooseColor, e o sentinela que
AsEntersChooseCreatureType grava (state::CHOSEN_CREATURE_TYPE, lido em
engine/layers.rs) so cobre subtipo de criatura em Filter::HasSubtype. Cor
escolhida precisa de um mecanismo equivalente mas em Filter/cor (nao existe
Filter::HasColor(ChosenColor) sentinela hoje). E capacidade de IR nova, na
mesma familia da que ja foi construida -- nao e mecanica desconhecida, e o
MESMO padrao replicado para outro tipo de escolha.

Onde mora: compile/replacement.rs (novo as_enters_choose_color, espelhando
as_enters_choose_creature_type), mais o sentinela de cor em
crates/mtg-core/src/state.rs e o consumidor em engine/layers.rs ou
engine/mana.rs (a maioria dessas cartas usa a cor escolhida para: bonus de
P/T por cor, mana extra por cor, gatilho por gastar mana da cor).

Exemplos: Utopia Sprawl, Sol Grail, Caged Sun, Gauntlet of Power, Prism
Ring.

Armadilha: a MESMA armadilha que Banner of Kinship ja documenta no teste
escolha_grudada_em_outra_frase_nao_compila -- o paragrafo as vezes tem a
escolha e o CONSUMO da escolha na mesma frase composta (choose a color.
Whenever a land's ability causes you to add mana of the chosen color, add
an additional mana of that color -- e uma frase so). Aceitar so a metade da
escolha sem o consumidor real (gatilho de mana extra, nao coberto por
engine/layers.rs) da carta que registra a cor e nunca faz nada com ela.

## 5. Reconhecer/revelar carta da mao para decidir se entra virado

Cartas: 21 (ciclo de "check-reveal lands": Game Trail, Secluded Glen,
Auntie's Hovel, Vineglimmer Snarl, e o ciclo completo)

    select count(*) from cards where playable=0
      and oracle_text like '%you may reveal a%from your hand%enters tapped%'

(A amostra por unsupported_reason like '%as ~ enters, you may reveal%' sozinha
da 23 porque inclui variantes como Temple of the Dragon Queen, que tambem
escolhe uma cor no mesmo paragrafo -- contagem por texto evita dupla-conta.)

O que resolve: nada. ReplacementEvent::EntersTappedUnlessPay (card.rs
linhas 270-287) e a familia certa POR ANALOGIA (decisao do controlador que
muda o resultado da entrada), mas o custo aqui nao e Cost::PayLife -- e
"revelar uma carta com tal caracteristica da mao". O proprio comentario de
enters_tapped_unless_pay (compile/replacement.rs linhas 180-182) ja avisa:
you may reveal a card from your hand pede um Cost::Reveal que
engine/cast.rs nao sabe pagar. Busquei Reveal como variante de Cost em
ir.rs -- so existe como Effect::Reveal e Effect::RevealTopOfLibrary (efeito,
nao custo pagavel na entrada). Capacidade de IR (novo Cost::Reveal com
filtro) mais motor (pagar esse custo durante a resolucao de
ReplacementEvent::EntersTappedUnlessPay, nao durante cast.rs, porque a
decisao acontece na entrada, nao no lancamento).

Onde mora: compile/replacement.rs (enters_tapped_unless_pay ganharia um
segundo ramo de custo, ou nova funcao enters_tapped_unless_reveal), e
ir.rs/engine/replacement.rs para o novo Cost::Reveal.

Exemplos: Game Trail, Secluded Glen, Auntie's Hovel, Vineglimmer Snarl,
Temple of the Dragon Queen (esta ultima tambem tem "as ~ enters, choose a
color" empilhado -- DUAS capacidades faltantes na mesma carta).

Armadilha: revelar muda o conhecimento publico do jogo (o oponente ve a
carta) mesmo quando a escolha e nao-pagar. Uma implementacao ingenua que so
verifica "tem carta do tipo na mao" sem de fato revelar (sem side-effect de
zona publica) faz o bot jogar com informacao que o oponente nao deveria ter.

## 6. Marcador com nome/keyword fora do lexico fechado (shield, indestructible, divinity)

Cartas: shield ~10, indestructible-counter ~6, divinity-counter ~5. Total ~21.

    select count(*) from cards where playable=0 and unsupported_reason like '%enters with a shield counter%'
    select count(*) from cards where playable=0 and unsupported_reason like '%enters with an indestructible counter%'
    select count(*) from cards where playable=0 and unsupported_reason like '%enters with a divinity counter%'

O que resolve -- separando tres casos que parecem um:

Shield: CounterKind::Shield JA EXISTE em types.rs linha 95, e ja e usado
por compile/selector.rs linha 874 em outro contexto (leitura de "remove a
shield counter"). Mas compile/counters.rs::counter_kind (a funcao que
enters_with_counters chama) nao mapeia a palavra "shield" -- cai no caso
default None porque so +1/+1, -1/-1, charge, loyalty, stun e o BOOKKEEPING
(nomeados) estao na tabela (counters.rs linhas 299-310). Isto e barato de
parser: uma linha. MAS -- armadilha grande abaixo -- a mecanica de escudo
(CR 702.157, prevenir dano ou destruicao removendo o marcador) nao esta
implementada em lugar nenhum do motor: busquei CounterKind::Shield em todo
crates/mtg-core/src e so aparece na definicao do enum e no selector.rs do
import, nunca em sba.rs ou damage.rs. Adicionar so a linha do parser faz a
carta compilar e contar como jogavel SEM o efeito de protecao nunca disparar.

Indestructible counter / Divinity counter (ciclo Myojin, Kamigawa): NAO sao
marcadores numericos comuns -- sao marcadores-chave de uma carta so (remove
o marcador para ativar a habilidade lendaria), e a condicao de entrada e
"se voce a lancou da mao" (CastFromHand), que nao existe em
Condition/PlayerRef hoje (busquei CastFromHand, from_hand, cast_from em
ir.rs -- zero). Isto e capacidade de IR (novo CounterKind ou Named
reaproveitando o BOOKKEEPING ja existente) mais capacidade de motor
(rastrear que a carta foi lancada da mao, nao de outra zona, no ObjectState).

Onde mora: compile/counters.rs (mapa de palavras), compile/replacement.rs
(condicao de cast from hand), crates/mtg-core/src/state.rs (rastrear zona
de origem do lancamento).

Exemplos: Swooping Protector, Rigo Streetwise Mentor, Dapper Shieldmate
(shield); Myojin of Towering Might, Myojin of Roaring Blades, Arwen Mortal
Queen (indestructible); Myojin of Night's Reach, Myojin of Seeing Winds
(divinity).

Armadilha (a mais cara desta familia inteira): shield counter e um
falso-barato classico -- uma linha de parser resolveria a sintaxe, mas sem
o consumidor no motor a carta compila e mente da forma mais perigosa
possivel: ela parece uma criatura normal, ninguem le no log que ela tem
shield counter sem efeito, e o bot vai troca-la em combate como se ela nao
tivesse protecao nenhuma -- o oposto do que a carta promete. Nao
implementar so a linha do parser sem o motor.

## 7. Converge -- marcador por cor de mana gasta no lancamento

Cartas: 8 so no padrao "enters with a" + converge; a palavra-chave Converge
aparece em mais cartas com outros efeitos, fora do escopo desta familia.

    select count(*) from cards where playable=0 and unsupported_reason like '%converge%enters with a%'

O que resolve: nada. Igual ao item 2 (X pago), mas pior: precisa saber
QUANTAS CORES DIFERENTES de mana foram gastas no lancamento, nao so o
total. Busquei ManaSpent, Sunburst e colors_spent em crates/mtg-core/src --
zero ocorrencias. Capacidade de motor nova, e pre-condicao para Sunburst
tambem (a mesma pergunta "quantas cores voce gastou" aparece em dezenas de
cartas fora desta familia -- vale nomear para a proxima rodada como
capacidade partilhada, nao reimplementar por familia).

Onde mora: engine/mana.rs (capturar cores gastas no pagamento), ir.rs (novo
Value::ColorsSpentCount ou similar), compile/replacement.rs
(enters_with_dynamic_counters ganharia um ramo para "for each color of mana
spent to cast it" -- ver o teste conjunto_que_nao_e_selecionavel_continua_fora,
que ja documenta essa frase como fora de escopo hoje).

Exemplos: Wildgrowth Archaic, Crystalline Crawler, Rancorous Archaic, Prism
Array, Tajuru Stalwart.

Armadilha: nenhuma armadilha de "compila errado" aqui -- hoje a carta so
FALHA em compilar (reprovada corretamente), entao o risco e o contrario:
implementar so a metade (por exemplo contar cores distintas na mana pool no
momento errado, depois de gasta e devolvida ao vazio) daria zero sempre. A
captura tem que acontecer no momento exato do pagamento, antes do mana pool
esvaziar.

## 8. Condicao de entrada sobre estado global do jogo

Cartas: 10 + 10 = 20

    select count(*) from cards where playable=0 and unsupported_reason like '%enters tapped unless a player%'
    select count(*) from cards where playable=0 and unsupported_reason like '%enters tapped unless you have%'

O que resolve: parcialmente. Condition::Compare(Value, Cmp, Value) (ir.rs
linhas 237-240) e generico o bastante para qualquer comparacao -- o
problema nao e o Condition, e faltar os dois Values especificos:

- "a player has 13 or less life" precisa de um quantificador existencial
  sobre jogadores (existe um jogador com vida menor ou igual a 13) que
  PlayerRef nao tem -- so ha You, Opponents, Each, Target, ControllerOf,
  OwnerOf, ActivePlayer, TriggerPlayer (ir.rs linhas 17-40), nenhum deles
  significa "algum jogador, nao importa qual". control_condition em
  compile/replacement.rs linhas 117-133 so cobre contagem de permanente
  controlado, nunca vida.
- "you have two or more opponents" precisa de Value::OpponentCount ou
  equivalente -- busquei em ir.rs e nao existe Value que conte jogadores.

Ambos sao pequenos (um Value novo cada) mas sao IR + motor, nao so parser:
control_condition teria que aprender um caminho novo alem de "you control
X", e o motor teria que responder a pergunta "existe jogador com vida N"
varrendo Game.players.

Onde mora: ir.rs (Value::OpponentCount, Condition::AnyPlayer), compile/replacement.rs
(control_condition ganha dois ramos novos).

Exemplos: Abandoned Campground, Raucous Carnival, Strangled Cemetery (vida
de qualquer jogador); Spire Garden, Sea of Clouds, Bountiful Promenade
(numero de oponentes).

Armadilha: "a player" e qualquer jogador (inclusive voce mesmo), nao "um
oponente" -- confundir os dois faz o terreno checar a vida errada em mesa
multiplayer (3+ jogadores), quando so ai a diferenca aparece; em 1x1 os dois
sao quase equivalentes e o bug passaria despercebido nos testes ate alguem
rodar Commander.

## Veredito

A familia entrada-em-campo NAO se dissolve em cauda longa -- ao contrario
das familias "condicional" e "aura e equipamento" citadas no enunciado,
aqui existem 5 a 8 capacidades nomeaveis que cobrem a maioria das ~495
cartas do escopo (X-counters 80, escolher-cor e variantes mais de 100
somando as sub-formas do padrao "as ~ enters, choose a <coisa>", kicker 30,
reveal-land 21, shield/indestructible/divinity 21, converge 8,
condicao-global 20 -- soma mais de 280 so nos itens detalhados aqui; o
resto se reparte em formas menores nao tabeladas, mas a maioria delas E a
MESMA capacidade do item 4 (escolha-na-entrada) com objeto de escolha
diferente -- palavra, numero, artista, jogador --, nao capacidades novas).

O achado mais importante nao e quantitativo, e qualitativo: quase nada
desta familia e trabalho barato de parser. Das 8 capacidades listadas, so
UMA (shield em counter_kind) e literalmente uma linha -- e essa e
justamente a que tem a armadilha mais perigosa, porque a sintaxe compila
sem o motor que da sentido a ela. As outras sete pedem estado novo no
motor (X sobrevivendo ate a entrada, kicker sobrevivendo ate a entrada,
cor escolhida com sentinela e consumidor, custo de revelar pagavel fora do
lancamento, zona-de-origem do lancamento, cores de mana gastas,
quantificador existencial sobre jogadores). Isso confirma o padrao que o
enunciado ja media noutras familias: a proxima trava depois da primeira
quase sempre existe, e aqui ela e sistematica -- cada capacidade de
entrada-em-campo tem uma segunda pergunta (quem sabe que X foi pago, quem
sabe que foi kicado, quem consome a cor escolhida) que nenhuma capacidade
de IR existente responde sozinha.

# Taxonomia da cauda-longa

Universo analisado: 23.194 cartas nao jogaveis, 11.329 valores distintos de
`unsupported_reason` (media de ~2 cartas por reason unico). Isso ja e o
primeiro resultado: a cauda e majoritariamente irredutivel — depois de
tirar as familias grandes conhecidas (condicional, aura/equipamento, entrada,
olhar-topo, saga, e as ~20 familias que o proprio relatorio ja nomeia), o que
sobra e centenas de motivos com 1-2 cartas cada.

Dentro disso, agrupando por SEMANTICA (nao por prefixo de texto) achei dez
familias de tamanho medio que ninguem havia nomeado. A maior tem 466 cartas —
ainda assim so ~2% do total nao-jogavel. Nenhuma delas sozinha resolve o
problema de chegar em 20.000; juntas as dez somam ~1.560 cartas (~6,7% do
nao-jogavel), o que confirma o diagnostico do enunciado: a hora mais valiosa
continua sendo classificar cauda fina, nao cacar familia grande escondida.

Consulta base usada para tudo abaixo:

```
select unsupported_reason, count(*) c from cards where playable=0
group by unsupported_reason order by c desc
```

Banco: C:/Users/gedasio.filho/.claude/jobs/8d9a5030/tmp/r8.db (somente leitura).

---

## 1. Restricao de combate (nao pode atacar/bloquear) — 466 cartas

Consultas (motivos disjuntos, cada carta tem um unico unsupported_reason):

```
select count(*) from cards where playable=0 and unsupported_reason like '%can''t attack%'            -- 196
select count(*) from cards where playable=0 and unsupported_reason like '%can''t block%'             -- 129
select count(*) from cards where playable=0 and unsupported_reason like '%must be blocked%'          --  18
select count(*) from cards where playable=0 and unsupported_reason like '%able to block%'            --  20
select count(*) from cards where playable=0 and unsupported_reason like '%can block an additional%'  --  18
select count(*) from cards where playable=0 and unsupported_reason like '%can''t be blocked%'        --  85
```

Total 466.

Resolve com: ja existe no IR, pronto para uso. crates/mtg-core/src/ir.rs:1061-1065
- StaticModRuntime::CantAttack, CantBlock, CantBeBlocked,
CantBeBlockedExceptBy(Filter), CantAttackOrBlock. Tambem ha
Effect::CantBeBlocked { target, duration } e Effect::CantAttackOrBlock { target, duration }
em ir.rs:711-712 para versoes de efeito pontual (nao estatica-permanente).
Isto e trabalho de PARSER, nao de motor. O gargalo e reconhecer o texto e
extrair a condicao (quando ha uma), nao criar capacidade nova.

Onde mora: crates/mtg-import/src/compile/static_ability.rs (STATIC_RULES),
com a condicao dinamica delegada a selector.rs/amount.rs quando o texto tem
clausula "unless/as long as".

Cinco exemplos:
- Desperate Castaways: "This creature can't attack unless you control an artifact."
- Red Cliffs Armada: "This creature can't attack unless defending player controls an Island."
- Sab-Sunen, Luxa Embodied: "can't attack or block unless it has an even number of counters on it"
- Kargan Intimidator: "Cowards can't block Warriors." (restricao por tipo de criatura, nao generica)
- Bursting Beebles: "can't be blocked as long as defending player controls two or more nonland permanents that share an artist" (metadado de impressao, nao estado de jogo)

Armadilha: a maioria destas frases tem uma clausula condicional acoplada.
Um implementador apressado vai reconhecer so o "can't attack" e aplicar a
restricao incondicional, fazendo a criatura nunca atacar/bloquear quando na
verdade deveria poder em metade dos jogos. Cada variante de condicao e uma
sub-regra separada.

---

## 2. Nao desvira no untap step (do jogador ou de outra fonte) — 175 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like '%doesn''t untap%'  -- 118
select count(*) from cards where playable=0 and unsupported_reason like '%not to untap%'    --  44
select count(*) from cards where playable=0 and unsupported_reason like '%skip your draw%'  --  12
```
Total 175 (subconjunto principal "doesn't untap"/"not to untap").

Resolve com: ja existe. ir.rs:1070 — StaticModRuntime::DoesNotUntap.
Trabalho de PARSER: reconhecer "Enchanted creature doesn't untap during its
controller's untap step", "~ doesn't untap during your untap step", e a
variante com escolha "You may choose not to untap this [creature/artifact]
during your untap step" (uma decisao do jogador a cada turno, nao uma
restricao fixa).

Onde mora: crates/mtg-import/src/compile/static_ability.rs.

Cinco exemplos:
- Waterknot: "Enchanted creature doesn't untap during its controller's untap step."
- Jasconian Isle: "~ doesn't untap during your untap step" (permanente propria, sem aura)
- Battered Golem: "doesn't untap during your untap step. Whenever an artifact enters, you may untap this creature." (restricao fixa com valvula de escape)
- Tawnos's Coffin: "You may choose not to untap this artifact during your untap step." (opcional)
- Grand Marshal Macie: "You may choose not to untap ... If you do, put a pause counter on it" (escolha com consequencia amarrada)

Armadilha: "doesn't untap" fixo e "may choose not to untap" sao capacidades
DIFERENTES apesar do texto parecido — a primeira e DoesNotUntap sem escolha,
a segunda exige uma decisao do jogador a cada untap step. Compilar as duas
com a mesma regra faz a versao opcional nunca dar a escolha ao jogador.

---

## 3. Protecao de qualidade escolhida ou multipla (nao a linha simples) — 164 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like '%protection from%'   -- 112
select count(*) from cards where playable=0 and unsupported_reason like '%gains protection%'  --  38
select count(*) from cards where playable=0 and unsupported_reason like '%has protection%'    --  14
```

Resolve com: parcialmente. Keyword::Protection(Color) existe em ir.rs:340 e
ja cobre "Protection from [uma cor]" simples. O que trava aqui sao as
variantes que o keyword de cor unica NAO representa: "protection from the
color of your choice" (escolha em runtime), "protection from Demons and from
Dragons" (multiplos tipos de criatura), "protection from non-Spirit
creatures" (protecao NEGADA por tipo), "protection from enchantments"
(protecao de tipo de carta, nao cor). Isto e gap de IR.

Onde mora: o keyword em si fica em keyword.rs, mas a extensao do TIPO
Protection e mudanca em ir.rs primeiro, so depois parser.

Cinco exemplos:
- Jareth, Leonine Titan: "Jareth gains protection from the color of your choice until end of turn"
- Baneslayer Angel: "protection from Demons and from Dragons"
- Harbinger of Spring: "Protection from non-Spirit creatures"
- Dragon Hunter: "Protection from Dragons"
- Azorius First-Wing: "protection from enchantments"

Armadilha: um implementador que so olhar Keyword::Protection(Color) vai
tentar mapear "protection from Dragons" para uma cor e vai travar ou, pior,
mapear errado para uma cor qualquer so pra "compilar algo". Protection
precisa carregar um Filter/qualificador generico, nao um enum de cor fechado.

---

## 4. Escolha livre de valor (cor, tipo de criatura, nome de carta) fora do gatilho de entrada — 124 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like '%choose a color%'          -- 72
select count(*) from cards where playable=0 and unsupported_reason like '%choose a creature type%'  -- 30
select count(*) from cards where playable=0 and unsupported_reason like '%choose a card name%'      -- 22
```
Nota: exclui deliberadamente "as ~ enters, choose a color" (ja cai na
familia "entrada" que outro analista cobre — 52+11 cartas).

Resolve com: nao achei nenhuma variante em ir.rs para "escolher uma cor
livre" ou "escolher um tipo de criatura" como valor reusavel (ha
ChooseFromZone para escolher OBJETOS de uma zona, ir.rs:680, que e outra
coisa). Gap de IR: falta um Effect::ChooseColor / ChooseCreatureType /
ChooseCardName cujo resultado fique disponivel para efeitos subsequentes.

Onde mora: o gap de tipo e em ir.rs (Effect); depois de existir, o
reconhecedor cai em effect.rs/effect_player.rs.

Cinco exemplos:
- Roar of the Crowd: "Choose a creature type. ~ deals damage to any target equal to the number of permanents you control of that type"
- Unnatural Selection: "Choose a creature type other than Wall. Target creature becomes that type"
- Tunnel Vision: "Choose a card name. Target player reveals cards ... until a card with that name is revealed"
- Cheering Fanatic: "Whenever this creature attacks, choose a card name. Spells with the chosen name cost {1} less"
- Sol Grail: "As this artifact enters, choose a color. {T}: Add one mana of the chosen color." (contraste — este e entrada, ja excluido da contagem)

Armadilha: a escolha precisa persistir ligada ao OBJETO, nao ao efeito que a
criou — Cheering Fanatic re-escolhe a cada ativacao, Sol Grail escolhe uma
vez na entrada e o valor dura a vida da permanente.

---

## 5. Efeito de substituicao com "would" (nao e condicional comum) — 119 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like '%if damage would be%'      -- 21
select count(*) from cards where playable=0 and unsupported_reason like '%if a source would deal%'  -- 15
select count(*) from cards where playable=0 and unsupported_reason like '%if ~ would be put%'       -- 17
select count(*) from cards where playable=0 and unsupported_reason like '%if you would gain life%'  -- 12
select count(*) from cards where playable=0 and unsupported_reason like '%if you would draw%'       -- 19
select count(*) from cards where playable=0 and unsupported_reason like '%if you would lose%'       --  4
select count(*) from cards where playable=0 and unsupported_reason like '%would die%'                -- 31
```
Aviso deliberado sobre prefixo: varias dessas linhas comecam com "if a" ou
"if you", os dois primeiros termos da familia "condicional" ja dada como
coberta por outro analista. Prefixo junta errado aqui: "if you control a
creature..." (condicional comum) e "if you would gain life..." (substituicao,
CR 614, reescreve o proprio evento) sao capacidades de IR completamente
diferentes. Reporto aqui porque agrupar por semantica e o que este relatorio
pediu, diferente do prefixo.

Resolve com: o arquivo crates/mtg-import/src/compile/replacement.rs
(REPLACEMENT_RULES) ja existe como familia dedicada — falta o efeito-alvo
especifico dentro de ir.rs para os casos aqui: dano prevenido "instead" com
clausula anexa, morte trocada por exilio (CR 700.4), e ganho-de-vida
dobrado/ajustado. Nao confirmei linha-a-linha quais variantes replacement.rs
ja produz hoje — ver Pontas soltas.

Onde mora: crates/mtg-import/src/compile/replacement.rs.

Cinco exemplos:
- Phantom Nantuko: "If damage would be dealt to this creature, prevent that damage. Remove [counters equal]..."
- Dralnu, Lich Lord: "If damage would be dealt to Dralnu, sacrifice that many permanents instead."
- Puncturing Blow: "If that creature would die this turn, exile it instead."
- Rhox Faithmender: "If you would gain life, you gain twice that much life instead." (multiplicativo)
- Bilbo, Birthday Celebrant: "If you would gain life, you gain that much life plus 1 instead." (aditivo, diferente do de cima)

Armadilha: estes replacement effects competem com OUTROS replacement effects
quando duas fontes se aplicam ao mesmo objeto (CR 616 — o afetado escolhe a
ordem). Tratar isso como um "if" comum vai aplicar sem checar se ja existe
outro replacement pendente no mesmo evento, e cartas como Rhox Faithmender +
Angel of Vitality juntas vao dar resultado errado dependendo da ordem de
avaliacao do codigo, nao da escolha do jogador como a regra exige.

---

## 6. Face alternativa com regra propria (layout multi-face alem de split/dfc simples) — 112 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason = "layout 'prepare': a face de tras e lancavel como copia, com custo proprio"  -- 52
select count(*) from cards where playable=0 and unsupported_reason = "layout 'flip': virar a carta em jogo troca nome, tipo e P/T"                -- 26
select count(*) from cards where playable=0 and unsupported_reason = "layout 'meld': fundir duas cartas numa terceira"                            -- 21
select count(*) from cards where playable=0 and unsupported_reason like "layout 'adventure'%"                                                     -- 13
```
(adventure "normal" ja compila; estas 13 travam por outro motivo alem do
proprio layout)

Resolve com: gap ESTRUTURAL, nao so de texto. faces.rs ja reconhece
FaceLayout::Adventure (compile/faces.rs:34,106) e o comentario do arquivo diz
que e "um dos quatro que mtg_oracle::layouts::compiles_every_face aceita" —
ou seja, flip, meld e prepare nao estao na lista de layouts aceitos hoje.
Trabalho de MOTOR: cada layout muda a mecanica de jogo.

Onde mora: crates/mtg-import/src/compile/faces.rs (uma linha por layout,
conforme mod.rs:35), mas o tipo FaceLayout em ir.rs/mtg-oracle precisa ganhar
as tres variantes antes.

Cinco exemplos:
- Adventurous Eater // Have a Bite: "enters prepared. (While it's prepared, you may cast a copy...)"
- Wicked // Cursed: token que vira ("flip") entre duas Auras-Role diferentes
- Jushi Apprentice // Tomoya the Revealer: flip classico (Kamigawa), muda nome/tipo/P-T na mesma carta fisica
- Phyrexian Dragon Engine: meld (funde com outra carta fisica numa terceira)
- Hanweir Battlements: meld (metade "Hanweir Garrison" funde nesta)

Armadilha: "flip" NAO e "transform" (DFC) — na carta flip so existe UMA face
fisica que muda de estado. Tratar flip como se fosse DFC normal faz o motor
pensar que existem duas cartas fisicas distintas, quebrando zonas. Meld e
pior: a carta fundida nao tem impressao propria no banco.

---

## 7. Ficha ou objeto que se torna copia dinamica de outro objeto — 108 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like "%create a token that's a copy%" -- 65
select count(*) from cards where playable=0 and unsupported_reason like "%copy of%"                       -- 41
```

Resolve com: gap de IR. TokenSpec (ir.rs:470-496) so descreve uma ficha
ESTATICA — nao tem como dizer "esta ficha copia as caracteristicas de
[objeto X] no momento da copia" (CR 707). CreateToken { spec: TokenSpec, .. }
(ir.rs:698) so aceita esse spec fixo. Falta TokenSpec::CopyOf(ObjRef) ou
Effect::CreateTokenCopy { source: ObjRef, modifications, .. } para capturar
excecoes de caracteristica ("except it's not legendary and it's a 4/4").

Onde mora: mudanca de tipo em ir.rs primeiro; reconhecedor em
effect.rs/effect_object.rs depois.

Cinco exemplos:
- Saheeli's Artistry: "Create a token that's a copy of target artifact." (copia simples)
- Ember Island Production: "...except it's not legendary and it's a 4/4 Hero..." (copia com excecoes)
- Cogwork Assembler: "...That token gains haste. Exile it at the beginning of the next end step." (copia temporaria)
- The Mycosynth Gardens: "This land becomes a copy of target nontoken artifact you control" (objeto existente vira copia)
- Renegade Doppelganger: "you may have this creature become a copy of that creature until end of turn" (copia temporaria com duracao)

Armadilha: "create token copy" e "[objeto] becomes a copy" sao operacoes
DIFERENTES sobre o motor de estado — a segunda precisa desfazer a copia
depois (duration), a primeira nao. Tratar as duas com o mesmo codigo faz uma
Renegade Doppelganger nunca voltar a ser ela mesma no fim do turno.

---

## 8. Mana que so pode ser gasto num proposito especifico (nao e reducao de custo) — 92 cartas

Consulta:
```
select count(*) from cards where playable=0 and unsupported_reason like '%spend this mana only to%' -- 92
```

Confirma a pista do enunciado. Nao e "reducao de custo" — e uma restricao
sobre COMO o mana pode ser gasto depois de adicionado, checada no pagamento.

Resolve com: gap parcial de IR. Effect::AddManaRestricted { count, player,
pool: ColorPool } (ir.rs:727) restringe quais CORES podem entrar no pool —
nao restringe PARA QUE o mana pode ser gasto depois. Falta um campo/variante
de "restricao de uso" que o motor cheque na hora de pagar custo.

Onde mora: tipo novo em ir.rs (perto de AddManaRestricted); reconhecedor em
crates/mtg-import/src/compile/cost.rs ou effect.rs.

Cinco exemplos:
- Titans' Nest: "Add {C}. Spend this mana only to cast a [spell type]"
- Guidelight Optimizer: "Add {U}. Spend this mana only to cast an artifact spell or activate an ability."
- Karfell Harbinger: "Spend this mana only to foretell a card from your hand or cast an instant or sorcery spell."
- Soldevi Machinist: "Spend this mana only to activate abilities of artifacts."
- Life of Toshiro Umezawa (Saga): mesma restricao dentro de capitulo de saga, empilhando dois gaps na mesma carta

Armadilha: o motor precisa rastrear mana "marcado" dentro do pool (nao um
bool global) — se dois mana restritos diferentes estiverem no pool ao mesmo
tempo, pagar um custo generico sem checar a marca faz o motor aceitar um
pagamento ilegal.

---

## 9. Subjogos introduzidos por sets tematicos (Ring, Iniciativa, Masmorra, Atracao) — 93 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like '%the ring tempts you%'      -- 29
select count(*) from cards where playable=0 and unsupported_reason like '%you take the initiative%'  -- 22
select count(*) from cards where playable=0 and unsupported_reason like '%venture into the dungeon%' -- 24
select count(*) from cards where playable=0 and unsupported_reason like '%open an attraction%'       -- 18
```

Resolve com: nada — gap estrutural grande. Cada um e um SUBSISTEMA de estado
de jogo completo. Estes NAO sao 4 reconhecedores de texto — sao 4 mecanismos
de estado novos. Busquei "Dungeon"/"Initiative"/"Attraction" em ir.rs e
nenhum bateu.

Onde mora: nao e so compile/ — precisa de suporte em mtg-core (estado de
partida) antes de qualquer parser fazer sentido.

Cinco exemplos:
- Uruk-hai Berserker: "When this creature enters, the Ring tempts you."
- Nadaar, Selfless Paladin: "Whenever Nadaar enters or attacks, venture into the dungeon."
- Ravenloft Adventurer: "When this creature enters, you take the initiative."
- Complaints Clerk: "When this creature enters, open an Attraction."
- Aragorn, Company Leader: dependencia do estado do Ring ja existir para ler

Armadilha: nao ha risco de compilar ERRADO aqui — o risco e a tentacao de
fingir que compilou fazendo o efeito nao fazer nada, o que faria a carta
parecer jogavel e o bot ignoraria uma vantagem real de algum jogador.

---

## 10. Tipos de carta de formato nao-padrao (Stickers, Conspiracy, Hero) — 99 cartas

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason = "tipo 'Stickers'"    -- 49
select count(*) from cards where playable=0 and unsupported_reason = "tipo 'Conspiracy'"  -- 29
select count(*) from cards where playable=0 and unsupported_reason = "tipo 'Hero'"        -- 21
```

Resolve com: nada — cada um exige infraestrutura de jogo fora do modelo
"carta na mao/campo/cemiterio": Stickers vem de adesivos fisicos escolhidos
antes do jogo; Conspiracy e draft-only; Hero e tipo de Un-sets com regra
propria de setup. Nota: sao formatos nao competitivos — pode nao valer a
pena priorizar vs. as familias dos itens 1-8.

Onde mora: decisao de produto antes de engenharia.

Cinco exemplos:
- Playable Delusionary Hydra: custo em "{TK}" (token de adesivo), nao mana real
- Summoner's Bond: agenda escondida no command zone, formato Conspiracy draft
- The Harvester (Hero): "{T}: Draw a card, then discard a card." (o TIPO Hero em si e o bloqueio)
- Muzzio's Preparations: agenda escondida, escolha secreta de nome de carta
- The Slayer (Hero): "You start the game with an additional 7 life."

Armadilha: o risco e o OPOSTO de compilar errado — gastar hora de engenharia
tentando destravar 99 cartas de formato que o simulador talvez nunca precise
suportar, quando o mesmo tempo destrava 466 cartas do item 1.

---

## Bonus fora do top-10 (menor que o #10): rolagem de dado

Consultas:
```
select count(*) from cards where playable=0 and unsupported_reason like '%roll a six-sided die%' -- 28
select count(*) from cards where playable=0 and unsupported_reason like '%roll a d20%'           -- 27
select count(*) from cards where playable=0 and unsupported_reason like '%roll two six-sided%'   --  4
```
Total 59. Confirma a pista do enunciado. Gap de IR: nao ha Effect::RollDie em
ir.rs. E motor, nao parser.

---

## Duas pistas do enunciado, resultado

- "I —" ~143 cartas = capitulo de saga. CONFIRMADO por amostra (Summon:
  Primal Odin, Nightmares and Daydreams, Summon: Magus Sisters, Battle at the
  Helvault, Tales of Master Seshiro). Saga nao tem representacao alguma em
  ir.rs — busquei "Saga"/"Chapter"/"lore counter" e nada bateu. E o gap de IR
  mais caro dos que toquei nesta rodada.
- "spend this mana only to cast" ~103 (medi 92 na frase "spend this mana only
  to") = restricao de uso de mana. CONFIRMADO, ver item 8 — gap PARCIAL de IR.

---

## Veredito

A cauda-longa se dissolve, nao concentra. 11.329 motivos distintos para
23.194 cartas. As dez familias deste relatorio sao o melhor que a semantica
consegue oferecer acima da linha de ruido, e mesmo a maior (restricao de
combate, 466 cartas) e ~2% do total nao-jogavel. Depois de tirar as familias
grandes ja conhecidas e estas dez, ainda sobram dezenas de milhares de cartas
em motivos de 1-5 ocorrencias — consistente com a aritmetica do enunciado (470
destravadas revelam 526 com segundo bloqueio): nao existe uma familia oculta
grande faltando ser nomeada. O caminho para 20.000 passa por classificar em
lote fino, nao por achar um balde escondido.

Ordem de prioridade sugerida, por razao trabalho/retorno:
1. Restricao de combate (466, so parser, IR pronto)
2. Nao desvira / untap opcional (175, so parser, IR pronto)
3. Protecao generalizada (164, IR pequeno + parser)
4. Escolha livre de valor (124, IR pequeno + parser)
5. Substituicao "would" (119, parser em arquivo ja existente)
6. Layout multi-face novo (112, motor + parser, caro)
7. Copia dinamica de objeto (108, IR + parser)
8. Mana restrita a proposito (92, IR pequeno + parser)
9. Subjogos tematicos (93, motor grande, baixo retorno competitivo)
10. Tipos nao-padrao (99, decisao de produto antes de engenharia)

---

## Pontas soltas

- Nao localizei uma enum Replacement dedicada em ir.rs de forma direta nesta
  passada — o arquivo compile/replacement.rs existe e tem tabela propria
  (REPLACEMENT_RULES), mas nao confirmei linha-a-linha quais variantes de
  Effect ele ja produz hoje versus quais precisam ser criadas para o item 5.
- Nao abri keyword.rs para confirmar se "Protection from non-X" ja tem algum
  tratamento parcial — assumi gap total a partir da ausencia de variante
  generica em ir.rs.
- Os numeros dos itens 9 e 10 sao os que menos verifiquei contra ir.rs em
  profundidade — a ausencia de qualquer variante relacionada tornou a
  conclusao "gap total" razoavelmente segura sem leitura linha a linha, mas
  nao fiz a leitura completa de mtg-core fora de ir.rs.
- Nao rodei nenhum comando de escrita ou build; este relatorio e
  exclusivamente leitura de banco e leitura de codigo-fonte.

# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-18T09:01:59.163+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 8492 (25.3%)
- Não jogáveis: 25026 (74.7%)
- Travadas com trecho de texto: 18897 · sem trecho, só com motivo: 6129
- Tempo de importação: 23.8s
- SQLite gerado: 148.8 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 8492 | 25.3% |
| Pauper | 10791 | 4836 | 44.8% |
| Standard | 4885 | 1054 | 21.6% |
| Modern | 22447 | 6400 | 28.5% |
| Comuns e incomuns | 20908 | 7142 | 34.2% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2264 | 584 | 362 | 1490 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 1775 | 241 | 320 | 1024 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 789 | 157 | 102 | 481 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Pôr e tirar marcadores | 638 | 143 | 169 | 459 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 5 | Quantidade não reconhecida | 615 | 167 | 101 | 423 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Abolish |
| 6 | Redução e aumento de custo de lançamento | 478 | 127 | 115 | 346 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 7 | Entra virado, entra com marcadores, substituição de entrada | 415 | 92 | 70 | 271 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 8 | Causar dano | 396 | 120 | 56 | 280 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 9 | Sacrificar e descartar | 348 | 69 | 46 | 207 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 10 | Não pode bloquear nem atacar até o fim do turno | 233 | 114 | 36 | 188 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 11 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 213 | 45 | 58 | 123 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 12 | Pump em alvo somado a palavra-chave, até o fim do turno | 196 | 95 | 42 | 156 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 13 | Modo: escolha uma ou mais opções | 193 | 23 | 47 | 121 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 14 | Exilar | 168 | 40 | 24 | 138 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 15 | Devolver do cemitério para a mão ou para o campo | 151 | 25 | 27 | 97 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 16 | Buscar na biblioteca e pôr direto no campo | 148 | 13 | 21 | 96 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 17 | Scry, surveil, moer | 130 | 35 | 35 | 105 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Anchor to Reality |
| 18 | Mana de qualquer cor | 115 | 27 | 25 | 76 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 19 | Pump ou debuff de massa | 103 | 21 | 17 | 73 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 20 | Ganhar controle de permanente | 88 | 12 | 11 | 64 | 'Effect::GainControl { duration }' | Admiral Beckett Brass |
| 21 | Virar e desvirar | 75 | 17 | 8 | 55 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Aboshan, Cephalid Emperor |
| 22 | Buscar na biblioteca e pôr na mão | 74 | 6 | 9 | 60 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | Ajani's Aid |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 843 | 363 | 82 | 589 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 534 | 225 | 43 | 373 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 416 | 111 | 90 | 329 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (parcial, de combate, do próximo) | 330 | 159 | 6 | 167 | só existe 'StaticMod::PreventAllDamage', contínua e total — falta escudo com quantidade e prevenção de uma vez só | Abuna Acolyte |
| 5 | Revelar cartas (mão, topo da biblioteca) | 304 | 66 | 37 | 223 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 6 | Ficha com corpo que 'TokenSpec' não descreve | 285 | 47 | 77 | 188 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 7 | Escolher tipo ou cor ao entrar no campo | 210 | 26 | 19 | 95 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Addle |
| 8 | Não pode ser bloqueado (estático, permanente) | 161 | 67 | 23 | 110 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Amrou Kithkin |
| 9 | Custo de mana ou de ativação não representável | 142 | 37 | 49 | 107 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 10 | Ficha que é cópia de outro permanente | 123 | 0 | 27 | 79 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 11 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 12 | Contramágica condicional ("a menos que pague") | 116 | 43 | 5 | 67 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 13 | Contadores de energia {E} | 115 | 35 | 0 | 86 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 14 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 15 | Cara ou coroa, dados | 106 | 15 | 1 | 40 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 16 | Designações: monarca, iniciativa, bênção da cidade | 105 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 17 | Não pode ser contraespelado | 104 | 4 | 21 | 90 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 18 | Não desvira no passo de desvirar | 103 | 10 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 19 | Regenerar | 95 | 30 | 0 | 36 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 20 | Ataca ou bloqueia se puder, precisa ser bloqueado | 88 | 34 | 9 | 71 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 21 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10948 cartas** (2461 em Pauper, 1545 em Standard, 6861 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 11644 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 50 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 189 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 101 | `pay {N}` | Alistair, the Brigadier |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 5 | 65 | `changeling` | Amoeboid Changeling |
| 6 | 58 | `investigate` | Agent 13, Sharon Carter |
| 7 | 54 | `~ can't be blocked` | Azorius Herald |
| 8 | 53 | `crew N` | Adventurer's Airship |
| 9 | 52 | `reveal the top N cards of your library` | Adéwalé, Breaker of Chains |
| 10 | 51 | `~ attacks each combat if able` | Akoum Firebird |
| 11 | 49 | `choose one or both —` | Against All Odds |
| 12 | 49 | `~ enters with x +N/+N counters on it` | Balduvian Hydra |
| 13 | 48 | `prevent the next N damage that would be dealt to any target this turn` | Abuna Acolyte |
| 14 | 48 | `you get {e}{e}` | Aether Chaser |
| 15 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 16 | 45 | `start your engines!` | Aether Syphon |
| 17 | 44 | `attach it to target creature you control` | Barbed Bloodletter |
| 18 | 43 | `infect` | Blackcleave Goblin |
| 19 | 42 | `you may look at the top card of your library any time` | All-You-Can-Eat Buffet |
| 20 | 40 | `as ~ enters, choose a color` | Alloy Golem |
| 21 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 22 | 40 | `you may choose not to untap ~ during your untap step` | Amber Prison |
| 23 | 39 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 24 | 39 | `if you do, draw a card` | Academy Raider |
| 25 | 39 | `proliferate` | Atomize |
| 26 | 39 | `shadow` | Augur il-Vec |
| 27 | 39 | `target creature can't block this turn` | Bola Warrior |
| 28 | 37 | `affinity for artifacts` | Assert Authority |
| 29 | 34 | `amass <tipo> N` | Aven Eternal |
| 30 | 34 | `bushido N` | Araba Mothrider |
| 31 | 34 | `flip a coin` | Boompile |
| 32 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 33 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 34 | 31 | `toxic N` | Annex Sentry |
| 35 | 30 | `~ can block only creatures with flying` | Ascending Aven |
| 36 | 29 | `it can't be regenerated` | Afterlife |
| 37 | 29 | `look at the top card of your library` | Amareth, the Lustrous |
| 38 | 28 | `ascend` | Andúril, Narsil Reforged |
| 39 | 27 | `aftermath` | Appeal // Authority |
| 40 | 27 | `horsemanship` | Barbarian General |
| 41 | 27 | `prevent all combat damage that would be dealt this turn` | Angelsong |
| 42 | 26 | `buyback {N}` | Allay |
| 43 | 26 | `flanking` | Benalish Cavalry |
| 44 | 26 | `wither` | Boggart Ram-Gang |
| 45 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 46 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 47 | 24 | `roll a dN` | Ancient Brass Dragon |
| 48 | 24 | `soulbond` | Deadeye Navigator |
| 49 | 24 | `split second` | Angel's Grace |
| 50 | 24 | `station` | Adagia, Windswept Bastion |

### Por começo de frase (6 primeiras palavras, 7720 distintos)

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 234 | `look at the top N cards …` | Accumulate Wisdom |
| 2 | 195 | `this spell costs {N} less to …` | Academy Journeymage |
| 3 | 101 | `pay {N}` | Alistair, the Brigadier |
| 4 | 84 | `this spell can't be countered` | Abrupt Decay |
| 5 | 82 | `prevent all combat damage that would …` | Angelsong |
| 6 | 82 | `spend this mana only to cast …` | Abstract Paintmage |
| 7 | 77 | `prevent the next N damage that …` | Abuna Acolyte |
| 8 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 9 | 66 | `until end of turn, target creature …` | Abnormal Endurance |
| 10 | 65 | `changeling` | Amoeboid Changeling |
| 11 | 64 | `~ enters with x +N/+N counters …` | Academy Elite |
| 12 | 62 | `create a token that's a copy …` | Anikthea, Hand of Erebos |
| 13 | 59 | `prevent all damage that would be …` | Al-abara's Carpet |
| 14 | 58 | `investigate` | Agent 13, Sharon Carter |
| 15 | 58 | `reveal the top N cards of …` | Adéwalé, Breaker of Chains |
| 16 | 57 | `if you control N or more …` | Biovisionary |
| 17 | 56 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 18 | 54 | `~ can't be blocked` | Azorius Herald |
| 19 | 53 | `crew N` | Adventurer's Airship |
| 20 | 51 | `~ attacks each combat if able` | Akoum Firebird |
| 21 | 49 | `choose one or both —` | Against All Odds |
| 22 | 48 | `target creature gets +N/+N and gains …` | Adaptive Sporesinger |
| 23 | 48 | `you get {e}{e}` | Aether Chaser |
| 24 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 25 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 26 | 46 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 27 | 45 | `look at the top card of …` | Amareth, the Lustrous |
| 28 | 45 | `start your engines!` | Aether Syphon |
| 29 | 45 | `~ can't be blocked by creatures …` | Amrou Kithkin |
| 30 | 44 | `attach it to target creature you …` | Barbed Bloodletter |
| 31 | 44 | `create x N/N <cor> <tipo> creature …` | Aang and Katara |
| 32 | 43 | `infect` | Blackcleave Goblin |
| 33 | 43 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 34 | 42 | `it deals N damage to target …` | Annie Joins Up |
| 35 | 42 | `you may choose not to untap …` | Amber Prison |
| 36 | 42 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 37 | 41 | `enchanted creature doesn't untap during its …` | Apathy |
| 38 | 41 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 39 | 40 | `as ~ enters, choose a color` | Alloy Golem |
| 40 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 41 | 39 | `if you do, draw a card` | Academy Raider |
| 42 | 39 | `proliferate` | Atomize |
| 43 | 39 | `search your library and/or graveyard for …` | Ajani's Aid |
| 44 | 39 | `shadow` | Augur il-Vec |
| 45 | 39 | `target creature can't block this turn` | Bola Warrior |
| 46 | 37 | `affinity for artifacts` | Assert Authority |
| 47 | 35 | `it deals N damage to each …` | Battle-Scarred Goblin |
| 48 | 34 | `amass <tipo> N` | Aven Eternal |
| 49 | 34 | `bushido N` | Araba Mothrider |
| 50 | 34 | `enchanted creature gets +N/+N and has …` | Agility |

# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-24T21:01:57.524+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 9848 (29.4%)
- Não jogáveis: 23670 (70.6%)
- Travadas com trecho de texto: 17607 · sem trecho, só com motivo: 6063
- Tempo de importação: 21.4s
- SQLite gerado: 92.1 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 9848 | 29.4% |
| Pauper | 10791 | 5353 | 49.6% |
| Standard | 4885 | 1258 | 25.8% |
| Modern | 22447 | 7422 | 33.1% |
| Comuns e incomuns | 20908 | 8161 | 39.0% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2244 | 577 | 336 | 1428 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 1720 | 225 | 311 | 980 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 676 | 131 | 80 | 389 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Pôr e tirar marcadores | 569 | 118 | 166 | 410 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 5 | Quantidade não reconhecida | 483 | 95 | 62 | 284 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Aberrant Manawurm |
| 6 | Redução e aumento de custo de lançamento | 457 | 115 | 113 | 333 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 7 | Causar dano | 386 | 116 | 57 | 275 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 8 | Entra virado, entra com marcadores, substituição de entrada | 385 | 87 | 62 | 249 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 9 | Sacrificar e descartar | 324 | 61 | 46 | 197 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 10 | Modo: escolha uma ou mais opções | 196 | 23 | 48 | 122 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 11 | Exilar | 174 | 41 | 27 | 144 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 12 | Não pode bloquear nem atacar até o fim do turno | 164 | 85 | 24 | 132 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 13 | Devolver do cemitério para a mão ou para o campo | 151 | 26 | 26 | 99 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 14 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 149 | 25 | 40 | 84 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 15 | Scry, surveil, moer | 134 | 37 | 37 | 108 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Acolyte of Affliction |
| 16 | Buscar na biblioteca e pôr direto no campo | 108 | 12 | 19 | 75 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 17 | Mana de qualquer cor | 90 | 13 | 19 | 55 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 18 | Buscar na biblioteca e pôr na mão | 74 | 4 | 9 | 60 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | Ajani's Aid |
| 19 | Pump em alvo somado a palavra-chave, até o fim do turno | 72 | 29 | 14 | 52 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 20 | Virar e desvirar | 65 | 18 | 7 | 49 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Ahn-Crop Champion |
| 21 | Pump ou debuff de massa | 63 | 11 | 10 | 41 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 22 | Ganhar controle de permanente | 10 | 3 | 1 | 8 | 'Effect::GainControl { duration }' | Evil's Thrall |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 797 | 344 | 80 | 560 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 479 | 201 | 48 | 369 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 423 | 111 | 91 | 333 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (com fonte, do próximo N, this turn) | 309 | 156 | 5 | 155 | sabor "total e contínuo" ('PreventAllDamage'/'PreventCombatDamage'/'PreventNoncombatDamage') já compila (24/08/2026) — falta escopo de FONTE ("by artifact sources"), escudo com QUANTIDADE ("prevent the next N damage", precisa de estado que decrementa) e efeito CONTÍNUO TEMPORÁRIO criado por mágica ("this turn", a maioria de Fog/Darkness/Circle of Protection) | Abuna Acolyte |
| 5 | Revelar cartas (mão, topo da biblioteca) | 308 | 67 | 37 | 227 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 6 | Ficha com corpo que 'TokenSpec' não descreve | 275 | 40 | 67 | 177 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 7 | Escolher tipo ou cor ao entrar no campo | 211 | 26 | 19 | 96 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Addle |
| 8 | Custo de mana ou de ativação não representável | 137 | 35 | 48 | 103 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 9 | Ficha que é cópia de outro permanente | 128 | 0 | 30 | 83 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 10 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 11 | Contadores de energia {E} | 118 | 36 | 0 | 89 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 12 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 13 | Cara ou coroa, dados | 108 | 15 | 1 | 41 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 14 | Contramágica condicional ("a menos que pague") | 108 | 37 | 4 | 60 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 15 | Designações: monarca, iniciativa, bênção da cidade | 107 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 16 | Não desvira no passo de desvirar | 106 | 11 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 17 | Não pode ser contraespelado | 104 | 4 | 21 | 90 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 18 | Regenerar | 97 | 32 | 0 | 38 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 19 | Ataca ou bloqueia se puder, precisa ser bloqueado | 91 | 35 | 9 | 73 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 20 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 21 | Não pode ser bloqueado (estático, permanente) | 16 | 5 | 5 | 11 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Ant-Man, Elusive Avenger |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10761 cartas** (2382 em Pauper, 1552 em Standard, 6743 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 10911 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 400 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 191 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 106 | `pay {N}` | Alistair, the Brigadier |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 5 | 65 | `changeling` | Amoeboid Changeling |
| 6 | 61 | `crew N` | Adventurer's Airship |
| 7 | 52 | `reveal the top N cards of your library` | Adéwalé, Breaker of Chains |
| 8 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 9 | 49 | `choose one or both —` | Against All Odds |
| 10 | 49 | `prevent the next N damage that would be dealt to any target this turn` | Abuna Acolyte |
| 11 | 49 | `~ enters with x +N/+N counters on it` | Balduvian Hydra |
| 12 | 48 | `you get {e}{e}` | Aether Chaser |
| 13 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 14 | 45 | `start your engines!` | Aether Syphon |
| 15 | 43 | `infect` | Blackcleave Goblin |
| 16 | 42 | `if you do, draw a card` | Academy Raider |
| 17 | 42 | `you may choose not to untap ~ during your untap step` | Amber Prison |
| 18 | 42 | `you may look at the top card of your library any time` | All-You-Can-Eat Buffet |
| 19 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 20 | 40 | `proliferate` | Adaptive Sporesinger |
| 21 | 40 | `target creature can't block this turn` | Bola Warrior |
| 22 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 23 | 39 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 24 | 37 | `affinity for artifacts` | Assert Authority |
| 25 | 37 | `amass <tipo> N` | Aven Eternal |
| 26 | 35 | `flip a coin` | Boompile |
| 27 | 34 | `bushido N` | Araba Mothrider |
| 28 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 29 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 30 | 32 | `it can't be regenerated` | Afterlife |
| 31 | 31 | `toxic N` | Annex Sentry |
| 32 | 30 | `look at the top card of your library` | Amareth, the Lustrous |
| 33 | 28 | `ascend` | Andúril, Narsil Reforged |
| 34 | 28 | `prevent all combat damage that would be dealt this turn` | Angelsong |
| 35 | 27 | `aftermath` | Appeal // Authority |
| 36 | 27 | `it deals N damage to any target` | Ballista Charger |
| 37 | 26 | `buyback {N}` | Allay |
| 38 | 26 | `wither` | Boggart Ram-Gang |
| 39 | 25 | `roll a dN` | Ancient Brass Dragon |
| 40 | 25 | `the ring tempts you` | Bilbo, Retired Burglar |
| 41 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 42 | 24 | `if a player cast N or more spells last turn, transform ~` | Breakneck Rider // Neck Breaker |
| 43 | 24 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 44 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 45 | 24 | `soulbond` | Deadeye Navigator |
| 46 | 24 | `split second` | Angel's Grace |
| 47 | 24 | `station` | Adagia, Windswept Bastion |
| 48 | 24 | `~ can't attack unless defending player controls an <terreno>` | Armored Galleon |
| 49 | 23 | `exploit` | Colonel Autumn |
| 50 | 23 | `improvise` | Arc Reactor |
| 51 | 23 | `reveal the top card of your library` | Baneful Omen |
| 52 | 22 | `evolve` | Adaptive Snapjaw |
| 53 | 22 | `monstrosity N` | Arbor Colossus |
| 54 | 21 | `backup N` | Archpriest of Shadows |
| 55 | 21 | `bloodthirst N` | Battering Wurm |
| 56 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 57 | 21 | `spree` | Caught in the Crossfire |
| 58 | 21 | `venture into the dungeon` | Bar the Gate |
| 59 | 20 | `adapt N` | Aeromunculus |
| 60 | 20 | `bargain` | Agatha's Champion |
| 61 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 62 | 20 | `renown N` | Acolyte of the Inferno |
| 63 | 20 | `you control enchanted creature` | Abduction |
| 64 | 20 | `you take the initiative` | Aarakocra Sneak |
| 65 | 19 | `choose target creature` | Arcbond |
| 66 | 19 | `devour N` | Bloodspore Thrinax |
| 67 | 19 | `job select` | Astrologian's Planisphere |
| 68 | 19 | `living weapon` | Batterbone |
| 69 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 70 | 19 | `modular N` | Arcbound Bruiser |
| 71 | 19 | `soulshift N` | Body of Jukai |
| 72 | 19 | `vanishing N` | Aven Riftwatcher |
| 73 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 74 | 18 | `firebending N` | Azula, Cunning Usurper |
| 75 | 18 | `if that creature would die this turn, exile it instead` | Agate Assault |
| 76 | 18 | `if this card is in your opening hand, you may begin the game with it on the battlefield` | Leyline Axe |
| 77 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 78 | 18 | `incubate N` | Blighted Burgeoning |
| 79 | 18 | `it explores` | Brazen Buccaneers |
| 80 | 18 | `myriad` | Banshee of the Dread Choir |
| 81 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 82 | 18 | `target player reveals their hand` | Distress |
| 83 | 17 | `basic landcycling {N}` | Ash Barrens |
| 84 | 17 | `bolster N` | Abzan Advantage |
| 85 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 86 | 17 | `extort` | Basilica Guards |
| 87 | 17 | `fading N` | Ancient Hydra |
| 88 | 17 | `look at the top N cards of your library, then put them back in any order` | Aven Fateshaper |
| 89 | 17 | `teamwork N` | Atlantis Attacks |
| 90 | 17 | `they can't be regenerated` | Child of Alara |
| 91 | 17 | `you get {e}` | Aether Hub |
| 92 | 16 | `affinity for <tipo>` | Angelic Observer |
| 93 | 16 | `assist` | Bloodborn Scoundrels |
| 94 | 16 | `fabricate N` | Accomplished Automaton |
| 95 | 16 | `fuse` | Alive // Well |
| 96 | 16 | `if ~ was kicked, it enters with N +N/+N counters on it` | Academy Drake |
| 97 | 16 | `persist` | Glen Elendra Archmage |
| 98 | 16 | `rebound` | Artful Maneuver |
| 99 | 16 | `return that card to the battlefield under its owner's control at the beginning of the next end step` | Angel of Condemnation |
| 100 | 16 | `undying` | Butcher Ghoul |
| 101 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 102 | 15 | `choose N. you may choose the same mode more than once` | Brokers Confluence |
| 103 | 15 | `learn` | Arcane Subtraction |
| 104 | 15 | `offspring {N}` | Bushy Bodyguard |
| 105 | 15 | `sunburst` | Baton of Courage |
| 106 | 15 | `that player discards a card` | Blazing Specter |
| 107 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 108 | 14 | `banding` | Ayesha Tanaka |
| 109 | 14 | `cast this spell only during the declare attackers step and only if you've been attacked this step` | Assassin's Blade |
| 110 | 14 | `casualty N` | A Little Chat |
| 111 | 14 | `choose one or more —` | Black Market Connections |
| 112 | 14 | `hideaway N` | Cemetery Tampering |
| 113 | 14 | `if ~ would be put into a graveyard from anywhere, exile it instead` | Baithook Angler // Hook-Haunt Drifter |
| 114 | 14 | `it connives` | A.I.M. Scientists |
| 115 | 14 | `it has "sacrifice this token: add {c}."` | Awakening Zone |
| 116 | 14 | `level N` | Builder's Talent |
| 117 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 118 | 14 | `support N` | Aerie Auxiliary |
| 119 | 14 | `this spell costs {N} less to cast if you control a <tipo>` | Academy Journeymage |
| 120 | 14 | `unleash` | Bloodfray Giant |
| 121 | 14 | `you may play an additional land on each of your turns` | Aesi, Tyrant of Gyre Strait |
| 122 | 13 | `battle cry` | Accorder Paladin |
| 123 | 13 | `choose a color` | Addle |
| 124 | 13 | `choose one. if you control a commander as you cast this spell, you may choose both instead` | Akroma's Will |
| 125 | 13 | `draft this card face up` | Agent of Acquisitions |
| 126 | 13 | `for mirrodin!` | Barbed Batterfist |
| 127 | 13 | `graft N` | Aquastrand Spider |
| 128 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 129 | 13 | `morph {N}{u}` | Ascending Aven |
| 130 | 13 | `prevent the next N damage that would be dealt to target creature this turn` | Abuna's Chant |
| 131 | 13 | `put a land card from your hand onto the battlefield` | Broken Bond |
| 132 | 13 | `target creature you control gains protection from the color of your choice until end of turn` | Armored Guardian |
| 133 | 13 | `up to N target creatures can't block this turn` | Abandon the Post |
| 134 | 12 | `add N mana of any one color` | Astrolabe |
| 135 | 12 | `as long as your devotion to <cor> and <cor> is less than N, ~ isn't a creature` | Athreos, God of Passage |
| 136 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 137 | 12 | `echo {N}{r}` | Avalanche Riders |
| 138 | 12 | `enlist` | Aradesh, the Founder |
| 139 | 12 | `gift a card` | Coiling Rebirth |
| 140 | 12 | `if that spell is countered this way, exile it instead of putting it into its owner's graveyard` | Defabricate |
| 141 | 12 | `kinship — at the beginning of your upkeep, you may look at the top card of your library. if it shares a creature type with ~, you may reveal it. if…` | Ink Dissolver |
| 142 | 12 | `manifest dread` | Abhorrent Oculus |
| 143 | 12 | `melee` | Adriana, Captain of the Guard |
| 144 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 145 | 12 | `phasing` | Breezekeeper |
| 146 | 12 | `play with the top card of your library revealed` | Benjamin Sisko, Besieged |
| 147 | 12 | `populate` | Ate-o'-Clock |
| 148 | 12 | `ravenous` | Aberrant |
| 149 | 12 | `return it to the battlefield under its owner's control at the beginning of the next end step` | Abuelo, Ancestral Echo |
| 150 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 151 | 12 | `they have "sacrifice this token: add {c}."` | Birthing Hulk |
| 152 | 12 | `~ loses this ability and becomes an aura enchantment with enchant creature` | Calming Licid |
| 153 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 154 | 11 | `any player may activate this ability` | Excavation |
| 155 | 11 | `choose a card name` | Ancient Vendetta |
| 156 | 11 | `if it's neither day nor night, it becomes day as ~ enters` | Brimstone Vandal |
| 157 | 11 | `if you do, draw N cards` | Abandon Attachments |
| 158 | 11 | `level up {N}` | Caravan Escort |
| 159 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 160 | 11 | `pay {x}` | Halo Forager |
| 161 | 11 | `retrace` | Call the Skybreaker |
| 162 | 11 | `reveal any number of <cor> cards in your hand` | Brine Seer |
| 163 | 11 | `squad {N}` | Arco-Flagellant |
| 164 | 11 | `that player loses N life` | Ashenmoor Liege |
| 165 | 11 | `tribute N` | Fanatic of Xenagos |
| 166 | 11 | `~ can block an additional creature each combat` | Foriysian Brigade |
| 167 | 10 | `all creatures able to block ~ do so` | Breaker of Armies |
| 168 | 10 | `as long as your devotion to <cor> is less than N, ~ isn't a creature` | Erebos, Bleak-Hearted |
| 169 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 170 | 10 | `choose one that hasn't been chosen —` | Another Night in Vegas |
| 171 | 10 | `create a token that's a copy of ~` | Bloodforged Battle-Axe |
| 172 | 10 | `discover N` | Etali's Favor |
| 173 | 10 | `dredge N` | Dakmor Salvage |
| 174 | 10 | `equipped creature gets +N/+N and has protection from <cor> and from <cor>` | Sword of Body and Mind |
| 175 | 10 | `if a creature dealt damage this way would die this turn, exile it instead` | Anger of the Gods |
| 176 | 10 | `it deals N damage to target creature` | Barrels of Blasting Jelly |
| 177 | 10 | `look at the top card of target player's library` | Dewdrop Spy |
| 178 | 10 | `madness {N}{b}` | Biting Rain |
| 179 | 10 | `morph {N}{w}` | Aven Liberator |
| 180 | 10 | `partner` | Akiri, Line-Slinger |
| 181 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 182 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 183 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 184 | 10 | `read ahead` | Braids's Frightful Return |
| 185 | 10 | `spend this mana only to cast a creature spell` | Abundant Countryside |
| 186 | 10 | `the next time a <cor> source of your choice would deal damage to you this turn, prevent that damage` | Circle of Protection: Black |
| 187 | 10 | `this spell costs {N} less to cast if it targets a tapped creature` | Ajani's Response |
| 188 | 10 | `training` | Apprentice Sharpshooter |
| 189 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 190 | 10 | `you may cast this spell as though it had flash. if you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes…` | Armor of Thorns |
| 191 | 10 | `~ enters tapped unless a player has N or less life` | Abandoned Campground |
| 192 | 10 | `~ enters tapped unless you have N or more opponents` | Bountiful Promenade |
| 193 | 9 | `amplify N` | Aven Warhawk |
| 194 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 195 | 9 | `blight N` | Blighted Blackthorn |
| 196 | 9 | `choose target opponent` | Curious Herd |
| 197 | 9 | `cipher` | Call of the Nightwing |
| 198 | 9 | `conspire` | Aethertow |
| 199 | 9 | `creatures without flying can't block this turn` | Destructive Tampering |
| 200 | 9 | `dethrone` | Enraged Revolutionary |
| 201 | 9 | `enchanted creature can't attack or block, and its activated abilities can't be activated` | Arachnus Web |
| 202 | 9 | `haunt` | Absolver Thrull |
| 203 | 9 | `increment` | Ambitious Augmenter |
| 204 | 9 | `ingest` | Benthic Infiltrator |
| 205 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 206 | 9 | `madness {N}{r}` | Abandon Reason |
| 207 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 208 | 9 | `pay N life` | Ambulatory Edifice |
| 209 | 9 | `put a land card from your hand onto the battlefield tapped` | Arboreal Grazer |
| 210 | 9 | `rampage N` | Aerathi Berserker |
| 211 | 9 | `remove this card from your deck before playing if you're not playing for ante` | Amulet of Quoz |
| 212 | 9 | `storied` | Balin, Loremaster |
| 213 | 9 | `switch target creature's power and toughness until end of turn` | About Face |
| 214 | 9 | `the next time a source of your choice would deal damage to you this turn, prevent that damage` | Bone Mask |
| 215 | 9 | `this spell costs {N} less to cast for each creature card in your graveyard` | Cyan, Vengeful Samurai |
| 216 | 9 | `this spell costs {N} less to cast for each creature in your party` | Coveted Prize |
| 217 | 9 | `umbra armor` | Boar Umbra |
| 218 | 9 | `unearth {N}{b}` | Ashnod's Harvester |
| 219 | 9 | `~ becomes a N/N <tipo> artifact creature until end of turn` | Chimeric Idol |
| 220 | 9 | `~ enters with a shield counter on it` | Dapper Shieldmate |
| 221 | 8 | `as ~ enters, you may reveal a <terreno> or <terreno> card from your hand. if you don't, ~ enters tapped` | Foreboding Ruins |
| 222 | 8 | `choose an opponent` | Benevolent Offering |
| 223 | 8 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 224 | 8 | `echo {N}{g}` | Acridian |
| 225 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 226 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 227 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 228 | 8 | `look at target player's hand` | Clairvoyance |
| 229 | 8 | `manifest the top card of your library` | Primordial Mist |
| 230 | 8 | `morph {N}{g}{g}` | Hystrodon |
| 231 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 232 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 233 | 8 | `plainscycling {N}` | Angel of the Ruins |
| 234 | 8 | `players can't gain life` | Everlasting Torment |
| 235 | 8 | `protection from artifacts` | Infested Roothold |
| 236 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 237 | 8 | `return the exiled card to the battlefield under its owner's control` | Faceless Butcher |
| 238 | 8 | `switch ~'s power and toughness until end of turn` | Aeromoeba |
| 239 | 8 | `target player shuffles up to N target cards from their graveyard into their library` | Dwell on the Past |
| 240 | 8 | `those creatures don't untap during their controller's next untap step` | Adverse Conditions |
| 241 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 242 | 8 | `~ can attack this turn as though it didn't have defender` | Dark Maze |
| 243 | 8 | `~ enters tapped. as it enters, choose a color` | Big Apple, 3 a.m. |
| 244 | 7 | `+N: create a N/N <cor> <tipo> creature token` | Chandra, Gremlin Wrangler |
| 245 | 7 | `afterlife N` | Debtors' Transport |
| 246 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 247 | 7 | `choose a nonland card name` | Academic Probation |
| 248 | 7 | `converge — ~ enters with a +N/+N counter on it for each color of mana spent to cast it` | Crystalline Crawler |
| 249 | 7 | `create a token that's a copy of target creature you control` | Cackling Counterpart |
| 250 | 7 | `create x N/N <cor> <tipo> creature tokens` | An Unexpected Party // At the Door |
| 251 | 7 | `demonstrate` | Creative Technique |
| 252 | 7 | `echo {N}` | Extruder |
| 253 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 254 | 7 | `it deals N damage to target creature an opponent controls` | Blood Spatter Analysis |
| 255 | 7 | `jump-start` | Chemister's Insight |
| 256 | 7 | `morph {N}{b}` | Aphetto Exterminator |
| 257 | 7 | `morph {N}{r}` | Ainok Tracker |
| 258 | 7 | `morph {u}` | Aphetto Alchemist |
| 259 | 7 | `mountaincycling {N}` | Bedhead Beastie |
| 260 | 7 | `pay {b}` | Drainpipe Vermin |
| 261 | 7 | `pay {w}` | Haazda Snare Squad |
| 262 | 7 | `put a creature card from your hand onto the battlefield` | Akul the Unrepentant |
| 263 | 7 | `target instant or sorcery card in your graveyard gains flashback until end of turn` | Archmage's Newt |
| 264 | 7 | `target land becomes the basic land type of your choice until end of turn` | Dream Thrush |
| 265 | 7 | `this spell costs {N} less to cast for each instant and sorcery card in your graveyard` | Bedlam Reveler |
| 266 | 7 | `tiered` | Cloud's Limit Break |
| 267 | 7 | `you may have ~ assign its combat damage as though it weren't blocked` | Deathcoil Wurm |
| 268 | 7 | `you may play lands from your graveyard` | Ancient Greenwarden |
| 269 | 7 | `~ becomes the creature type of your choice until end of turn` | Mistform Dreamer |
| 270 | 7 | `~ deals N damage divided as you choose among any number of targets` | Amethyst Dragon // Explosive Crystal |
| 271 | 7 | `~ deals damage equal to the sacrificed creature's power to any target` | Airdrop Condor |
| 272 | 7 | `~ gains protection from the color of your choice until end of turn` | Cartel Aristocrat |
| 273 | 6 | `affinity for <terreno>` | Dross Golem |
| 274 | 6 | `as ~ enters, choose a nonland card name` | Meddling Mage |
| 275 | 6 | `as ~ enters, you may reveal a <tipo> card from your hand. if you don't, ~ enters tapped` | Ancient Amphitheater |
| 276 | 6 | `bestow {N}{b}` | Baleful Eidolon |
| 277 | 6 | `cast this spell as though it had flash if you pay {N} more to cast it` | Asinine Antics |
| 278 | 6 | `choose up to one —` | Biblioplex Tomekeeper |
| 279 | 6 | `creatures with power less than ~'s power can't block it` | Aura Gnarlid |
| 280 | 6 | `cumulative upkeep {u}` | Arnjlot's Ascent |
| 281 | 6 | `dash {N}{b}` | Alesha's Vanguard |
| 282 | 6 | `each creature you control assigns combat damage equal to its toughness rather than its power` | Assault Formation |
| 283 | 6 | `each player shuffles their hand and graveyard into their library, then draws N cards` | Day's Undoing |
| 284 | 6 | `enchanted creature gets +N/+N and is goaded` | Acquired Mutation |
| 285 | 6 | `enchanted permanent can't attack or block, and its activated abilities can't be activated` | Detention Vortex |
| 286 | 6 | `equip <tipo> {N}` | Ceremonial Groundbreaker |
| 287 | 6 | `gift a tapped <tipo>` | Into the Flood Maw |
| 288 | 6 | `if an opponent controls a <terreno> and you control a <terreno>, you may cast this spell without paying its mana cost` | Cho-Arrim Legate |
| 289 | 6 | `if damage would be dealt to ~, prevent that damage. remove a +N/+N counter from ~` | Phantom Centaur |
| 290 | 6 | `if you would gain life, you gain that much life plus N instead` | Angel of Vitality |
| 291 | 6 | `if you would gain life, you gain twice that much life instead` | Alhammarret's Archive |
| 292 | 6 | `islandcycling {N}` | Daggermaw Megalodon |
| 293 | 6 | `it deals N damage to target player or planeswalker` | Font of Ire |
| 294 | 6 | `it gets +N/+N until end of turn for each creature blocking it` | Berserk Murlodont |
| 295 | 6 | `look at the top N cards of target player's library` | Dimir Charm |
| 296 | 6 | `morph {N}{u}{u}` | Brine Elemental |
| 297 | 6 | `pay {N}{r}` | Akoum Stonewaker |
| 298 | 6 | `pay {g}` | Bog-Strider Ash |
| 299 | 6 | `play an additional land this turn` | Beanstalk Wurm // Plant Beans |
| 300 | 6 | `provoke` | Brontotherium |
| 301 | 6 | `reveal cards from the top of your library until you reveal a creature card` | Amplifire |
| 302 | 6 | `spend this mana only to cast an instant or sorcery spell` | Curious Homunculus // Voracious Reader |
| 303 | 6 | `suspend N—{N}{u}` | Deep-Sea Kraken |
| 304 | 6 | `suspend N—{g}` | Crashing Footfalls |
| 305 | 6 | `suspend N—{w}` | Heroes Remembered |
| 306 | 6 | `target creature an opponent controls can't block this turn` | Arena Athlete |
| 307 | 6 | `target creature blocks ~ this turn if able` | Maraleaf Rider |
| 308 | 6 | `target creature has base power and toughness N/N until end of turn` | Diminish |
| 309 | 6 | `target creature you control fights target creature you don't control` | Bushwhack |
| 310 | 6 | `that player draws an additional card` | Dictate of Kruphix |
| 311 | 6 | `the next N damage that would be dealt to ~ this turn is dealt to target creature you control instead` | Lancers en-Kor |
| 312 | 6 | `you get {e}{e}{e}{e}` | Aethertorch Renegade |
| 313 | 6 | `you get {tk}, then you may put a sticker on a nonland permanent you own` | Aerialephant |
| 314 | 6 | `your opponents can't gain life` | Archfiend of Despair |
| 315 | 6 | `~ becomes a N/N <cor> and <cor> <tipo> artifact creature with flying until end of turn` | Atarka Monument |
| 316 | 6 | `~ can't be blocked except by N or more creatures` | Guile |
| 317 | 6 | `~ enters with a +N/+N counter on it if you attacked this turn` | Cruel Administrator |
| 318 | 6 | `~ enters with x charge counters on it` | Astral Cornucopia |
| 319 | 6 | `~ gets +N/+N for each aura attached to it` | Evershrike |
| 320 | 5 | `<cor> legendary creatures you control have "bands with other legendary creatures."` | Adventurers' Guildhouse |
| 321 | 5 | `<tipo> offering` | Patron of the Akki |
| 322 | 5 | `after this phase, there is an additional combat phase` | Anzrag, the Quake-Mole |
| 323 | 5 | `all creatures able to block target creature this turn do so` | Alluring Scent |
| 324 | 5 | `as ~ enters, choose a card name` | Declaration of Naught |
| 325 | 5 | `as ~ enters, choose a color other than <cor>` | Black Dragon Gate |
| 326 | 5 | `as ~ enters, choose a player` | Handcuffs |
| 327 | 5 | `as ~ enters, choose a word` | Bicycle Elemental |
| 328 | 5 | `bestow {N}{r}` | Everflame Eidolon |
| 329 | 5 | `bestow {N}{u}` | Flitterstep Eidolon |
| 330 | 5 | `cast this spell only during combat before blockers are declared` | Blaze of Glory |
| 331 | 5 | `cast this spell only during the declare blockers step` | Choking Vines |
| 332 | 5 | `choose another player` | Double Cross |
| 333 | 5 | `choose one that hasn't been chosen this turn —` | Breeches, Eager Pillager |
| 334 | 5 | `choose up to N {p} worth of modes` | Season of Gathering |
| 335 | 5 | `commander enchantment` | Taught by Bruce Tarl |
| 336 | 5 | `cumulative upkeep—pay N life` | Dystopia |
| 337 | 5 | `detain target creature an opponent controls` | Azorius Arrester |
| 338 | 5 | `disguise {N}{w}` | Defenestrated Phantom |
| 339 | 5 | `each player can't cast more than one spell each turn` | Arcane Laboratory |
| 340 | 5 | `enchanted creature can't be blocked by <cor> creatures` | Black Scarab |
| 341 | 5 | `enchanted creature has "{t}: ~ deals N damage to any target."` | Fire Whip |
| 342 | 5 | `enchanted creature has protection from <cor>. this effect doesn't remove ~` | Black Ward |
| 343 | 5 | `enchanted land has "{t}: add N mana of any one color."` | Gift of Paradise |
| 344 | 5 | `enchanted permanent doesn't untap during its controller's untap step` | Coma Veil |
| 345 | 5 | `escalate {N}` | Blessed Alliance |
| 346 | 5 | `escape—{N}{b}, exile N other cards from your graveyard` | Fruit of Tizerus |
| 347 | 5 | `for each player, choose friend or foe` | Khorvath's Fury |
| 348 | 5 | `freerunning {N}{b}` | Brotherhood Ambushers |
| 349 | 5 | `have it deal damage equal to its power to target creature` | Laccolith Grunt |
| 350 | 5 | `have target creature get -N/-N until end of turn` | Blightcaster |
| 351 | 5 | `i — scry N` | Era of Enlightenment // Hand of Enlightenment |
| 352 | 5 | `if a <cor> source would deal damage to you, prevent N of that damage` | Sphere of Duty |
| 353 | 5 | `if a creature an opponent controls would die, exile it instead` | Garruk, Veiled Butcher |
| 354 | 5 | `if at least N <cor> mana was spent to cast this spell, ~ enters with a +N/+N counter on it` | Ardenvale Paladin |
| 355 | 5 | `if it's not your turn, you may exile a <cor> card from your hand rather than pay this spell's mana cost` | Force of Despair |
| 356 | 5 | `if you control N or more other lands, ~ enters tapped` | Cave of the Frost Dragon |
| 357 | 5 | `if you control a <terreno>, you may tap an untapped creature you control rather than pay this spell's mana cost` | Angelic Favor |
| 358 | 5 | `if you control a commander, you may cast this spell without paying its mana cost` | Deadly Rollick |
| 359 | 5 | `if you do, create a N/N <cor> <tipo> creature token` | Boneclad Necromancer |
| 360 | 5 | `if you do, you gain N life` | Carrion Imp |
| 361 | 5 | `if ~ was kicked, it enters with a +N/+N counter on it` | Ardent Soldier |
| 362 | 5 | `it deals N damage to each creature and each player` | Bloodfire Colossus |
| 363 | 5 | `it deals N damage to each opponent` | Fear of Burning Alive |
| 364 | 5 | `it endures N` | Dusyut Earthcarver |
| 365 | 5 | `it fights up to one target creature you don't control` | Apex Altisaur |
| 366 | 5 | `its controller creates a N/N <cor> <tipo> creature token` | Beast Within |
| 367 | 5 | `its controller creates a N/N <cor> <tipo> creature token with flying` | Angelic Ascension |
| 368 | 5 | `look at the top x cards of your library` | Flash of Insight |
| 369 | 5 | `megamorph {N}{u}` | Dirgur Nemesis |
| 370 | 5 | `morph {N}` | Proteus Machine |
| 371 | 5 | `multikicker {N}` | Batroc the Leaper |
| 372 | 5 | `mutate {N}{u}` | Archipelagore |
| 373 | 5 | `one or more target creatures become <cor> until end of turn` | Dwarven Song |
| 374 | 5 | `poison tolerance +N` | Burn the Phyresis |
| 375 | 5 | `prevent all combat damage that would be dealt by target creature this turn` | Fend Off |
| 376 | 5 | `prevent all combat damage that would be dealt to and dealt by that creature this turn` | Ebony Horse |
| 377 | 5 | `protection from <cor> and from <cor>` | Animar, Soul of Elements |
| 378 | 5 | `prowl {N}{b}` | Auntie's Snitch |
| 379 | 5 | `put a card an opponent owns from exile into that player's graveyard` | Mind Raker |
| 380 | 5 | `reconfigure {N}` | Armguard Familiar |
| 381 | 5 | `ripple N` | Surging Aether |
| 382 | 5 | `roll N dN and choose one result` | Arcane Endeavor |
| 383 | 5 | `shuffle ~ into its owner's library` | Beacon of Destruction |
| 384 | 5 | `spell commander` | Clear, the Mind |
| 385 | 5 | `swampcycling {N}` | Bebop, Warthog Warrior |
| 386 | 5 | `target creature attacks this turn if able` | Boiling Blood |
| 387 | 5 | `target creature can't be regenerated this turn` | Furnace Brood |
| 388 | 5 | `target creature can't block ~ this turn` | Duct Crawler |
| 389 | 5 | `target creature loses flying until end of turn` | Adarkar Windform |
| 390 | 5 | `target opponent exiles a card from their hand` | Kyoki, Sanity's Eclipse |
| 391 | 5 | `target opponent reveals a card at random from their hand` | Planeswalker's Favor |
| 392 | 5 | `target player shuffles their graveyard into their library` | Blessed Respite |
| 393 | 5 | `target spell or permanent becomes <cor>` | Chaoslace |
| 394 | 5 | `that player sacrifices a creature of their choice` | Cabal Executioner |
| 395 | 5 | `then if it has N or more +N/+N counters on it, sacrifice ~` | Ordeal of Erebos |
| 396 | 5 | `this spell costs {N} less to cast for each basic land type among lands you control` | Draco |
| 397 | 5 | `this spell costs {N} less to cast if it targets an attacking creature` | Bury in Books |
| 398 | 5 | `transmute {N}{u}{u}` | Dizzy Spell |
| 399 | 5 | `undaunted` | Coastal Breach |
| 400 | 5 | `when you cast this spell, copy it for each time you've cast your commander from the command zone this game` | Echo Storm |

### Por começo de frase (6 primeiras palavras, 7490 distintos)

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 237 | `look at the top N cards …` | Accumulate Wisdom |
| 2 | 195 | `this spell costs {N} less to …` | Academy Journeymage |
| 3 | 106 | `pay {N}` | Alistair, the Brigadier |
| 4 | 92 | `spend this mana only to cast …` | Abstract Paintmage |
| 5 | 84 | `this spell can't be countered` | Abrupt Decay |
| 6 | 82 | `prevent the next N damage that …` | Abuna Acolyte |
| 7 | 71 | `prevent all combat damage that would …` | Angelsong |
| 8 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 9 | 65 | `changeling` | Amoeboid Changeling |
| 10 | 64 | `create a token that's a copy …` | Anikthea, Hand of Erebos |
| 11 | 64 | `~ enters with x +N/+N counters …` | Academy Elite |
| 12 | 61 | `crew N` | Adventurer's Airship |
| 13 | 58 | `reveal the top N cards of …` | Adéwalé, Breaker of Chains |
| 14 | 57 | `if you control N or more …` | Agent of Treachery |
| 15 | 54 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 16 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 17 | 51 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 18 | 49 | `choose one or both —` | Against All Odds |
| 19 | 48 | `look at the top card of …` | Amareth, the Lustrous |
| 20 | 48 | `you get {e}{e}` | Aether Chaser |
| 21 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 22 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 23 | 45 | `create x N/N <cor> <tipo> creature …` | Aang and Katara |
| 24 | 45 | `start your engines!` | Aether Syphon |
| 25 | 44 | `you may choose not to untap …` | Amber Prison |
| 26 | 43 | `infect` | Blackcleave Goblin |
| 27 | 43 | `it deals N damage to target …` | Annie Joins Up |
| 28 | 43 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 29 | 42 | `if you do, draw a card` | Academy Raider |
| 30 | 42 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 31 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 32 | 41 | `enchanted creature doesn't untap during its …` | Apathy |
| 33 | 41 | `search your library and/or graveyard for …` | Ajani's Aid |
| 34 | 40 | `prevent all damage that would be …` | Al-abara's Carpet |
| 35 | 40 | `proliferate` | Adaptive Sporesinger |
| 36 | 40 | `target creature can't block this turn` | Bola Warrior |
| 37 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 38 | 37 | `affinity for artifacts` | Assert Authority |
| 39 | 37 | `amass <tipo> N` | Aven Eternal |
| 40 | 36 | `it deals N damage to each …` | Battle-Scarred Goblin |
| 41 | 35 | `flip a coin` | Boompile |
| 42 | 35 | `~ becomes a N/N <cor> and …` | Atarka Monument |
| 43 | 34 | `bushido N` | Araba Mothrider |
| 44 | 33 | `enchanted creature gets +N/+N and has …` | Arcane Teachings |
| 45 | 33 | `it deals N damage to any …` | Ballista Charger |
| 46 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 47 | 32 | `if a creature died this turn, …` | Bulette |
| 48 | 32 | `it can't be regenerated` | Afterlife |
| 49 | 31 | `toxic N` | Annex Sentry |
| 50 | 31 | `~ can't attack unless defending player …` | Armored Galleon |
| 51 | 30 | `if ~ was kicked, it enters …` | Academy Drake |
| 52 | 30 | `look at the top x cards …` | Consult the Star Charts |
| 53 | 30 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 54 | 29 | `as long as there are N …` | Bloodcurdler |
| 55 | 28 | `ascend` | Andúril, Narsil Reforged |
| 56 | 28 | `reveal the top card of your …` | Ad Nauseam |
| 57 | 27 | `aftermath` | Appeal // Authority |
| 58 | 26 | `buyback {N}` | Allay |
| 59 | 26 | `if this card is in your …` | Gemstone Caverns |
| 60 | 26 | `return that card to the battlefield …` | Angel of Condemnation |
| 61 | 26 | `reveal cards from the top of …` | Amplifire |
| 62 | 26 | `wither` | Boggart Ram-Gang |
| 63 | 26 | `you may exert ~ as it …` | Ahn-Crop Champion |
| 64 | 26 | `~ gets +N/+N as long as …` | Blackbloom Rogue // Blackbloom Bog |
| 65 | 25 | `if a player cast N or …` | Breakneck Rider // Neck Breaker |
| 66 | 25 | `if you control a creature with …` | Baird, Argivian Recruiter |
| 67 | 25 | `roll a dN` | Ancient Brass Dragon |
| 68 | 25 | `the ring tempts you` | Bilbo, Retired Burglar |
| 69 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 70 | 24 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 71 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 72 | 24 | `soulbond` | Deadeye Navigator |
| 73 | 24 | `split second` | Angel's Grace |
| 74 | 24 | `station` | Adagia, Windswept Bastion |
| 75 | 23 | `as ~ enters, you may reveal …` | Ancient Amphitheater |
| 76 | 23 | `exploit` | Colonel Autumn |
| 77 | 23 | `improvise` | Arc Reactor |
| 78 | 23 | `put a land card from your …` | Arboreal Grazer |
| 79 | 23 | `return it to the battlefield under …` | Abuelo, Ancestral Echo |
| 80 | 22 | `as long as your devotion to …` | Athreos, God of Passage |
| 81 | 22 | `cast this spell only during the …` | Assassin's Blade |
| 82 | 22 | `evolve` | Adaptive Snapjaw |
| 83 | 22 | `monstrosity N` | Arbor Colossus |
| 84 | 22 | `the next time a source of …` | Beacon of Destiny |
| 85 | 21 | `backup N` | Archpriest of Shadows |
| 86 | 21 | `bloodthirst N` | Battering Wurm |
| 87 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 88 | 21 | `if damage would be dealt to …` | Angel of Suffering |
| 89 | 21 | `spree` | Caught in the Crossfire |
| 90 | 21 | `venture into the dungeon` | Bar the Gate |
| 91 | 20 | `adapt N` | Aeromunculus |
| 92 | 20 | `bargain` | Agatha's Champion |
| 93 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 94 | 20 | `renown N` | Acolyte of the Inferno |
| 95 | 20 | `this spell costs {x} less to …` | Cavern-Hoard Dragon |
| 96 | 20 | `you control enchanted creature` | Abduction |
| 97 | 20 | `you take the initiative` | Aarakocra Sneak |
| 98 | 19 | `choose target creature` | Arcbond |
| 99 | 19 | `devour N` | Bloodspore Thrinax |
| 100 | 19 | `inspired — whenever ~ becomes untapped, …` | Aerie Worshippers |
| 101 | 19 | `job select` | Astrologian's Planisphere |
| 102 | 19 | `living weapon` | Batterbone |
| 103 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 104 | 19 | `modular N` | Arcbound Bruiser |
| 105 | 19 | `soulshift N` | Body of Jukai |
| 106 | 19 | `this ability costs {N} less to …` | Battlefield Butcher |
| 107 | 19 | `vanishing N` | Aven Riftwatcher |
| 108 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 109 | 18 | `choose one that hasn't been chosen …` | Another Night in Vegas |
| 110 | 18 | `firebending N` | Azula, Cunning Usurper |
| 111 | 18 | `if that creature would die this …` | Agate Assault |
| 112 | 18 | `if that spell is countered this …` | Defabricate |
| 113 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 114 | 18 | `incubate N` | Blighted Burgeoning |
| 115 | 18 | `it explores` | Brazen Buccaneers |
| 116 | 18 | `myriad` | Banshee of the Dread Choir |
| 117 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 118 | 18 | `target player reveals their hand` | Distress |
| 119 | 18 | `~ deals damage equal to the …` | Airdrop Condor |
| 120 | 17 | `+N: create a N/N <cor> <tipo> …` | Archangel Elspeth |
| 121 | 17 | `add x mana of any one …` | Accomplished Alchemist |
| 122 | 17 | `basic landcycling {N}` | Ash Barrens |
| 123 | 17 | `bolster N` | Abzan Advantage |
| 124 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 125 | 17 | `extort` | Basilica Guards |
| 126 | 17 | `fading N` | Ancient Hydra |
| 127 | 17 | `if ~ would be put into …` | Baithook Angler // Hook-Haunt Drifter |
| 128 | 17 | `teamwork N` | Atlantis Attacks |
| 129 | 17 | `they can't be regenerated` | Child of Alara |
| 130 | 17 | `you get {e}` | Aether Hub |
| 131 | 17 | `~ can't attack or block unless …` | Bast, Panther Goddess |
| 132 | 17 | `~ enters with N +N/+N counters …` | Ancient Imperiosaur |
| 133 | 16 | `affinity for <tipo>` | Angelic Observer |
| 134 | 16 | `assist` | Bloodborn Scoundrels |
| 135 | 16 | `fabricate N` | Accomplished Automaton |
| 136 | 16 | `fuse` | Alive // Well |
| 137 | 16 | `it deals that much damage to …` | Balefire Dragon |
| 138 | 16 | `persist` | Glen Elendra Archmage |
| 139 | 16 | `rebound` | Artful Maneuver |
| 140 | 16 | `target creature gets +N/+N and gains …` | Abnormal Endurance |
| 141 | 16 | `undying` | Butcher Ghoul |
| 142 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 143 | 16 | `~ can block an additional creature …` | Anurid Swarmsnapper |
| 144 | 15 | `choose N. you may choose the …` | Brokers Confluence |
| 145 | 15 | `choose one. if you control a …` | Akroma's Will |
| 146 | 15 | `i — create a N/N <cor> …` | Battle for Bretagard |
| 147 | 15 | `imprint — when ~ enters, you …` | Chrome Mox |
| 148 | 15 | `its controller creates a N/N <cor> …` | Angelic Ascension |
| 149 | 15 | `learn` | Arcane Subtraction |
| 150 | 15 | `offspring {N}` | Bushy Bodyguard |
| 151 | 15 | `once during each of your turns, …` | Cramped Vents // Access Maze |
| 152 | 15 | `sunburst` | Baton of Courage |
| 153 | 15 | `target creature you control gains protection …` | Armored Guardian |
| 154 | 15 | `that player discards a card` | Blazing Specter |
| 155 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 156 | 15 | `you may cast this spell as …` | Armor of Thorns |
| 157 | 15 | `~ becomes a N/N <tipo> artifact …` | Chimeric Egg |
| 158 | 15 | `~ can't be blocked as long …` | Bouncing Beebles |
| 159 | 14 | `banding` | Ayesha Tanaka |
| 160 | 14 | `casualty N` | A Little Chat |
| 161 | 14 | `choose one or more —` | Black Market Connections |
| 162 | 14 | `hideaway N` | Cemetery Tampering |
| 163 | 14 | `if this spell was cast from …` | Approach of the Second Sun |
| 164 | 14 | `if you cast it from your …` | Angel of the Dire Hour |
| 165 | 14 | `if ~ is an enchantment, it …` | Hidden Ancients |
| 166 | 14 | `it connives` | A.I.M. Scientists |
| 167 | 14 | `it has "sacrifice this token: add …` | Awakening Zone |
| 168 | 14 | `level N` | Builder's Talent |
| 169 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 170 | 14 | `rally — whenever ~ or another …` | Chasm Guide |
| 171 | 14 | `support N` | Aerie Auxiliary |
| 172 | 14 | `the next N damage that would …` | Carom |
| 173 | 14 | `unleash` | Bloodfray Giant |
| 174 | 14 | `you may cast this card from …` | Ebondeath, Dracolich |
| 175 | 14 | `you may play an additional land …` | Aesi, Tyrant of Gyre Strait |
| 176 | 14 | `~ enters tapped. as it enters, …` | Big Apple, 3 a.m. |
| 177 | 13 | `add N mana of any one …` | Astrolabe |
| 178 | 13 | `battle cry` | Accorder Paladin |
| 179 | 13 | `cast target instant or sorcery card …` | Arcane Heist |
| 180 | 13 | `cast this spell only during combat …` | Aleatory |
| 181 | 13 | `choose a color` | Addle |
| 182 | 13 | `draft this card face up` | Agent of Acquisitions |
| 183 | 13 | `eerie — whenever an enchantment you …` | Balemurk Leech |
| 184 | 13 | `for mirrodin!` | Barbed Batterfist |
| 185 | 13 | `graft N` | Aquastrand Spider |
| 186 | 13 | `if a source would deal damage …` | Battletide Alchemist |
| 187 | 13 | `if at least N <cor> mana …` | Ardenvale Paladin |
| 188 | 13 | `if one or more +N/+N counters …` | Branching Evolution |
| 189 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 190 | 13 | `morph {N}{u}` | Ascending Aven |
| 191 | 13 | `up to N target creatures can't …` | Abandon the Post |
| 192 | 12 | `+N: ~ deals N damage to …` | Angrath, Minotaur Pirate |
| 193 | 12 | `as long as enchanted permanent is …` | Aerial Modification |
| 194 | 12 | `cast this spell as though it …` | Asinine Antics |
| 195 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 196 | 12 | `commander creatures you own have "whenever …` | Agent of the Iron Throne |
| 197 | 12 | `echo {N}{r}` | Avalanche Riders |
| 198 | 12 | `enchanted creature can't attack or block, …` | Arachnus Web |
| 199 | 12 | `enlist` | Aradesh, the Founder |
| 200 | 12 | `equipped creature gets +N/+N for each …` | Blazing Sunsteel |
| 201 | 12 | `gift a card` | Coiling Rebirth |
| 202 | 12 | `if you gained life this turn, …` | Bre of Clan Stoutarm |
| 203 | 12 | `if you would gain life, you …` | Alhammarret's Archive |
| 204 | 12 | `it gets +N/+N until end of …` | Act of Heroism |
| 205 | 12 | `kinship — at the beginning of …` | Ink Dissolver |
| 206 | 12 | `manifest dread` | Abhorrent Oculus |
| 207 | 12 | `melee` | Adriana, Captain of the Guard |
| 208 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 209 | 12 | `phasing` | Breezekeeper |
| 210 | 12 | `play with the top card of …` | Benjamin Sisko, Besieged |
| 211 | 12 | `populate` | Ate-o'-Clock |
| 212 | 12 | `prevent the next x damage that …` | Acolyte's Reward |
| 213 | 12 | `ravenous` | Aberrant |
| 214 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 215 | 12 | `survival — at the beginning of …` | Acrobatic Cheerleader |
| 216 | 12 | `the next time a <cor> source …` | Circle of Protection: Black |
| 217 | 12 | `they have "sacrifice this token: add …` | Birthing Hulk |
| 218 | 12 | `~ loses this ability and becomes …` | Calming Licid |
| 219 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 220 | 11 | `all creatures able to block ~ …` | Breaker of Armies |
| 221 | 11 | `all damage that would be dealt …` | Empyrial Archangel |
| 222 | 11 | `any player may activate this ability` | Excavation |
| 223 | 11 | `as long as ~ is untapped, …` | Archangel of Tithes |
| 224 | 11 | `as ~ enters, choose a color …` | Black Dragon Gate |
| 225 | 11 | `choose a card name` | Ancient Vendetta |
| 226 | 11 | `enchanted creature loses all abilities and …` | Amphibian Downpour |
| 227 | 11 | `if a creature dealt damage this …` | Anger of the Gods |
| 228 | 11 | `if a permanent left the battlefield …` | Aid from the Cowl |
| 229 | 11 | `if it's neither day nor night, …` | Brimstone Vandal |
| 230 | 11 | `if this spell was kicked, it …` | Aggressive Sabotage |
| 231 | 11 | `if you cast this spell during …` | Arrester's Admonition |
| 232 | 11 | `if you do, draw N cards` | Abandon Attachments |
| 233 | 11 | `if you gained N or more …` | Angelic Accord |
| 234 | 11 | `level up {N}` | Caravan Escort |
| 235 | 11 | `manifest the top card of your …` | Fierce Invocation |
| 236 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 237 | 11 | `pay {x}` | Halo Forager |
| 238 | 11 | `put a creature card from your …` | Akul the Unrepentant |
| 239 | 11 | `repartee — whenever you cast an …` | Conciliator's Duelist |
| 240 | 11 | `retrace` | Call the Skybreaker |
| 241 | 11 | `reveal any number of <cor> cards …` | Brine Seer |
| 242 | 11 | `reveal this card as you draft …` | Aether Searcher |
| 243 | 11 | `squad {N}` | Arco-Flagellant |
| 244 | 11 | `that player loses N life` | Ashenmoor Liege |
| 245 | 11 | `tribute N` | Fanatic of Xenagos |
| 246 | 11 | `when that creature dies this turn, …` | A Good Day to Die |
| 247 | 11 | `{N}, exile this card from your …` | Buried Treasure |
| 248 | 11 | `{N}, return a land you control …` | Floodbringer |
| 249 | 11 | `~ becomes a N/N <cor> <tipo> …` | Chronatog Totem |
| 250 | 11 | `~ can't attack unless you control …` | Chief Warg's Company |
| 251 | 11 | `~ deals N damage divided as …` | Amethyst Dragon // Explosive Crystal |
| 252 | 11 | `~ deals damage to target creature …` | Beacon Bolt |
| 253 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 254 | 10 | `change the target of target spell …` | Deflection |
| 255 | 10 | `discover N` | Etali's Favor |
| 256 | 10 | `dredge N` | Dakmor Salvage |
| 257 | 10 | `enchanted creature gets +N/+N for each …` | Alpha Status |
| 258 | 10 | `enchanted creature has "{t}: ~ deals …` | Burning Anger |
| 259 | 10 | `flurry — whenever you cast your …` | Aligned Heart |
| 260 | 10 | `if an opponent controls more lands …` | Claim Jumper |
| 261 | 10 | `if an opponent lost life this …` | Arrogant Outlaw |
| 262 | 10 | `if it was kicked, return target …` | Balduvian Atrocity |
| 263 | 10 | `if you control a <terreno>, you …` | Angelic Favor |
| 264 | 10 | `if you do, search your library …` | Academy Rector |
| 265 | 10 | `if you would draw a card, …` | Abundance |
| 266 | 10 | `madness {N}{b}` | Biting Rain |
| 267 | 10 | `morph {N}{w}` | Aven Liberator |
| 268 | 10 | `partner` | Akiri, Line-Slinger |
| 269 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 270 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 271 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 272 | 10 | `read ahead` | Braids's Frightful Return |
| 273 | 10 | `target creature you control fights target …` | Barroom Brawl |
| 274 | 10 | `training` | Apprentice Sharpshooter |
| 275 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 276 | 10 | `when you next cast an instant …` | Doublecast |
| 277 | 10 | `{N}{b}, exile this card from your …` | Bonebind Orator |
| 278 | 10 | `~ can't be the target of …` | Bartel Runeaxe |
| 279 | 10 | `~ deals x damage divided as …` | Aurelia's Fury |
| 280 | 10 | `~ enters tapped unless a player …` | Abandoned Campground |
| 281 | 10 | `~ enters tapped unless you have …` | Bountiful Promenade |
| 282 | 10 | `~ enters with a shield counter …` | Captain America, Super-Soldier |
| 283 | 9 | `add one mana of any color …` | Artist Alley |
| 284 | 9 | `amplify N` | Aven Warhawk |
| 285 | 9 | `at the beginning of the next …` | Drive to Work |
| 286 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 287 | 9 | `blight N` | Blighted Blackthorn |
| 288 | 9 | `choose target opponent` | Curious Herd |
| 289 | 9 | `cipher` | Call of the Nightwing |
| 290 | 9 | `cohort — {t}, tap an untapped …` | Akoum Flameseeker |
| 291 | 9 | `conspire` | Aethertow |
| 292 | 9 | `create x N/N <cor> <tipo> <tipo> …` | Defenders of Humanity |
| 293 | 9 | `creatures without flying can't block this …` | Destructive Tampering |
| 294 | 9 | `dethrone` | Enraged Revolutionary |
| 295 | 9 | `enchanted creature gets +N/+N and can't …` | Aether Tunnel |
| 296 | 9 | `enchanted creature gets +N/+N as long …` | Bonds of Faith |
| 297 | 9 | `haunt` | Absolver Thrull |
| 298 | 9 | `have ~ deal N damage to …` | Boggart Shenanigans |
| 299 | 9 | `if a creature an opponent controls …` | Garruk, Veiled Butcher |
| 300 | 9 | `if it was kicked, destroy target …` | Benalish Emissary |
| 301 | 9 | `if one or more tokens would …` | Adrix and Nev, Twincasters |
| 302 | 9 | `if you do, create a N/N …` | Ajani's Last Stand |
| 303 | 9 | `if you would draw a card …` | Bard, King of Dale |
| 304 | 9 | `increment` | Ambitious Augmenter |
| 305 | 9 | `ingest` | Benthic Infiltrator |
| 306 | 9 | `it deals damage equal to the …` | Barret Wallace |
| 307 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 308 | 9 | `madness {N}{r}` | Abandon Reason |
| 309 | 9 | `mill N cards, then you may …` | Acolyte of Affliction |
| 310 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 311 | 9 | `opus — whenever you cast an …` | Colorstorm Stallion |
| 312 | 9 | `pay N life` | Ambulatory Edifice |
| 313 | 9 | `rampage N` | Aerathi Berserker |
| 314 | 9 | `remove this card from your deck …` | Amulet of Quoz |
| 315 | 9 | `return the exiled card to the …` | Faceless Butcher |
| 316 | 9 | `storied` | Balin, Loremaster |
| 317 | 9 | `switch target creature's power and toughness …` | About Face |
| 318 | 9 | `those creatures don't untap during their …` | Adverse Conditions |
| 319 | 9 | `umbra armor` | Boar Umbra |
| 320 | 9 | `unearth {N}{b}` | Ashnod's Harvester |
| 321 | 9 | `when you cast this spell, copy …` | Echo Storm |
| 322 | 9 | `when you cycle this card, you …` | Choking Tethers |
| 323 | 9 | `~ has flying as long as …` | Croakid Amphibonaut |
| 324 | 8 | `+N: up to one target creature …` | Garruk, Unleashed |
| 325 | 8 | `all <tipo> have "{N}, sacrifice ~: …` | Acidic Sliver |
| 326 | 8 | `any number of target players each …` | Cabal Conditioning |
| 327 | 8 | `at the beginning of your next …` | Casey Jones, Vigilante |
| 328 | 8 | `change the text of target spell …` | Alter Reality |
| 329 | 8 | `choose an opponent` | Benevolent Offering |
| 330 | 8 | `choose target creature you control and …` | Beastie Beatdown |
| 331 | 8 | `converge — ~ enters with a …` | Crystalline Crawler |
| 332 | 8 | `coven — at the beginning of …` | Candlegrove Witch |
| 333 | 8 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 334 | 8 | `each player shuffles their hand and …` | Day's Undoing |
| 335 | 8 | `echo {N}{g}` | Acridian |
| 336 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 337 | 8 | `enchanted creature can't be blocked by …` | Artifact Ward |
| 338 | 8 | `enchanted land is a N/N <cor> …` | Corrupted Zendikon |
| 339 | 8 | `enchanted permanent can't attack or block, …` | Detention Vortex |
| 340 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 341 | 8 | `have it deal N damage to …` | Aether Charge |
| 342 | 8 | `have ~ become a copy of …` | Artisan of Forms |
| 343 | 8 | `if an opponent controls a <terreno> …` | Cho-Arrim Legate |
| 344 | 8 | `if x is N or more, …` | Banefire |
| 345 | 8 | `if you control a <cor> permanent, …` | Bloodhall Ooze |
| 346 | 8 | `if you do, put N +N/+N …` | Chipper Chopper |
| 347 | 8 | `if you've cast a noncreature spell …` | Alicia Masters, Skilled Sculptor |
| 348 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 349 | 8 | `look at target player's hand` | Clairvoyance |
| 350 | 8 | `morph {N}{g}{g}` | Hystrodon |
| 351 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 352 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 353 | 8 | `plainscycling {N}` | Angel of the Ruins |
| 354 | 8 | `players can't gain life` | Everlasting Torment |
| 355 | 8 | `protection from artifacts` | Infested Roothold |
| 356 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 357 | 8 | `search its controller's graveyard, hand, and …` | Counterbore |
| 358 | 8 | `spells your opponents cast that target …` | Boreal Elemental |
| 359 | 8 | `switch ~'s power and toughness until …` | Aeromoeba |
| 360 | 8 | `target creature gets +N/+N until end …` | Compelled Duel |
| 361 | 8 | `target creature you control gets +N/+N …` | Burrog Barrage |
| 362 | 8 | `target instant or sorcery card in …` | Archmage's Newt |
| 363 | 8 | `target player shuffles up to N …` | Dwell on the Past |
| 364 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 365 | 8 | `you may pay {w}{u}{b}{r}{g} rather than …` | Bringer of Green Zenith's Twilight |
| 366 | 8 | `you may reveal this card from …` | Chancellor of the Annex |
| 367 | 8 | `{t}: ~ deals N damage to …` | Apprentice Sorcerer |
| 368 | 8 | `~ can attack this turn as …` | Dark Maze |
| 369 | 8 | `~ deals damage to that player …` | Ancient Runes |
| 370 | 8 | `~ enters with a number of …` | Bone Devourer |
| 371 | 8 | `~ gets +N/+N for each aura …` | Champion of the Flame |
| 372 | 8 | `~ gets +N/+N for each other …` | Desmond Miles |
| 373 | 7 | `+N: put a +N/+N counter on …` | Ajani, Adversary of Tyrants |
| 374 | 7 | `afterlife N` | Debtors' Transport |
| 375 | 7 | `as ~ enters the battlefield, choose …` | Catch of the Day |
| 376 | 7 | `as ~ enters, choose a card …` | Declaration of Naught |
| 377 | 7 | `attach up to one target <tipo> …` | Amy Rose |
| 378 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 379 | 7 | `cast an instant or sorcery spell …` | Diviner of Mist |
| 380 | 7 | `channel — {N}{g}, discard this card: …` | Bamboo Grove Archer |
| 381 | 7 | `choose a nonland card name` | Academic Probation |
| 382 | 7 | `creatures with power less than ~'s …` | Aura Gnarlid |
| 383 | 7 | `creatures you control get +N/+N and …` | Aardwolf's Advantage |
| 384 | 7 | `demonstrate` | Creative Technique |
| 385 | 7 | `distribute N +N/+N counters among one …` | Abzan Charm |
| 386 | 7 | `each creature card in your graveyard …` | Ashes of the Fallen |
| 387 | 7 | `each player can't cast more than …` | Arcane Laboratory |
| 388 | 7 | `echo {N}` | Extruder |
| 389 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 390 | 7 | `enchanted creature gets +N/+N and is …` | Acquired Mutation |
| 391 | 7 | `enchanted creature has "at the beginning …` | Commander's Authority |
| 392 | 7 | `enchanted creature has "whenever ~ attacks, …` | Animal Friend |
| 393 | 7 | `enchanted permanent doesn't untap during its …` | Coma Veil |
| 394 | 7 | `i — create N N/N <cor> …` | Avengers: Under Siege |
| 395 | 7 | `i — search your library for …` | Boseiju Reaches Skyward // Branch of Boseiju |
| 396 | 7 | `i — ~ deals N damage …` | Battle of Frost and Fire |
| 397 | 7 | `if that player has N or …` | Ebony Owl Netsuke |
| 398 | 7 | `if this spell was kicked, that …` | Explosive Growth |
| 399 | 7 | `if you attacked this turn, create …` | Fire Nation Raider |
| 400 | 7 | `if you attacked with creatures with …` | Battle Cry Goblin |

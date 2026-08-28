# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-24T21:01:57.524+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 9179 (27.4%)
- Não jogáveis: 24339 (72.6%)
- Travadas com trecho de texto: 18160 · sem trecho, só com motivo: 6179
- Tempo de importação: 12.3s
- SQLite gerado: 91.1 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 9179 | 27.4% |
| Pauper | 10791 | 5096 | 47.2% |
| Standard | 4885 | 1155 | 23.6% |
| Modern | 22447 | 6931 | 30.9% |
| Comuns e incomuns | 20908 | 7654 | 36.6% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2388 | 609 | 380 | 1556 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 1775 | 236 | 326 | 1025 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 731 | 150 | 89 | 428 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Pôr e tirar marcadores | 647 | 142 | 171 | 466 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 5 | Redução e aumento de custo de lançamento | 459 | 115 | 114 | 335 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 6 | Quantidade não reconhecida | 423 | 93 | 59 | 269 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Aberrant Manawurm |
| 7 | Entra virado, entra com marcadores, substituição de entrada | 415 | 92 | 70 | 271 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 8 | Causar dano | 391 | 119 | 55 | 278 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 9 | Sacrificar e descartar | 337 | 65 | 48 | 201 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 10 | Modo: escolha uma ou mais opções | 196 | 23 | 48 | 122 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 11 | Exilar | 171 | 41 | 27 | 142 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 12 | Não pode bloquear nem atacar até o fim do turno | 164 | 85 | 23 | 132 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 13 | Devolver do cemitério para a mão ou para o campo | 154 | 26 | 27 | 102 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 14 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 152 | 26 | 40 | 85 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 15 | Buscar na biblioteca e pôr direto no campo | 147 | 13 | 21 | 95 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 16 | Scry, surveil, moer | 137 | 39 | 37 | 111 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Acolyte of Affliction |
| 17 | Mana de qualquer cor | 95 | 14 | 19 | 59 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 18 | Pump ou debuff de massa | 90 | 19 | 16 | 66 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 19 | Buscar na biblioteca e pôr na mão | 76 | 6 | 9 | 62 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | Ajani's Aid |
| 20 | Pump em alvo somado a palavra-chave, até o fim do turno | 73 | 30 | 14 | 52 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 21 | Virar e desvirar | 65 | 18 | 7 | 49 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Ahn-Crop Champion |
| 22 | Ganhar controle de permanente | 10 | 3 | 2 | 9 | 'Effect::GainControl { duration }' | Evil's Thrall |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 802 | 350 | 78 | 560 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 539 | 227 | 45 | 377 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 419 | 111 | 90 | 331 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (com fonte, do próximo N, this turn) | 308 | 156 | 5 | 155 | sabor "total e contínuo" ('PreventAllDamage'/'PreventCombatDamage'/'PreventNoncombatDamage') já compila (24/08/2026) — falta escopo de FONTE ("by artifact sources"), escudo com QUANTIDADE ("prevent the next N damage", precisa de estado que decrementa) e efeito CONTÍNUO TEMPORÁRIO criado por mágica ("this turn", a maioria de Fog/Darkness/Circle of Protection) | Abuna Acolyte |
| 5 | Revelar cartas (mão, topo da biblioteca) | 307 | 67 | 37 | 226 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 6 | Ficha com corpo que 'TokenSpec' não descreve | 292 | 48 | 79 | 192 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 7 | Escolher tipo ou cor ao entrar no campo | 210 | 26 | 19 | 95 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Addle |
| 8 | Custo de mana ou de ativação não representável | 137 | 35 | 48 | 103 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 9 | Ficha que é cópia de outro permanente | 126 | 0 | 29 | 81 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 10 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 11 | Contadores de energia {E} | 117 | 36 | 0 | 88 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 12 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 13 | Contramágica condicional ("a menos que pague") | 108 | 37 | 4 | 60 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 14 | Cara ou coroa, dados | 106 | 15 | 1 | 40 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 15 | Designações: monarca, iniciativa, bênção da cidade | 106 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 16 | Não desvira no passo de desvirar | 104 | 10 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 17 | Não pode ser contraespelado | 104 | 4 | 21 | 90 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 18 | Regenerar | 94 | 30 | 0 | 36 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 19 | Ataca ou bloqueia se puder, precisa ser bloqueado | 90 | 34 | 9 | 72 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 20 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 21 | Não pode ser bloqueado (estático, permanente) | 34 | 13 | 8 | 21 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Ant-Man, Elusive Avenger |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10947 cartas** (2483 em Pauper, 1559 em Standard, 6871 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 11185 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 400 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 190 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 106 | `pay {N}` | Alistair, the Brigadier |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 5 | 65 | `changeling` | Amoeboid Changeling |
| 6 | 58 | `crew N` | Adventurer's Airship |
| 7 | 52 | `reveal the top N cards of your library` | Adéwalé, Breaker of Chains |
| 8 | 51 | `~ attacks each combat if able` | Akoum Firebird |
| 9 | 49 | `choose one or both —` | Against All Odds |
| 10 | 49 | `prevent the next N damage that would be dealt to any target this turn` | Abuna Acolyte |
| 11 | 49 | `~ enters with x +N/+N counters on it` | Balduvian Hydra |
| 12 | 48 | `you get {e}{e}` | Aether Chaser |
| 13 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 14 | 45 | `start your engines!` | Aether Syphon |
| 15 | 44 | `attach it to target creature you control` | Barbed Bloodletter |
| 16 | 43 | `infect` | Blackcleave Goblin |
| 17 | 42 | `if you do, draw a card` | Academy Raider |
| 18 | 42 | `you may look at the top card of your library any time` | All-You-Can-Eat Buffet |
| 19 | 41 | `proliferate` | Adaptive Sporesinger |
| 20 | 40 | `as ~ enters, choose a color` | Alloy Golem |
| 21 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 22 | 40 | `you may choose not to untap ~ during your untap step` | Amber Prison |
| 23 | 39 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 24 | 39 | `shadow` | Augur il-Vec |
| 25 | 39 | `target creature can't block this turn` | Bola Warrior |
| 26 | 37 | `affinity for artifacts` | Assert Authority |
| 27 | 37 | `amass <tipo> N` | Aven Eternal |
| 28 | 34 | `bushido N` | Araba Mothrider |
| 29 | 34 | `flip a coin` | Boompile |
| 30 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 31 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 32 | 31 | `toxic N` | Annex Sentry |
| 33 | 30 | `~ can block only creatures with flying` | Ascending Aven |
| 34 | 29 | `it can't be regenerated` | Afterlife |
| 35 | 29 | `look at the top card of your library` | Amareth, the Lustrous |
| 36 | 28 | `ascend` | Andúril, Narsil Reforged |
| 37 | 27 | `aftermath` | Appeal // Authority |
| 38 | 27 | `horsemanship` | Barbarian General |
| 39 | 27 | `prevent all combat damage that would be dealt this turn` | Angelsong |
| 40 | 26 | `buyback {N}` | Allay |
| 41 | 26 | `flanking` | Benalish Cavalry |
| 42 | 26 | `wither` | Boggart Ram-Gang |
| 43 | 25 | `creatures your opponents control get -N/-N until end of turn` | Archfiend of Sorrows |
| 44 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 45 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 46 | 24 | `roll a dN` | Ancient Brass Dragon |
| 47 | 24 | `soulbond` | Deadeye Navigator |
| 48 | 24 | `split second` | Angel's Grace |
| 49 | 24 | `station` | Adagia, Windswept Bastion |
| 50 | 24 | `the ring tempts you` | Bilbo, Retired Burglar |
| 51 | 24 | `~ can't attack unless defending player controls an <terreno>` | Armored Galleon |
| 52 | 23 | `exploit` | Colonel Autumn |
| 53 | 23 | `if a player cast N or more spells last turn, transform ~` | Breakneck Rider // Neck Breaker |
| 54 | 23 | `improvise` | Arc Reactor |
| 55 | 23 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 56 | 22 | `evolve` | Adaptive Snapjaw |
| 57 | 22 | `it deals N damage to any target` | Ballista Charger |
| 58 | 22 | `monstrosity N` | Arbor Colossus |
| 59 | 22 | `reveal the top card of your library` | Baneful Omen |
| 60 | 21 | `backup N` | Archpriest of Shadows |
| 61 | 21 | `bloodthirst N` | Battering Wurm |
| 62 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 63 | 21 | `spree` | Caught in the Crossfire |
| 64 | 21 | `venture into the dungeon` | Bar the Gate |
| 65 | 20 | `bargain` | Agatha's Champion |
| 66 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 67 | 20 | `renown N` | Acolyte of the Inferno |
| 68 | 20 | `you control enchanted creature` | Abduction |
| 69 | 20 | `you take the initiative` | Aarakocra Sneak |
| 70 | 19 | `adapt N` | Aeromunculus |
| 71 | 19 | `choose target creature` | Arcbond |
| 72 | 19 | `devour N` | Bloodspore Thrinax |
| 73 | 19 | `job select` | Astrologian's Planisphere |
| 74 | 19 | `living weapon` | Batterbone |
| 75 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 76 | 19 | `modular N` | Arcbound Bruiser |
| 77 | 19 | `vanishing N` | Aven Riftwatcher |
| 78 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 79 | 18 | `firebending N` | Azula, Cunning Usurper |
| 80 | 18 | `if that creature would die this turn, exile it instead` | Agate Assault |
| 81 | 18 | `if this card is in your opening hand, you may begin the game with it on the battlefield` | Leyline Axe |
| 82 | 18 | `incubate N` | Blighted Burgeoning |
| 83 | 18 | `it explores` | Brazen Buccaneers |
| 84 | 18 | `myriad` | Banshee of the Dread Choir |
| 85 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 86 | 18 | `soulshift N` | Body of Jukai |
| 87 | 18 | `target player reveals their hand` | Distress |
| 88 | 17 | `basic landcycling {N}` | Ash Barrens |
| 89 | 17 | `bolster N` | Abzan Advantage |
| 90 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 91 | 17 | `extort` | Basilica Guards |
| 92 | 17 | `fading N` | Ancient Hydra |
| 93 | 17 | `if you do, discard a card` | Abomination of Gudul |
| 94 | 17 | `teamwork N` | Atlantis Attacks |
| 95 | 17 | `they can't be regenerated` | Child of Alara |
| 96 | 17 | `this ability triggers only once each turn` | Basim Ibn Ishaq |
| 97 | 17 | `you get {e}` | Aether Hub |
| 98 | 16 | `add N mana in any combination of colors` | Altar of the Lost |
| 99 | 16 | `affinity for <tipo>` | Angelic Observer |
| 100 | 16 | `assist` | Bloodborn Scoundrels |
| 101 | 16 | `fabricate N` | Accomplished Automaton |
| 102 | 16 | `if ~ was kicked, it enters with N +N/+N counters on it` | Academy Drake |
| 103 | 16 | `look at the top N cards of your library, then put them back in any order` | Aven Fateshaper |
| 104 | 16 | `rebound` | Artful Maneuver |
| 105 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 106 | 15 | `choose N. you may choose the same mode more than once` | Brokers Confluence |
| 107 | 15 | `learn` | Arcane Subtraction |
| 108 | 15 | `offspring {N}` | Bushy Bodyguard |
| 109 | 15 | `persist` | Glen Elendra Archmage |
| 110 | 15 | `sunburst` | Baton of Courage |
| 111 | 15 | `that player discards a card` | Blazing Specter |
| 112 | 15 | `undying` | Butcher Ghoul |
| 113 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 114 | 14 | `banding` | Ayesha Tanaka |
| 115 | 14 | `cast this spell only during the declare attackers step and only if you've been attacked this step` | Assassin's Blade |
| 116 | 14 | `casualty N` | A Little Chat |
| 117 | 14 | `choose one or more —` | Black Market Connections |
| 118 | 14 | `hideaway N` | Cemetery Tampering |
| 119 | 14 | `it connives` | A.I.M. Scientists |
| 120 | 14 | `it has "sacrifice this token: add {c}."` | Awakening Zone |
| 121 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 122 | 14 | `return that card to the battlefield under its owner's control at the beginning of the next end step` | Angel of Condemnation |
| 123 | 14 | `support N` | Aerie Auxiliary |
| 124 | 14 | `take an extra turn after this one` | Alrund's Epiphany |
| 125 | 14 | `this spell costs {N} less to cast if you control a <tipo>` | Academy Journeymage |
| 126 | 14 | `unleash` | Bloodfray Giant |
| 127 | 14 | `you may play an additional land on each of your turns` | Aesi, Tyrant of Gyre Strait |
| 128 | 14 | `~ can't be blocked by more than one creature` | Battlefront Krushok |
| 129 | 13 | `battle cry` | Accorder Paladin |
| 130 | 13 | `choose a color` | Addle |
| 131 | 13 | `choose one. if you control a commander as you cast this spell, you may choose both instead` | Akroma's Will |
| 132 | 13 | `draft this card face up` | Agent of Acquisitions |
| 133 | 13 | `for mirrodin!` | Barbed Batterfist |
| 134 | 13 | `fuse` | Alive // Well |
| 135 | 13 | `graft N` | Aquastrand Spider |
| 136 | 13 | `if ~ would be put into a graveyard from anywhere, exile it instead` | Baithook Angler // Hook-Haunt Drifter |
| 137 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 138 | 13 | `prevent the next N damage that would be dealt to target creature this turn` | Abuna's Chant |
| 139 | 13 | `put a land card from your hand onto the battlefield` | Broken Bond |
| 140 | 13 | `remove N spore counters from ~: create a N/N <cor> saproling creature token` | Deathspore Thallid |
| 141 | 13 | `target creature you control gains protection from the color of your choice until end of turn` | Armored Guardian |
| 142 | 13 | `up to N target creatures can't block this turn` | Abandon the Post |
| 143 | 12 | `any player may activate this ability` | Deadly Designs |
| 144 | 12 | `as long as your devotion to <cor> and <cor> is less than N, ~ isn't a creature` | Athreos, God of Passage |
| 145 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 146 | 12 | `echo {N}{r}` | Avalanche Riders |
| 147 | 12 | `enlist` | Aradesh, the Founder |
| 148 | 12 | `gift a card` | Coiling Rebirth |
| 149 | 12 | `if that spell is countered this way, exile it instead of putting it into its owner's graveyard` | Defabricate |
| 150 | 12 | `kinship — at the beginning of your upkeep, you may look at the top card of your library. if it shares a creature type with ~, you may reveal it. if…` | Ink Dissolver |
| 151 | 12 | `level N` | Builder's Talent |
| 152 | 12 | `manifest dread` | Abhorrent Oculus |
| 153 | 12 | `melee` | Adriana, Captain of the Guard |
| 154 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 155 | 12 | `morph {N}{u}` | Chromeshell Crab |
| 156 | 12 | `phasing` | Breezekeeper |
| 157 | 12 | `play with the top card of your library revealed` | Benjamin Sisko, Besieged |
| 158 | 12 | `populate` | Ate-o'-Clock |
| 159 | 12 | `put target creature on top of its owner's library` | Anchor to the Aether |
| 160 | 12 | `ravenous` | Aberrant |
| 161 | 12 | `return it to the battlefield under its owner's control at the beginning of the next end step` | Abuelo, Ancestral Echo |
| 162 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 163 | 12 | `~ loses this ability and becomes an aura enchantment with enchant creature` | Calming Licid |
| 164 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 165 | 11 | `add N mana of any one color` | Astrolabe |
| 166 | 11 | `choose a card name` | Ancient Vendetta |
| 167 | 11 | `if it's neither day nor night, it becomes day as ~ enters` | Brimstone Vandal |
| 168 | 11 | `level up {N}` | Caravan Escort |
| 169 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 170 | 11 | `pay {x}` | Halo Forager |
| 171 | 11 | `retrace` | Call the Skybreaker |
| 172 | 11 | `reveal any number of <cor> cards in your hand` | Brine Seer |
| 173 | 11 | `squad {N}` | Arco-Flagellant |
| 174 | 11 | `they have "sacrifice this token: add {c}."` | Birthing Hulk |
| 175 | 11 | `tribute N` | Fanatic of Xenagos |
| 176 | 11 | `~ can block an additional creature each combat` | Foriysian Brigade |
| 177 | 10 | `all creatures able to block ~ do so` | Breaker of Armies |
| 178 | 10 | `as long as your devotion to <cor> is less than N, ~ isn't a creature` | Erebos, Bleak-Hearted |
| 179 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 180 | 10 | `choose one that hasn't been chosen —` | Another Night in Vegas |
| 181 | 10 | `create a token that's a copy of ~` | Bloodforged Battle-Axe |
| 182 | 10 | `discover N` | Etali's Favor |
| 183 | 10 | `equipped creature gets +N/+N and has protection from <cor> and from <cor>` | Sword of Body and Mind |
| 184 | 10 | `if a creature dealt damage this way would die this turn, exile it instead` | Anger of the Gods |
| 185 | 10 | `if you do, draw N cards` | Abandon Attachments |
| 186 | 10 | `it deals N damage to target creature` | Barrels of Blasting Jelly |
| 187 | 10 | `look at the top card of target player's library` | Dewdrop Spy |
| 188 | 10 | `madness {N}{b}` | Biting Rain |
| 189 | 10 | `morph {N}{w}` | Aven Liberator |
| 190 | 10 | `partner` | Akiri, Line-Slinger |
| 191 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 192 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 193 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 194 | 10 | `read ahead` | Braids's Frightful Return |
| 195 | 10 | `spend this mana only to cast a creature spell` | Abundant Countryside |
| 196 | 10 | `that player loses N life` | Ashenmoor Liege |
| 197 | 10 | `the next time a <cor> source of your choice would deal damage to you this turn, prevent that damage` | Circle of Protection: Black |
| 198 | 10 | `this spell costs {N} less to cast if it targets a tapped creature` | Ajani's Response |
| 199 | 10 | `training` | Apprentice Sharpshooter |
| 200 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 201 | 10 | `you may cast this spell as though it had flash. if you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes…` | Armor of Thorns |
| 202 | 10 | `~ enters tapped unless a player has N or less life` | Abandoned Campground |
| 203 | 10 | `~ enters tapped unless you have N or more opponents` | Bountiful Promenade |
| 204 | 9 | `amplify N` | Aven Warhawk |
| 205 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 206 | 9 | `blight N` | Blighted Blackthorn |
| 207 | 9 | `choose target opponent` | Curious Herd |
| 208 | 9 | `cipher` | Call of the Nightwing |
| 209 | 9 | `creatures without flying can't block this turn` | Destructive Tampering |
| 210 | 9 | `dethrone` | Enraged Revolutionary |
| 211 | 9 | `dredge N` | Dakmor Salvage |
| 212 | 9 | `enchanted creature can't attack or block, and its activated abilities can't be activated` | Arachnus Web |
| 213 | 9 | `increment` | Ambitious Augmenter |
| 214 | 9 | `ingest` | Benthic Infiltrator |
| 215 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 216 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 217 | 9 | `pay N life` | Ambulatory Edifice |
| 218 | 9 | `put a land card from your hand onto the battlefield tapped` | Arboreal Grazer |
| 219 | 9 | `rampage N` | Aerathi Berserker |
| 220 | 9 | `remove this card from your deck before playing if you're not playing for ante` | Amulet of Quoz |
| 221 | 9 | `storied` | Balin, Loremaster |
| 222 | 9 | `switch target creature's power and toughness until end of turn` | About Face |
| 223 | 9 | `the next time a source of your choice would deal damage to you this turn, prevent that damage` | Bone Mask |
| 224 | 9 | `this spell costs {N} less to cast for each creature card in your graveyard` | Cyan, Vengeful Samurai |
| 225 | 9 | `this spell costs {N} less to cast for each creature in your party` | Coveted Prize |
| 226 | 9 | `~ becomes a N/N <tipo> artifact creature until end of turn` | Chimeric Idol |
| 227 | 9 | `~ enters with a shield counter on it` | Dapper Shieldmate |
| 228 | 8 | `as ~ enters, you may reveal a <terreno> or <terreno> card from your hand. if you don't, ~ enters tapped` | Foreboding Ruins |
| 229 | 8 | `choose an opponent` | Benevolent Offering |
| 230 | 8 | `echo {N}{g}` | Acridian |
| 231 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 232 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 233 | 8 | `haunt` | Absolver Thrull |
| 234 | 8 | `it gets +N/+N until end of turn for each other attacking <tipo>` | Angelic Captain |
| 235 | 8 | `look at target player's hand` | Clairvoyance |
| 236 | 8 | `madness {N}{r}` | Alchemist's Greeting |
| 237 | 8 | `manifest the top card of your library` | Primordial Mist |
| 238 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 239 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 240 | 8 | `players can't gain life` | Everlasting Torment |
| 241 | 8 | `protection from artifacts` | Infested Roothold |
| 242 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 243 | 8 | `switch ~'s power and toughness until end of turn` | Aeromoeba |
| 244 | 8 | `target player shuffles up to N target cards from their graveyard into their library` | Dwell on the Past |
| 245 | 8 | `those creatures don't untap during their controller's next untap step` | Adverse Conditions |
| 246 | 8 | `umbra armor` | Boar Umbra |
| 247 | 8 | `unearth {N}{b}` | Ashnod's Harvester |
| 248 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 249 | 8 | `~ can attack this turn as though it didn't have defender` | Dark Maze |
| 250 | 8 | `~ deals N damage divided as you choose among one or N targets` | Arc Mage |
| 251 | 8 | `~ enters tapped. as it enters, choose a color` | Big Apple, 3 a.m. |
| 252 | 7 | `+N: create a N/N <cor> <tipo> creature token` | Chandra, Gremlin Wrangler |
| 253 | 7 | `afterlife N` | Debtors' Transport |
| 254 | 7 | `attach ~ to it` | Cloak and Dagger |
| 255 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 256 | 7 | `choose a nonland card name` | Academic Probation |
| 257 | 7 | `conspire` | Barkshell Blessing |
| 258 | 7 | `converge — ~ enters with a +N/+N counter on it for each color of mana spent to cast it` | Crystalline Crawler |
| 259 | 7 | `create a token that's a copy of target creature you control` | Cackling Counterpart |
| 260 | 7 | `create x N/N <cor> <tipo> creature tokens` | An Unexpected Party // At the Door |
| 261 | 7 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 262 | 7 | `demonstrate` | Creative Technique |
| 263 | 7 | `echo {N}` | Extruder |
| 264 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 265 | 7 | `it deals N damage to target creature an opponent controls` | Blood Spatter Analysis |
| 266 | 7 | `jump-start` | Chemister's Insight |
| 267 | 7 | `look at target opponent's hand` | Deep-Cavern Bat |
| 268 | 7 | `morph {N}{b}` | Aphetto Exterminator |
| 269 | 7 | `morph {N}{g}{g}` | Hystrodon |
| 270 | 7 | `morph {N}{r}` | Ainok Tracker |
| 271 | 7 | `morph {u}` | Aphetto Alchemist |
| 272 | 7 | `mountaincycling {N}` | Bedhead Beastie |
| 273 | 7 | `pay {b}` | Drainpipe Vermin |
| 274 | 7 | `pay {w}` | Haazda Snare Squad |
| 275 | 7 | `plainscycling {N}` | Angel of the Ruins |
| 276 | 7 | `put a creature card from your hand onto the battlefield` | Akul the Unrepentant |
| 277 | 7 | `return the exiled card to the battlefield under its owner's control` | Faceless Butcher |
| 278 | 7 | `target creature deals damage to itself equal to its power` | Cut Propulsion |
| 279 | 7 | `target instant or sorcery card in your graveyard gains flashback until end of turn` | Archmage's Newt |
| 280 | 7 | `target land becomes the basic land type of your choice until end of turn` | Dream Thrush |
| 281 | 7 | `this spell costs {N} less to cast for each instant and sorcery card in your graveyard` | Bedlam Reveler |
| 282 | 7 | `tiered` | Cloud's Limit Break |
| 283 | 7 | `you may have ~ assign its combat damage as though it weren't blocked` | Deathcoil Wurm |
| 284 | 7 | `you may play lands from your graveyard` | Ancient Greenwarden |
| 285 | 7 | `~ becomes the creature type of your choice until end of turn` | Mistform Dreamer |
| 286 | 7 | `~ deals N damage divided as you choose among any number of targets` | Amethyst Dragon // Explosive Crystal |
| 287 | 7 | `~ deals damage equal to the sacrificed creature's power to any target` | Airdrop Condor |
| 288 | 7 | `~ gains protection from the color of your choice until end of turn` | Cartel Aristocrat |
| 289 | 6 | `affinity for <terreno>` | Dross Golem |
| 290 | 6 | `as ~ enters, choose a nonland card name` | Meddling Mage |
| 291 | 6 | `as ~ enters, you may reveal a <tipo> card from your hand. if you don't, ~ enters tapped` | Ancient Amphitheater |
| 292 | 6 | `attach ~ to target creature you control` | Cranial Plating |
| 293 | 6 | `bestow {N}{b}` | Baleful Eidolon |
| 294 | 6 | `cast this spell as though it had flash if you pay {N} more to cast it` | Asinine Antics |
| 295 | 6 | `choose up to one —` | Biblioplex Tomekeeper |
| 296 | 6 | `creatures with power less than ~'s power can't block it` | Aura Gnarlid |
| 297 | 6 | `cumulative upkeep {u}` | Arnjlot's Ascent |
| 298 | 6 | `dash {N}{b}` | Alesha's Vanguard |
| 299 | 6 | `each creature you control assigns combat damage equal to its toughness rather than its power` | Assault Formation |
| 300 | 6 | `each player shuffles their hand and graveyard into their library, then draws N cards` | Day's Undoing |
| 301 | 6 | `enchanted creature gets +N/+N and is goaded` | Acquired Mutation |
| 302 | 6 | `enchanted permanent can't attack or block, and its activated abilities can't be activated` | Detention Vortex |
| 303 | 6 | `gift a tapped <tipo>` | Into the Flood Maw |
| 304 | 6 | `if an opponent controls a <terreno> and you control a <terreno>, you may cast this spell without paying its mana cost` | Cho-Arrim Legate |
| 305 | 6 | `if damage would be dealt to ~, prevent that damage. remove a +N/+N counter from ~` | Phantom Centaur |
| 306 | 6 | `if you would gain life, you gain that much life plus N instead` | Angel of Vitality |
| 307 | 6 | `if you would gain life, you gain twice that much life instead` | Alhammarret's Archive |
| 308 | 6 | `islandcycling {N}` | Daggermaw Megalodon |
| 309 | 6 | `it deals N damage to target player or planeswalker` | Font of Ire |
| 310 | 6 | `it gets +N/+N until end of turn for each creature blocking it` | Berserk Murlodont |
| 311 | 6 | `look at the top N cards of target player's library` | Dimir Charm |
| 312 | 6 | `morph {N}{u}{u}` | Brine Elemental |
| 313 | 6 | `pay {N}{r}` | Akoum Stonewaker |
| 314 | 6 | `pay {g}` | Bog-Strider Ash |
| 315 | 6 | `play an additional land this turn` | Beanstalk Wurm // Plant Beans |
| 316 | 6 | `provoke` | Brontotherium |
| 317 | 6 | `reveal cards from the top of your library until you reveal a creature card` | Amplifire |
| 318 | 6 | `spend this mana only to cast an instant or sorcery spell` | Curious Homunculus // Voracious Reader |
| 319 | 6 | `suspend N—{g}` | Crashing Footfalls |
| 320 | 6 | `target creature an opponent controls can't block this turn` | Arena Athlete |
| 321 | 6 | `target creature blocks ~ this turn if able` | Maraleaf Rider |
| 322 | 6 | `target creature has base power and toughness N/N until end of turn` | Diminish |
| 323 | 6 | `target creature you control fights target creature you don't control` | Bushwhack |
| 324 | 6 | `that player draws an additional card` | Dictate of Kruphix |
| 325 | 6 | `you get {e}{e}{e}{e}` | Aethertorch Renegade |
| 326 | 6 | `you get {tk}, then you may put a sticker on a nonland permanent you own` | Aerialephant |
| 327 | 6 | `your opponents can't gain life` | Archfiend of Despair |
| 328 | 6 | `~ becomes a N/N <cor> and <cor> <tipo> artifact creature with flying until end of turn` | Atarka Monument |
| 329 | 6 | `~ can't be blocked except by N or more creatures` | Guile |
| 330 | 6 | `~ enters with a +N/+N counter on it if you attacked this turn` | Cruel Administrator |
| 331 | 6 | `~ enters with x charge counters on it` | Astral Cornucopia |
| 332 | 6 | `~ gets +N/+N for each aura attached to it` | Evershrike |
| 333 | 5 | `<cor> legendary creatures you control have "bands with other legendary creatures."` | Adventurers' Guildhouse |
| 334 | 5 | `<tipo> offering` | Patron of the Akki |
| 335 | 5 | `all creatures able to block target creature this turn do so` | Alluring Scent |
| 336 | 5 | `as ~ enters, choose a card name` | Declaration of Naught |
| 337 | 5 | `as ~ enters, choose a color other than <cor>` | Black Dragon Gate |
| 338 | 5 | `as ~ enters, choose a player` | Handcuffs |
| 339 | 5 | `as ~ enters, choose a word` | Bicycle Elemental |
| 340 | 5 | `bestow {N}{r}` | Everflame Eidolon |
| 341 | 5 | `bestow {N}{u}` | Flitterstep Eidolon |
| 342 | 5 | `cast this spell only during combat before blockers are declared` | Blaze of Glory |
| 343 | 5 | `cast this spell only during the declare blockers step` | Choking Vines |
| 344 | 5 | `choose another player` | Double Cross |
| 345 | 5 | `choose one that hasn't been chosen this turn —` | Breeches, Eager Pillager |
| 346 | 5 | `choose up to N {p} worth of modes` | Season of Gathering |
| 347 | 5 | `commander enchantment` | Taught by Bruce Tarl |
| 348 | 5 | `cumulative upkeep—pay N life` | Dystopia |
| 349 | 5 | `detain target creature an opponent controls` | Azorius Arrester |
| 350 | 5 | `disguise {N}{w}` | Defenestrated Phantom |
| 351 | 5 | `each player can't cast more than one spell each turn` | Arcane Laboratory |
| 352 | 5 | `enchanted creature can't be blocked by <cor> creatures` | Black Scarab |
| 353 | 5 | `enchanted creature has "{t}: ~ deals N damage to any target."` | Fire Whip |
| 354 | 5 | `enchanted creature has protection from <cor>. this effect doesn't remove ~` | Black Ward |
| 355 | 5 | `enchanted land has "{t}: add N mana of any one color."` | Gift of Paradise |
| 356 | 5 | `enchanted permanent doesn't untap during its controller's untap step` | Coma Veil |
| 357 | 5 | `escalate {N}` | Blessed Alliance |
| 358 | 5 | `escape—{N}{b}, exile N other cards from your graveyard` | Fruit of Tizerus |
| 359 | 5 | `for each player, choose friend or foe` | Khorvath's Fury |
| 360 | 5 | `freerunning {N}{b}` | Brotherhood Ambushers |
| 361 | 5 | `have it deal damage equal to its power to target creature` | Laccolith Grunt |
| 362 | 5 | `have target creature get -N/-N until end of turn` | Blightcaster |
| 363 | 5 | `i — scry N` | Era of Enlightenment // Hand of Enlightenment |
| 364 | 5 | `if a <cor> source would deal damage to you, prevent N of that damage` | Sphere of Duty |
| 365 | 5 | `if a creature an opponent controls would die, exile it instead` | Garruk, Veiled Butcher |
| 366 | 5 | `if at least N <cor> mana was spent to cast this spell, ~ enters with a +N/+N counter on it` | Ardenvale Paladin |
| 367 | 5 | `if it's not your turn, you may exile a <cor> card from your hand rather than pay this spell's mana cost` | Force of Despair |
| 368 | 5 | `if you control N or more other lands, ~ enters tapped` | Cave of the Frost Dragon |
| 369 | 5 | `if you control a <terreno>, you may tap an untapped creature you control rather than pay this spell's mana cost` | Angelic Favor |
| 370 | 5 | `if you control a commander, you may cast this spell without paying its mana cost` | Deadly Rollick |
| 371 | 5 | `if you do, create a N/N <cor> <tipo> creature token` | Boneclad Necromancer |
| 372 | 5 | `if you do, you gain N life` | Carrion Imp |
| 373 | 5 | `if ~ was kicked, it enters with a +N/+N counter on it` | Ardent Soldier |
| 374 | 5 | `it deals N damage to each creature and each player` | Bloodfire Colossus |
| 375 | 5 | `it endures N` | Dusyut Earthcarver |
| 376 | 5 | `it fights up to one target creature you don't control` | Apex Altisaur |
| 377 | 5 | `its controller creates a N/N <cor> <tipo> creature token` | Beast Within |
| 378 | 5 | `its controller creates a N/N <cor> <tipo> creature token with flying` | Angelic Ascension |
| 379 | 5 | `look at the top x cards of your library` | Flash of Insight |
| 380 | 5 | `megamorph {N}{u}` | Dirgur Nemesis |
| 381 | 5 | `morph {N}` | Proteus Machine |
| 382 | 5 | `multikicker {N}` | Batroc the Leaper |
| 383 | 5 | `mutate {N}{u}` | Archipelagore |
| 384 | 5 | `one or more target creatures become <cor> until end of turn` | Dwarven Song |
| 385 | 5 | `poison tolerance +N` | Burn the Phyresis |
| 386 | 5 | `prevent all combat damage that would be dealt by target creature this turn` | Fend Off |
| 387 | 5 | `protection from <cor> and from <cor>` | Animar, Soul of Elements |
| 388 | 5 | `prowl {N}{b}` | Auntie's Snitch |
| 389 | 5 | `put a card an opponent owns from exile into that player's graveyard` | Mind Raker |
| 390 | 5 | `reconfigure {N}` | Armguard Familiar |
| 391 | 5 | `ripple N` | Surging Aether |
| 392 | 5 | `roll N dN and choose one result` | Arcane Endeavor |
| 393 | 5 | `spell commander` | Clear, the Mind |
| 394 | 5 | `suspend N—{N}{u}` | Deep-Sea Kraken |
| 395 | 5 | `suspend N—{w}` | Heroes Remembered |
| 396 | 5 | `swampcycling {N}` | Bebop, Warthog Warrior |
| 397 | 5 | `target creature attacks this turn if able` | Boiling Blood |
| 398 | 5 | `target creature can't be regenerated this turn` | Furnace Brood |
| 399 | 5 | `target creature can't block ~ this turn` | Duct Crawler |
| 400 | 5 | `target creature loses flying until end of turn` | Adarkar Windform |

### Por começo de frase (6 primeiras palavras, 7618 distintos)

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 235 | `look at the top N cards …` | Accumulate Wisdom |
| 2 | 195 | `this spell costs {N} less to …` | Academy Journeymage |
| 3 | 106 | `pay {N}` | Alistair, the Brigadier |
| 4 | 84 | `this spell can't be countered` | Abrupt Decay |
| 5 | 82 | `spend this mana only to cast …` | Abstract Paintmage |
| 6 | 79 | `prevent the next N damage that …` | Abuna Acolyte |
| 7 | 69 | `prevent all combat damage that would …` | Angelsong |
| 8 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 9 | 65 | `changeling` | Amoeboid Changeling |
| 10 | 64 | `~ enters with x +N/+N counters …` | Academy Elite |
| 11 | 63 | `create a token that's a copy …` | Anikthea, Hand of Erebos |
| 12 | 58 | `crew N` | Adventurer's Airship |
| 13 | 58 | `reveal the top N cards of …` | Adéwalé, Breaker of Chains |
| 14 | 57 | `if you control N or more …` | Agent of Treachery |
| 15 | 56 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 16 | 51 | `~ attacks each combat if able` | Akoum Firebird |
| 17 | 49 | `choose one or both —` | Against All Odds |
| 18 | 48 | `you get {e}{e}` | Aether Chaser |
| 19 | 47 | `look at the top card of …` | Amareth, the Lustrous |
| 20 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 21 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 22 | 46 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 23 | 45 | `start your engines!` | Aether Syphon |
| 24 | 44 | `attach it to target creature you …` | Barbed Bloodletter |
| 25 | 44 | `create x N/N <cor> <tipo> creature …` | Aang and Katara |
| 26 | 43 | `infect` | Blackcleave Goblin |
| 27 | 43 | `it deals N damage to target …` | Annie Joins Up |
| 28 | 43 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 29 | 42 | `if you do, draw a card` | Academy Raider |
| 30 | 42 | `you may choose not to untap …` | Amber Prison |
| 31 | 42 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 32 | 42 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 33 | 41 | `enchanted creature doesn't untap during its …` | Apathy |
| 34 | 41 | `proliferate` | Adaptive Sporesinger |
| 35 | 40 | `as ~ enters, choose a color` | Alloy Golem |
| 36 | 40 | `search your library and/or graveyard for …` | Ajani's Aid |
| 37 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 38 | 39 | `prevent all damage that would be …` | Al-abara's Carpet |
| 39 | 39 | `shadow` | Augur il-Vec |
| 40 | 39 | `target creature can't block this turn` | Bola Warrior |
| 41 | 37 | `affinity for artifacts` | Assert Authority |
| 42 | 37 | `amass <tipo> N` | Aven Eternal |
| 43 | 35 | `it deals N damage to each …` | Battle-Scarred Goblin |
| 44 | 35 | `~ becomes a N/N <cor> and …` | Atarka Monument |
| 45 | 34 | `bushido N` | Araba Mothrider |
| 46 | 34 | `enchanted creature gets +N/+N and has …` | Agility |
| 47 | 34 | `flip a coin` | Boompile |
| 48 | 33 | `~ gets +N/+N as long as …` | Angrath's Ambusher |
| 49 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 50 | 32 | `it gets +N/+N until end of …` | Act of Heroism |
| 51 | 31 | `if a creature died this turn, …` | Bulette |
| 52 | 31 | `toxic N` | Annex Sentry |
| 53 | 31 | `~ can't attack unless defending player …` | Armored Galleon |
| 54 | 30 | `as long as there are N …` | Bloodcurdler |
| 55 | 30 | `if ~ was kicked, it enters …` | Academy Drake |
| 56 | 30 | `~ can block only creatures with …` | Ascending Aven |
| 57 | 29 | `it can't be regenerated` | Afterlife |
| 58 | 29 | `look at the top x cards …` | Consult the Star Charts |
| 59 | 28 | `ascend` | Andúril, Narsil Reforged |
| 60 | 28 | `it deals N damage to any …` | Ballista Charger |
| 61 | 28 | `it deals damage equal to its …` | Aerie Ouphes |
| 62 | 27 | `aftermath` | Appeal // Authority |
| 63 | 27 | `creatures your opponents control get -N/-N …` | Archfiend of Sorrows |
| 64 | 27 | `horsemanship` | Barbarian General |
| 65 | 27 | `reveal the top card of your …` | Ad Nauseam |
| 66 | 27 | `~ deals N damage divided as …` | Aerial Volley |
| 67 | 26 | `buyback {N}` | Allay |
| 68 | 26 | `flanking` | Benalish Cavalry |
| 69 | 26 | `reveal cards from the top of …` | Amplifire |
| 70 | 26 | `wither` | Boggart Ram-Gang |
| 71 | 26 | `you may exert ~ as it …` | Ahn-Crop Champion |
| 72 | 25 | `if this card is in your …` | Gemstone Caverns |
| 73 | 25 | `if you control a creature with …` | Baird, Argivian Recruiter |
| 74 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 75 | 24 | `if a player cast N or …` | Breakneck Rider // Neck Breaker |
| 76 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 77 | 24 | `roll a dN` | Ancient Brass Dragon |
| 78 | 24 | `soulbond` | Deadeye Navigator |
| 79 | 24 | `split second` | Angel's Grace |
| 80 | 24 | `station` | Adagia, Windswept Bastion |
| 81 | 24 | `the ring tempts you` | Bilbo, Retired Burglar |
| 82 | 23 | `as ~ enters, you may reveal …` | Ancient Amphitheater |
| 83 | 23 | `exploit` | Colonel Autumn |
| 84 | 23 | `improvise` | Arc Reactor |
| 85 | 23 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 86 | 23 | `put a land card from your …` | Arboreal Grazer |
| 87 | 23 | `return that card to the battlefield …` | Angel of Condemnation |
| 88 | 22 | `as long as your devotion to …` | Athreos, God of Passage |
| 89 | 22 | `cast this spell only during the …` | Assassin's Blade |
| 90 | 22 | `evolve` | Adaptive Snapjaw |
| 91 | 22 | `monstrosity N` | Arbor Colossus |
| 92 | 22 | `return it to the battlefield under …` | Abuelo, Ancestral Echo |
| 93 | 22 | `search your library for up to …` | Celebrate the Harvest |
| 94 | 22 | `the next time a source of …` | Beacon of Destiny |
| 95 | 21 | `backup N` | Archpriest of Shadows |
| 96 | 21 | `bloodthirst N` | Battering Wurm |
| 97 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 98 | 21 | `if damage would be dealt to …` | Angel of Suffering |
| 99 | 21 | `spree` | Caught in the Crossfire |
| 100 | 21 | `venture into the dungeon` | Bar the Gate |
| 101 | 20 | `bargain` | Agatha's Champion |
| 102 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 103 | 20 | `renown N` | Acolyte of the Inferno |
| 104 | 20 | `this spell costs {x} less to …` | Cavern-Hoard Dragon |
| 105 | 20 | `you control enchanted creature` | Abduction |
| 106 | 20 | `you take the initiative` | Aarakocra Sneak |
| 107 | 19 | `adapt N` | Aeromunculus |
| 108 | 19 | `add N mana in any combination …` | Altar of the Lost |
| 109 | 19 | `add x mana of any one …` | Accomplished Alchemist |
| 110 | 19 | `choose target creature` | Arcbond |
| 111 | 19 | `devour N` | Bloodspore Thrinax |
| 112 | 19 | `inspired — whenever ~ becomes untapped, …` | Aerie Worshippers |
| 113 | 19 | `job select` | Astrologian's Planisphere |
| 114 | 19 | `living weapon` | Batterbone |
| 115 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 116 | 19 | `modular N` | Arcbound Bruiser |
| 117 | 19 | `this ability costs {N} less to …` | Battlefield Butcher |
| 118 | 19 | `vanishing N` | Aven Riftwatcher |
| 119 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 120 | 18 | `choose one that hasn't been chosen …` | Another Night in Vegas |
| 121 | 18 | `firebending N` | Azula, Cunning Usurper |
| 122 | 18 | `if that creature would die this …` | Agate Assault |
| 123 | 18 | `if that spell is countered this …` | Defabricate |
| 124 | 18 | `incubate N` | Blighted Burgeoning |
| 125 | 18 | `it explores` | Brazen Buccaneers |
| 126 | 18 | `myriad` | Banshee of the Dread Choir |
| 127 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 128 | 18 | `soulshift N` | Body of Jukai |
| 129 | 18 | `target player reveals their hand` | Distress |
| 130 | 18 | `~ enters with N +N/+N counters …` | Ancient Imperiosaur |
| 131 | 17 | `+N: create a N/N <cor> <tipo> …` | Archangel Elspeth |
| 132 | 17 | `basic landcycling {N}` | Ash Barrens |
| 133 | 17 | `bolster N` | Abzan Advantage |
| 134 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 135 | 17 | `extort` | Basilica Guards |
| 136 | 17 | `fading N` | Ancient Hydra |
| 137 | 17 | `if you do, discard a card` | Abomination of Gudul |
| 138 | 17 | `target creature gets +N/+N and gains …` | Abnormal Endurance |
| 139 | 17 | `teamwork N` | Atlantis Attacks |
| 140 | 17 | `they can't be regenerated` | Child of Alara |
| 141 | 17 | `this ability triggers only once each …` | Basim Ibn Ishaq |
| 142 | 17 | `you get {e}` | Aether Hub |
| 143 | 17 | `~ can't attack or block unless …` | Bast, Panther Goddess |
| 144 | 17 | `~ deals damage equal to the …` | Airdrop Condor |
| 145 | 16 | `affinity for <tipo>` | Angelic Observer |
| 146 | 16 | `assist` | Bloodborn Scoundrels |
| 147 | 16 | `fabricate N` | Accomplished Automaton |
| 148 | 16 | `rebound` | Artful Maneuver |
| 149 | 16 | `remove N spore counters from ~: …` | Deathspore Thallid |
| 150 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 151 | 16 | `~ can block an additional creature …` | Anurid Swarmsnapper |
| 152 | 15 | `choose N. you may choose the …` | Brokers Confluence |
| 153 | 15 | `choose one. if you control a …` | Akroma's Will |
| 154 | 15 | `i — create a N/N <cor> …` | Battle for Bretagard |
| 155 | 15 | `if ~ would be put into …` | Baithook Angler // Hook-Haunt Drifter |
| 156 | 15 | `imprint — when ~ enters, you …` | Chrome Mox |
| 157 | 15 | `it deals that much damage to …` | Balefire Dragon |
| 158 | 15 | `learn` | Arcane Subtraction |
| 159 | 15 | `offspring {N}` | Bushy Bodyguard |
| 160 | 15 | `once during each of your turns, …` | Cramped Vents // Access Maze |
| 161 | 15 | `persist` | Glen Elendra Archmage |
| 162 | 15 | `sunburst` | Baton of Courage |
| 163 | 15 | `target creature you control gains protection …` | Armored Guardian |
| 164 | 15 | `that player discards a card` | Blazing Specter |
| 165 | 15 | `undying` | Butcher Ghoul |
| 166 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 167 | 15 | `you may cast this spell as …` | Armor of Thorns |
| 168 | 15 | `~ can't be blocked as long …` | Bouncing Beebles |
| 169 | 14 | `banding` | Ayesha Tanaka |
| 170 | 14 | `casualty N` | A Little Chat |
| 171 | 14 | `choose one or more —` | Black Market Connections |
| 172 | 14 | `hideaway N` | Cemetery Tampering |
| 173 | 14 | `if this spell was cast from …` | Approach of the Second Sun |
| 174 | 14 | `if you cast it from your …` | Angel of the Dire Hour |
| 175 | 14 | `if ~ is an enchantment, it …` | Hidden Ancients |
| 176 | 14 | `it connives` | A.I.M. Scientists |
| 177 | 14 | `it has "sacrifice this token: add …` | Awakening Zone |
| 178 | 14 | `its controller creates a N/N <cor> …` | Angelic Ascension |
| 179 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 180 | 14 | `rally — whenever ~ or another …` | Chasm Guide |
| 181 | 14 | `support N` | Aerie Auxiliary |
| 182 | 14 | `take an extra turn after this …` | Alrund's Epiphany |
| 183 | 14 | `unleash` | Bloodfray Giant |
| 184 | 14 | `you may cast this card from …` | Ebondeath, Dracolich |
| 185 | 14 | `you may play an additional land …` | Aesi, Tyrant of Gyre Strait |
| 186 | 14 | `~ becomes a N/N <tipo> artifact …` | Chimeric Idol |
| 187 | 14 | `~ can't be blocked by more …` | Battlefront Krushok |
| 188 | 14 | `~ enters tapped. as it enters, …` | Big Apple, 3 a.m. |
| 189 | 13 | `as long as enchanted permanent is …` | Aerial Modification |
| 190 | 13 | `battle cry` | Accorder Paladin |
| 191 | 13 | `cast target instant or sorcery card …` | Arcane Heist |
| 192 | 13 | `cast this spell only during combat …` | Aleatory |
| 193 | 13 | `choose a color` | Addle |
| 194 | 13 | `draft this card face up` | Agent of Acquisitions |
| 195 | 13 | `eerie — whenever an enchantment you …` | Balemurk Leech |
| 196 | 13 | `enchanted creature loses all abilities and …` | Amphibian Downpour |
| 197 | 13 | `for mirrodin!` | Barbed Batterfist |
| 198 | 13 | `fuse` | Alive // Well |
| 199 | 13 | `graft N` | Aquastrand Spider |
| 200 | 13 | `if a source would deal damage …` | Battletide Alchemist |
| 201 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 202 | 13 | `put target creature on top of …` | Anchor to the Aether |
| 203 | 13 | `up to N target creatures can't …` | Abandon the Post |
| 204 | 13 | `~ enters with a number of …` | Bone Devourer |
| 205 | 12 | `+N: ~ deals N damage to …` | Angrath, Minotaur Pirate |
| 206 | 12 | `add N mana of any one …` | Astrolabe |
| 207 | 12 | `any player may activate this ability` | Deadly Designs |
| 208 | 12 | `cast this spell as though it …` | Asinine Antics |
| 209 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 210 | 12 | `commander creatures you own have "whenever …` | Agent of the Iron Throne |
| 211 | 12 | `echo {N}{r}` | Avalanche Riders |
| 212 | 12 | `enchanted creature can't attack or block, …` | Arachnus Web |
| 213 | 12 | `enlist` | Aradesh, the Founder |
| 214 | 12 | `equipped creature gets +N/+N for each …` | Blazing Sunsteel |
| 215 | 12 | `gift a card` | Coiling Rebirth |
| 216 | 12 | `if at least N <cor> mana …` | Ardenvale Paladin |
| 217 | 12 | `if you gained life this turn, …` | Bre of Clan Stoutarm |
| 218 | 12 | `if you would gain life, you …` | Alhammarret's Archive |
| 219 | 12 | `kinship — at the beginning of …` | Ink Dissolver |
| 220 | 12 | `level N` | Builder's Talent |
| 221 | 12 | `manifest dread` | Abhorrent Oculus |
| 222 | 12 | `melee` | Adriana, Captain of the Guard |
| 223 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 224 | 12 | `morph {N}{u}` | Chromeshell Crab |
| 225 | 12 | `phasing` | Breezekeeper |
| 226 | 12 | `play with the top card of …` | Benjamin Sisko, Besieged |
| 227 | 12 | `populate` | Ate-o'-Clock |
| 228 | 12 | `prevent the next x damage that …` | Acolyte's Reward |
| 229 | 12 | `ravenous` | Aberrant |
| 230 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 231 | 12 | `survival — at the beginning of …` | Acrobatic Cheerleader |
| 232 | 12 | `the next N damage that would …` | Carom |
| 233 | 12 | `the next time a <cor> source …` | Circle of Protection: Black |
| 234 | 12 | `~ loses this ability and becomes …` | Calming Licid |
| 235 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 236 | 11 | `all creatures able to block ~ …` | Breaker of Armies |
| 237 | 11 | `all damage that would be dealt …` | Empyrial Archangel |
| 238 | 11 | `as long as ~ is untapped, …` | Archangel of Tithes |
| 239 | 11 | `as ~ enters, choose a color …` | Black Dragon Gate |
| 240 | 11 | `choose a card name` | Ancient Vendetta |
| 241 | 11 | `enchanted creature has "{t}: ~ deals …` | Archery Training |
| 242 | 11 | `if a creature dealt damage this …` | Anger of the Gods |
| 243 | 11 | `if a permanent left the battlefield …` | Aid from the Cowl |
| 244 | 11 | `if it's neither day nor night, …` | Brimstone Vandal |
| 245 | 11 | `if one or more +N/+N counters …` | Branching Evolution |
| 246 | 11 | `if this spell was kicked, it …` | Aggressive Sabotage |
| 247 | 11 | `if you cast this spell during …` | Arrester's Admonition |
| 248 | 11 | `if you gained N or more …` | Angelic Accord |
| 249 | 11 | `level up {N}` | Caravan Escort |
| 250 | 11 | `manifest the top card of your …` | Fierce Invocation |
| 251 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 252 | 11 | `pay {x}` | Halo Forager |
| 253 | 11 | `put a creature card from your …` | Akul the Unrepentant |
| 254 | 11 | `repartee — whenever you cast an …` | Conciliator's Duelist |
| 255 | 11 | `retrace` | Call the Skybreaker |
| 256 | 11 | `reveal any number of <cor> cards …` | Brine Seer |
| 257 | 11 | `reveal this card as you draft …` | Aether Searcher |
| 258 | 11 | `squad {N}` | Arco-Flagellant |
| 259 | 11 | `target creature gets +N/+N until end …` | Compelled Duel |
| 260 | 11 | `they have "sacrifice this token: add …` | Birthing Hulk |
| 261 | 11 | `tribute N` | Fanatic of Xenagos |
| 262 | 11 | `when that creature dies this turn, …` | A Good Day to Die |
| 263 | 11 | `{N}, exile this card from your …` | Buried Treasure |
| 264 | 11 | `{N}, return a land you control …` | Floodbringer |
| 265 | 11 | `~ becomes a N/N <cor> <tipo> …` | Chronatog Totem |
| 266 | 11 | `~ can't attack unless you control …` | Chief Warg's Company |
| 267 | 11 | `~ deals damage to target creature …` | Beacon Bolt |
| 268 | 11 | `~ deals x damage divided as …` | Aurelia's Fury |
| 269 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 270 | 10 | `change the target of target spell …` | Deflection |
| 271 | 10 | `discover N` | Etali's Favor |
| 272 | 10 | `double the number of +N/+N counters …` | Big Mother Mouser |
| 273 | 10 | `enchanted creature gets +N/+N for each …` | Alpha Status |
| 274 | 10 | `flurry — whenever you cast your …` | Aligned Heart |
| 275 | 10 | `if an opponent controls more lands …` | Claim Jumper |
| 276 | 10 | `if an opponent lost life this …` | Arrogant Outlaw |
| 277 | 10 | `if it was kicked, return target …` | Balduvian Atrocity |
| 278 | 10 | `if you control a <terreno>, you …` | Angelic Favor |
| 279 | 10 | `if you do, draw N cards` | Abandon Attachments |
| 280 | 10 | `if you do, search your library …` | Academy Rector |
| 281 | 10 | `if you would draw a card, …` | Abundance |
| 282 | 10 | `madness {N}{b}` | Biting Rain |
| 283 | 10 | `morph {N}{w}` | Aven Liberator |
| 284 | 10 | `partner` | Akiri, Line-Slinger |
| 285 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 286 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 287 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 288 | 10 | `read ahead` | Braids's Frightful Return |
| 289 | 10 | `target creature you control fights target …` | Barroom Brawl |
| 290 | 10 | `that player loses N life` | Ashenmoor Liege |
| 291 | 10 | `training` | Apprentice Sharpshooter |
| 292 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 293 | 10 | `when you next cast an instant …` | Doublecast |
| 294 | 10 | `{N}, {t}, remove a charge counter …` | Conversion Chamber |
| 295 | 10 | `{N}{b}, exile this card from your …` | Bonebind Orator |
| 296 | 10 | `~ can't be the target of …` | Bartel Runeaxe |
| 297 | 10 | `~ enters tapped unless a player …` | Abandoned Campground |
| 298 | 10 | `~ enters tapped unless you have …` | Bountiful Promenade |
| 299 | 10 | `~ enters with a shield counter …` | Captain America, Super-Soldier |
| 300 | 10 | `~ has flying as long as …` | Croakid Amphibonaut |
| 301 | 9 | `+N: up to one target creature …` | Garruk, Unleashed |
| 302 | 9 | `add one mana of any color …` | Artist Alley |
| 303 | 9 | `amplify N` | Aven Warhawk |
| 304 | 9 | `at the beginning of the next …` | Drive to Work |
| 305 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 306 | 9 | `blight N` | Blighted Blackthorn |
| 307 | 9 | `choose target opponent` | Curious Herd |
| 308 | 9 | `cipher` | Call of the Nightwing |
| 309 | 9 | `cohort — {t}, tap an untapped …` | Akoum Flameseeker |
| 310 | 9 | `creatures without flying can't block this …` | Destructive Tampering |
| 311 | 9 | `dethrone` | Enraged Revolutionary |
| 312 | 9 | `dredge N` | Dakmor Salvage |
| 313 | 9 | `enchanted creature gets +N/+N and can't …` | Aether Tunnel |
| 314 | 9 | `enchanted creature gets +N/+N as long …` | Bonds of Faith |
| 315 | 9 | `have ~ deal N damage to …` | Boggart Shenanigans |
| 316 | 9 | `if a creature an opponent controls …` | Garruk, Veiled Butcher |
| 317 | 9 | `if it was kicked, destroy target …` | Benalish Emissary |
| 318 | 9 | `if one or more tokens would …` | Adrix and Nev, Twincasters |
| 319 | 9 | `if you do, create a N/N …` | Ajani's Last Stand |
| 320 | 9 | `if you would draw a card …` | Bard, King of Dale |
| 321 | 9 | `increment` | Ambitious Augmenter |
| 322 | 9 | `ingest` | Benthic Infiltrator |
| 323 | 9 | `it deals damage equal to the …` | Barret Wallace |
| 324 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 325 | 9 | `mill N cards, then you may …` | Acolyte of Affliction |
| 326 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 327 | 9 | `opus — whenever you cast an …` | Colorstorm Stallion |
| 328 | 9 | `pay N life` | Ambulatory Edifice |
| 329 | 9 | `rampage N` | Aerathi Berserker |
| 330 | 9 | `remove this card from your deck …` | Amulet of Quoz |
| 331 | 9 | `storied` | Balin, Loremaster |
| 332 | 9 | `switch target creature's power and toughness …` | About Face |
| 333 | 9 | `those creatures don't untap during their …` | Adverse Conditions |
| 334 | 9 | `when you cast this spell, copy …` | Echo Storm |
| 335 | 9 | `when you cycle this card, you …` | Choking Tethers |
| 336 | 9 | `~ can't be blocked by creatures …` | Ant-Man, Elusive Avenger |
| 337 | 8 | `all <tipo> have "{N}, sacrifice ~: …` | Acidic Sliver |
| 338 | 8 | `any number of target players each …` | Cabal Conditioning |
| 339 | 8 | `at the beginning of your next …` | Casey Jones, Vigilante |
| 340 | 8 | `change the text of target spell …` | Alter Reality |
| 341 | 8 | `choose an opponent` | Benevolent Offering |
| 342 | 8 | `choose target creature you control and …` | Beastie Beatdown |
| 343 | 8 | `converge — ~ enters with a …` | Crystalline Crawler |
| 344 | 8 | `coven — at the beginning of …` | Candlegrove Witch |
| 345 | 8 | `create x N/N <cor> <tipo> <tipo> …` | Defenders of Humanity |
| 346 | 8 | `each player shuffles their hand and …` | Day's Undoing |
| 347 | 8 | `echo {N}{g}` | Acridian |
| 348 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 349 | 8 | `enchanted creature can't be blocked by …` | Artifact Ward |
| 350 | 8 | `enchanted creature has base power and …` | Almost Perfect |
| 351 | 8 | `enchanted land is a N/N <cor> …` | Corrupted Zendikon |
| 352 | 8 | `enchanted permanent can't attack or block, …` | Detention Vortex |
| 353 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 354 | 8 | `haunt` | Absolver Thrull |
| 355 | 8 | `have it deal N damage to …` | Aether Charge |
| 356 | 8 | `have ~ become a copy of …` | Artisan of Forms |
| 357 | 8 | `if an opponent controls a <terreno> …` | Cho-Arrim Legate |
| 358 | 8 | `if you control a <cor> permanent, …` | Bloodhall Ooze |
| 359 | 8 | `if you've cast a noncreature spell …` | Alicia Masters, Skilled Sculptor |
| 360 | 8 | `look at target player's hand` | Clairvoyance |
| 361 | 8 | `madness {N}{r}` | Alchemist's Greeting |
| 362 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 363 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 364 | 8 | `players can't gain life` | Everlasting Torment |
| 365 | 8 | `protection from artifacts` | Infested Roothold |
| 366 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 367 | 8 | `return the exiled card to the …` | Faceless Butcher |
| 368 | 8 | `search its controller's graveyard, hand, and …` | Counterbore |
| 369 | 8 | `spells your opponents cast that target …` | Boreal Elemental |
| 370 | 8 | `switch ~'s power and toughness until …` | Aeromoeba |
| 371 | 8 | `target creature you control gets +N/+N …` | Burrog Barrage |
| 372 | 8 | `target instant or sorcery card in …` | Archmage's Newt |
| 373 | 8 | `target player shuffles up to N …` | Dwell on the Past |
| 374 | 8 | `then if it has N or …` | Heirloom Mirror // Inherited Fiend |
| 375 | 8 | `umbra armor` | Boar Umbra |
| 376 | 8 | `unearth {N}{b}` | Ashnod's Harvester |
| 377 | 8 | `up to N target creatures each …` | Abandon Reason |
| 378 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 379 | 8 | `you may pay {w}{u}{b}{r}{g} rather than …` | Bringer of Green Zenith's Twilight |
| 380 | 8 | `you may reveal this card from …` | Chancellor of the Annex |
| 381 | 8 | `{t}: ~ deals N damage to …` | Apprentice Sorcerer |
| 382 | 8 | `~ can attack this turn as …` | Dark Maze |
| 383 | 8 | `~ gets +N/+N for each aura …` | Champion of the Flame |
| 384 | 8 | `~ gets +N/+N for each other …` | Desmond Miles |
| 385 | 7 | `+N: put a +N/+N counter on …` | Ajani, Adversary of Tyrants |
| 386 | 7 | `afterlife N` | Debtors' Transport |
| 387 | 7 | `as long as ~ has N …` | Ezio, Brash Novice |
| 388 | 7 | `as ~ enters the battlefield, choose …` | Catch of the Day |
| 389 | 7 | `as ~ enters, choose a card …` | Declaration of Naught |
| 390 | 7 | `attach ~ to it` | Cloak and Dagger |
| 391 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 392 | 7 | `cast an instant or sorcery spell …` | Diviner of Mist |
| 393 | 7 | `channel — {N}{g}, discard this card: …` | Bamboo Grove Archer |
| 394 | 7 | `choose a nonland card name` | Academic Probation |
| 395 | 7 | `conspire` | Barkshell Blessing |
| 396 | 7 | `creatures with power less than ~'s …` | Aura Gnarlid |
| 397 | 7 | `creatures you control get +N/+N and …` | Aardwolf's Advantage |
| 398 | 7 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 399 | 7 | `demonstrate` | Creative Technique |
| 400 | 7 | `distribute N +N/+N counters among one …` | Abzan Charm |

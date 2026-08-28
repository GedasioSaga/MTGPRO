# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-24T21:01:57.524+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 9673 (28.9%)
- Não jogáveis: 23845 (71.1%)
- Travadas com trecho de texto: 17742 · sem trecho, só com motivo: 6103
- Tempo de importação: 12.7s
- SQLite gerado: 91.8 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 9673 | 28.9% |
| Pauper | 10791 | 5296 | 49.1% |
| Standard | 4885 | 1213 | 24.8% |
| Modern | 22447 | 7280 | 32.4% |
| Comuns e incomuns | 20908 | 8043 | 38.5% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2278 | 581 | 356 | 1465 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 1781 | 240 | 329 | 1025 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 723 | 144 | 86 | 416 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Pôr e tirar marcadores | 585 | 119 | 166 | 414 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 5 | Redução e aumento de custo de lançamento | 458 | 115 | 114 | 334 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 6 | Quantidade não reconhecida | 411 | 92 | 60 | 264 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Aberrant Manawurm |
| 7 | Entra virado, entra com marcadores, substituição de entrada | 395 | 89 | 67 | 257 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 8 | Causar dano | 385 | 116 | 56 | 274 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 9 | Sacrificar e descartar | 338 | 68 | 49 | 206 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 10 | Modo: escolha uma ou mais opções | 196 | 23 | 48 | 122 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 11 | Exilar | 172 | 41 | 27 | 143 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 12 | Não pode bloquear nem atacar até o fim do turno | 165 | 85 | 24 | 133 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 13 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 152 | 26 | 40 | 85 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 14 | Devolver do cemitério para a mão ou para o campo | 152 | 26 | 26 | 99 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 15 | Scry, surveil, moer | 133 | 36 | 37 | 107 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Acolyte of Affliction |
| 16 | Buscar na biblioteca e pôr direto no campo | 103 | 11 | 16 | 69 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 17 | Mana de qualquer cor | 93 | 13 | 19 | 57 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 18 | Buscar na biblioteca e pôr na mão | 73 | 4 | 8 | 59 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | Ajani's Aid |
| 19 | Pump em alvo somado a palavra-chave, até o fim do turno | 72 | 29 | 14 | 52 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 20 | Pump ou debuff de massa | 65 | 11 | 10 | 43 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 21 | Virar e desvirar | 65 | 18 | 7 | 49 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Ahn-Crop Champion |
| 22 | Ganhar controle de permanente | 9 | 3 | 1 | 8 | 'Effect::GainControl { duration }' | Evil's Thrall |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 805 | 348 | 80 | 563 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 477 | 201 | 47 | 367 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 421 | 111 | 90 | 332 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (com fonte, do próximo N, this turn) | 310 | 156 | 5 | 156 | sabor "total e contínuo" ('PreventAllDamage'/'PreventCombatDamage'/'PreventNoncombatDamage') já compila (24/08/2026) — falta escopo de FONTE ("by artifact sources"), escudo com QUANTIDADE ("prevent the next N damage", precisa de estado que decrementa) e efeito CONTÍNUO TEMPORÁRIO criado por mágica ("this turn", a maioria de Fog/Darkness/Circle of Protection) | Abuna Acolyte |
| 5 | Revelar cartas (mão, topo da biblioteca) | 308 | 67 | 37 | 227 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 6 | Ficha com corpo que 'TokenSpec' não descreve | 285 | 44 | 70 | 185 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 7 | Escolher tipo ou cor ao entrar no campo | 211 | 26 | 19 | 96 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Addle |
| 8 | Custo de mana ou de ativação não representável | 137 | 35 | 48 | 103 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 9 | Ficha que é cópia de outro permanente | 127 | 0 | 29 | 82 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 10 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 11 | Contadores de energia {E} | 118 | 36 | 0 | 89 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 12 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 13 | Contramágica condicional ("a menos que pague") | 108 | 37 | 4 | 60 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 14 | Cara ou coroa, dados | 107 | 15 | 1 | 40 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 15 | Designações: monarca, iniciativa, bênção da cidade | 107 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 16 | Não desvira no passo de desvirar | 106 | 11 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 17 | Não pode ser contraespelado | 104 | 4 | 21 | 90 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 18 | Regenerar | 98 | 33 | 0 | 39 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 19 | Ataca ou bloqueia se puder, precisa ser bloqueado | 91 | 35 | 9 | 73 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 20 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 21 | Não pode ser bloqueado (estático, permanente) | 18 | 5 | 5 | 12 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Ant-Man, Elusive Avenger |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10810 cartas** (2392 em Pauper, 1551 em Standard, 6769 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 11005 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 400 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 191 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 106 | `pay {N}` | Alistair, the Brigadier |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 5 | 65 | `changeling` | Amoeboid Changeling |
| 6 | 60 | `crew N` | Adventurer's Airship |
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
| 20 | 41 | `proliferate` | Adaptive Sporesinger |
| 21 | 40 | `target creature can't block this turn` | Bola Warrior |
| 22 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 23 | 39 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 24 | 37 | `affinity for artifacts` | Assert Authority |
| 25 | 37 | `amass <tipo> N` | Aven Eternal |
| 26 | 34 | `bushido N` | Araba Mothrider |
| 27 | 34 | `flip a coin` | Boompile |
| 28 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 29 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 30 | 32 | `it can't be regenerated` | Afterlife |
| 31 | 31 | `toxic N` | Annex Sentry |
| 32 | 29 | `look at the top card of your library` | Amareth, the Lustrous |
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
| 91 | 17 | `this ability triggers only once each turn` | Basim Ibn Ishaq |
| 92 | 17 | `you get {e}` | Aether Hub |
| 93 | 16 | `affinity for <tipo>` | Angelic Observer |
| 94 | 16 | `assist` | Bloodborn Scoundrels |
| 95 | 16 | `fabricate N` | Accomplished Automaton |
| 96 | 16 | `fuse` | Alive // Well |
| 97 | 16 | `if ~ was kicked, it enters with N +N/+N counters on it` | Academy Drake |
| 98 | 16 | `rebound` | Artful Maneuver |
| 99 | 16 | `return that card to the battlefield under its owner's control at the beginning of the next end step` | Angel of Condemnation |
| 100 | 16 | `undying` | Butcher Ghoul |
| 101 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 102 | 15 | `choose N. you may choose the same mode more than once` | Brokers Confluence |
| 103 | 15 | `learn` | Arcane Subtraction |
| 104 | 15 | `offspring {N}` | Bushy Bodyguard |
| 105 | 15 | `persist` | Glen Elendra Archmage |
| 106 | 15 | `sunburst` | Baton of Courage |
| 107 | 15 | `take an extra turn after this one` | Alrund's Epiphany |
| 108 | 15 | `that player discards a card` | Blazing Specter |
| 109 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 110 | 14 | `banding` | Ayesha Tanaka |
| 111 | 14 | `cast this spell only during the declare attackers step and only if you've been attacked this step` | Assassin's Blade |
| 112 | 14 | `casualty N` | A Little Chat |
| 113 | 14 | `choose one or more —` | Black Market Connections |
| 114 | 14 | `hideaway N` | Cemetery Tampering |
| 115 | 14 | `if ~ would be put into a graveyard from anywhere, exile it instead` | Baithook Angler // Hook-Haunt Drifter |
| 116 | 14 | `it connives` | A.I.M. Scientists |
| 117 | 14 | `it has "sacrifice this token: add {c}."` | Awakening Zone |
| 118 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 119 | 14 | `support N` | Aerie Auxiliary |
| 120 | 14 | `this spell costs {N} less to cast if you control a <tipo>` | Academy Journeymage |
| 121 | 14 | `unleash` | Bloodfray Giant |
| 122 | 14 | `you may play an additional land on each of your turns` | Aesi, Tyrant of Gyre Strait |
| 123 | 13 | `battle cry` | Accorder Paladin |
| 124 | 13 | `choose a color` | Addle |
| 125 | 13 | `choose one. if you control a commander as you cast this spell, you may choose both instead` | Akroma's Will |
| 126 | 13 | `draft this card face up` | Agent of Acquisitions |
| 127 | 13 | `for mirrodin!` | Barbed Batterfist |
| 128 | 13 | `graft N` | Aquastrand Spider |
| 129 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 130 | 13 | `morph {N}{u}` | Ascending Aven |
| 131 | 13 | `prevent the next N damage that would be dealt to target creature this turn` | Abuna's Chant |
| 132 | 13 | `put a land card from your hand onto the battlefield` | Broken Bond |
| 133 | 13 | `target creature you control gains protection from the color of your choice until end of turn` | Armored Guardian |
| 134 | 13 | `up to N target creatures can't block this turn` | Abandon the Post |
| 135 | 12 | `add N mana of any one color` | Astrolabe |
| 136 | 12 | `any player may activate this ability` | Deadly Designs |
| 137 | 12 | `as long as your devotion to <cor> and <cor> is less than N, ~ isn't a creature` | Athreos, God of Passage |
| 138 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 139 | 12 | `echo {N}{r}` | Avalanche Riders |
| 140 | 12 | `enlist` | Aradesh, the Founder |
| 141 | 12 | `gift a card` | Coiling Rebirth |
| 142 | 12 | `if that spell is countered this way, exile it instead of putting it into its owner's graveyard` | Defabricate |
| 143 | 12 | `kinship — at the beginning of your upkeep, you may look at the top card of your library. if it shares a creature type with ~, you may reveal it. if…` | Ink Dissolver |
| 144 | 12 | `level N` | Builder's Talent |
| 145 | 12 | `manifest dread` | Abhorrent Oculus |
| 146 | 12 | `melee` | Adriana, Captain of the Guard |
| 147 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 148 | 12 | `phasing` | Breezekeeper |
| 149 | 12 | `play with the top card of your library revealed` | Benjamin Sisko, Besieged |
| 150 | 12 | `populate` | Ate-o'-Clock |
| 151 | 12 | `ravenous` | Aberrant |
| 152 | 12 | `return it to the battlefield under its owner's control at the beginning of the next end step` | Abuelo, Ancestral Echo |
| 153 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 154 | 12 | `~ loses this ability and becomes an aura enchantment with enchant creature` | Calming Licid |
| 155 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 156 | 11 | `choose a card name` | Ancient Vendetta |
| 157 | 11 | `if it's neither day nor night, it becomes day as ~ enters` | Brimstone Vandal |
| 158 | 11 | `if you do, draw N cards` | Abandon Attachments |
| 159 | 11 | `level up {N}` | Caravan Escort |
| 160 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 161 | 11 | `pay {x}` | Halo Forager |
| 162 | 11 | `retrace` | Call the Skybreaker |
| 163 | 11 | `reveal any number of <cor> cards in your hand` | Brine Seer |
| 164 | 11 | `squad {N}` | Arco-Flagellant |
| 165 | 11 | `that player loses N life` | Ashenmoor Liege |
| 166 | 11 | `they have "sacrifice this token: add {c}."` | Birthing Hulk |
| 167 | 11 | `tribute N` | Fanatic of Xenagos |
| 168 | 11 | `~ can block an additional creature each combat` | Foriysian Brigade |
| 169 | 10 | `all creatures able to block ~ do so` | Breaker of Armies |
| 170 | 10 | `as long as your devotion to <cor> is less than N, ~ isn't a creature` | Erebos, Bleak-Hearted |
| 171 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 172 | 10 | `choose one that hasn't been chosen —` | Another Night in Vegas |
| 173 | 10 | `create a token that's a copy of ~` | Bloodforged Battle-Axe |
| 174 | 10 | `discover N` | Etali's Favor |
| 175 | 10 | `dredge N` | Dakmor Salvage |
| 176 | 10 | `equipped creature gets +N/+N and has protection from <cor> and from <cor>` | Sword of Body and Mind |
| 177 | 10 | `if a creature dealt damage this way would die this turn, exile it instead` | Anger of the Gods |
| 178 | 10 | `it deals N damage to target creature` | Barrels of Blasting Jelly |
| 179 | 10 | `look at the top card of target player's library` | Dewdrop Spy |
| 180 | 10 | `madness {N}{b}` | Biting Rain |
| 181 | 10 | `morph {N}{w}` | Aven Liberator |
| 182 | 10 | `partner` | Akiri, Line-Slinger |
| 183 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 184 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 185 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 186 | 10 | `read ahead` | Braids's Frightful Return |
| 187 | 10 | `spend this mana only to cast a creature spell` | Abundant Countryside |
| 188 | 10 | `the next time a <cor> source of your choice would deal damage to you this turn, prevent that damage` | Circle of Protection: Black |
| 189 | 10 | `this spell costs {N} less to cast if it targets a tapped creature` | Ajani's Response |
| 190 | 10 | `training` | Apprentice Sharpshooter |
| 191 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 192 | 10 | `you may cast this spell as though it had flash. if you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes…` | Armor of Thorns |
| 193 | 10 | `~ enters tapped unless a player has N or less life` | Abandoned Campground |
| 194 | 10 | `~ enters tapped unless you have N or more opponents` | Bountiful Promenade |
| 195 | 9 | `amplify N` | Aven Warhawk |
| 196 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 197 | 9 | `blight N` | Blighted Blackthorn |
| 198 | 9 | `choose target opponent` | Curious Herd |
| 199 | 9 | `cipher` | Call of the Nightwing |
| 200 | 9 | `creatures without flying can't block this turn` | Destructive Tampering |
| 201 | 9 | `dethrone` | Enraged Revolutionary |
| 202 | 9 | `enchanted creature can't attack or block, and its activated abilities can't be activated` | Arachnus Web |
| 203 | 9 | `haunt` | Absolver Thrull |
| 204 | 9 | `increment` | Ambitious Augmenter |
| 205 | 9 | `ingest` | Benthic Infiltrator |
| 206 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 207 | 9 | `madness {N}{r}` | Abandon Reason |
| 208 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 209 | 9 | `pay N life` | Ambulatory Edifice |
| 210 | 9 | `put a land card from your hand onto the battlefield tapped` | Arboreal Grazer |
| 211 | 9 | `rampage N` | Aerathi Berserker |
| 212 | 9 | `remove this card from your deck before playing if you're not playing for ante` | Amulet of Quoz |
| 213 | 9 | `storied` | Balin, Loremaster |
| 214 | 9 | `switch target creature's power and toughness until end of turn` | About Face |
| 215 | 9 | `the next time a source of your choice would deal damage to you this turn, prevent that damage` | Bone Mask |
| 216 | 9 | `this spell costs {N} less to cast for each creature card in your graveyard` | Cyan, Vengeful Samurai |
| 217 | 9 | `this spell costs {N} less to cast for each creature in your party` | Coveted Prize |
| 218 | 9 | `umbra armor` | Boar Umbra |
| 219 | 9 | `unearth {N}{b}` | Ashnod's Harvester |
| 220 | 9 | `~ becomes a N/N <tipo> artifact creature until end of turn` | Chimeric Idol |
| 221 | 9 | `~ enters with a shield counter on it` | Dapper Shieldmate |
| 222 | 8 | `as ~ enters, you may reveal a <terreno> or <terreno> card from your hand. if you don't, ~ enters tapped` | Foreboding Ruins |
| 223 | 8 | `choose an opponent` | Benevolent Offering |
| 224 | 8 | `conspire` | Aethertow |
| 225 | 8 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 226 | 8 | `echo {N}{g}` | Acridian |
| 227 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 228 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 229 | 8 | `it gets +N/+N until end of turn for each other attacking <tipo>` | Angelic Captain |
| 230 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 231 | 8 | `look at target player's hand` | Clairvoyance |
| 232 | 8 | `manifest the top card of your library` | Primordial Mist |
| 233 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 234 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 235 | 8 | `plainscycling {N}` | Angel of the Ruins |
| 236 | 8 | `players can't gain life` | Everlasting Torment |
| 237 | 8 | `protection from artifacts` | Infested Roothold |
| 238 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 239 | 8 | `return the exiled card to the battlefield under its owner's control` | Faceless Butcher |
| 240 | 8 | `switch ~'s power and toughness until end of turn` | Aeromoeba |
| 241 | 8 | `target player shuffles up to N target cards from their graveyard into their library` | Dwell on the Past |
| 242 | 8 | `those creatures don't untap during their controller's next untap step` | Adverse Conditions |
| 243 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 244 | 8 | `~ can attack this turn as though it didn't have defender` | Dark Maze |
| 245 | 8 | `~ enters tapped. as it enters, choose a color` | Big Apple, 3 a.m. |
| 246 | 7 | `+N: create a N/N <cor> <tipo> creature token` | Chandra, Gremlin Wrangler |
| 247 | 7 | `afterlife N` | Debtors' Transport |
| 248 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 249 | 7 | `choose a nonland card name` | Academic Probation |
| 250 | 7 | `converge — ~ enters with a +N/+N counter on it for each color of mana spent to cast it` | Crystalline Crawler |
| 251 | 7 | `create a token that's a copy of target creature you control` | Cackling Counterpart |
| 252 | 7 | `create x N/N <cor> <tipo> creature tokens` | An Unexpected Party // At the Door |
| 253 | 7 | `demonstrate` | Creative Technique |
| 254 | 7 | `echo {N}` | Extruder |
| 255 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 256 | 7 | `it deals N damage to target creature an opponent controls` | Blood Spatter Analysis |
| 257 | 7 | `jump-start` | Chemister's Insight |
| 258 | 7 | `morph {N}{b}` | Aphetto Exterminator |
| 259 | 7 | `morph {N}{g}{g}` | Hystrodon |
| 260 | 7 | `morph {N}{r}` | Ainok Tracker |
| 261 | 7 | `morph {u}` | Aphetto Alchemist |
| 262 | 7 | `mountaincycling {N}` | Bedhead Beastie |
| 263 | 7 | `pay {b}` | Drainpipe Vermin |
| 264 | 7 | `pay {w}` | Haazda Snare Squad |
| 265 | 7 | `put a creature card from your hand onto the battlefield` | Akul the Unrepentant |
| 266 | 7 | `target instant or sorcery card in your graveyard gains flashback until end of turn` | Archmage's Newt |
| 267 | 7 | `target land becomes the basic land type of your choice until end of turn` | Dream Thrush |
| 268 | 7 | `this spell costs {N} less to cast for each instant and sorcery card in your graveyard` | Bedlam Reveler |
| 269 | 7 | `tiered` | Cloud's Limit Break |
| 270 | 7 | `you may have ~ assign its combat damage as though it weren't blocked` | Deathcoil Wurm |
| 271 | 7 | `you may play lands from your graveyard` | Ancient Greenwarden |
| 272 | 7 | `~ becomes the creature type of your choice until end of turn` | Mistform Dreamer |
| 273 | 7 | `~ deals N damage divided as you choose among any number of targets` | Amethyst Dragon // Explosive Crystal |
| 274 | 7 | `~ deals damage equal to the sacrificed creature's power to any target` | Airdrop Condor |
| 275 | 7 | `~ gains protection from the color of your choice until end of turn` | Cartel Aristocrat |
| 276 | 6 | `affinity for <terreno>` | Dross Golem |
| 277 | 6 | `as ~ enters, choose a nonland card name` | Meddling Mage |
| 278 | 6 | `as ~ enters, you may reveal a <tipo> card from your hand. if you don't, ~ enters tapped` | Ancient Amphitheater |
| 279 | 6 | `bestow {N}{b}` | Baleful Eidolon |
| 280 | 6 | `cast this spell as though it had flash if you pay {N} more to cast it` | Asinine Antics |
| 281 | 6 | `choose up to one —` | Biblioplex Tomekeeper |
| 282 | 6 | `creatures with power less than ~'s power can't block it` | Aura Gnarlid |
| 283 | 6 | `cumulative upkeep {u}` | Arnjlot's Ascent |
| 284 | 6 | `dash {N}{b}` | Alesha's Vanguard |
| 285 | 6 | `each creature you control assigns combat damage equal to its toughness rather than its power` | Assault Formation |
| 286 | 6 | `each player shuffles their hand and graveyard into their library, then draws N cards` | Day's Undoing |
| 287 | 6 | `enchanted creature gets +N/+N and is goaded` | Acquired Mutation |
| 288 | 6 | `enchanted permanent can't attack or block, and its activated abilities can't be activated` | Detention Vortex |
| 289 | 6 | `gift a tapped <tipo>` | Into the Flood Maw |
| 290 | 6 | `if an opponent controls a <terreno> and you control a <terreno>, you may cast this spell without paying its mana cost` | Cho-Arrim Legate |
| 291 | 6 | `if damage would be dealt to ~, prevent that damage. remove a +N/+N counter from ~` | Phantom Centaur |
| 292 | 6 | `if you would gain life, you gain that much life plus N instead` | Angel of Vitality |
| 293 | 6 | `if you would gain life, you gain twice that much life instead` | Alhammarret's Archive |
| 294 | 6 | `islandcycling {N}` | Daggermaw Megalodon |
| 295 | 6 | `it deals N damage to target player or planeswalker` | Font of Ire |
| 296 | 6 | `it gets +N/+N until end of turn for each creature blocking it` | Berserk Murlodont |
| 297 | 6 | `look at the top N cards of target player's library` | Dimir Charm |
| 298 | 6 | `morph {N}{u}{u}` | Brine Elemental |
| 299 | 6 | `pay {N}{r}` | Akoum Stonewaker |
| 300 | 6 | `pay {g}` | Bog-Strider Ash |
| 301 | 6 | `play an additional land this turn` | Beanstalk Wurm // Plant Beans |
| 302 | 6 | `provoke` | Brontotherium |
| 303 | 6 | `reveal cards from the top of your library until you reveal a creature card` | Amplifire |
| 304 | 6 | `spend this mana only to cast an instant or sorcery spell` | Curious Homunculus // Voracious Reader |
| 305 | 6 | `suspend N—{N}{u}` | Deep-Sea Kraken |
| 306 | 6 | `suspend N—{g}` | Crashing Footfalls |
| 307 | 6 | `suspend N—{w}` | Heroes Remembered |
| 308 | 6 | `target creature an opponent controls can't block this turn` | Arena Athlete |
| 309 | 6 | `target creature blocks ~ this turn if able` | Maraleaf Rider |
| 310 | 6 | `target creature has base power and toughness N/N until end of turn` | Diminish |
| 311 | 6 | `target creature you control fights target creature you don't control` | Bushwhack |
| 312 | 6 | `that player draws an additional card` | Dictate of Kruphix |
| 313 | 6 | `the next N damage that would be dealt to ~ this turn is dealt to target creature you control instead` | Lancers en-Kor |
| 314 | 6 | `you get {e}{e}{e}{e}` | Aethertorch Renegade |
| 315 | 6 | `you get {tk}, then you may put a sticker on a nonland permanent you own` | Aerialephant |
| 316 | 6 | `your opponents can't gain life` | Archfiend of Despair |
| 317 | 6 | `~ becomes a N/N <cor> and <cor> <tipo> artifact creature with flying until end of turn` | Atarka Monument |
| 318 | 6 | `~ can't be blocked except by N or more creatures` | Guile |
| 319 | 6 | `~ enters with a +N/+N counter on it if you attacked this turn` | Cruel Administrator |
| 320 | 6 | `~ enters with x charge counters on it` | Astral Cornucopia |
| 321 | 6 | `~ gets +N/+N for each aura attached to it` | Evershrike |
| 322 | 5 | `<cor> legendary creatures you control have "bands with other legendary creatures."` | Adventurers' Guildhouse |
| 323 | 5 | `<tipo> offering` | Patron of the Akki |
| 324 | 5 | `all creatures able to block target creature this turn do so` | Alluring Scent |
| 325 | 5 | `as ~ enters, choose a card name` | Declaration of Naught |
| 326 | 5 | `as ~ enters, choose a color other than <cor>` | Black Dragon Gate |
| 327 | 5 | `as ~ enters, choose a player` | Handcuffs |
| 328 | 5 | `as ~ enters, choose a word` | Bicycle Elemental |
| 329 | 5 | `bestow {N}{r}` | Everflame Eidolon |
| 330 | 5 | `bestow {N}{u}` | Flitterstep Eidolon |
| 331 | 5 | `cast this spell only during combat before blockers are declared` | Blaze of Glory |
| 332 | 5 | `cast this spell only during the declare blockers step` | Choking Vines |
| 333 | 5 | `choose another player` | Double Cross |
| 334 | 5 | `choose one that hasn't been chosen this turn —` | Breeches, Eager Pillager |
| 335 | 5 | `choose up to N {p} worth of modes` | Season of Gathering |
| 336 | 5 | `commander enchantment` | Taught by Bruce Tarl |
| 337 | 5 | `cumulative upkeep—pay N life` | Dystopia |
| 338 | 5 | `detain target creature an opponent controls` | Azorius Arrester |
| 339 | 5 | `disguise {N}{w}` | Defenestrated Phantom |
| 340 | 5 | `each player can't cast more than one spell each turn` | Arcane Laboratory |
| 341 | 5 | `enchanted creature can't be blocked by <cor> creatures` | Black Scarab |
| 342 | 5 | `enchanted creature has "{t}: ~ deals N damage to any target."` | Fire Whip |
| 343 | 5 | `enchanted creature has protection from <cor>. this effect doesn't remove ~` | Black Ward |
| 344 | 5 | `enchanted land has "{t}: add N mana of any one color."` | Gift of Paradise |
| 345 | 5 | `enchanted permanent doesn't untap during its controller's untap step` | Coma Veil |
| 346 | 5 | `escalate {N}` | Blessed Alliance |
| 347 | 5 | `escape—{N}{b}, exile N other cards from your graveyard` | Fruit of Tizerus |
| 348 | 5 | `for each player, choose friend or foe` | Khorvath's Fury |
| 349 | 5 | `freerunning {N}{b}` | Brotherhood Ambushers |
| 350 | 5 | `have it deal damage equal to its power to target creature` | Laccolith Grunt |
| 351 | 5 | `have target creature get -N/-N until end of turn` | Blightcaster |
| 352 | 5 | `i — scry N` | Era of Enlightenment // Hand of Enlightenment |
| 353 | 5 | `if a <cor> source would deal damage to you, prevent N of that damage` | Sphere of Duty |
| 354 | 5 | `if a creature an opponent controls would die, exile it instead` | Garruk, Veiled Butcher |
| 355 | 5 | `if at least N <cor> mana was spent to cast this spell, ~ enters with a +N/+N counter on it` | Ardenvale Paladin |
| 356 | 5 | `if it's not your turn, you may exile a <cor> card from your hand rather than pay this spell's mana cost` | Force of Despair |
| 357 | 5 | `if you control N or more other lands, ~ enters tapped` | Cave of the Frost Dragon |
| 358 | 5 | `if you control a <terreno>, you may tap an untapped creature you control rather than pay this spell's mana cost` | Angelic Favor |
| 359 | 5 | `if you control a commander, you may cast this spell without paying its mana cost` | Deadly Rollick |
| 360 | 5 | `if you do, create a N/N <cor> <tipo> creature token` | Boneclad Necromancer |
| 361 | 5 | `if you do, you gain N life` | Carrion Imp |
| 362 | 5 | `if ~ was kicked, it enters with a +N/+N counter on it` | Ardent Soldier |
| 363 | 5 | `it deals N damage to each creature and each player` | Bloodfire Colossus |
| 364 | 5 | `it deals N damage to each opponent` | Fear of Burning Alive |
| 365 | 5 | `it endures N` | Dusyut Earthcarver |
| 366 | 5 | `it fights up to one target creature you don't control` | Apex Altisaur |
| 367 | 5 | `its controller creates a N/N <cor> <tipo> creature token` | Beast Within |
| 368 | 5 | `its controller creates a N/N <cor> <tipo> creature token with flying` | Angelic Ascension |
| 369 | 5 | `look at the top x cards of your library` | Flash of Insight |
| 370 | 5 | `megamorph {N}{u}` | Dirgur Nemesis |
| 371 | 5 | `morph {N}` | Proteus Machine |
| 372 | 5 | `multikicker {N}` | Batroc the Leaper |
| 373 | 5 | `mutate {N}{u}` | Archipelagore |
| 374 | 5 | `one or more target creatures become <cor> until end of turn` | Dwarven Song |
| 375 | 5 | `poison tolerance +N` | Burn the Phyresis |
| 376 | 5 | `prevent all combat damage that would be dealt by target creature this turn` | Fend Off |
| 377 | 5 | `prevent all combat damage that would be dealt to and dealt by that creature this turn` | Ebony Horse |
| 378 | 5 | `protection from <cor> and from <cor>` | Animar, Soul of Elements |
| 379 | 5 | `prowl {N}{b}` | Auntie's Snitch |
| 380 | 5 | `put a card an opponent owns from exile into that player's graveyard` | Mind Raker |
| 381 | 5 | `reconfigure {N}` | Armguard Familiar |
| 382 | 5 | `ripple N` | Surging Aether |
| 383 | 5 | `roll N dN and choose one result` | Arcane Endeavor |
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

### Por começo de frase (6 primeiras palavras, 7527 distintos)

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
| 12 | 60 | `crew N` | Adventurer's Airship |
| 13 | 58 | `reveal the top N cards of …` | Adéwalé, Breaker of Chains |
| 14 | 57 | `if you control N or more …` | Agent of Treachery |
| 15 | 56 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 16 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 17 | 50 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 18 | 49 | `choose one or both —` | Against All Odds |
| 19 | 48 | `you get {e}{e}` | Aether Chaser |
| 20 | 47 | `look at the top card of …` | Amareth, the Lustrous |
| 21 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 22 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 23 | 45 | `start your engines!` | Aether Syphon |
| 24 | 44 | `create x N/N <cor> <tipo> creature …` | Aang and Katara |
| 25 | 44 | `you may choose not to untap …` | Amber Prison |
| 26 | 43 | `infect` | Blackcleave Goblin |
| 27 | 43 | `it deals N damage to target …` | Annie Joins Up |
| 28 | 43 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 29 | 42 | `if you do, draw a card` | Academy Raider |
| 30 | 42 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 31 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 32 | 41 | `enchanted creature doesn't untap during its …` | Apathy |
| 33 | 41 | `proliferate` | Adaptive Sporesinger |
| 34 | 41 | `search your library and/or graveyard for …` | Ajani's Aid |
| 35 | 40 | `prevent all damage that would be …` | Al-abara's Carpet |
| 36 | 40 | `target creature can't block this turn` | Bola Warrior |
| 37 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 38 | 37 | `affinity for artifacts` | Assert Authority |
| 39 | 37 | `amass <tipo> N` | Aven Eternal |
| 40 | 36 | `it deals N damage to each …` | Battle-Scarred Goblin |
| 41 | 35 | `~ becomes a N/N <cor> and …` | Atarka Monument |
| 42 | 34 | `bushido N` | Araba Mothrider |
| 43 | 34 | `flip a coin` | Boompile |
| 44 | 33 | `enchanted creature gets +N/+N and has …` | Arcane Teachings |
| 45 | 33 | `it deals N damage to any …` | Ballista Charger |
| 46 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 47 | 32 | `if a creature died this turn, …` | Bulette |
| 48 | 32 | `it can't be regenerated` | Afterlife |
| 49 | 32 | `it gets +N/+N until end of …` | Act of Heroism |
| 50 | 31 | `toxic N` | Annex Sentry |
| 51 | 31 | `~ can't attack unless defending player …` | Armored Galleon |
| 52 | 30 | `as long as there are N …` | Bloodcurdler |
| 53 | 30 | `if ~ was kicked, it enters …` | Academy Drake |
| 54 | 30 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 55 | 29 | `look at the top x cards …` | Consult the Star Charts |
| 56 | 28 | `ascend` | Andúril, Narsil Reforged |
| 57 | 28 | `it deals damage equal to its …` | Aerie Ouphes |
| 58 | 28 | `reveal the top card of your …` | Ad Nauseam |
| 59 | 27 | `aftermath` | Appeal // Authority |
| 60 | 27 | `~ gets +N/+N as long as …` | Blackbloom Rogue // Blackbloom Bog |
| 61 | 26 | `buyback {N}` | Allay |
| 62 | 26 | `return that card to the battlefield …` | Angel of Condemnation |
| 63 | 26 | `reveal cards from the top of …` | Amplifire |
| 64 | 26 | `wither` | Boggart Ram-Gang |
| 65 | 26 | `you may exert ~ as it …` | Ahn-Crop Champion |
| 66 | 25 | `if a player cast N or …` | Breakneck Rider // Neck Breaker |
| 67 | 25 | `if this card is in your …` | Gemstone Caverns |
| 68 | 25 | `if you control a creature with …` | Baird, Argivian Recruiter |
| 69 | 25 | `roll a dN` | Ancient Brass Dragon |
| 70 | 25 | `the ring tempts you` | Bilbo, Retired Burglar |
| 71 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 72 | 24 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 73 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 74 | 24 | `soulbond` | Deadeye Navigator |
| 75 | 24 | `split second` | Angel's Grace |
| 76 | 24 | `station` | Adagia, Windswept Bastion |
| 77 | 23 | `as ~ enters, you may reveal …` | Ancient Amphitheater |
| 78 | 23 | `exploit` | Colonel Autumn |
| 79 | 23 | `improvise` | Arc Reactor |
| 80 | 23 | `put a land card from your …` | Arboreal Grazer |
| 81 | 22 | `as long as your devotion to …` | Athreos, God of Passage |
| 82 | 22 | `cast this spell only during the …` | Assassin's Blade |
| 83 | 22 | `evolve` | Adaptive Snapjaw |
| 84 | 22 | `monstrosity N` | Arbor Colossus |
| 85 | 22 | `return it to the battlefield under …` | Abuelo, Ancestral Echo |
| 86 | 22 | `the next time a source of …` | Beacon of Destiny |
| 87 | 21 | `backup N` | Archpriest of Shadows |
| 88 | 21 | `bloodthirst N` | Battering Wurm |
| 89 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 90 | 21 | `if damage would be dealt to …` | Angel of Suffering |
| 91 | 21 | `spree` | Caught in the Crossfire |
| 92 | 21 | `venture into the dungeon` | Bar the Gate |
| 93 | 20 | `adapt N` | Aeromunculus |
| 94 | 20 | `bargain` | Agatha's Champion |
| 95 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 96 | 20 | `renown N` | Acolyte of the Inferno |
| 97 | 20 | `this spell costs {x} less to …` | Cavern-Hoard Dragon |
| 98 | 20 | `you control enchanted creature` | Abduction |
| 99 | 20 | `you take the initiative` | Aarakocra Sneak |
| 100 | 19 | `add x mana of any one …` | Accomplished Alchemist |
| 101 | 19 | `choose target creature` | Arcbond |
| 102 | 19 | `devour N` | Bloodspore Thrinax |
| 103 | 19 | `inspired — whenever ~ becomes untapped, …` | Aerie Worshippers |
| 104 | 19 | `job select` | Astrologian's Planisphere |
| 105 | 19 | `living weapon` | Batterbone |
| 106 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 107 | 19 | `modular N` | Arcbound Bruiser |
| 108 | 19 | `soulshift N` | Body of Jukai |
| 109 | 19 | `this ability costs {N} less to …` | Battlefield Butcher |
| 110 | 19 | `vanishing N` | Aven Riftwatcher |
| 111 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 112 | 18 | `choose one that hasn't been chosen …` | Another Night in Vegas |
| 113 | 18 | `firebending N` | Azula, Cunning Usurper |
| 114 | 18 | `if that creature would die this …` | Agate Assault |
| 115 | 18 | `if that spell is countered this …` | Defabricate |
| 116 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 117 | 18 | `incubate N` | Blighted Burgeoning |
| 118 | 18 | `it explores` | Brazen Buccaneers |
| 119 | 18 | `myriad` | Banshee of the Dread Choir |
| 120 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 121 | 18 | `target player reveals their hand` | Distress |
| 122 | 18 | `~ deals damage equal to the …` | Airdrop Condor |
| 123 | 17 | `+N: create a N/N <cor> <tipo> …` | Archangel Elspeth |
| 124 | 17 | `basic landcycling {N}` | Ash Barrens |
| 125 | 17 | `bolster N` | Abzan Advantage |
| 126 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 127 | 17 | `extort` | Basilica Guards |
| 128 | 17 | `fading N` | Ancient Hydra |
| 129 | 17 | `teamwork N` | Atlantis Attacks |
| 130 | 17 | `they can't be regenerated` | Child of Alara |
| 131 | 17 | `this ability triggers only once each …` | Basim Ibn Ishaq |
| 132 | 17 | `you get {e}` | Aether Hub |
| 133 | 17 | `~ can't attack or block unless …` | Bast, Panther Goddess |
| 134 | 17 | `~ enters with N +N/+N counters …` | Ancient Imperiosaur |
| 135 | 16 | `affinity for <tipo>` | Angelic Observer |
| 136 | 16 | `assist` | Bloodborn Scoundrels |
| 137 | 16 | `fabricate N` | Accomplished Automaton |
| 138 | 16 | `fuse` | Alive // Well |
| 139 | 16 | `if ~ would be put into …` | Baithook Angler // Hook-Haunt Drifter |
| 140 | 16 | `rebound` | Artful Maneuver |
| 141 | 16 | `target creature gets +N/+N and gains …` | Abnormal Endurance |
| 142 | 16 | `undying` | Butcher Ghoul |
| 143 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 144 | 16 | `~ can block an additional creature …` | Anurid Swarmsnapper |
| 145 | 15 | `choose N. you may choose the …` | Brokers Confluence |
| 146 | 15 | `choose one. if you control a …` | Akroma's Will |
| 147 | 15 | `i — create a N/N <cor> …` | Battle for Bretagard |
| 148 | 15 | `imprint — when ~ enters, you …` | Chrome Mox |
| 149 | 15 | `it deals that much damage to …` | Balefire Dragon |
| 150 | 15 | `its controller creates a N/N <cor> …` | Angelic Ascension |
| 151 | 15 | `learn` | Arcane Subtraction |
| 152 | 15 | `offspring {N}` | Bushy Bodyguard |
| 153 | 15 | `once during each of your turns, …` | Cramped Vents // Access Maze |
| 154 | 15 | `persist` | Glen Elendra Archmage |
| 155 | 15 | `sunburst` | Baton of Courage |
| 156 | 15 | `take an extra turn after this …` | Alrund's Epiphany |
| 157 | 15 | `target creature you control gains protection …` | Armored Guardian |
| 158 | 15 | `that player discards a card` | Blazing Specter |
| 159 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 160 | 15 | `you may cast this spell as …` | Armor of Thorns |
| 161 | 15 | `~ becomes a N/N <tipo> artifact …` | Chimeric Egg |
| 162 | 15 | `~ can't be blocked as long …` | Bouncing Beebles |
| 163 | 14 | `banding` | Ayesha Tanaka |
| 164 | 14 | `casualty N` | A Little Chat |
| 165 | 14 | `choose one or more —` | Black Market Connections |
| 166 | 14 | `hideaway N` | Cemetery Tampering |
| 167 | 14 | `if this spell was cast from …` | Approach of the Second Sun |
| 168 | 14 | `if you cast it from your …` | Angel of the Dire Hour |
| 169 | 14 | `if ~ is an enchantment, it …` | Hidden Ancients |
| 170 | 14 | `it connives` | A.I.M. Scientists |
| 171 | 14 | `it has "sacrifice this token: add …` | Awakening Zone |
| 172 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 173 | 14 | `rally — whenever ~ or another …` | Chasm Guide |
| 174 | 14 | `support N` | Aerie Auxiliary |
| 175 | 14 | `the next N damage that would …` | Carom |
| 176 | 14 | `unleash` | Bloodfray Giant |
| 177 | 14 | `you may cast this card from …` | Ebondeath, Dracolich |
| 178 | 14 | `you may play an additional land …` | Aesi, Tyrant of Gyre Strait |
| 179 | 14 | `~ enters tapped. as it enters, …` | Big Apple, 3 a.m. |
| 180 | 13 | `add N mana of any one …` | Astrolabe |
| 181 | 13 | `as long as enchanted permanent is …` | Aerial Modification |
| 182 | 13 | `battle cry` | Accorder Paladin |
| 183 | 13 | `cast target instant or sorcery card …` | Arcane Heist |
| 184 | 13 | `cast this spell only during combat …` | Aleatory |
| 185 | 13 | `choose a color` | Addle |
| 186 | 13 | `draft this card face up` | Agent of Acquisitions |
| 187 | 13 | `eerie — whenever an enchantment you …` | Balemurk Leech |
| 188 | 13 | `enchanted creature loses all abilities and …` | Amphibian Downpour |
| 189 | 13 | `for mirrodin!` | Barbed Batterfist |
| 190 | 13 | `graft N` | Aquastrand Spider |
| 191 | 13 | `if a source would deal damage …` | Battletide Alchemist |
| 192 | 13 | `if at least N <cor> mana …` | Ardenvale Paladin |
| 193 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 194 | 13 | `morph {N}{u}` | Ascending Aven |
| 195 | 13 | `up to N target creatures can't …` | Abandon the Post |
| 196 | 13 | `~ enters with a number of …` | Bone Devourer |
| 197 | 12 | `+N: ~ deals N damage to …` | Angrath, Minotaur Pirate |
| 198 | 12 | `any player may activate this ability` | Deadly Designs |
| 199 | 12 | `cast this spell as though it …` | Asinine Antics |
| 200 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 201 | 12 | `commander creatures you own have "whenever …` | Agent of the Iron Throne |
| 202 | 12 | `echo {N}{r}` | Avalanche Riders |
| 203 | 12 | `enchanted creature can't attack or block, …` | Arachnus Web |
| 204 | 12 | `enlist` | Aradesh, the Founder |
| 205 | 12 | `equipped creature gets +N/+N for each …` | Blazing Sunsteel |
| 206 | 12 | `gift a card` | Coiling Rebirth |
| 207 | 12 | `if one or more +N/+N counters …` | Branching Evolution |
| 208 | 12 | `if you gained life this turn, …` | Bre of Clan Stoutarm |
| 209 | 12 | `if you would gain life, you …` | Alhammarret's Archive |
| 210 | 12 | `kinship — at the beginning of …` | Ink Dissolver |
| 211 | 12 | `level N` | Builder's Talent |
| 212 | 12 | `manifest dread` | Abhorrent Oculus |
| 213 | 12 | `melee` | Adriana, Captain of the Guard |
| 214 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 215 | 12 | `phasing` | Breezekeeper |
| 216 | 12 | `play with the top card of …` | Benjamin Sisko, Besieged |
| 217 | 12 | `populate` | Ate-o'-Clock |
| 218 | 12 | `prevent the next x damage that …` | Acolyte's Reward |
| 219 | 12 | `ravenous` | Aberrant |
| 220 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 221 | 12 | `survival — at the beginning of …` | Acrobatic Cheerleader |
| 222 | 12 | `the next time a <cor> source …` | Circle of Protection: Black |
| 223 | 12 | `~ loses this ability and becomes …` | Calming Licid |
| 224 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 225 | 11 | `all creatures able to block ~ …` | Breaker of Armies |
| 226 | 11 | `all damage that would be dealt …` | Empyrial Archangel |
| 227 | 11 | `as long as ~ is untapped, …` | Archangel of Tithes |
| 228 | 11 | `as ~ enters, choose a color …` | Black Dragon Gate |
| 229 | 11 | `choose a card name` | Ancient Vendetta |
| 230 | 11 | `enchanted creature has "{t}: ~ deals …` | Archery Training |
| 231 | 11 | `if a creature dealt damage this …` | Anger of the Gods |
| 232 | 11 | `if a permanent left the battlefield …` | Aid from the Cowl |
| 233 | 11 | `if it's neither day nor night, …` | Brimstone Vandal |
| 234 | 11 | `if this spell was kicked, it …` | Aggressive Sabotage |
| 235 | 11 | `if you cast this spell during …` | Arrester's Admonition |
| 236 | 11 | `if you do, draw N cards` | Abandon Attachments |
| 237 | 11 | `if you gained N or more …` | Angelic Accord |
| 238 | 11 | `level up {N}` | Caravan Escort |
| 239 | 11 | `manifest the top card of your …` | Fierce Invocation |
| 240 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 241 | 11 | `pay {x}` | Halo Forager |
| 242 | 11 | `put a creature card from your …` | Akul the Unrepentant |
| 243 | 11 | `repartee — whenever you cast an …` | Conciliator's Duelist |
| 244 | 11 | `retrace` | Call the Skybreaker |
| 245 | 11 | `reveal any number of <cor> cards …` | Brine Seer |
| 246 | 11 | `reveal this card as you draft …` | Aether Searcher |
| 247 | 11 | `squad {N}` | Arco-Flagellant |
| 248 | 11 | `target creature gets +N/+N until end …` | Compelled Duel |
| 249 | 11 | `that player loses N life` | Ashenmoor Liege |
| 250 | 11 | `they have "sacrifice this token: add …` | Birthing Hulk |
| 251 | 11 | `tribute N` | Fanatic of Xenagos |
| 252 | 11 | `when that creature dies this turn, …` | A Good Day to Die |
| 253 | 11 | `{N}, exile this card from your …` | Buried Treasure |
| 254 | 11 | `{N}, return a land you control …` | Floodbringer |
| 255 | 11 | `~ becomes a N/N <cor> <tipo> …` | Chronatog Totem |
| 256 | 11 | `~ can't attack unless you control …` | Chief Warg's Company |
| 257 | 11 | `~ deals N damage divided as …` | Amethyst Dragon // Explosive Crystal |
| 258 | 11 | `~ deals damage to target creature …` | Beacon Bolt |
| 259 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 260 | 10 | `change the target of target spell …` | Deflection |
| 261 | 10 | `discover N` | Etali's Favor |
| 262 | 10 | `dredge N` | Dakmor Salvage |
| 263 | 10 | `enchanted creature gets +N/+N for each …` | Alpha Status |
| 264 | 10 | `flurry — whenever you cast your …` | Aligned Heart |
| 265 | 10 | `if an opponent controls more lands …` | Claim Jumper |
| 266 | 10 | `if an opponent lost life this …` | Arrogant Outlaw |
| 267 | 10 | `if it was kicked, return target …` | Balduvian Atrocity |
| 268 | 10 | `if you control a <terreno>, you …` | Angelic Favor |
| 269 | 10 | `if you do, search your library …` | Academy Rector |
| 270 | 10 | `if you would draw a card, …` | Abundance |
| 271 | 10 | `madness {N}{b}` | Biting Rain |
| 272 | 10 | `morph {N}{w}` | Aven Liberator |
| 273 | 10 | `partner` | Akiri, Line-Slinger |
| 274 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 275 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 276 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 277 | 10 | `read ahead` | Braids's Frightful Return |
| 278 | 10 | `target creature you control fights target …` | Barroom Brawl |
| 279 | 10 | `training` | Apprentice Sharpshooter |
| 280 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 281 | 10 | `when you next cast an instant …` | Doublecast |
| 282 | 10 | `{N}{b}, exile this card from your …` | Bonebind Orator |
| 283 | 10 | `~ can't be the target of …` | Bartel Runeaxe |
| 284 | 10 | `~ deals x damage divided as …` | Aurelia's Fury |
| 285 | 10 | `~ enters tapped unless a player …` | Abandoned Campground |
| 286 | 10 | `~ enters tapped unless you have …` | Bountiful Promenade |
| 287 | 10 | `~ enters with a shield counter …` | Captain America, Super-Soldier |
| 288 | 10 | `~ has flying as long as …` | Croakid Amphibonaut |
| 289 | 9 | `+N: up to one target creature …` | Garruk, Unleashed |
| 290 | 9 | `add one mana of any color …` | Artist Alley |
| 291 | 9 | `amplify N` | Aven Warhawk |
| 292 | 9 | `at the beginning of the next …` | Drive to Work |
| 293 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 294 | 9 | `blight N` | Blighted Blackthorn |
| 295 | 9 | `choose target opponent` | Curious Herd |
| 296 | 9 | `cipher` | Call of the Nightwing |
| 297 | 9 | `cohort — {t}, tap an untapped …` | Akoum Flameseeker |
| 298 | 9 | `create x N/N <cor> <tipo> <tipo> …` | Defenders of Humanity |
| 299 | 9 | `creatures without flying can't block this …` | Destructive Tampering |
| 300 | 9 | `dethrone` | Enraged Revolutionary |
| 301 | 9 | `enchanted creature gets +N/+N and can't …` | Aether Tunnel |
| 302 | 9 | `enchanted creature gets +N/+N as long …` | Bonds of Faith |
| 303 | 9 | `haunt` | Absolver Thrull |
| 304 | 9 | `have ~ deal N damage to …` | Boggart Shenanigans |
| 305 | 9 | `if a creature an opponent controls …` | Garruk, Veiled Butcher |
| 306 | 9 | `if it was kicked, destroy target …` | Benalish Emissary |
| 307 | 9 | `if one or more tokens would …` | Adrix and Nev, Twincasters |
| 308 | 9 | `if you do, create a N/N …` | Ajani's Last Stand |
| 309 | 9 | `if you would draw a card …` | Bard, King of Dale |
| 310 | 9 | `increment` | Ambitious Augmenter |
| 311 | 9 | `ingest` | Benthic Infiltrator |
| 312 | 9 | `it deals damage equal to the …` | Barret Wallace |
| 313 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 314 | 9 | `madness {N}{r}` | Abandon Reason |
| 315 | 9 | `mill N cards, then you may …` | Acolyte of Affliction |
| 316 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 317 | 9 | `opus — whenever you cast an …` | Colorstorm Stallion |
| 318 | 9 | `pay N life` | Ambulatory Edifice |
| 319 | 9 | `rampage N` | Aerathi Berserker |
| 320 | 9 | `remove this card from your deck …` | Amulet of Quoz |
| 321 | 9 | `return the exiled card to the …` | Faceless Butcher |
| 322 | 9 | `storied` | Balin, Loremaster |
| 323 | 9 | `switch target creature's power and toughness …` | About Face |
| 324 | 9 | `those creatures don't untap during their …` | Adverse Conditions |
| 325 | 9 | `umbra armor` | Boar Umbra |
| 326 | 9 | `unearth {N}{b}` | Ashnod's Harvester |
| 327 | 9 | `when you cast this spell, copy …` | Echo Storm |
| 328 | 9 | `when you cycle this card, you …` | Choking Tethers |
| 329 | 8 | `all <tipo> have "{N}, sacrifice ~: …` | Acidic Sliver |
| 330 | 8 | `any number of target players each …` | Cabal Conditioning |
| 331 | 8 | `at the beginning of your next …` | Casey Jones, Vigilante |
| 332 | 8 | `change the text of target spell …` | Alter Reality |
| 333 | 8 | `choose an opponent` | Benevolent Offering |
| 334 | 8 | `choose target creature you control and …` | Beastie Beatdown |
| 335 | 8 | `conspire` | Aethertow |
| 336 | 8 | `converge — ~ enters with a …` | Crystalline Crawler |
| 337 | 8 | `coven — at the beginning of …` | Candlegrove Witch |
| 338 | 8 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 339 | 8 | `each player shuffles their hand and …` | Day's Undoing |
| 340 | 8 | `echo {N}{g}` | Acridian |
| 341 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 342 | 8 | `enchanted creature can't be blocked by …` | Artifact Ward |
| 343 | 8 | `enchanted creature has base power and …` | Almost Perfect |
| 344 | 8 | `enchanted land is a N/N <cor> …` | Corrupted Zendikon |
| 345 | 8 | `enchanted permanent can't attack or block, …` | Detention Vortex |
| 346 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 347 | 8 | `have it deal N damage to …` | Aether Charge |
| 348 | 8 | `have ~ become a copy of …` | Artisan of Forms |
| 349 | 8 | `if an opponent controls a <terreno> …` | Cho-Arrim Legate |
| 350 | 8 | `if x is N or more, …` | Banefire |
| 351 | 8 | `if you control a <cor> permanent, …` | Bloodhall Ooze |
| 352 | 8 | `if you do, put N +N/+N …` | Chipper Chopper |
| 353 | 8 | `if you've cast a noncreature spell …` | Alicia Masters, Skilled Sculptor |
| 354 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 355 | 8 | `look at target player's hand` | Clairvoyance |
| 356 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 357 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 358 | 8 | `plainscycling {N}` | Angel of the Ruins |
| 359 | 8 | `players can't gain life` | Everlasting Torment |
| 360 | 8 | `protection from artifacts` | Infested Roothold |
| 361 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 362 | 8 | `search its controller's graveyard, hand, and …` | Counterbore |
| 363 | 8 | `spells your opponents cast that target …` | Boreal Elemental |
| 364 | 8 | `switch ~'s power and toughness until …` | Aeromoeba |
| 365 | 8 | `target creature you control gets +N/+N …` | Burrog Barrage |
| 366 | 8 | `target instant or sorcery card in …` | Archmage's Newt |
| 367 | 8 | `target player shuffles up to N …` | Dwell on the Past |
| 368 | 8 | `then if it has N or …` | Heirloom Mirror // Inherited Fiend |
| 369 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 370 | 8 | `you may pay {w}{u}{b}{r}{g} rather than …` | Bringer of Green Zenith's Twilight |
| 371 | 8 | `you may reveal this card from …` | Chancellor of the Annex |
| 372 | 8 | `{t}: ~ deals N damage to …` | Apprentice Sorcerer |
| 373 | 8 | `~ can attack this turn as …` | Dark Maze |
| 374 | 8 | `~ gets +N/+N for each aura …` | Champion of the Flame |
| 375 | 8 | `~ gets +N/+N for each other …` | Desmond Miles |
| 376 | 8 | `~ gets +N/+N until end of …` | Creeping Trailblazer |
| 377 | 7 | `+N: put a +N/+N counter on …` | Ajani, Adversary of Tyrants |
| 378 | 7 | `afterlife N` | Debtors' Transport |
| 379 | 7 | `as long as ~ has N …` | Ezio, Brash Novice |
| 380 | 7 | `as ~ enters the battlefield, choose …` | Catch of the Day |
| 381 | 7 | `as ~ enters, choose a card …` | Declaration of Naught |
| 382 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 383 | 7 | `cast an instant or sorcery spell …` | Diviner of Mist |
| 384 | 7 | `channel — {N}{g}, discard this card: …` | Bamboo Grove Archer |
| 385 | 7 | `choose a nonland card name` | Academic Probation |
| 386 | 7 | `creatures with power less than ~'s …` | Aura Gnarlid |
| 387 | 7 | `creatures you control get +N/+N and …` | Aardwolf's Advantage |
| 388 | 7 | `demonstrate` | Creative Technique |
| 389 | 7 | `distribute N +N/+N counters among one …` | Abzan Charm |
| 390 | 7 | `each creature card in your graveyard …` | Ashes of the Fallen |
| 391 | 7 | `each player can't cast more than …` | Arcane Laboratory |
| 392 | 7 | `echo {N}` | Extruder |
| 393 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 394 | 7 | `enchanted creature gets +N/+N and is …` | Acquired Mutation |
| 395 | 7 | `enchanted creature has "at the beginning …` | Commander's Authority |
| 396 | 7 | `enchanted creature has "whenever ~ attacks, …` | Animal Friend |
| 397 | 7 | `enchanted permanent doesn't untap during its …` | Coma Veil |
| 398 | 7 | `i — create N N/N <cor> …` | Avengers: Under Siege |
| 399 | 7 | `i — search your library for …` | Boseiju Reaches Skyward // Branch of Boseiju |
| 400 | 7 | `i — ~ deals N damage …` | Battle of Frost and Fire |

# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-24T21:01:57.524+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 9361 (27.9%)
- Não jogáveis: 24157 (72.1%)
- Travadas com trecho de texto: 17997 · sem trecho, só com motivo: 6160
- Tempo de importação: 13.1s
- SQLite gerado: 91.3 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 9361 | 27.9% |
| Pauper | 10791 | 5182 | 48.0% |
| Standard | 4885 | 1163 | 23.8% |
| Modern | 22447 | 7028 | 31.3% |
| Comuns e incomuns | 20908 | 7795 | 37.3% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2392 | 608 | 382 | 1561 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 1787 | 239 | 327 | 1029 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 732 | 150 | 89 | 427 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Pôr e tirar marcadores | 597 | 120 | 170 | 420 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 5 | Redução e aumento de custo de lançamento | 459 | 115 | 114 | 335 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 6 | Entra virado, entra com marcadores, substituição de entrada | 411 | 92 | 68 | 267 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 7 | Quantidade não reconhecida | 401 | 89 | 57 | 252 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Aberrant Manawurm |
| 8 | Causar dano | 396 | 122 | 56 | 282 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 9 | Sacrificar e descartar | 346 | 70 | 48 | 208 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 10 | Modo: escolha uma ou mais opções | 196 | 23 | 48 | 122 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 11 | Exilar | 172 | 41 | 27 | 143 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 12 | Não pode bloquear nem atacar até o fim do turno | 164 | 85 | 23 | 132 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 13 | Devolver do cemitério para a mão ou para o campo | 154 | 26 | 27 | 101 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 14 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 152 | 26 | 40 | 85 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 15 | Buscar na biblioteca e pôr direto no campo | 147 | 13 | 21 | 95 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 16 | Scry, surveil, moer | 134 | 37 | 37 | 108 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Acolyte of Affliction |
| 17 | Mana de qualquer cor | 93 | 13 | 19 | 57 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 18 | Pump ou debuff de massa | 90 | 19 | 16 | 66 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 19 | Buscar na biblioteca e pôr na mão | 76 | 6 | 9 | 62 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | Ajani's Aid |
| 20 | Pump em alvo somado a palavra-chave, até o fim do turno | 72 | 29 | 14 | 52 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 21 | Virar e desvirar | 66 | 18 | 7 | 50 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Ahn-Crop Champion |
| 22 | Ganhar controle de permanente | 10 | 3 | 2 | 9 | 'Effect::GainControl { duration }' | Evil's Thrall |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 799 | 348 | 78 | 559 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 474 | 201 | 45 | 365 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 420 | 111 | 90 | 332 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (com fonte, do próximo N, this turn) | 310 | 156 | 5 | 156 | sabor "total e contínuo" ('PreventAllDamage'/'PreventCombatDamage'/'PreventNoncombatDamage') já compila (24/08/2026) — falta escopo de FONTE ("by artifact sources"), escudo com QUANTIDADE ("prevent the next N damage", precisa de estado que decrementa) e efeito CONTÍNUO TEMPORÁRIO criado por mágica ("this turn", a maioria de Fog/Darkness/Circle of Protection) | Abuna Acolyte |
| 5 | Revelar cartas (mão, topo da biblioteca) | 308 | 67 | 37 | 227 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 6 | Ficha com corpo que 'TokenSpec' não descreve | 281 | 44 | 70 | 182 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 7 | Escolher tipo ou cor ao entrar no campo | 211 | 26 | 19 | 96 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Addle |
| 8 | Custo de mana ou de ativação não representável | 137 | 35 | 48 | 103 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 9 | Ficha que é cópia de outro permanente | 126 | 0 | 29 | 81 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 10 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 11 | Contadores de energia {E} | 117 | 36 | 0 | 88 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 12 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 13 | Contramágica condicional ("a menos que pague") | 108 | 37 | 4 | 60 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 14 | Cara ou coroa, dados | 106 | 15 | 1 | 40 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 15 | Designações: monarca, iniciativa, bênção da cidade | 106 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 16 | Não desvira no passo de desvirar | 106 | 11 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 17 | Não pode ser contraespelado | 104 | 4 | 21 | 90 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 18 | Regenerar | 94 | 30 | 0 | 37 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 19 | Ataca ou bloqueia se puder, precisa ser bloqueado | 91 | 35 | 9 | 73 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 20 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 21 | Não pode ser bloqueado (estático, permanente) | 18 | 5 | 5 | 12 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Ant-Man, Elusive Avenger |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10901 cartas** (2455 em Pauper, 1564 em Standard, 6852 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 11133 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 400 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 191 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 106 | `pay {N}` | Alistair, the Brigadier |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 5 | 65 | `changeling` | Amoeboid Changeling |
| 6 | 58 | `crew N` | Adventurer's Airship |
| 7 | 52 | `reveal the top N cards of your library` | Adéwalé, Breaker of Chains |
| 8 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 9 | 49 | `choose one or both —` | Against All Odds |
| 10 | 49 | `prevent the next N damage that would be dealt to any target this turn` | Abuna Acolyte |
| 11 | 49 | `~ enters with x +N/+N counters on it` | Balduvian Hydra |
| 12 | 48 | `you get {e}{e}` | Aether Chaser |
| 13 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 14 | 45 | `start your engines!` | Aether Syphon |
| 15 | 44 | `attach it to target creature you control` | Barbed Bloodletter |
| 16 | 43 | `infect` | Blackcleave Goblin |
| 17 | 42 | `if you do, draw a card` | Academy Raider |
| 18 | 42 | `you may choose not to untap ~ during your untap step` | Amber Prison |
| 19 | 42 | `you may look at the top card of your library any time` | All-You-Can-Eat Buffet |
| 20 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 21 | 41 | `proliferate` | Adaptive Sporesinger |
| 22 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 23 | 39 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 24 | 39 | `target creature can't block this turn` | Bola Warrior |
| 25 | 37 | `affinity for artifacts` | Assert Authority |
| 26 | 37 | `amass <tipo> N` | Aven Eternal |
| 27 | 34 | `bushido N` | Araba Mothrider |
| 28 | 34 | `flip a coin` | Boompile |
| 29 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 30 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 31 | 31 | `toxic N` | Annex Sentry |
| 32 | 29 | `it can't be regenerated` | Afterlife |
| 33 | 29 | `look at the top card of your library` | Amareth, the Lustrous |
| 34 | 28 | `ascend` | Andúril, Narsil Reforged |
| 35 | 28 | `prevent all combat damage that would be dealt this turn` | Angelsong |
| 36 | 27 | `aftermath` | Appeal // Authority |
| 37 | 26 | `buyback {N}` | Allay |
| 38 | 26 | `wither` | Boggart Ram-Gang |
| 39 | 25 | `creatures your opponents control get -N/-N until end of turn` | Archfiend of Sorrows |
| 40 | 25 | `it deals N damage to any target` | Ballista Charger |
| 41 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 42 | 24 | `if a player cast N or more spells last turn, transform ~` | Breakneck Rider // Neck Breaker |
| 43 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 44 | 24 | `roll a dN` | Ancient Brass Dragon |
| 45 | 24 | `soulbond` | Deadeye Navigator |
| 46 | 24 | `split second` | Angel's Grace |
| 47 | 24 | `station` | Adagia, Windswept Bastion |
| 48 | 24 | `the ring tempts you` | Bilbo, Retired Burglar |
| 49 | 24 | `~ can't attack unless defending player controls an <terreno>` | Armored Galleon |
| 50 | 23 | `exploit` | Colonel Autumn |
| 51 | 23 | `improvise` | Arc Reactor |
| 52 | 23 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 53 | 23 | `reveal the top card of your library` | Baneful Omen |
| 54 | 22 | `evolve` | Adaptive Snapjaw |
| 55 | 22 | `monstrosity N` | Arbor Colossus |
| 56 | 21 | `backup N` | Archpriest of Shadows |
| 57 | 21 | `bloodthirst N` | Battering Wurm |
| 58 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 59 | 21 | `spree` | Caught in the Crossfire |
| 60 | 21 | `venture into the dungeon` | Bar the Gate |
| 61 | 20 | `adapt N` | Aeromunculus |
| 62 | 20 | `bargain` | Agatha's Champion |
| 63 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 64 | 20 | `renown N` | Acolyte of the Inferno |
| 65 | 20 | `you control enchanted creature` | Abduction |
| 66 | 20 | `you take the initiative` | Aarakocra Sneak |
| 67 | 19 | `choose target creature` | Arcbond |
| 68 | 19 | `devour N` | Bloodspore Thrinax |
| 69 | 19 | `job select` | Astrologian's Planisphere |
| 70 | 19 | `living weapon` | Batterbone |
| 71 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 72 | 19 | `modular N` | Arcbound Bruiser |
| 73 | 19 | `vanishing N` | Aven Riftwatcher |
| 74 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 75 | 18 | `firebending N` | Azula, Cunning Usurper |
| 76 | 18 | `if that creature would die this turn, exile it instead` | Agate Assault |
| 77 | 18 | `if this card is in your opening hand, you may begin the game with it on the battlefield` | Leyline Axe |
| 78 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 79 | 18 | `incubate N` | Blighted Burgeoning |
| 80 | 18 | `it explores` | Brazen Buccaneers |
| 81 | 18 | `myriad` | Banshee of the Dread Choir |
| 82 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 83 | 18 | `soulshift N` | Body of Jukai |
| 84 | 18 | `target player reveals their hand` | Distress |
| 85 | 17 | `basic landcycling {N}` | Ash Barrens |
| 86 | 17 | `bolster N` | Abzan Advantage |
| 87 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 88 | 17 | `extort` | Basilica Guards |
| 89 | 17 | `fading N` | Ancient Hydra |
| 90 | 17 | `teamwork N` | Atlantis Attacks |
| 91 | 17 | `they can't be regenerated` | Child of Alara |
| 92 | 17 | `this ability triggers only once each turn` | Basim Ibn Ishaq |
| 93 | 17 | `you get {e}` | Aether Hub |
| 94 | 16 | `add N mana in any combination of colors` | Altar of the Lost |
| 95 | 16 | `affinity for <tipo>` | Angelic Observer |
| 96 | 16 | `assist` | Bloodborn Scoundrels |
| 97 | 16 | `fabricate N` | Accomplished Automaton |
| 98 | 16 | `if ~ was kicked, it enters with N +N/+N counters on it` | Academy Drake |
| 99 | 16 | `look at the top N cards of your library, then put them back in any order` | Aven Fateshaper |
| 100 | 16 | `rebound` | Artful Maneuver |
| 101 | 16 | `undying` | Butcher Ghoul |
| 102 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 103 | 15 | `choose N. you may choose the same mode more than once` | Brokers Confluence |
| 104 | 15 | `learn` | Arcane Subtraction |
| 105 | 15 | `offspring {N}` | Bushy Bodyguard |
| 106 | 15 | `persist` | Glen Elendra Archmage |
| 107 | 15 | `sunburst` | Baton of Courage |
| 108 | 15 | `take an extra turn after this one` | Alrund's Epiphany |
| 109 | 15 | `that player discards a card` | Blazing Specter |
| 110 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 111 | 14 | `banding` | Ayesha Tanaka |
| 112 | 14 | `cast this spell only during the declare attackers step and only if you've been attacked this step` | Assassin's Blade |
| 113 | 14 | `casualty N` | A Little Chat |
| 114 | 14 | `choose one or more —` | Black Market Connections |
| 115 | 14 | `hideaway N` | Cemetery Tampering |
| 116 | 14 | `if ~ would be put into a graveyard from anywhere, exile it instead` | Baithook Angler // Hook-Haunt Drifter |
| 117 | 14 | `it connives` | A.I.M. Scientists |
| 118 | 14 | `it has "sacrifice this token: add {c}."` | Awakening Zone |
| 119 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 120 | 14 | `return that card to the battlefield under its owner's control at the beginning of the next end step` | Angel of Condemnation |
| 121 | 14 | `support N` | Aerie Auxiliary |
| 122 | 14 | `this spell costs {N} less to cast if you control a <tipo>` | Academy Journeymage |
| 123 | 14 | `unleash` | Bloodfray Giant |
| 124 | 14 | `you may play an additional land on each of your turns` | Aesi, Tyrant of Gyre Strait |
| 125 | 13 | `battle cry` | Accorder Paladin |
| 126 | 13 | `choose a color` | Addle |
| 127 | 13 | `choose one. if you control a commander as you cast this spell, you may choose both instead` | Akroma's Will |
| 128 | 13 | `draft this card face up` | Agent of Acquisitions |
| 129 | 13 | `for mirrodin!` | Barbed Batterfist |
| 130 | 13 | `fuse` | Alive // Well |
| 131 | 13 | `graft N` | Aquastrand Spider |
| 132 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 133 | 13 | `morph {N}{u}` | Ascending Aven |
| 134 | 13 | `prevent the next N damage that would be dealt to target creature this turn` | Abuna's Chant |
| 135 | 13 | `put a land card from your hand onto the battlefield` | Broken Bond |
| 136 | 13 | `target creature you control gains protection from the color of your choice until end of turn` | Armored Guardian |
| 137 | 13 | `up to N target creatures can't block this turn` | Abandon the Post |
| 138 | 12 | `add N mana of any one color` | Astrolabe |
| 139 | 12 | `any player may activate this ability` | Deadly Designs |
| 140 | 12 | `as long as your devotion to <cor> and <cor> is less than N, ~ isn't a creature` | Athreos, God of Passage |
| 141 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 142 | 12 | `echo {N}{r}` | Avalanche Riders |
| 143 | 12 | `enlist` | Aradesh, the Founder |
| 144 | 12 | `gift a card` | Coiling Rebirth |
| 145 | 12 | `if that spell is countered this way, exile it instead of putting it into its owner's graveyard` | Defabricate |
| 146 | 12 | `kinship — at the beginning of your upkeep, you may look at the top card of your library. if it shares a creature type with ~, you may reveal it. if…` | Ink Dissolver |
| 147 | 12 | `level N` | Builder's Talent |
| 148 | 12 | `manifest dread` | Abhorrent Oculus |
| 149 | 12 | `melee` | Adriana, Captain of the Guard |
| 150 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 151 | 12 | `phasing` | Breezekeeper |
| 152 | 12 | `play with the top card of your library revealed` | Benjamin Sisko, Besieged |
| 153 | 12 | `populate` | Ate-o'-Clock |
| 154 | 12 | `put target creature on top of its owner's library` | Anchor to the Aether |
| 155 | 12 | `ravenous` | Aberrant |
| 156 | 12 | `return it to the battlefield under its owner's control at the beginning of the next end step` | Abuelo, Ancestral Echo |
| 157 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 158 | 12 | `~ loses this ability and becomes an aura enchantment with enchant creature` | Calming Licid |
| 159 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 160 | 11 | `choose a card name` | Ancient Vendetta |
| 161 | 11 | `if it's neither day nor night, it becomes day as ~ enters` | Brimstone Vandal |
| 162 | 11 | `level up {N}` | Caravan Escort |
| 163 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 164 | 11 | `pay {x}` | Halo Forager |
| 165 | 11 | `retrace` | Call the Skybreaker |
| 166 | 11 | `reveal any number of <cor> cards in your hand` | Brine Seer |
| 167 | 11 | `squad {N}` | Arco-Flagellant |
| 168 | 11 | `they have "sacrifice this token: add {c}."` | Birthing Hulk |
| 169 | 11 | `tribute N` | Fanatic of Xenagos |
| 170 | 11 | `~ can block an additional creature each combat` | Foriysian Brigade |
| 171 | 10 | `all creatures able to block ~ do so` | Breaker of Armies |
| 172 | 10 | `as long as your devotion to <cor> is less than N, ~ isn't a creature` | Erebos, Bleak-Hearted |
| 173 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 174 | 10 | `choose one that hasn't been chosen —` | Another Night in Vegas |
| 175 | 10 | `create a token that's a copy of ~` | Bloodforged Battle-Axe |
| 176 | 10 | `discover N` | Etali's Favor |
| 177 | 10 | `equipped creature gets +N/+N and has protection from <cor> and from <cor>` | Sword of Body and Mind |
| 178 | 10 | `if a creature dealt damage this way would die this turn, exile it instead` | Anger of the Gods |
| 179 | 10 | `if you do, draw N cards` | Abandon Attachments |
| 180 | 10 | `it deals N damage to target creature` | Barrels of Blasting Jelly |
| 181 | 10 | `look at the top card of target player's library` | Dewdrop Spy |
| 182 | 10 | `madness {N}{b}` | Biting Rain |
| 183 | 10 | `morph {N}{w}` | Aven Liberator |
| 184 | 10 | `partner` | Akiri, Line-Slinger |
| 185 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 186 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 187 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 188 | 10 | `read ahead` | Braids's Frightful Return |
| 189 | 10 | `spend this mana only to cast a creature spell` | Abundant Countryside |
| 190 | 10 | `that player loses N life` | Ashenmoor Liege |
| 191 | 10 | `the next time a <cor> source of your choice would deal damage to you this turn, prevent that damage` | Circle of Protection: Black |
| 192 | 10 | `this spell costs {N} less to cast if it targets a tapped creature` | Ajani's Response |
| 193 | 10 | `training` | Apprentice Sharpshooter |
| 194 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 195 | 10 | `you may cast this spell as though it had flash. if you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes…` | Armor of Thorns |
| 196 | 10 | `~ enters tapped unless a player has N or less life` | Abandoned Campground |
| 197 | 10 | `~ enters tapped unless you have N or more opponents` | Bountiful Promenade |
| 198 | 9 | `amplify N` | Aven Warhawk |
| 199 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 200 | 9 | `blight N` | Blighted Blackthorn |
| 201 | 9 | `choose target opponent` | Curious Herd |
| 202 | 9 | `cipher` | Call of the Nightwing |
| 203 | 9 | `creatures without flying can't block this turn` | Destructive Tampering |
| 204 | 9 | `dethrone` | Enraged Revolutionary |
| 205 | 9 | `dredge N` | Dakmor Salvage |
| 206 | 9 | `enchanted creature can't attack or block, and its activated abilities can't be activated` | Arachnus Web |
| 207 | 9 | `increment` | Ambitious Augmenter |
| 208 | 9 | `ingest` | Benthic Infiltrator |
| 209 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 210 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 211 | 9 | `pay N life` | Ambulatory Edifice |
| 212 | 9 | `put a land card from your hand onto the battlefield tapped` | Arboreal Grazer |
| 213 | 9 | `rampage N` | Aerathi Berserker |
| 214 | 9 | `remove this card from your deck before playing if you're not playing for ante` | Amulet of Quoz |
| 215 | 9 | `storied` | Balin, Loremaster |
| 216 | 9 | `switch target creature's power and toughness until end of turn` | About Face |
| 217 | 9 | `the next time a source of your choice would deal damage to you this turn, prevent that damage` | Bone Mask |
| 218 | 9 | `this spell costs {N} less to cast for each creature card in your graveyard` | Cyan, Vengeful Samurai |
| 219 | 9 | `this spell costs {N} less to cast for each creature in your party` | Coveted Prize |
| 220 | 9 | `~ becomes a N/N <tipo> artifact creature until end of turn` | Chimeric Idol |
| 221 | 9 | `~ enters with a shield counter on it` | Dapper Shieldmate |
| 222 | 8 | `as ~ enters, you may reveal a <terreno> or <terreno> card from your hand. if you don't, ~ enters tapped` | Foreboding Ruins |
| 223 | 8 | `choose an opponent` | Benevolent Offering |
| 224 | 8 | `echo {N}{g}` | Acridian |
| 225 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 226 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 227 | 8 | `haunt` | Absolver Thrull |
| 228 | 8 | `it gets +N/+N until end of turn for each other attacking <tipo>` | Angelic Captain |
| 229 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 230 | 8 | `look at target player's hand` | Clairvoyance |
| 231 | 8 | `madness {N}{r}` | Alchemist's Greeting |
| 232 | 8 | `manifest the top card of your library` | Primordial Mist |
| 233 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 234 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 235 | 8 | `players can't gain life` | Everlasting Torment |
| 236 | 8 | `protection from artifacts` | Infested Roothold |
| 237 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 238 | 8 | `return the exiled card to the battlefield under its owner's control` | Faceless Butcher |
| 239 | 8 | `switch ~'s power and toughness until end of turn` | Aeromoeba |
| 240 | 8 | `target player shuffles up to N target cards from their graveyard into their library` | Dwell on the Past |
| 241 | 8 | `those creatures don't untap during their controller's next untap step` | Adverse Conditions |
| 242 | 8 | `umbra armor` | Boar Umbra |
| 243 | 8 | `unearth {N}{b}` | Ashnod's Harvester |
| 244 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 245 | 8 | `~ can attack this turn as though it didn't have defender` | Dark Maze |
| 246 | 8 | `~ deals N damage divided as you choose among one or N targets` | Arc Mage |
| 247 | 8 | `~ enters tapped. as it enters, choose a color` | Big Apple, 3 a.m. |
| 248 | 7 | `+N: create a N/N <cor> <tipo> creature token` | Chandra, Gremlin Wrangler |
| 249 | 7 | `afterlife N` | Debtors' Transport |
| 250 | 7 | `attach ~ to it` | Cloak and Dagger |
| 251 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 252 | 7 | `choose a nonland card name` | Academic Probation |
| 253 | 7 | `conspire` | Barkshell Blessing |
| 254 | 7 | `converge — ~ enters with a +N/+N counter on it for each color of mana spent to cast it` | Crystalline Crawler |
| 255 | 7 | `create a token that's a copy of target creature you control` | Cackling Counterpart |
| 256 | 7 | `create x N/N <cor> <tipo> creature tokens` | An Unexpected Party // At the Door |
| 257 | 7 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 258 | 7 | `demonstrate` | Creative Technique |
| 259 | 7 | `echo {N}` | Extruder |
| 260 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 261 | 7 | `it deals N damage to target creature an opponent controls` | Blood Spatter Analysis |
| 262 | 7 | `jump-start` | Chemister's Insight |
| 263 | 7 | `morph {N}{b}` | Aphetto Exterminator |
| 264 | 7 | `morph {N}{g}{g}` | Hystrodon |
| 265 | 7 | `morph {N}{r}` | Ainok Tracker |
| 266 | 7 | `morph {u}` | Aphetto Alchemist |
| 267 | 7 | `mountaincycling {N}` | Bedhead Beastie |
| 268 | 7 | `pay {b}` | Drainpipe Vermin |
| 269 | 7 | `pay {w}` | Haazda Snare Squad |
| 270 | 7 | `plainscycling {N}` | Angel of the Ruins |
| 271 | 7 | `put a creature card from your hand onto the battlefield` | Akul the Unrepentant |
| 272 | 7 | `target creature deals damage to itself equal to its power` | Cut Propulsion |
| 273 | 7 | `target instant or sorcery card in your graveyard gains flashback until end of turn` | Archmage's Newt |
| 274 | 7 | `target land becomes the basic land type of your choice until end of turn` | Dream Thrush |
| 275 | 7 | `this spell costs {N} less to cast for each instant and sorcery card in your graveyard` | Bedlam Reveler |
| 276 | 7 | `tiered` | Cloud's Limit Break |
| 277 | 7 | `you may have ~ assign its combat damage as though it weren't blocked` | Deathcoil Wurm |
| 278 | 7 | `you may play lands from your graveyard` | Ancient Greenwarden |
| 279 | 7 | `~ becomes the creature type of your choice until end of turn` | Mistform Dreamer |
| 280 | 7 | `~ deals N damage divided as you choose among any number of targets` | Amethyst Dragon // Explosive Crystal |
| 281 | 7 | `~ deals damage equal to the sacrificed creature's power to any target` | Airdrop Condor |
| 282 | 7 | `~ gains protection from the color of your choice until end of turn` | Cartel Aristocrat |
| 283 | 6 | `affinity for <terreno>` | Dross Golem |
| 284 | 6 | `as ~ enters, choose a nonland card name` | Meddling Mage |
| 285 | 6 | `as ~ enters, you may reveal a <tipo> card from your hand. if you don't, ~ enters tapped` | Ancient Amphitheater |
| 286 | 6 | `attach ~ to target creature you control` | Cranial Plating |
| 287 | 6 | `bestow {N}{b}` | Baleful Eidolon |
| 288 | 6 | `cast this spell as though it had flash if you pay {N} more to cast it` | Asinine Antics |
| 289 | 6 | `choose up to one —` | Biblioplex Tomekeeper |
| 290 | 6 | `creatures with power less than ~'s power can't block it` | Aura Gnarlid |
| 291 | 6 | `cumulative upkeep {u}` | Arnjlot's Ascent |
| 292 | 6 | `dash {N}{b}` | Alesha's Vanguard |
| 293 | 6 | `each creature you control assigns combat damage equal to its toughness rather than its power` | Assault Formation |
| 294 | 6 | `each player shuffles their hand and graveyard into their library, then draws N cards` | Day's Undoing |
| 295 | 6 | `enchanted creature gets +N/+N and is goaded` | Acquired Mutation |
| 296 | 6 | `enchanted permanent can't attack or block, and its activated abilities can't be activated` | Detention Vortex |
| 297 | 6 | `gift a tapped <tipo>` | Into the Flood Maw |
| 298 | 6 | `if an opponent controls a <terreno> and you control a <terreno>, you may cast this spell without paying its mana cost` | Cho-Arrim Legate |
| 299 | 6 | `if damage would be dealt to ~, prevent that damage. remove a +N/+N counter from ~` | Phantom Centaur |
| 300 | 6 | `if you would gain life, you gain that much life plus N instead` | Angel of Vitality |
| 301 | 6 | `if you would gain life, you gain twice that much life instead` | Alhammarret's Archive |
| 302 | 6 | `islandcycling {N}` | Daggermaw Megalodon |
| 303 | 6 | `it deals N damage to target player or planeswalker` | Font of Ire |
| 304 | 6 | `it gets +N/+N until end of turn for each creature blocking it` | Berserk Murlodont |
| 305 | 6 | `look at the top N cards of target player's library` | Dimir Charm |
| 306 | 6 | `morph {N}{u}{u}` | Brine Elemental |
| 307 | 6 | `pay {N}{r}` | Akoum Stonewaker |
| 308 | 6 | `pay {g}` | Bog-Strider Ash |
| 309 | 6 | `play an additional land this turn` | Beanstalk Wurm // Plant Beans |
| 310 | 6 | `provoke` | Brontotherium |
| 311 | 6 | `reveal cards from the top of your library until you reveal a creature card` | Amplifire |
| 312 | 6 | `spend this mana only to cast an instant or sorcery spell` | Curious Homunculus // Voracious Reader |
| 313 | 6 | `suspend N—{N}{u}` | Deep-Sea Kraken |
| 314 | 6 | `suspend N—{g}` | Crashing Footfalls |
| 315 | 6 | `suspend N—{w}` | Heroes Remembered |
| 316 | 6 | `target creature an opponent controls can't block this turn` | Arena Athlete |
| 317 | 6 | `target creature blocks ~ this turn if able` | Maraleaf Rider |
| 318 | 6 | `target creature has base power and toughness N/N until end of turn` | Diminish |
| 319 | 6 | `target creature you control fights target creature you don't control` | Bushwhack |
| 320 | 6 | `that player draws an additional card` | Dictate of Kruphix |
| 321 | 6 | `the next N damage that would be dealt to ~ this turn is dealt to target creature you control instead` | Lancers en-Kor |
| 322 | 6 | `you get {e}{e}{e}{e}` | Aethertorch Renegade |
| 323 | 6 | `you get {tk}, then you may put a sticker on a nonland permanent you own` | Aerialephant |
| 324 | 6 | `your opponents can't gain life` | Archfiend of Despair |
| 325 | 6 | `~ becomes a N/N <cor> and <cor> <tipo> artifact creature with flying until end of turn` | Atarka Monument |
| 326 | 6 | `~ can't be blocked except by N or more creatures` | Guile |
| 327 | 6 | `~ enters with a +N/+N counter on it if you attacked this turn` | Cruel Administrator |
| 328 | 6 | `~ enters with x charge counters on it` | Astral Cornucopia |
| 329 | 6 | `~ gets +N/+N for each aura attached to it` | Evershrike |
| 330 | 5 | `<cor> legendary creatures you control have "bands with other legendary creatures."` | Adventurers' Guildhouse |
| 331 | 5 | `<tipo> offering` | Patron of the Akki |
| 332 | 5 | `all creatures able to block target creature this turn do so` | Alluring Scent |
| 333 | 5 | `as ~ enters, choose a card name` | Declaration of Naught |
| 334 | 5 | `as ~ enters, choose a color other than <cor>` | Black Dragon Gate |
| 335 | 5 | `as ~ enters, choose a player` | Handcuffs |
| 336 | 5 | `as ~ enters, choose a word` | Bicycle Elemental |
| 337 | 5 | `bestow {N}{r}` | Everflame Eidolon |
| 338 | 5 | `bestow {N}{u}` | Flitterstep Eidolon |
| 339 | 5 | `cast this spell only during combat before blockers are declared` | Blaze of Glory |
| 340 | 5 | `cast this spell only during the declare blockers step` | Choking Vines |
| 341 | 5 | `choose another player` | Double Cross |
| 342 | 5 | `choose one that hasn't been chosen this turn —` | Breeches, Eager Pillager |
| 343 | 5 | `choose up to N {p} worth of modes` | Season of Gathering |
| 344 | 5 | `commander enchantment` | Taught by Bruce Tarl |
| 345 | 5 | `cumulative upkeep—pay N life` | Dystopia |
| 346 | 5 | `detain target creature an opponent controls` | Azorius Arrester |
| 347 | 5 | `disguise {N}{w}` | Defenestrated Phantom |
| 348 | 5 | `each player can't cast more than one spell each turn` | Arcane Laboratory |
| 349 | 5 | `enchanted creature can't be blocked by <cor> creatures` | Black Scarab |
| 350 | 5 | `enchanted creature has "{t}: ~ deals N damage to any target."` | Fire Whip |
| 351 | 5 | `enchanted creature has protection from <cor>. this effect doesn't remove ~` | Black Ward |
| 352 | 5 | `enchanted land has "{t}: add N mana of any one color."` | Gift of Paradise |
| 353 | 5 | `enchanted permanent doesn't untap during its controller's untap step` | Coma Veil |
| 354 | 5 | `escalate {N}` | Blessed Alliance |
| 355 | 5 | `escape—{N}{b}, exile N other cards from your graveyard` | Fruit of Tizerus |
| 356 | 5 | `for each player, choose friend or foe` | Khorvath's Fury |
| 357 | 5 | `freerunning {N}{b}` | Brotherhood Ambushers |
| 358 | 5 | `have it deal damage equal to its power to target creature` | Laccolith Grunt |
| 359 | 5 | `have target creature get -N/-N until end of turn` | Blightcaster |
| 360 | 5 | `i — scry N` | Era of Enlightenment // Hand of Enlightenment |
| 361 | 5 | `if a <cor> source would deal damage to you, prevent N of that damage` | Sphere of Duty |
| 362 | 5 | `if a creature an opponent controls would die, exile it instead` | Garruk, Veiled Butcher |
| 363 | 5 | `if at least N <cor> mana was spent to cast this spell, ~ enters with a +N/+N counter on it` | Ardenvale Paladin |
| 364 | 5 | `if it's not your turn, you may exile a <cor> card from your hand rather than pay this spell's mana cost` | Force of Despair |
| 365 | 5 | `if you control N or more other lands, ~ enters tapped` | Cave of the Frost Dragon |
| 366 | 5 | `if you control a <terreno>, you may tap an untapped creature you control rather than pay this spell's mana cost` | Angelic Favor |
| 367 | 5 | `if you control a commander, you may cast this spell without paying its mana cost` | Deadly Rollick |
| 368 | 5 | `if you do, create a N/N <cor> <tipo> creature token` | Boneclad Necromancer |
| 369 | 5 | `if you do, you gain N life` | Carrion Imp |
| 370 | 5 | `if ~ was kicked, it enters with a +N/+N counter on it` | Ardent Soldier |
| 371 | 5 | `it deals N damage to each creature and each player` | Bloodfire Colossus |
| 372 | 5 | `it deals N damage to each opponent` | Fear of Burning Alive |
| 373 | 5 | `it endures N` | Dusyut Earthcarver |
| 374 | 5 | `it fights up to one target creature you don't control` | Apex Altisaur |
| 375 | 5 | `its controller creates a N/N <cor> <tipo> creature token` | Beast Within |
| 376 | 5 | `its controller creates a N/N <cor> <tipo> creature token with flying` | Angelic Ascension |
| 377 | 5 | `look at the top x cards of your library` | Flash of Insight |
| 378 | 5 | `megamorph {N}{u}` | Dirgur Nemesis |
| 379 | 5 | `morph {N}` | Proteus Machine |
| 380 | 5 | `multikicker {N}` | Batroc the Leaper |
| 381 | 5 | `mutate {N}{u}` | Archipelagore |
| 382 | 5 | `one or more target creatures become <cor> until end of turn` | Dwarven Song |
| 383 | 5 | `poison tolerance +N` | Burn the Phyresis |
| 384 | 5 | `prevent all combat damage that would be dealt by target creature this turn` | Fend Off |
| 385 | 5 | `prevent all combat damage that would be dealt to and dealt by that creature this turn` | Ebony Horse |
| 386 | 5 | `protection from <cor> and from <cor>` | Animar, Soul of Elements |
| 387 | 5 | `prowl {N}{b}` | Auntie's Snitch |
| 388 | 5 | `put a card an opponent owns from exile into that player's graveyard` | Mind Raker |
| 389 | 5 | `reconfigure {N}` | Armguard Familiar |
| 390 | 5 | `ripple N` | Surging Aether |
| 391 | 5 | `roll N dN and choose one result` | Arcane Endeavor |
| 392 | 5 | `spell commander` | Clear, the Mind |
| 393 | 5 | `swampcycling {N}` | Bebop, Warthog Warrior |
| 394 | 5 | `target creature attacks this turn if able` | Boiling Blood |
| 395 | 5 | `target creature can't be regenerated this turn` | Furnace Brood |
| 396 | 5 | `target creature can't block ~ this turn` | Duct Crawler |
| 397 | 5 | `target creature loses flying until end of turn` | Adarkar Windform |
| 398 | 5 | `target opponent exiles a card from their hand` | Kyoki, Sanity's Eclipse |
| 399 | 5 | `target opponent reveals a card at random from their hand` | Planeswalker's Favor |
| 400 | 5 | `target spell or permanent becomes <cor>` | Chaoslace |

### Por começo de frase (6 primeiras palavras, 7590 distintos)

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 236 | `look at the top N cards …` | Accumulate Wisdom |
| 2 | 195 | `this spell costs {N} less to …` | Academy Journeymage |
| 3 | 106 | `pay {N}` | Alistair, the Brigadier |
| 4 | 84 | `this spell can't be countered` | Abrupt Decay |
| 5 | 82 | `prevent the next N damage that …` | Abuna Acolyte |
| 6 | 82 | `spend this mana only to cast …` | Abstract Paintmage |
| 7 | 71 | `prevent all combat damage that would …` | Angelsong |
| 8 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 9 | 65 | `changeling` | Amoeboid Changeling |
| 10 | 64 | `~ enters with x +N/+N counters …` | Academy Elite |
| 11 | 63 | `create a token that's a copy …` | Anikthea, Hand of Erebos |
| 12 | 58 | `crew N` | Adventurer's Airship |
| 13 | 58 | `reveal the top N cards of …` | Adéwalé, Breaker of Chains |
| 14 | 57 | `if you control N or more …` | Agent of Treachery |
| 15 | 56 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 16 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 17 | 49 | `choose one or both —` | Against All Odds |
| 18 | 48 | `you get {e}{e}` | Aether Chaser |
| 19 | 47 | `look at the top card of …` | Amareth, the Lustrous |
| 20 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 21 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 22 | 46 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 23 | 45 | `start your engines!` | Aether Syphon |
| 24 | 44 | `attach it to target creature you …` | Barbed Bloodletter |
| 25 | 44 | `create x N/N <cor> <tipo> creature …` | Aang and Katara |
| 26 | 44 | `you may choose not to untap …` | Amber Prison |
| 27 | 43 | `infect` | Blackcleave Goblin |
| 28 | 43 | `it deals N damage to target …` | Annie Joins Up |
| 29 | 43 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 30 | 42 | `if you do, draw a card` | Academy Raider |
| 31 | 42 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 32 | 42 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 33 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 34 | 41 | `enchanted creature doesn't untap during its …` | Apathy |
| 35 | 41 | `proliferate` | Adaptive Sporesinger |
| 36 | 40 | `prevent all damage that would be …` | Al-abara's Carpet |
| 37 | 40 | `search your library and/or graveyard for …` | Ajani's Aid |
| 38 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 39 | 39 | `target creature can't block this turn` | Bola Warrior |
| 40 | 37 | `affinity for artifacts` | Assert Authority |
| 41 | 37 | `amass <tipo> N` | Aven Eternal |
| 42 | 36 | `it deals N damage to each …` | Battle-Scarred Goblin |
| 43 | 35 | `~ becomes a N/N <cor> and …` | Atarka Monument |
| 44 | 34 | `bushido N` | Araba Mothrider |
| 45 | 34 | `flip a coin` | Boompile |
| 46 | 34 | `~ gets +N/+N as long as …` | Angrath's Ambusher |
| 47 | 33 | `enchanted creature gets +N/+N and has …` | Arcane Teachings |
| 48 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 49 | 32 | `if a creature died this turn, …` | Bulette |
| 50 | 32 | `it gets +N/+N until end of …` | Act of Heroism |
| 51 | 31 | `it deals N damage to any …` | Ballista Charger |
| 52 | 31 | `toxic N` | Annex Sentry |
| 53 | 31 | `~ can't attack unless defending player …` | Armored Galleon |
| 54 | 30 | `as long as there are N …` | Bloodcurdler |
| 55 | 30 | `if ~ was kicked, it enters …` | Academy Drake |
| 56 | 29 | `it can't be regenerated` | Afterlife |
| 57 | 29 | `look at the top x cards …` | Consult the Star Charts |
| 58 | 28 | `ascend` | Andúril, Narsil Reforged |
| 59 | 28 | `it deals damage equal to its …` | Aerie Ouphes |
| 60 | 28 | `reveal the top card of your …` | Ad Nauseam |
| 61 | 27 | `aftermath` | Appeal // Authority |
| 62 | 27 | `creatures your opponents control get -N/-N …` | Archfiend of Sorrows |
| 63 | 27 | `~ deals N damage divided as …` | Aerial Volley |
| 64 | 26 | `buyback {N}` | Allay |
| 65 | 26 | `reveal cards from the top of …` | Amplifire |
| 66 | 26 | `wither` | Boggart Ram-Gang |
| 67 | 26 | `you may exert ~ as it …` | Ahn-Crop Champion |
| 68 | 25 | `if a player cast N or …` | Breakneck Rider // Neck Breaker |
| 69 | 25 | `if this card is in your …` | Gemstone Caverns |
| 70 | 25 | `if you control a creature with …` | Baird, Argivian Recruiter |
| 71 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 72 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 73 | 24 | `roll a dN` | Ancient Brass Dragon |
| 74 | 24 | `soulbond` | Deadeye Navigator |
| 75 | 24 | `split second` | Angel's Grace |
| 76 | 24 | `station` | Adagia, Windswept Bastion |
| 77 | 24 | `the ring tempts you` | Bilbo, Retired Burglar |
| 78 | 23 | `as ~ enters, you may reveal …` | Ancient Amphitheater |
| 79 | 23 | `exploit` | Colonel Autumn |
| 80 | 23 | `improvise` | Arc Reactor |
| 81 | 23 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 82 | 23 | `put a land card from your …` | Arboreal Grazer |
| 83 | 23 | `return that card to the battlefield …` | Angel of Condemnation |
| 84 | 22 | `as long as your devotion to …` | Athreos, God of Passage |
| 85 | 22 | `cast this spell only during the …` | Assassin's Blade |
| 86 | 22 | `evolve` | Adaptive Snapjaw |
| 87 | 22 | `monstrosity N` | Arbor Colossus |
| 88 | 22 | `return it to the battlefield under …` | Abuelo, Ancestral Echo |
| 89 | 22 | `search your library for up to …` | Celebrate the Harvest |
| 90 | 22 | `the next time a source of …` | Beacon of Destiny |
| 91 | 21 | `backup N` | Archpriest of Shadows |
| 92 | 21 | `bloodthirst N` | Battering Wurm |
| 93 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 94 | 21 | `if damage would be dealt to …` | Angel of Suffering |
| 95 | 21 | `spree` | Caught in the Crossfire |
| 96 | 21 | `venture into the dungeon` | Bar the Gate |
| 97 | 20 | `adapt N` | Aeromunculus |
| 98 | 20 | `bargain` | Agatha's Champion |
| 99 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 100 | 20 | `renown N` | Acolyte of the Inferno |
| 101 | 20 | `this spell costs {x} less to …` | Cavern-Hoard Dragon |
| 102 | 20 | `you control enchanted creature` | Abduction |
| 103 | 20 | `you take the initiative` | Aarakocra Sneak |
| 104 | 19 | `add N mana in any combination …` | Altar of the Lost |
| 105 | 19 | `add x mana of any one …` | Accomplished Alchemist |
| 106 | 19 | `choose target creature` | Arcbond |
| 107 | 19 | `devour N` | Bloodspore Thrinax |
| 108 | 19 | `inspired — whenever ~ becomes untapped, …` | Aerie Worshippers |
| 109 | 19 | `job select` | Astrologian's Planisphere |
| 110 | 19 | `living weapon` | Batterbone |
| 111 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 112 | 19 | `modular N` | Arcbound Bruiser |
| 113 | 19 | `this ability costs {N} less to …` | Battlefield Butcher |
| 114 | 19 | `vanishing N` | Aven Riftwatcher |
| 115 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 116 | 18 | `choose one that hasn't been chosen …` | Another Night in Vegas |
| 117 | 18 | `firebending N` | Azula, Cunning Usurper |
| 118 | 18 | `if that creature would die this …` | Agate Assault |
| 119 | 18 | `if that spell is countered this …` | Defabricate |
| 120 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 121 | 18 | `incubate N` | Blighted Burgeoning |
| 122 | 18 | `it explores` | Brazen Buccaneers |
| 123 | 18 | `myriad` | Banshee of the Dread Choir |
| 124 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 125 | 18 | `soulshift N` | Body of Jukai |
| 126 | 18 | `target player reveals their hand` | Distress |
| 127 | 18 | `~ deals damage equal to the …` | Airdrop Condor |
| 128 | 18 | `~ enters with N +N/+N counters …` | Ancient Imperiosaur |
| 129 | 17 | `+N: create a N/N <cor> <tipo> …` | Archangel Elspeth |
| 130 | 17 | `basic landcycling {N}` | Ash Barrens |
| 131 | 17 | `bolster N` | Abzan Advantage |
| 132 | 17 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 133 | 17 | `extort` | Basilica Guards |
| 134 | 17 | `fading N` | Ancient Hydra |
| 135 | 17 | `teamwork N` | Atlantis Attacks |
| 136 | 17 | `they can't be regenerated` | Child of Alara |
| 137 | 17 | `this ability triggers only once each …` | Basim Ibn Ishaq |
| 138 | 17 | `you get {e}` | Aether Hub |
| 139 | 17 | `~ can't attack or block unless …` | Bast, Panther Goddess |
| 140 | 16 | `affinity for <tipo>` | Angelic Observer |
| 141 | 16 | `assist` | Bloodborn Scoundrels |
| 142 | 16 | `fabricate N` | Accomplished Automaton |
| 143 | 16 | `if ~ would be put into …` | Baithook Angler // Hook-Haunt Drifter |
| 144 | 16 | `rebound` | Artful Maneuver |
| 145 | 16 | `target creature gets +N/+N and gains …` | Abnormal Endurance |
| 146 | 16 | `undying` | Butcher Ghoul |
| 147 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 148 | 16 | `~ can block an additional creature …` | Anurid Swarmsnapper |
| 149 | 15 | `choose N. you may choose the …` | Brokers Confluence |
| 150 | 15 | `choose one. if you control a …` | Akroma's Will |
| 151 | 15 | `i — create a N/N <cor> …` | Battle for Bretagard |
| 152 | 15 | `imprint — when ~ enters, you …` | Chrome Mox |
| 153 | 15 | `it deals that much damage to …` | Balefire Dragon |
| 154 | 15 | `its controller creates a N/N <cor> …` | Angelic Ascension |
| 155 | 15 | `learn` | Arcane Subtraction |
| 156 | 15 | `offspring {N}` | Bushy Bodyguard |
| 157 | 15 | `once during each of your turns, …` | Cramped Vents // Access Maze |
| 158 | 15 | `persist` | Glen Elendra Archmage |
| 159 | 15 | `sunburst` | Baton of Courage |
| 160 | 15 | `take an extra turn after this …` | Alrund's Epiphany |
| 161 | 15 | `target creature you control gains protection …` | Armored Guardian |
| 162 | 15 | `that player discards a card` | Blazing Specter |
| 163 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 164 | 15 | `you may cast this spell as …` | Armor of Thorns |
| 165 | 15 | `~ becomes a N/N <tipo> artifact …` | Chimeric Egg |
| 166 | 15 | `~ can't be blocked as long …` | Bouncing Beebles |
| 167 | 14 | `banding` | Ayesha Tanaka |
| 168 | 14 | `casualty N` | A Little Chat |
| 169 | 14 | `choose one or more —` | Black Market Connections |
| 170 | 14 | `hideaway N` | Cemetery Tampering |
| 171 | 14 | `if this spell was cast from …` | Approach of the Second Sun |
| 172 | 14 | `if you cast it from your …` | Angel of the Dire Hour |
| 173 | 14 | `if ~ is an enchantment, it …` | Hidden Ancients |
| 174 | 14 | `it connives` | A.I.M. Scientists |
| 175 | 14 | `it has "sacrifice this token: add …` | Awakening Zone |
| 176 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 177 | 14 | `rally — whenever ~ or another …` | Chasm Guide |
| 178 | 14 | `support N` | Aerie Auxiliary |
| 179 | 14 | `the next N damage that would …` | Carom |
| 180 | 14 | `unleash` | Bloodfray Giant |
| 181 | 14 | `you may cast this card from …` | Ebondeath, Dracolich |
| 182 | 14 | `you may play an additional land …` | Aesi, Tyrant of Gyre Strait |
| 183 | 14 | `~ enters tapped. as it enters, …` | Big Apple, 3 a.m. |
| 184 | 13 | `add N mana of any one …` | Astrolabe |
| 185 | 13 | `as long as enchanted permanent is …` | Aerial Modification |
| 186 | 13 | `battle cry` | Accorder Paladin |
| 187 | 13 | `cast target instant or sorcery card …` | Arcane Heist |
| 188 | 13 | `cast this spell only during combat …` | Aleatory |
| 189 | 13 | `choose a color` | Addle |
| 190 | 13 | `draft this card face up` | Agent of Acquisitions |
| 191 | 13 | `eerie — whenever an enchantment you …` | Balemurk Leech |
| 192 | 13 | `enchanted creature loses all abilities and …` | Amphibian Downpour |
| 193 | 13 | `for mirrodin!` | Barbed Batterfist |
| 194 | 13 | `fuse` | Alive // Well |
| 195 | 13 | `graft N` | Aquastrand Spider |
| 196 | 13 | `if a source would deal damage …` | Battletide Alchemist |
| 197 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 198 | 13 | `morph {N}{u}` | Ascending Aven |
| 199 | 13 | `put target creature on top of …` | Anchor to the Aether |
| 200 | 13 | `up to N target creatures can't …` | Abandon the Post |
| 201 | 13 | `~ enters with a number of …` | Bone Devourer |
| 202 | 12 | `+N: ~ deals N damage to …` | Angrath, Minotaur Pirate |
| 203 | 12 | `any player may activate this ability` | Deadly Designs |
| 204 | 12 | `cast this spell as though it …` | Asinine Antics |
| 205 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 206 | 12 | `commander creatures you own have "whenever …` | Agent of the Iron Throne |
| 207 | 12 | `echo {N}{r}` | Avalanche Riders |
| 208 | 12 | `enchanted creature can't attack or block, …` | Arachnus Web |
| 209 | 12 | `enlist` | Aradesh, the Founder |
| 210 | 12 | `equipped creature gets +N/+N for each …` | Blazing Sunsteel |
| 211 | 12 | `gift a card` | Coiling Rebirth |
| 212 | 12 | `if at least N <cor> mana …` | Ardenvale Paladin |
| 213 | 12 | `if one or more +N/+N counters …` | Branching Evolution |
| 214 | 12 | `if you gained life this turn, …` | Bre of Clan Stoutarm |
| 215 | 12 | `if you would gain life, you …` | Alhammarret's Archive |
| 216 | 12 | `kinship — at the beginning of …` | Ink Dissolver |
| 217 | 12 | `level N` | Builder's Talent |
| 218 | 12 | `manifest dread` | Abhorrent Oculus |
| 219 | 12 | `melee` | Adriana, Captain of the Guard |
| 220 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 221 | 12 | `phasing` | Breezekeeper |
| 222 | 12 | `play with the top card of …` | Benjamin Sisko, Besieged |
| 223 | 12 | `populate` | Ate-o'-Clock |
| 224 | 12 | `prevent the next x damage that …` | Acolyte's Reward |
| 225 | 12 | `ravenous` | Aberrant |
| 226 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 227 | 12 | `survival — at the beginning of …` | Acrobatic Cheerleader |
| 228 | 12 | `the next time a <cor> source …` | Circle of Protection: Black |
| 229 | 12 | `~ loses this ability and becomes …` | Calming Licid |
| 230 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 231 | 11 | `all creatures able to block ~ …` | Breaker of Armies |
| 232 | 11 | `all damage that would be dealt …` | Empyrial Archangel |
| 233 | 11 | `as long as ~ is untapped, …` | Archangel of Tithes |
| 234 | 11 | `as ~ enters, choose a color …` | Black Dragon Gate |
| 235 | 11 | `choose a card name` | Ancient Vendetta |
| 236 | 11 | `enchanted creature has "{t}: ~ deals …` | Archery Training |
| 237 | 11 | `if a creature dealt damage this …` | Anger of the Gods |
| 238 | 11 | `if a permanent left the battlefield …` | Aid from the Cowl |
| 239 | 11 | `if it's neither day nor night, …` | Brimstone Vandal |
| 240 | 11 | `if this spell was kicked, it …` | Aggressive Sabotage |
| 241 | 11 | `if you cast this spell during …` | Arrester's Admonition |
| 242 | 11 | `if you gained N or more …` | Angelic Accord |
| 243 | 11 | `level up {N}` | Caravan Escort |
| 244 | 11 | `manifest the top card of your …` | Fierce Invocation |
| 245 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 246 | 11 | `pay {x}` | Halo Forager |
| 247 | 11 | `put a creature card from your …` | Akul the Unrepentant |
| 248 | 11 | `repartee — whenever you cast an …` | Conciliator's Duelist |
| 249 | 11 | `retrace` | Call the Skybreaker |
| 250 | 11 | `reveal any number of <cor> cards …` | Brine Seer |
| 251 | 11 | `reveal this card as you draft …` | Aether Searcher |
| 252 | 11 | `squad {N}` | Arco-Flagellant |
| 253 | 11 | `target creature gets +N/+N until end …` | Compelled Duel |
| 254 | 11 | `they have "sacrifice this token: add …` | Birthing Hulk |
| 255 | 11 | `tribute N` | Fanatic of Xenagos |
| 256 | 11 | `when that creature dies this turn, …` | A Good Day to Die |
| 257 | 11 | `{N}, exile this card from your …` | Buried Treasure |
| 258 | 11 | `{N}, return a land you control …` | Floodbringer |
| 259 | 11 | `~ becomes a N/N <cor> <tipo> …` | Chronatog Totem |
| 260 | 11 | `~ can't attack unless you control …` | Chief Warg's Company |
| 261 | 11 | `~ deals damage to target creature …` | Beacon Bolt |
| 262 | 11 | `~ deals x damage divided as …` | Aurelia's Fury |
| 263 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 264 | 10 | `change the target of target spell …` | Deflection |
| 265 | 10 | `discover N` | Etali's Favor |
| 266 | 10 | `double the number of +N/+N counters …` | Big Mother Mouser |
| 267 | 10 | `enchanted creature gets +N/+N for each …` | Alpha Status |
| 268 | 10 | `flurry — whenever you cast your …` | Aligned Heart |
| 269 | 10 | `if an opponent controls more lands …` | Claim Jumper |
| 270 | 10 | `if an opponent lost life this …` | Arrogant Outlaw |
| 271 | 10 | `if it was kicked, return target …` | Balduvian Atrocity |
| 272 | 10 | `if you control a <terreno>, you …` | Angelic Favor |
| 273 | 10 | `if you do, draw N cards` | Abandon Attachments |
| 274 | 10 | `if you do, search your library …` | Academy Rector |
| 275 | 10 | `if you would draw a card, …` | Abundance |
| 276 | 10 | `madness {N}{b}` | Biting Rain |
| 277 | 10 | `morph {N}{w}` | Aven Liberator |
| 278 | 10 | `partner` | Akiri, Line-Slinger |
| 279 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 280 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 281 | 10 | `pay {N}{w}` | Cradle of Vitality |
| 282 | 10 | `read ahead` | Braids's Frightful Return |
| 283 | 10 | `target creature you control fights target …` | Barroom Brawl |
| 284 | 10 | `that player loses N life` | Ashenmoor Liege |
| 285 | 10 | `training` | Apprentice Sharpshooter |
| 286 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 287 | 10 | `when you next cast an instant …` | Doublecast |
| 288 | 10 | `{N}{b}, exile this card from your …` | Bonebind Orator |
| 289 | 10 | `~ can't be the target of …` | Bartel Runeaxe |
| 290 | 10 | `~ enters tapped unless a player …` | Abandoned Campground |
| 291 | 10 | `~ enters tapped unless you have …` | Bountiful Promenade |
| 292 | 10 | `~ enters with a shield counter …` | Captain America, Super-Soldier |
| 293 | 10 | `~ has flying as long as …` | Croakid Amphibonaut |
| 294 | 9 | `+N: up to one target creature …` | Garruk, Unleashed |
| 295 | 9 | `add one mana of any color …` | Artist Alley |
| 296 | 9 | `amplify N` | Aven Warhawk |
| 297 | 9 | `at the beginning of the next …` | Drive to Work |
| 298 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 299 | 9 | `blight N` | Blighted Blackthorn |
| 300 | 9 | `choose target opponent` | Curious Herd |
| 301 | 9 | `cipher` | Call of the Nightwing |
| 302 | 9 | `cohort — {t}, tap an untapped …` | Akoum Flameseeker |
| 303 | 9 | `creatures without flying can't block this …` | Destructive Tampering |
| 304 | 9 | `dethrone` | Enraged Revolutionary |
| 305 | 9 | `dredge N` | Dakmor Salvage |
| 306 | 9 | `enchanted creature gets +N/+N and can't …` | Aether Tunnel |
| 307 | 9 | `enchanted creature gets +N/+N as long …` | Bonds of Faith |
| 308 | 9 | `have ~ deal N damage to …` | Boggart Shenanigans |
| 309 | 9 | `if a creature an opponent controls …` | Garruk, Veiled Butcher |
| 310 | 9 | `if it was kicked, destroy target …` | Benalish Emissary |
| 311 | 9 | `if one or more tokens would …` | Adrix and Nev, Twincasters |
| 312 | 9 | `if you do, create a N/N …` | Ajani's Last Stand |
| 313 | 9 | `if you would draw a card …` | Bard, King of Dale |
| 314 | 9 | `increment` | Ambitious Augmenter |
| 315 | 9 | `ingest` | Benthic Infiltrator |
| 316 | 9 | `it deals damage equal to the …` | Barret Wallace |
| 317 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 318 | 9 | `mill N cards, then you may …` | Acolyte of Affliction |
| 319 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 320 | 9 | `opus — whenever you cast an …` | Colorstorm Stallion |
| 321 | 9 | `pay N life` | Ambulatory Edifice |
| 322 | 9 | `rampage N` | Aerathi Berserker |
| 323 | 9 | `remove this card from your deck …` | Amulet of Quoz |
| 324 | 9 | `return the exiled card to the …` | Faceless Butcher |
| 325 | 9 | `storied` | Balin, Loremaster |
| 326 | 9 | `switch target creature's power and toughness …` | About Face |
| 327 | 9 | `those creatures don't untap during their …` | Adverse Conditions |
| 328 | 9 | `when you cast this spell, copy …` | Echo Storm |
| 329 | 9 | `when you cycle this card, you …` | Choking Tethers |
| 330 | 8 | `all <tipo> have "{N}, sacrifice ~: …` | Acidic Sliver |
| 331 | 8 | `any number of target players each …` | Cabal Conditioning |
| 332 | 8 | `at the beginning of your next …` | Casey Jones, Vigilante |
| 333 | 8 | `change the text of target spell …` | Alter Reality |
| 334 | 8 | `choose an opponent` | Benevolent Offering |
| 335 | 8 | `choose target creature you control and …` | Beastie Beatdown |
| 336 | 8 | `converge — ~ enters with a …` | Crystalline Crawler |
| 337 | 8 | `coven — at the beginning of …` | Candlegrove Witch |
| 338 | 8 | `create x N/N <cor> <tipo> <tipo> …` | Defenders of Humanity |
| 339 | 8 | `each player shuffles their hand and …` | Day's Undoing |
| 340 | 8 | `echo {N}{g}` | Acridian |
| 341 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 342 | 8 | `enchanted creature can't be blocked by …` | Artifact Ward |
| 343 | 8 | `enchanted creature has base power and …` | Almost Perfect |
| 344 | 8 | `enchanted land is a N/N <cor> …` | Corrupted Zendikon |
| 345 | 8 | `enchanted permanent can't attack or block, …` | Detention Vortex |
| 346 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 347 | 8 | `haunt` | Absolver Thrull |
| 348 | 8 | `have it deal N damage to …` | Aether Charge |
| 349 | 8 | `have ~ become a copy of …` | Artisan of Forms |
| 350 | 8 | `if an opponent controls a <terreno> …` | Cho-Arrim Legate |
| 351 | 8 | `if you control a <cor> permanent, …` | Bloodhall Ooze |
| 352 | 8 | `if you've cast a noncreature spell …` | Alicia Masters, Skilled Sculptor |
| 353 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 354 | 8 | `look at target player's hand` | Clairvoyance |
| 355 | 8 | `madness {N}{r}` | Alchemist's Greeting |
| 356 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 357 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 358 | 8 | `players can't gain life` | Everlasting Torment |
| 359 | 8 | `protection from artifacts` | Infested Roothold |
| 360 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 361 | 8 | `search its controller's graveyard, hand, and …` | Counterbore |
| 362 | 8 | `spells your opponents cast that target …` | Boreal Elemental |
| 363 | 8 | `switch ~'s power and toughness until …` | Aeromoeba |
| 364 | 8 | `target creature you control gets +N/+N …` | Burrog Barrage |
| 365 | 8 | `target instant or sorcery card in …` | Archmage's Newt |
| 366 | 8 | `target player shuffles up to N …` | Dwell on the Past |
| 367 | 8 | `then if it has N or …` | Heirloom Mirror // Inherited Fiend |
| 368 | 8 | `umbra armor` | Boar Umbra |
| 369 | 8 | `unearth {N}{b}` | Ashnod's Harvester |
| 370 | 8 | `up to N target creatures each …` | Abandon Reason |
| 371 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 372 | 8 | `you may pay {w}{u}{b}{r}{g} rather than …` | Bringer of Green Zenith's Twilight |
| 373 | 8 | `you may reveal this card from …` | Chancellor of the Annex |
| 374 | 8 | `{t}: ~ deals N damage to …` | Apprentice Sorcerer |
| 375 | 8 | `~ can attack this turn as …` | Dark Maze |
| 376 | 8 | `~ gets +N/+N for each aura …` | Champion of the Flame |
| 377 | 8 | `~ gets +N/+N for each other …` | Desmond Miles |
| 378 | 8 | `~ gets +N/+N until end of …` | Creeping Trailblazer |
| 379 | 7 | `+N: put a +N/+N counter on …` | Ajani, Adversary of Tyrants |
| 380 | 7 | `afterlife N` | Debtors' Transport |
| 381 | 7 | `as long as ~ has N …` | Ezio, Brash Novice |
| 382 | 7 | `as ~ enters the battlefield, choose …` | Catch of the Day |
| 383 | 7 | `as ~ enters, choose a card …` | Declaration of Naught |
| 384 | 7 | `attach ~ to it` | Cloak and Dagger |
| 385 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 386 | 7 | `cast an instant or sorcery spell …` | Diviner of Mist |
| 387 | 7 | `channel — {N}{g}, discard this card: …` | Bamboo Grove Archer |
| 388 | 7 | `choose a nonland card name` | Academic Probation |
| 389 | 7 | `conspire` | Barkshell Blessing |
| 390 | 7 | `creatures with power less than ~'s …` | Aura Gnarlid |
| 391 | 7 | `creatures you control get +N/+N and …` | Aardwolf's Advantage |
| 392 | 7 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 393 | 7 | `demonstrate` | Creative Technique |
| 394 | 7 | `distribute N +N/+N counters among one …` | Abzan Charm |
| 395 | 7 | `each creature card in your graveyard …` | Ashes of the Fallen |
| 396 | 7 | `each player can't cast more than …` | Arcane Laboratory |
| 397 | 7 | `echo {N}` | Extruder |
| 398 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 399 | 7 | `enchanted creature gets +N/+N and is …` | Acquired Mutation |
| 400 | 7 | `enchanted creature has "at the beginning …` | Commander's Authority |

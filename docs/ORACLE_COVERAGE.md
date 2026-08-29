# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-24T21:01:57.524+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 10324 (30.8%)
- Não jogáveis: 23194 (69.2%)
- Travadas com trecho de texto: 17411 · sem trecho, só com motivo: 5783
- Tempo de importação: 15.5s
- SQLite gerado: 93.2 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 10324 | 30.8% |
| Pauper | 10791 | 5526 | 51.2% |
| Standard | 4885 | 1346 | 27.6% |
| Modern | 22447 | 7787 | 34.7% |
| Comuns e incomuns | 20908 | 8518 | 40.7% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2088 | 537 | 280 | 1307 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 1641 | 210 | 312 | 952 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 669 | 121 | 81 | 377 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Pôr e tirar marcadores | 583 | 118 | 170 | 416 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 5 | Quantidade não reconhecida | 457 | 95 | 57 | 270 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Aberrant Manawurm |
| 6 | Redução e aumento de custo de lançamento | 454 | 113 | 111 | 330 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 7 | Entra virado, entra com marcadores, substituição de entrada | 379 | 86 | 62 | 245 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 8 | Sacrificar e descartar | 326 | 61 | 47 | 199 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 9 | Causar dano | 304 | 85 | 33 | 204 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 10 | Exilar | 185 | 44 | 30 | 155 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 11 | Não pode bloquear nem atacar até o fim do turno | 165 | 85 | 24 | 133 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 12 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 153 | 25 | 40 | 86 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 13 | Devolver do cemitério para a mão ou para o campo | 151 | 26 | 26 | 99 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 14 | Modo: escolha uma ou mais opções | 134 | 3 | 30 | 68 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 15 | Scry, surveil, moer | 134 | 36 | 38 | 108 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Aang's Iceberg |
| 16 | Buscar na biblioteca e pôr direto no campo | 108 | 12 | 19 | 75 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 17 | Mana de qualquer cor | 90 | 13 | 19 | 55 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 18 | Buscar na biblioteca e pôr na mão | 74 | 4 | 9 | 60 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | Ajani's Aid |
| 19 | Pump em alvo somado a palavra-chave, até o fim do turno | 72 | 29 | 14 | 52 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 20 | Virar e desvirar | 65 | 18 | 7 | 49 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Ahn-Crop Champion |
| 21 | Pump ou debuff de massa | 63 | 11 | 9 | 40 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 22 | Ganhar controle de permanente | 10 | 3 | 1 | 8 | 'Effect::GainControl { duration }' | Evil's Thrall |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 788 | 332 | 83 | 549 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 484 | 201 | 49 | 374 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 425 | 111 | 91 | 334 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (com fonte, do próximo N, this turn) | 308 | 155 | 5 | 156 | sabor "total e contínuo" ('PreventAllDamage'/'PreventCombatDamage'/'PreventNoncombatDamage') já compila (24/08/2026) — falta escopo de FONTE ("by artifact sources"), escudo com QUANTIDADE ("prevent the next N damage", precisa de estado que decrementa) e efeito CONTÍNUO TEMPORÁRIO criado por mágica ("this turn", a maioria de Fog/Darkness/Circle of Protection) | Abuna Acolyte |
| 5 | Ficha com corpo que 'TokenSpec' não descreve | 268 | 39 | 64 | 174 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 6 | Escolher tipo ou cor ao entrar no campo | 211 | 26 | 19 | 96 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Addle |
| 7 | Custo de mana ou de ativação não representável | 137 | 35 | 48 | 103 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 8 | Ficha que é cópia de outro permanente | 130 | 0 | 30 | 84 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 9 | Revelar cartas (mão, topo da biblioteca) | 125 | 11 | 17 | 76 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 10 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 11 | Contadores de energia {E} | 121 | 36 | 0 | 90 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 12 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 13 | Cara ou coroa, dados | 108 | 15 | 1 | 41 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 14 | Contramágica condicional ("a menos que pague") | 108 | 37 | 4 | 61 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 15 | Designações: monarca, iniciativa, bênção da cidade | 107 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 16 | Não desvira no passo de desvirar | 106 | 11 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 17 | Não pode ser contraespelado | 104 | 4 | 21 | 90 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 18 | Regenerar | 97 | 32 | 0 | 38 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 19 | Ataca ou bloqueia se puder, precisa ser bloqueado | 91 | 35 | 9 | 73 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 20 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 21 | Não pode ser bloqueado (estático, permanente) | 17 | 5 | 6 | 12 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Ant-Man, Elusive Avenger |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10861 cartas** (2396 em Pauper, 1577 em Standard, 6818 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 10939 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 400 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 192 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 106 | `pay {N}` | Alistair, the Brigadier |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 65 | `changeling` | Amoeboid Changeling |
| 5 | 65 | `crew N` | Adventurer's Airship |
| 6 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 7 | 50 | `you get {e}{e}` | Aether Chaser |
| 8 | 49 | `prevent the next N damage that would be dealt to any target this turn` | Abuna Acolyte |
| 9 | 49 | `~ enters with x +N/+N counters on it` | Balduvian Hydra |
| 10 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 11 | 45 | `start your engines!` | Aether Syphon |
| 12 | 44 | `if you do, draw a card` | Academy Raider |
| 13 | 43 | `infect` | Blackcleave Goblin |
| 14 | 42 | `you may choose not to untap ~ during your untap step` | Amber Prison |
| 15 | 42 | `you may look at the top card of your library any time` | All-You-Can-Eat Buffet |
| 16 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 17 | 40 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 18 | 40 | `proliferate` | Adaptive Sporesinger |
| 19 | 40 | `target creature can't block this turn` | Bola Warrior |
| 20 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 21 | 39 | `amass <tipo> N` | Aven Eternal |
| 22 | 37 | `affinity for artifacts` | Assert Authority |
| 23 | 35 | `flip a coin` | Boompile |
| 24 | 34 | `bushido N` | Araba Mothrider |
| 25 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 26 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 27 | 32 | `it can't be regenerated` | Afterlife |
| 28 | 31 | `toxic N` | Annex Sentry |
| 29 | 30 | `look at the top card of your library` | Amareth, the Lustrous |
| 30 | 28 | `ascend` | Andúril, Narsil Reforged |
| 31 | 28 | `prevent all combat damage that would be dealt this turn` | Angelsong |
| 32 | 27 | `aftermath` | Appeal // Authority |
| 33 | 27 | `station` | Adagia, Windswept Bastion |
| 34 | 26 | `buyback {N}` | Allay |
| 35 | 26 | `the ring tempts you` | Bilbo, Retired Burglar |
| 36 | 26 | `wither` | Boggart Ram-Gang |
| 37 | 25 | `if a player cast N or more spells last turn, transform ~` | Breakneck Rider // Neck Breaker |
| 38 | 25 | `roll a dN` | Ancient Brass Dragon |
| 39 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 40 | 24 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 41 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 42 | 24 | `soulbond` | Deadeye Navigator |
| 43 | 24 | `split second` | Angel's Grace |
| 44 | 24 | `~ can't attack unless defending player controls an <terreno>` | Armored Galleon |
| 45 | 23 | `exploit` | Colonel Autumn |
| 46 | 23 | `improvise` | Arc Reactor |
| 47 | 22 | `evolve` | Adaptive Snapjaw |
| 48 | 22 | `monstrosity N` | Arbor Colossus |
| 49 | 22 | `venture into the dungeon` | Bar the Gate |
| 50 | 21 | `backup N` | Archpriest of Shadows |
| 51 | 21 | `bloodthirst N` | Battering Wurm |
| 52 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 53 | 21 | `soulshift N` | Body of Jukai |
| 54 | 21 | `spree` | Caught in the Crossfire |
| 55 | 20 | `adapt N` | Aeromunculus |
| 56 | 20 | `bargain` | Agatha's Champion |
| 57 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 58 | 20 | `renown N` | Acolyte of the Inferno |
| 59 | 20 | `you control enchanted creature` | Abduction |
| 60 | 20 | `you take the initiative` | Aarakocra Sneak |
| 61 | 19 | `choose target creature` | Arcbond |
| 62 | 19 | `devour N` | Bloodspore Thrinax |
| 63 | 19 | `if that creature would die this turn, exile it instead` | Agate Assault |
| 64 | 19 | `job select` | Astrologian's Planisphere |
| 65 | 19 | `living weapon` | Batterbone |
| 66 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 67 | 19 | `modular N` | Arcbound Bruiser |
| 68 | 19 | `vanishing N` | Aven Riftwatcher |
| 69 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 70 | 18 | `basic landcycling {N}` | Ash Barrens |
| 71 | 18 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 72 | 18 | `firebending N` | Azula, Cunning Usurper |
| 73 | 18 | `if this card is in your opening hand, you may begin the game with it on the battlefield` | Leyline Axe |
| 74 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 75 | 18 | `incubate N` | Blighted Burgeoning |
| 76 | 18 | `it explores` | Brazen Buccaneers |
| 77 | 18 | `myriad` | Banshee of the Dread Choir |
| 78 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 79 | 18 | `you get {e}` | Aether Hub |
| 80 | 17 | `bolster N` | Abzan Advantage |
| 81 | 17 | `extort` | Basilica Guards |
| 82 | 17 | `fading N` | Ancient Hydra |
| 83 | 17 | `look at the top N cards of your library, then put them back in any order` | Aven Fateshaper |
| 84 | 17 | `return that card to the battlefield under its owner's control at the beginning of the next end step` | Angel of Condemnation |
| 85 | 17 | `teamwork N` | Atlantis Attacks |
| 86 | 17 | `they can't be regenerated` | Child of Alara |
| 87 | 16 | `affinity for <tipo>` | Angelic Observer |
| 88 | 16 | `assist` | Bloodborn Scoundrels |
| 89 | 16 | `fabricate N` | Accomplished Automaton |
| 90 | 16 | `fuse` | Alive // Well |
| 91 | 16 | `if ~ was kicked, it enters with N +N/+N counters on it` | Academy Drake |
| 92 | 16 | `persist` | Glen Elendra Archmage |
| 93 | 16 | `rebound` | Artful Maneuver |
| 94 | 16 | `that player discards a card` | Blazing Specter |
| 95 | 16 | `undying` | Butcher Ghoul |
| 96 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 97 | 15 | `choose N. you may choose the same mode more than once` | Brokers Confluence |
| 98 | 15 | `it has "sacrifice this token: add {c}."` | Adverse Conditions |
| 99 | 15 | `learn` | Arcane Subtraction |
| 100 | 15 | `level N` | Alchemist's Talent |
| 101 | 15 | `offspring {N}` | Bushy Bodyguard |
| 102 | 15 | `sunburst` | Baton of Courage |
| 103 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 104 | 14 | `banding` | Ayesha Tanaka |
| 105 | 14 | `cast this spell only during the declare attackers step and only if you've been attacked this step` | Assassin's Blade |
| 106 | 14 | `casualty N` | A Little Chat |
| 107 | 14 | `hideaway N` | Cemetery Tampering |
| 108 | 14 | `if ~ would be put into a graveyard from anywhere, exile it instead` | Baithook Angler // Hook-Haunt Drifter |
| 109 | 14 | `it connives` | A.I.M. Scientists |
| 110 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 111 | 14 | `support N` | Aerie Auxiliary |
| 112 | 14 | `this spell costs {N} less to cast if you control a <tipo>` | Academy Journeymage |
| 113 | 14 | `unleash` | Bloodfray Giant |
| 114 | 14 | `you may play an additional land on each of your turns` | Aesi, Tyrant of Gyre Strait |
| 115 | 13 | `battle cry` | Accorder Paladin |
| 116 | 13 | `choose a color` | Addle |
| 117 | 13 | `choose one. if you control a commander as you cast this spell, you may choose both instead` | Akroma's Will |
| 118 | 13 | `draft this card face up` | Agent of Acquisitions |
| 119 | 13 | `for mirrodin!` | Barbed Batterfist |
| 120 | 13 | `graft N` | Aquastrand Spider |
| 121 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 122 | 13 | `morph {N}{u}` | Ascending Aven |
| 123 | 13 | `prevent the next N damage that would be dealt to target creature this turn` | Abuna's Chant |
| 124 | 13 | `put a land card from your hand onto the battlefield` | Broken Bond |
| 125 | 13 | `target creature you control gains protection from the color of your choice until end of turn` | Armored Guardian |
| 126 | 13 | `up to N target creatures can't block this turn` | Abandon the Post |
| 127 | 12 | `add N mana of any one color` | Astrolabe |
| 128 | 12 | `any player may activate this ability` | Deadly Designs |
| 129 | 12 | `as long as your devotion to <cor> and <cor> is less than N, ~ isn't a creature` | Athreos, God of Passage |
| 130 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 131 | 12 | `echo {N}{r}` | Avalanche Riders |
| 132 | 12 | `enlist` | Aradesh, the Founder |
| 133 | 12 | `gift a card` | Coiling Rebirth |
| 134 | 12 | `if that spell is countered this way, exile it instead of putting it into its owner's graveyard` | Defabricate |
| 135 | 12 | `kinship — at the beginning of your upkeep, you may look at the top card of your library. if it shares a creature type with ~, you may reveal it. if…` | Ink Dissolver |
| 136 | 12 | `manifest dread` | Abhorrent Oculus |
| 137 | 12 | `melee` | Adriana, Captain of the Guard |
| 138 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 139 | 12 | `phasing` | Breezekeeper |
| 140 | 12 | `play with the top card of your library revealed` | Benjamin Sisko, Besieged |
| 141 | 12 | `populate` | Ate-o'-Clock |
| 142 | 12 | `ravenous` | Aberrant |
| 143 | 12 | `return it to the battlefield under its owner's control at the beginning of the next end step` | Abuelo, Ancestral Echo |
| 144 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 145 | 12 | `they have "sacrifice this token: add {c}."` | Birthing Hulk |
| 146 | 12 | `~ loses this ability and becomes an aura enchantment with enchant creature` | Calming Licid |
| 147 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 148 | 11 | `choose a card name` | Ancient Vendetta |
| 149 | 11 | `dredge N` | Dakmor Salvage |
| 150 | 11 | `if it's neither day nor night, it becomes day as ~ enters` | Brimstone Vandal |
| 151 | 11 | `if you do, draw N cards` | Abandon Attachments |
| 152 | 11 | `level up {N}` | Caravan Escort |
| 153 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 154 | 11 | `partner` | Akiri, Line-Slinger |
| 155 | 11 | `pay {N}{w}` | Cradle of Vitality |
| 156 | 11 | `pay {x}` | Halo Forager |
| 157 | 11 | `retrace` | Call the Skybreaker |
| 158 | 11 | `reveal any number of <cor> cards in your hand` | Brine Seer |
| 159 | 11 | `squad {N}` | Arco-Flagellant |
| 160 | 11 | `that player loses N life` | Ashenmoor Liege |
| 161 | 11 | `tribute N` | Fanatic of Xenagos |
| 162 | 11 | `~ can block an additional creature each combat` | Foriysian Brigade |
| 163 | 10 | `all creatures able to block ~ do so` | Breaker of Armies |
| 164 | 10 | `as long as your devotion to <cor> is less than N, ~ isn't a creature` | Erebos, Bleak-Hearted |
| 165 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 166 | 10 | `choose one that hasn't been chosen —` | Another Night in Vegas |
| 167 | 10 | `create a token that's a copy of ~` | Bloodforged Battle-Axe |
| 168 | 10 | `discover N` | Etali's Favor |
| 169 | 10 | `equipped creature gets +N/+N and has protection from <cor> and from <cor>` | Sword of Body and Mind |
| 170 | 10 | `if a creature dealt damage this way would die this turn, exile it instead` | Anger of the Gods |
| 171 | 10 | `it deals N damage to any target` | Barbarian Ring |
| 172 | 10 | `look at the top card of target player's library` | Dewdrop Spy |
| 173 | 10 | `madness {N}{b}` | Biting Rain |
| 174 | 10 | `madness {N}{r}` | Abandon Reason |
| 175 | 10 | `morph {N}{w}` | Aven Liberator |
| 176 | 10 | `pay N life` | Ambulatory Edifice |
| 177 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 178 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 179 | 10 | `plainscycling {N}` | Alabaster Host Intercessor |
| 180 | 10 | `read ahead` | Braids's Frightful Return |
| 181 | 10 | `spend this mana only to cast a creature spell` | Abundant Countryside |
| 182 | 10 | `the next time a <cor> source of your choice would deal damage to you this turn, prevent that damage` | Circle of Protection: Black |
| 183 | 10 | `this spell costs {N} less to cast if it targets a tapped creature` | Ajani's Response |
| 184 | 10 | `training` | Apprentice Sharpshooter |
| 185 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 186 | 10 | `you may cast this spell as though it had flash. if you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes…` | Armor of Thorns |
| 187 | 10 | `~ enters tapped unless a player has N or less life` | Abandoned Campground |
| 188 | 10 | `~ enters tapped unless you have N or more opponents` | Bountiful Promenade |
| 189 | 9 | `amplify N` | Aven Warhawk |
| 190 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 191 | 9 | `blight N` | Blighted Blackthorn |
| 192 | 9 | `choose target opponent` | Curious Herd |
| 193 | 9 | `cipher` | Call of the Nightwing |
| 194 | 9 | `conspire` | Aethertow |
| 195 | 9 | `creatures without flying can't block this turn` | Destructive Tampering |
| 196 | 9 | `dethrone` | Enraged Revolutionary |
| 197 | 9 | `enchanted creature can't attack or block, and its activated abilities can't be activated` | Arachnus Web |
| 198 | 9 | `haunt` | Absolver Thrull |
| 199 | 9 | `increment` | Ambitious Augmenter |
| 200 | 9 | `ingest` | Benthic Infiltrator |
| 201 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 202 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 203 | 9 | `put a land card from your hand onto the battlefield tapped` | Arboreal Grazer |
| 204 | 9 | `rampage N` | Aerathi Berserker |
| 205 | 9 | `remove this card from your deck before playing if you're not playing for ante` | Amulet of Quoz |
| 206 | 9 | `storied` | Balin, Loremaster |
| 207 | 9 | `switch target creature's power and toughness until end of turn` | About Face |
| 208 | 9 | `the next time a source of your choice would deal damage to you this turn, prevent that damage` | Bone Mask |
| 209 | 9 | `this spell costs {N} less to cast for each creature card in your graveyard` | Cyan, Vengeful Samurai |
| 210 | 9 | `this spell costs {N} less to cast for each creature in your party` | Coveted Prize |
| 211 | 9 | `umbra armor` | Boar Umbra |
| 212 | 9 | `unearth {N}{b}` | Ashnod's Harvester |
| 213 | 9 | `~ becomes a N/N <tipo> artifact creature until end of turn` | Chimeric Idol |
| 214 | 9 | `~ enters with a shield counter on it` | Dapper Shieldmate |
| 215 | 8 | `as ~ enters, you may reveal a <terreno> or <terreno> card from your hand. if you don't, ~ enters tapped` | Foreboding Ruins |
| 216 | 8 | `choose an opponent` | Benevolent Offering |
| 217 | 8 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 218 | 8 | `echo {N}{g}` | Acridian |
| 219 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 220 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 221 | 8 | `it deals N damage to target creature` | Barrels of Blasting Jelly |
| 222 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 223 | 8 | `look at target player's hand` | Clairvoyance |
| 224 | 8 | `manifest the top card of your library` | Primordial Mist |
| 225 | 8 | `morph {N}{g}{g}` | Hystrodon |
| 226 | 8 | `mountaincycling {N}` | Bedhead Beastie |
| 227 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 228 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 229 | 8 | `pay {b}` | Drainpipe Vermin |
| 230 | 8 | `players can't gain life` | Everlasting Torment |
| 231 | 8 | `protection from artifacts` | Infested Roothold |
| 232 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 233 | 8 | `return the exiled card to the battlefield under its owner's control` | Faceless Butcher |
| 234 | 8 | `switch ~'s power and toughness until end of turn` | Aeromoeba |
| 235 | 8 | `target player shuffles up to N target cards from their graveyard into their library` | Dwell on the Past |
| 236 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 237 | 8 | `you may have ~ assign its combat damage as though it weren't blocked` | Deathcoil Wurm |
| 238 | 8 | `~ can attack this turn as though it didn't have defender` | Dark Maze |
| 239 | 8 | `~ enters tapped. as it enters, choose a color` | Big Apple, 3 a.m. |
| 240 | 7 | `+N: create a N/N <cor> <tipo> creature token` | Chandra, Gremlin Wrangler |
| 241 | 7 | `afterlife N` | Debtors' Transport |
| 242 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 243 | 7 | `choose a nonland card name` | Academic Probation |
| 244 | 7 | `converge — ~ enters with a +N/+N counter on it for each color of mana spent to cast it` | Crystalline Crawler |
| 245 | 7 | `create a token that's a copy of target creature you control` | Cackling Counterpart |
| 246 | 7 | `create x N/N <cor> <tipo> creature tokens` | An Unexpected Party // At the Door |
| 247 | 7 | `demonstrate` | Creative Technique |
| 248 | 7 | `echo {N}` | Extruder |
| 249 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 250 | 7 | `jump-start` | Chemister's Insight |
| 251 | 7 | `morph {N}{b}` | Aphetto Exterminator |
| 252 | 7 | `morph {N}{r}` | Ainok Tracker |
| 253 | 7 | `morph {u}` | Aphetto Alchemist |
| 254 | 7 | `pay {N}{r}` | Akoum Stonewaker |
| 255 | 7 | `pay {w}` | Haazda Snare Squad |
| 256 | 7 | `put a creature card from your hand onto the battlefield` | Akul the Unrepentant |
| 257 | 7 | `reconfigure {N}` | Acquisition Octopus |
| 258 | 7 | `target creature has base power and toughness N/N until end of turn` | Diminish |
| 259 | 7 | `target instant or sorcery card in your graveyard gains flashback until end of turn` | Archmage's Newt |
| 260 | 7 | `target land becomes the basic land type of your choice until end of turn` | Dream Thrush |
| 261 | 7 | `that player draws an additional card` | Dictate of Kruphix |
| 262 | 7 | `this spell costs {N} less to cast for each instant and sorcery card in your graveyard` | Bedlam Reveler |
| 263 | 7 | `tiered` | Cloud's Limit Break |
| 264 | 7 | `you may play lands from your graveyard` | Ancient Greenwarden |
| 265 | 7 | `~ becomes the creature type of your choice until end of turn` | Mistform Dreamer |
| 266 | 7 | `~ deals N damage divided as you choose among any number of targets` | Amethyst Dragon // Explosive Crystal |
| 267 | 7 | `~ deals damage equal to the sacrificed creature's power to any target` | Airdrop Condor |
| 268 | 7 | `~ gains protection from the color of your choice until end of turn` | Cartel Aristocrat |
| 269 | 6 | `affinity for <terreno>` | Dross Golem |
| 270 | 6 | `as ~ enters, choose a nonland card name` | Meddling Mage |
| 271 | 6 | `as ~ enters, you may reveal a <tipo> card from your hand. if you don't, ~ enters tapped` | Ancient Amphitheater |
| 272 | 6 | `bestow {N}{b}` | Baleful Eidolon |
| 273 | 6 | `cast this spell as though it had flash if you pay {N} more to cast it` | Asinine Antics |
| 274 | 6 | `choose one that hasn't been chosen this turn —` | Breeches, Eager Pillager |
| 275 | 6 | `choose up to one —` | Biblioplex Tomekeeper |
| 276 | 6 | `creatures with power less than ~'s power can't block it` | Aura Gnarlid |
| 277 | 6 | `cumulative upkeep {u}` | Arnjlot's Ascent |
| 278 | 6 | `dash {N}{b}` | Alesha's Vanguard |
| 279 | 6 | `each creature you control assigns combat damage equal to its toughness rather than its power` | Assault Formation |
| 280 | 6 | `each player shuffles their hand and graveyard into their library, then draws N cards` | Day's Undoing |
| 281 | 6 | `enchanted creature gets +N/+N and is goaded` | Acquired Mutation |
| 282 | 6 | `enchanted permanent can't attack or block, and its activated abilities can't be activated` | Detention Vortex |
| 283 | 6 | `equip <tipo> {N}` | Ceremonial Groundbreaker |
| 284 | 6 | `gift a tapped <tipo>` | Into the Flood Maw |
| 285 | 6 | `if an opponent controls a <terreno> and you control a <terreno>, you may cast this spell without paying its mana cost` | Cho-Arrim Legate |
| 286 | 6 | `if damage would be dealt to ~, prevent that damage. remove a +N/+N counter from ~` | Phantom Centaur |
| 287 | 6 | `if you would gain life, you gain that much life plus N instead` | Angel of Vitality |
| 288 | 6 | `if you would gain life, you gain twice that much life instead` | Alhammarret's Archive |
| 289 | 6 | `islandcycling {N}` | Daggermaw Megalodon |
| 290 | 6 | `it gets +N/+N until end of turn for each creature blocking it` | Berserk Murlodont |
| 291 | 6 | `look at the top N cards of target player's library` | Dimir Charm |
| 292 | 6 | `morph {N}{u}{u}` | Brine Elemental |
| 293 | 6 | `pay {g}` | Bog-Strider Ash |
| 294 | 6 | `play an additional land this turn` | Beanstalk Wurm // Plant Beans |
| 295 | 6 | `provoke` | Brontotherium |
| 296 | 6 | `reveal cards from the top of your library until you reveal a creature card` | Amplifire |
| 297 | 6 | `spend this mana only to cast an instant or sorcery spell` | Curious Homunculus // Voracious Reader |
| 298 | 6 | `suspend N—{N}{u}` | Deep-Sea Kraken |
| 299 | 6 | `suspend N—{g}` | Crashing Footfalls |
| 300 | 6 | `suspend N—{w}` | Heroes Remembered |
| 301 | 6 | `target creature an opponent controls can't block this turn` | Arena Athlete |
| 302 | 6 | `target creature blocks ~ this turn if able` | Maraleaf Rider |
| 303 | 6 | `target creature you control fights target creature you don't control` | Bushwhack |
| 304 | 6 | `the next N damage that would be dealt to ~ this turn is dealt to target creature you control instead` | Lancers en-Kor |
| 305 | 6 | `you get {e}{e}{e}{e}` | Aethertorch Renegade |
| 306 | 6 | `you get {tk}, then you may put a sticker on a nonland permanent you own` | Aerialephant |
| 307 | 6 | `your opponents can't gain life` | Archfiend of Despair |
| 308 | 6 | `~ becomes a N/N <cor> and <cor> <tipo> artifact creature with flying until end of turn` | Atarka Monument |
| 309 | 6 | `~ can't be blocked except by N or more creatures` | Guile |
| 310 | 6 | `~ enters with a +N/+N counter on it if you attacked this turn` | Cruel Administrator |
| 311 | 6 | `~ enters with x charge counters on it` | Astral Cornucopia |
| 312 | 6 | `~ gets +N/+N for each aura attached to it` | Evershrike |
| 313 | 5 | `<cor> legendary creatures you control have "bands with other legendary creatures."` | Adventurers' Guildhouse |
| 314 | 5 | `<tipo> offering` | Patron of the Akki |
| 315 | 5 | `after this phase, there is an additional combat phase` | Anzrag, the Quake-Mole |
| 316 | 5 | `all creatures able to block target creature this turn do so` | Alluring Scent |
| 317 | 5 | `as ~ enters, choose a card name` | Declaration of Naught |
| 318 | 5 | `as ~ enters, choose a color other than <cor>` | Black Dragon Gate |
| 319 | 5 | `as ~ enters, choose a player` | Handcuffs |
| 320 | 5 | `as ~ enters, choose a word` | Bicycle Elemental |
| 321 | 5 | `bestow {N}{r}` | Everflame Eidolon |
| 322 | 5 | `bestow {N}{u}` | Flitterstep Eidolon |
| 323 | 5 | `cast this spell only during combat before blockers are declared` | Blaze of Glory |
| 324 | 5 | `cast this spell only during the declare blockers step` | Choking Vines |
| 325 | 5 | `choose another player` | Double Cross |
| 326 | 5 | `choose up to N {p} worth of modes` | Season of Gathering |
| 327 | 5 | `commander enchantment` | Taught by Bruce Tarl |
| 328 | 5 | `cumulative upkeep—pay N life` | Dystopia |
| 329 | 5 | `detain target creature an opponent controls` | Azorius Arrester |
| 330 | 5 | `disguise {N}{w}` | Defenestrated Phantom |
| 331 | 5 | `each player can't cast more than one spell each turn` | Arcane Laboratory |
| 332 | 5 | `enchanted creature can't be blocked by <cor> creatures` | Black Scarab |
| 333 | 5 | `enchanted creature has "{t}: ~ deals N damage to any target."` | Fire Whip |
| 334 | 5 | `enchanted creature has protection from <cor>. this effect doesn't remove ~` | Black Ward |
| 335 | 5 | `enchanted land has "{t}: add N mana of any one color."` | Gift of Paradise |
| 336 | 5 | `enchanted permanent doesn't untap during its controller's untap step` | Coma Veil |
| 337 | 5 | `escalate {N}` | Blessed Alliance |
| 338 | 5 | `escape—{N}{b}, exile N other cards from your graveyard` | Fruit of Tizerus |
| 339 | 5 | `for each player, choose friend or foe` | Khorvath's Fury |
| 340 | 5 | `freerunning {N}{b}` | Brotherhood Ambushers |
| 341 | 5 | `have target creature get -N/-N until end of turn` | Blightcaster |
| 342 | 5 | `i — scry N` | Era of Enlightenment // Hand of Enlightenment |
| 343 | 5 | `if a <cor> source would deal damage to you, prevent N of that damage` | Sphere of Duty |
| 344 | 5 | `if a creature an opponent controls would die, exile it instead` | Garruk, Veiled Butcher |
| 345 | 5 | `if at least N <cor> mana was spent to cast this spell, ~ enters with a +N/+N counter on it` | Ardenvale Paladin |
| 346 | 5 | `if it's not your turn, you may exile a <cor> card from your hand rather than pay this spell's mana cost` | Force of Despair |
| 347 | 5 | `if that creature or planeswalker would die this turn, exile it instead` | Blitz of the Thunder-Raptor |
| 348 | 5 | `if you control N or more other lands, ~ enters tapped` | Cave of the Frost Dragon |
| 349 | 5 | `if you control a <terreno>, you may tap an untapped creature you control rather than pay this spell's mana cost` | Angelic Favor |
| 350 | 5 | `if you control a commander, you may cast this spell without paying its mana cost` | Deadly Rollick |
| 351 | 5 | `if you do, create a N/N <cor> <tipo> creature token` | Boneclad Necromancer |
| 352 | 5 | `if you do, you gain N life` | Carrion Imp |
| 353 | 5 | `if ~ was kicked, it enters with a +N/+N counter on it` | Ardent Soldier |
| 354 | 5 | `it endures N` | Dusyut Earthcarver |
| 355 | 5 | `it fights up to one target creature you don't control` | Apex Altisaur |
| 356 | 5 | `its controller creates a N/N <cor> <tipo> creature token` | Beast Within |
| 357 | 5 | `its controller creates a N/N <cor> <tipo> creature token with flying` | Angelic Ascension |
| 358 | 5 | `look at the top x cards of your library` | Flash of Insight |
| 359 | 5 | `megamorph {N}{u}` | Dirgur Nemesis |
| 360 | 5 | `morph {N}` | Proteus Machine |
| 361 | 5 | `morph—reveal a <cor> card in your hand` | Dragon's Eye Savants |
| 362 | 5 | `multikicker {N}` | Batroc the Leaper |
| 363 | 5 | `mutate {N}{u}` | Archipelagore |
| 364 | 5 | `one or more target creatures become <cor> until end of turn` | Dwarven Song |
| 365 | 5 | `poison tolerance +N` | Burn the Phyresis |
| 366 | 5 | `prevent all combat damage that would be dealt by target creature this turn` | Fend Off |
| 367 | 5 | `prevent all combat damage that would be dealt to and dealt by that creature this turn` | Ebony Horse |
| 368 | 5 | `prevent the next N damage that would be dealt to you this turn` | Conservator |
| 369 | 5 | `protection from <cor> and from <cor>` | Animar, Soul of Elements |
| 370 | 5 | `prowl {N}{b}` | Auntie's Snitch |
| 371 | 5 | `put a card an opponent owns from exile into that player's graveyard` | Mind Raker |
| 372 | 5 | `put a land card from among them into your hand` | Ainok Wayfarer |
| 373 | 5 | `ripple N` | Surging Aether |
| 374 | 5 | `roll N dN and choose one result` | Arcane Endeavor |
| 375 | 5 | `shuffle ~ into its owner's library` | Beacon of Destruction |
| 376 | 5 | `spell commander` | Clear, the Mind |
| 377 | 5 | `swampcycling {N}` | Bebop, Warthog Warrior |
| 378 | 5 | `target creature attacks this turn if able` | Boiling Blood |
| 379 | 5 | `target creature can't be regenerated this turn` | Furnace Brood |
| 380 | 5 | `target creature can't block ~ this turn` | Duct Crawler |
| 381 | 5 | `target creature loses flying until end of turn` | Adarkar Windform |
| 382 | 5 | `target opponent exiles a card from their hand` | Kyoki, Sanity's Eclipse |
| 383 | 5 | `target opponent reveals a card at random from their hand` | Planeswalker's Favor |
| 384 | 5 | `target player shuffles their graveyard into their library` | Blessed Respite |
| 385 | 5 | `target spell or permanent becomes <cor>` | Chaoslace |
| 386 | 5 | `that player sacrifices a creature of their choice` | Cabal Executioner |
| 387 | 5 | `then if it has N or more +N/+N counters on it, sacrifice ~` | Ordeal of Erebos |
| 388 | 5 | `this spell costs {N} less to cast for each basic land type among lands you control` | Draco |
| 389 | 5 | `this spell costs {N} less to cast if it targets an attacking creature` | Bury in Books |
| 390 | 5 | `transmute {N}{u}{u}` | Dizzy Spell |
| 391 | 5 | `undaunted` | Coastal Breach |
| 392 | 5 | `warp {N}{w}` | All-Fates Stalker |
| 393 | 5 | `when you cast this spell, copy it for each time you've cast your commander from the command zone this game` | Echo Storm |
| 394 | 5 | `you may exert ~ as it attacks` | Battlefield Scavenger |
| 395 | 5 | `you may pay {N} and return a basic land you control to its owner's hand rather than pay this spell's mana cost` | Fieldmist Borderpost |
| 396 | 5 | `you may pay {w}{u}{b}{r}{g} rather than pay this spell's mana cost` | Bringer of the Black Dawn |
| 397 | 5 | `~ becomes a <tipo> <tipo> with base power and toughness N/N` | Ascendant Spirit |
| 398 | 5 | `~ can't attack or block alone` | Bonded Horncrest |
| 399 | 5 | `~ doesn't untap during your untap step if it has a depletion counter on it` | Land Cap |
| 400 | 5 | `~ enters tapped with N charge counters on it` | Vivid Crag |

### Por começo de frase (6 primeiras palavras, 7588 distintos)

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 238 | `look at the top N cards …` | Accumulate Wisdom |
| 2 | 195 | `this spell costs {N} less to …` | Academy Journeymage |
| 3 | 106 | `pay {N}` | Alistair, the Brigadier |
| 4 | 92 | `spend this mana only to cast …` | Abstract Paintmage |
| 5 | 84 | `this spell can't be countered` | Abrupt Decay |
| 6 | 83 | `prevent the next N damage that …` | Abuna Acolyte |
| 7 | 71 | `prevent all combat damage that would …` | Angelsong |
| 8 | 65 | `changeling` | Amoeboid Changeling |
| 9 | 65 | `create a token that's a copy …` | Anikthea, Hand of Erebos |
| 10 | 65 | `crew N` | Adventurer's Airship |
| 11 | 64 | `~ enters with x +N/+N counters …` | Academy Elite |
| 12 | 59 | `if you control N or more …` | Agent of Treachery |
| 13 | 58 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 14 | 52 | `~ attacks each combat if able` | Akoum Firebird |
| 15 | 51 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 16 | 50 | `you get {e}{e}` | Aether Chaser |
| 17 | 48 | `look at the top card of …` | Amareth, the Lustrous |
| 18 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 19 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 20 | 45 | `create x N/N <cor> <tipo> creature …` | Aang and Katara |
| 21 | 45 | `start your engines!` | Aether Syphon |
| 22 | 44 | `if you do, draw a card` | Academy Raider |
| 23 | 44 | `you may choose not to untap …` | Amber Prison |
| 24 | 44 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 25 | 43 | `enchanted creature doesn't untap during its …` | Apathy |
| 26 | 43 | `infect` | Blackcleave Goblin |
| 27 | 42 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 28 | 41 | `as ~ enters, choose a color` | Alloy Golem |
| 29 | 41 | `search your library and/or graveyard for …` | Ajani's Aid |
| 30 | 40 | `prevent all damage that would be …` | Al-abara's Carpet |
| 31 | 40 | `proliferate` | Adaptive Sporesinger |
| 32 | 40 | `target creature can't block this turn` | Bola Warrior |
| 33 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 34 | 39 | `amass <tipo> N` | Aven Eternal |
| 35 | 37 | `affinity for artifacts` | Assert Authority |
| 36 | 35 | `flip a coin` | Boompile |
| 37 | 35 | `~ becomes a N/N <cor> and …` | Atarka Monument |
| 38 | 34 | `bushido N` | Araba Mothrider |
| 39 | 33 | `enchanted creature gets +N/+N and has …` | Arcane Teachings |
| 40 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 41 | 32 | `if a creature died this turn, …` | Bulette |
| 42 | 32 | `it can't be regenerated` | Afterlife |
| 43 | 31 | `toxic N` | Annex Sentry |
| 44 | 31 | `~ can't attack unless defending player …` | Armored Galleon |
| 45 | 30 | `if ~ was kicked, it enters …` | Academy Drake |
| 46 | 30 | `look at the top x cards …` | Consult the Star Charts |
| 47 | 28 | `ascend` | Andúril, Narsil Reforged |
| 48 | 27 | `aftermath` | Appeal // Authority |
| 49 | 27 | `if this card is in your …` | Bridge from Below |
| 50 | 27 | `station` | Adagia, Windswept Bastion |
| 51 | 27 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 52 | 26 | `buyback {N}` | Allay |
| 53 | 26 | `if a player cast N or …` | Breakneck Rider // Neck Breaker |
| 54 | 26 | `reveal cards from the top of …` | Amplifire |
| 55 | 26 | `the ring tempts you` | Bilbo, Retired Burglar |
| 56 | 26 | `wither` | Boggart Ram-Gang |
| 57 | 26 | `you may exert ~ as it …` | Ahn-Crop Champion |
| 58 | 25 | `if you control a creature with …` | Baird, Argivian Recruiter |
| 59 | 25 | `roll a dN` | Ancient Brass Dragon |
| 60 | 24 | `as long as there are N …` | Bloodcurdler |
| 61 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 62 | 24 | `nightbound` | Arlinn, the Pack's Hope // Arlinn, the Moon's Fury |
| 63 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 64 | 24 | `soulbond` | Deadeye Navigator |
| 65 | 24 | `split second` | Angel's Grace |
| 66 | 23 | `as ~ enters, you may reveal …` | Ancient Amphitheater |
| 67 | 23 | `exploit` | Colonel Autumn |
| 68 | 23 | `improvise` | Arc Reactor |
| 69 | 23 | `put a land card from your …` | Arboreal Grazer |
| 70 | 22 | `as long as your devotion to …` | Athreos, God of Passage |
| 71 | 22 | `cast this spell only during the …` | Assassin's Blade |
| 72 | 22 | `evolve` | Adaptive Snapjaw |
| 73 | 22 | `monstrosity N` | Arbor Colossus |
| 74 | 22 | `return that card to the battlefield …` | Angel of Condemnation |
| 75 | 22 | `the next time a source of …` | Beacon of Destiny |
| 76 | 22 | `venture into the dungeon` | Bar the Gate |
| 77 | 21 | `backup N` | Archpriest of Shadows |
| 78 | 21 | `bloodthirst N` | Battering Wurm |
| 79 | 21 | `clash with an opponent` | Adder-Staff Boggart |
| 80 | 21 | `if damage would be dealt to …` | Angel of Suffering |
| 81 | 21 | `soulshift N` | Body of Jukai |
| 82 | 21 | `spree` | Caught in the Crossfire |
| 83 | 20 | `adapt N` | Aeromunculus |
| 84 | 20 | `bargain` | Agatha's Champion |
| 85 | 20 | `enchanted creature can't attack or block` | Bound in Silence |
| 86 | 20 | `renown N` | Acolyte of the Inferno |
| 87 | 20 | `this spell costs {x} less to …` | Cavern-Hoard Dragon |
| 88 | 20 | `you control enchanted creature` | Abduction |
| 89 | 20 | `you take the initiative` | Aarakocra Sneak |
| 90 | 20 | `~ gets +N/+N as long as …` | Brightspear Zealot |
| 91 | 19 | `add x mana of any one …` | Accomplished Alchemist |
| 92 | 19 | `choose one that hasn't been chosen …` | Another Night in Vegas |
| 93 | 19 | `choose target creature` | Arcbond |
| 94 | 19 | `devour N` | Bloodspore Thrinax |
| 95 | 19 | `if that creature would die this …` | Agate Assault |
| 96 | 19 | `inspired — whenever ~ becomes untapped, …` | Aerie Worshippers |
| 97 | 19 | `job select` | Astrologian's Planisphere |
| 98 | 19 | `living weapon` | Batterbone |
| 99 | 19 | `mentor` | Aurelia, Exemplar of Justice |
| 100 | 19 | `modular N` | Arcbound Bruiser |
| 101 | 19 | `this ability costs {N} less to …` | Battlefield Butcher |
| 102 | 19 | `vanishing N` | Aven Riftwatcher |
| 103 | 19 | `you have no maximum hand size` | Body of Knowledge |
| 104 | 18 | `basic landcycling {N}` | Ash Barrens |
| 105 | 18 | `earthbend N` | Aang, at the Crossroads // Aang, Destined Savior |
| 106 | 18 | `firebending N` | Azula, Cunning Usurper |
| 107 | 18 | `if that spell is countered this …` | Defabricate |
| 108 | 18 | `if you do, discard a card` | Abomination of Gudul |
| 109 | 18 | `incubate N` | Blighted Burgeoning |
| 110 | 18 | `it explores` | Brazen Buccaneers |
| 111 | 18 | `myriad` | Banshee of the Dread Choir |
| 112 | 18 | `open an attraction` | "Lifetime" Pass Holder |
| 113 | 18 | `return it to the battlefield under …` | Abuelo, Ancestral Echo |
| 114 | 18 | `you get {e}` | Aether Hub |
| 115 | 18 | `~ deals damage equal to the …` | Airdrop Condor |
| 116 | 17 | `+N: create a N/N <cor> <tipo> …` | Archangel Elspeth |
| 117 | 17 | `bolster N` | Abzan Advantage |
| 118 | 17 | `extort` | Basilica Guards |
| 119 | 17 | `fading N` | Ancient Hydra |
| 120 | 17 | `if ~ would be put into …` | Baithook Angler // Hook-Haunt Drifter |
| 121 | 17 | `teamwork N` | Atlantis Attacks |
| 122 | 17 | `they can't be regenerated` | Child of Alara |
| 123 | 17 | `~ can't attack or block unless …` | Bast, Panther Goddess |
| 124 | 17 | `~ enters with N +N/+N counters …` | Ancient Imperiosaur |
| 125 | 16 | `affinity for <tipo>` | Angelic Observer |
| 126 | 16 | `assist` | Bloodborn Scoundrels |
| 127 | 16 | `fabricate N` | Accomplished Automaton |
| 128 | 16 | `fuse` | Alive // Well |
| 129 | 16 | `persist` | Glen Elendra Archmage |
| 130 | 16 | `rebound` | Artful Maneuver |
| 131 | 16 | `target creature gets +N/+N and gains …` | Abnormal Endurance |
| 132 | 16 | `that player discards a card` | Blazing Specter |
| 133 | 16 | `undying` | Butcher Ghoul |
| 134 | 16 | `you get {e}{e}{e}` | Aether Theorist |
| 135 | 16 | `~ can block an additional creature …` | Anurid Swarmsnapper |
| 136 | 15 | `choose N. you may choose the …` | Brokers Confluence |
| 137 | 15 | `choose one. if you control a …` | Akroma's Will |
| 138 | 15 | `i — create a N/N <cor> …` | Battle for Bretagard |
| 139 | 15 | `imprint — when ~ enters, you …` | Chrome Mox |
| 140 | 15 | `it deals N damage to target …` | Barrels of Blasting Jelly |
| 141 | 15 | `it has "sacrifice this token: add …` | Adverse Conditions |
| 142 | 15 | `its controller creates a N/N <cor> …` | Angelic Ascension |
| 143 | 15 | `learn` | Arcane Subtraction |
| 144 | 15 | `level N` | Alchemist's Talent |
| 145 | 15 | `offspring {N}` | Bushy Bodyguard |
| 146 | 15 | `once during each of your turns, …` | Cramped Vents // Access Maze |
| 147 | 15 | `sunburst` | Baton of Courage |
| 148 | 15 | `target creature you control gains protection …` | Armored Guardian |
| 149 | 15 | `ward—pay N life` | Amalia Benavides Aguirre |
| 150 | 15 | `you may cast this spell as …` | Armor of Thorns |
| 151 | 15 | `~ becomes a N/N <tipo> artifact …` | Chimeric Egg |
| 152 | 15 | `~ can't be blocked as long …` | Bouncing Beebles |
| 153 | 14 | `banding` | Ayesha Tanaka |
| 154 | 14 | `casualty N` | A Little Chat |
| 155 | 14 | `hideaway N` | Cemetery Tampering |
| 156 | 14 | `if this spell was cast from …` | Approach of the Second Sun |
| 157 | 14 | `if you cast it from your …` | Angel of the Dire Hour |
| 158 | 14 | `if ~ is an enchantment, it …` | Hidden Ancients |
| 159 | 14 | `it connives` | A.I.M. Scientists |
| 160 | 14 | `protection from <tipo>` | Bamboozling Beeble |
| 161 | 14 | `rally — whenever ~ or another …` | Chasm Guide |
| 162 | 14 | `support N` | Aerie Auxiliary |
| 163 | 14 | `the next N damage that would …` | Carom |
| 164 | 14 | `unleash` | Bloodfray Giant |
| 165 | 14 | `you may cast this card from …` | Ebondeath, Dracolich |
| 166 | 14 | `you may play an additional land …` | Aesi, Tyrant of Gyre Strait |
| 167 | 14 | `~ enters tapped. as it enters, …` | Big Apple, 3 a.m. |
| 168 | 13 | `+N: ~ deals N damage to …` | Angrath, Minotaur Pirate |
| 169 | 13 | `add N mana of any one …` | Astrolabe |
| 170 | 13 | `battle cry` | Accorder Paladin |
| 171 | 13 | `cast target instant or sorcery card …` | Arcane Heist |
| 172 | 13 | `cast this spell only during combat …` | Aleatory |
| 173 | 13 | `choose a color` | Addle |
| 174 | 13 | `draft this card face up` | Agent of Acquisitions |
| 175 | 13 | `eerie — whenever an enchantment you …` | Balemurk Leech |
| 176 | 13 | `enchanted creature loses all abilities and …` | Amphibian Downpour |
| 177 | 13 | `for mirrodin!` | Barbed Batterfist |
| 178 | 13 | `graft N` | Aquastrand Spider |
| 179 | 13 | `if a source would deal damage …` | Battletide Alchemist |
| 180 | 13 | `if at least N <cor> mana …` | Ardenvale Paladin |
| 181 | 13 | `if one or more +N/+N counters …` | Branching Evolution |
| 182 | 13 | `if you gained life this turn, …` | Bre of Clan Stoutarm |
| 183 | 13 | `living metal` | Arcee, Sharpshooter // Arcee, Acrobatic Coupe |
| 184 | 13 | `morph {N}{u}` | Ascending Aven |
| 185 | 13 | `up to N target creatures can't …` | Abandon the Post |
| 186 | 12 | `any player may activate this ability` | Deadly Designs |
| 187 | 12 | `cast this spell as though it …` | Asinine Antics |
| 188 | 12 | `choose target creature you control` | Augmenter Pugilist // Echoing Equation |
| 189 | 12 | `commander creatures you own have "whenever …` | Agent of the Iron Throne |
| 190 | 12 | `echo {N}{r}` | Avalanche Riders |
| 191 | 12 | `enchanted creature can't attack or block, …` | Arachnus Web |
| 192 | 12 | `enlist` | Aradesh, the Founder |
| 193 | 12 | `gift a card` | Coiling Rebirth |
| 194 | 12 | `if you would gain life, you …` | Alhammarret's Archive |
| 195 | 12 | `kinship — at the beginning of …` | Ink Dissolver |
| 196 | 12 | `manifest dread` | Abhorrent Oculus |
| 197 | 12 | `melee` | Adriana, Captain of the Guard |
| 198 | 12 | `mobilize N` | Bone-Cairn Butcher |
| 199 | 12 | `phasing` | Breezekeeper |
| 200 | 12 | `play with the top card of …` | Benjamin Sisko, Besieged |
| 201 | 12 | `populate` | Ate-o'-Clock |
| 202 | 12 | `prevent the next x damage that …` | Acolyte's Reward |
| 203 | 12 | `ravenous` | Aberrant |
| 204 | 12 | `skip your draw step` | Damia, Sage of Stone |
| 205 | 12 | `survival — at the beginning of …` | Acrobatic Cheerleader |
| 206 | 12 | `the next time a <cor> source …` | Circle of Protection: Black |
| 207 | 12 | `they have "sacrifice this token: add …` | Birthing Hulk |
| 208 | 12 | `{N}, exile this card from your …` | Buried Treasure |
| 209 | 12 | `~ loses this ability and becomes …` | Calming Licid |
| 210 | 12 | `~ must be blocked if able` | Canopy Stalker |
| 211 | 11 | `all creatures able to block ~ …` | Breaker of Armies |
| 212 | 11 | `all damage that would be dealt …` | Empyrial Archangel |
| 213 | 11 | `as long as enchanted permanent is …` | Aerial Modification |
| 214 | 11 | `as long as ~ is untapped, …` | Archangel of Tithes |
| 215 | 11 | `as ~ enters, choose a color …` | Black Dragon Gate |
| 216 | 11 | `choose a card name` | Ancient Vendetta |
| 217 | 11 | `dredge N` | Dakmor Salvage |
| 218 | 11 | `enchanted creature has "{t}: ~ deals …` | Archery Training |
| 219 | 11 | `equipped creature gets +N/+N for each …` | Blazing Sunsteel |
| 220 | 11 | `if a creature dealt damage this …` | Anger of the Gods |
| 221 | 11 | `if a permanent left the battlefield …` | Aid from the Cowl |
| 222 | 11 | `if it's neither day nor night, …` | Brimstone Vandal |
| 223 | 11 | `if this spell was kicked, it …` | Aggressive Sabotage |
| 224 | 11 | `if you cast this spell during …` | Arrester's Admonition |
| 225 | 11 | `if you do, draw N cards` | Abandon Attachments |
| 226 | 11 | `if you gained N or more …` | Angelic Accord |
| 227 | 11 | `level up {N}` | Caravan Escort |
| 228 | 11 | `manifest the top card of your …` | Fierce Invocation |
| 229 | 11 | `ninjutsu {N}{b}` | Azra Smokeshaper |
| 230 | 11 | `partner` | Akiri, Line-Slinger |
| 231 | 11 | `pay {N}{w}` | Cradle of Vitality |
| 232 | 11 | `pay {x}` | Halo Forager |
| 233 | 11 | `put a creature card from your …` | Akul the Unrepentant |
| 234 | 11 | `repartee — whenever you cast an …` | Conciliator's Duelist |
| 235 | 11 | `retrace` | Call the Skybreaker |
| 236 | 11 | `reveal any number of <cor> cards …` | Brine Seer |
| 237 | 11 | `reveal this card as you draft …` | Aether Searcher |
| 238 | 11 | `squad {N}` | Arco-Flagellant |
| 239 | 11 | `target creature you control fights target …` | Barroom Brawl |
| 240 | 11 | `that player loses N life` | Ashenmoor Liege |
| 241 | 11 | `tribute N` | Fanatic of Xenagos |
| 242 | 11 | `when that creature dies this turn, …` | A Good Day to Die |
| 243 | 11 | `{N}, return a land you control …` | Floodbringer |
| 244 | 11 | `~ becomes a N/N <cor> <tipo> …` | Chronatog Totem |
| 245 | 11 | `~ can't attack unless you control …` | Chief Warg's Company |
| 246 | 11 | `~ deals N damage divided as …` | Amethyst Dragon // Explosive Crystal |
| 247 | 10 | `as ~ enters, choose an opponent` | Black Vise |
| 248 | 10 | `at the beginning of the next …` | Brood of Cockroaches |
| 249 | 10 | `change the target of target spell …` | Deflection |
| 250 | 10 | `discover N` | Etali's Favor |
| 251 | 10 | `flurry — whenever you cast your …` | Aligned Heart |
| 252 | 10 | `if an opponent controls more lands …` | Claim Jumper |
| 253 | 10 | `if an opponent lost life this …` | Arrogant Outlaw |
| 254 | 10 | `if it was kicked, return target …` | Balduvian Atrocity |
| 255 | 10 | `if you control a <terreno>, you …` | Angelic Favor |
| 256 | 10 | `if you do, search your library …` | Academy Rector |
| 257 | 10 | `if you would draw a card, …` | Abundance |
| 258 | 10 | `it deals N damage to any …` | Barbarian Ring |
| 259 | 10 | `it deals N damage to each …` | Blockbuster |
| 260 | 10 | `it gets +N/+N until end of …` | Act of Heroism |
| 261 | 10 | `madness {N}{b}` | Biting Rain |
| 262 | 10 | `madness {N}{r}` | Abandon Reason |
| 263 | 10 | `morph {N}{w}` | Aven Liberator |
| 264 | 10 | `opus — whenever you cast an …` | Colorstorm Stallion |
| 265 | 10 | `pay N life` | Ambulatory Edifice |
| 266 | 10 | `pay {N}{b}` | Crosis, the Purger |
| 267 | 10 | `pay {N}{u}` | Dromar, the Banisher |
| 268 | 10 | `plainscycling {N}` | Alabaster Host Intercessor |
| 269 | 10 | `read ahead` | Braids's Frightful Return |
| 270 | 10 | `training` | Apprentice Sharpshooter |
| 271 | 10 | `ward—discard a card` | Arna Kennerüd, Skycaptain |
| 272 | 10 | `when you next cast an instant …` | Doublecast |
| 273 | 10 | `{N}{b}, exile this card from your …` | Bonebind Orator |
| 274 | 10 | `~ can't be the target of …` | Bartel Runeaxe |
| 275 | 10 | `~ deals x damage divided as …` | Aurelia's Fury |
| 276 | 10 | `~ enters tapped unless a player …` | Abandoned Campground |
| 277 | 10 | `~ enters tapped unless you have …` | Bountiful Promenade |
| 278 | 10 | `~ enters with a shield counter …` | Captain America, Super-Soldier |
| 279 | 9 | `add one mana of any color …` | Artist Alley |
| 280 | 9 | `amplify N` | Aven Warhawk |
| 281 | 9 | `bestow {N}{w}` | Ghostblade Eidolon |
| 282 | 9 | `blight N` | Blighted Blackthorn |
| 283 | 9 | `cast an instant or sorcery spell …` | Diviner of Mist |
| 284 | 9 | `choose target opponent` | Curious Herd |
| 285 | 9 | `cipher` | Call of the Nightwing |
| 286 | 9 | `cohort — {t}, tap an untapped …` | Akoum Flameseeker |
| 287 | 9 | `conspire` | Aethertow |
| 288 | 9 | `create x N/N <cor> <tipo> <tipo> …` | Defenders of Humanity |
| 289 | 9 | `creatures without flying can't block this …` | Destructive Tampering |
| 290 | 9 | `dethrone` | Enraged Revolutionary |
| 291 | 9 | `enchanted creature gets +N/+N as long …` | Bonds of Faith |
| 292 | 9 | `haunt` | Absolver Thrull |
| 293 | 9 | `if a creature an opponent controls …` | Garruk, Veiled Butcher |
| 294 | 9 | `if it was kicked, destroy target …` | Benalish Emissary |
| 295 | 9 | `if one or more tokens would …` | Adrix and Nev, Twincasters |
| 296 | 9 | `if you do, create a N/N …` | Ajani's Last Stand |
| 297 | 9 | `if you would draw a card …` | Bard, King of Dale |
| 298 | 9 | `increment` | Ambitious Augmenter |
| 299 | 9 | `ingest` | Benthic Infiltrator |
| 300 | 9 | `it gains haste` | Ayara, Widow of the Realm // Ayara, Furnace Queen |
| 301 | 9 | `mill N cards, then you may …` | Acolyte of Affliction |
| 302 | 9 | `morph {N}{g}` | Nantuko Vigilante |
| 303 | 9 | `put a land card from among …` | Ainok Wayfarer |
| 304 | 9 | `rampage N` | Aerathi Berserker |
| 305 | 9 | `remove this card from your deck …` | Amulet of Quoz |
| 306 | 9 | `return the exiled card to the …` | Faceless Butcher |
| 307 | 9 | `storied` | Balin, Loremaster |
| 308 | 9 | `switch target creature's power and toughness …` | About Face |
| 309 | 9 | `umbra armor` | Boar Umbra |
| 310 | 9 | `unearth {N}{b}` | Ashnod's Harvester |
| 311 | 9 | `when you cast this spell, copy …` | Echo Storm |
| 312 | 9 | `when you cycle this card, you …` | Choking Tethers |
| 313 | 9 | `~ deals damage to that player …` | Ancient Runes |
| 314 | 9 | `~ has flying as long as …` | Croakid Amphibonaut |
| 315 | 8 | `+N: up to one target creature …` | Garruk, Unleashed |
| 316 | 8 | `all <tipo> have "{N}, sacrifice ~: …` | Acidic Sliver |
| 317 | 8 | `any number of target players each …` | Cabal Conditioning |
| 318 | 8 | `at the beginning of your next …` | Casey Jones, Vigilante |
| 319 | 8 | `change the text of target spell …` | Alter Reality |
| 320 | 8 | `choose an opponent` | Benevolent Offering |
| 321 | 8 | `choose target creature you control and …` | Beastie Beatdown |
| 322 | 8 | `converge — ~ enters with a …` | Crystalline Crawler |
| 323 | 8 | `coven — at the beginning of …` | Candlegrove Witch |
| 324 | 8 | `damage can't be prevented this turn` | Bonecrusher Giant // Stomp |
| 325 | 8 | `each player shuffles their hand and …` | Day's Undoing |
| 326 | 8 | `echo {N}{g}` | Acridian |
| 327 | 8 | `enchanted creature can't attack` | Captured by the Consulate |
| 328 | 8 | `enchanted creature can't be blocked by …` | Artifact Ward |
| 329 | 8 | `enchanted creature gets +N/+N for each …` | Alpha Status |
| 330 | 8 | `enchanted land is a N/N <cor> …` | Corrupted Zendikon |
| 331 | 8 | `enchanted permanent can't attack or block, …` | Detention Vortex |
| 332 | 8 | `enchanted permanent doesn't untap during its …` | Coma Veil |
| 333 | 8 | `forestcycling {N}` | Balamb T-Rexaur |
| 334 | 8 | `have ~ become a copy of …` | Artisan of Forms |
| 335 | 8 | `if an opponent controls a <terreno> …` | Cho-Arrim Legate |
| 336 | 8 | `if x is N or more, …` | Banefire |
| 337 | 8 | `if you control a <cor> permanent, …` | Bloodhall Ooze |
| 338 | 8 | `if you do, put N +N/+N …` | Chipper Chopper |
| 339 | 8 | `if you've cast a noncreature spell …` | Alicia Masters, Skilled Sculptor |
| 340 | 8 | `look at target opponent's hand` | Deep-Cavern Bat |
| 341 | 8 | `look at target player's hand` | Clairvoyance |
| 342 | 8 | `morph {N}{g}{g}` | Hystrodon |
| 343 | 8 | `mountaincycling {N}` | Bedhead Beastie |
| 344 | 8 | `ninjutsu {N}{u}` | Covert Technician |
| 345 | 8 | `pay {N}{g}` | Bramble Sovereign |
| 346 | 8 | `pay {b}` | Drainpipe Vermin |
| 347 | 8 | `players can't gain life` | Everlasting Torment |
| 348 | 8 | `protection from artifacts` | Infested Roothold |
| 349 | 8 | `put a name sticker on it` | Fight the _____ Fight |
| 350 | 8 | `put a permanent card from among …` | Cache Grab |
| 351 | 8 | `search its controller's graveyard, hand, and …` | Counterbore |
| 352 | 8 | `spells your opponents cast that target …` | Boreal Elemental |
| 353 | 8 | `switch ~'s power and toughness until …` | Aeromoeba |
| 354 | 8 | `target creature gets +N/+N until end …` | Compelled Duel |
| 355 | 8 | `target creature you control gets +N/+N …` | Burrog Barrage |
| 356 | 8 | `target instant or sorcery card in …` | Archmage's Newt |
| 357 | 8 | `target player shuffles up to N …` | Dwell on the Past |
| 358 | 8 | `you get an experience counter` | Azlask, the Swelling Scourge |
| 359 | 8 | `you may have ~ assign its …` | Deathcoil Wurm |
| 360 | 8 | `you may pay {w}{u}{b}{r}{g} rather than …` | Bringer of Green Zenith's Twilight |
| 361 | 8 | `you may reveal this card from …` | Chancellor of the Annex |
| 362 | 8 | `~ can attack this turn as …` | Dark Maze |
| 363 | 8 | `~ can't be blocked by creatures …` | Ant-Man, Elusive Avenger |
| 364 | 8 | `~ deals damage to target creature …` | Beacon Bolt |
| 365 | 8 | `~ enters with a number of …` | Bone Devourer |
| 366 | 8 | `~ gets +N/+N for each aura …` | Champion of the Flame |
| 367 | 8 | `~ gets +N/+N for each other …` | Desmond Miles |
| 368 | 7 | `+N: put a +N/+N counter on …` | Ajani, Adversary of Tyrants |
| 369 | 7 | `afterlife N` | Debtors' Transport |
| 370 | 7 | `as ~ enters the battlefield, choose …` | Catch of the Day |
| 371 | 7 | `as ~ enters, choose a card …` | Declaration of Naught |
| 372 | 7 | `attach up to one target <tipo> …` | Amy Rose |
| 373 | 7 | `bestow {N}{g}` | Leafcrown Dryad |
| 374 | 7 | `channel — {N}{g}, discard this card: …` | Bamboo Grove Archer |
| 375 | 7 | `choose a nonland card name` | Academic Probation |
| 376 | 7 | `creatures with power less than ~'s …` | Aura Gnarlid |
| 377 | 7 | `creatures you control get +N/+N and …` | Aardwolf's Advantage |
| 378 | 7 | `demonstrate` | Creative Technique |
| 379 | 7 | `distribute N +N/+N counters among one …` | Abzan Charm |
| 380 | 7 | `each creature card in your graveyard …` | Ashes of the Fallen |
| 381 | 7 | `each player can't cast more than …` | Arcane Laboratory |
| 382 | 7 | `echo {N}` | Extruder |
| 383 | 7 | `echo {N}{r}{r}` | Crater Hellion |
| 384 | 7 | `enchanted creature gets +N/+N and is …` | Acquired Mutation |
| 385 | 7 | `enchanted creature has "at the beginning …` | Commander's Authority |
| 386 | 7 | `enchanted creature has "whenever ~ attacks, …` | Animal Friend |
| 387 | 7 | `i — create N N/N <cor> …` | Avengers: Under Siege |
| 388 | 7 | `i — search your library for …` | Boseiju Reaches Skyward // Branch of Boseiju |
| 389 | 7 | `i — ~ deals N damage …` | Battle of Frost and Fire |
| 390 | 7 | `if it's a creature card, put …` | Call of the Wild |
| 391 | 7 | `if that player has N or …` | Ebony Owl Netsuke |
| 392 | 7 | `if this spell was kicked, that …` | Explosive Growth |
| 393 | 7 | `if you attacked this turn, create …` | Fire Nation Raider |
| 394 | 7 | `if you attacked with creatures with …` | Battle Cry Goblin |
| 395 | 7 | `if you have N or more …` | Battle of Wits |
| 396 | 7 | `it deals damage equal to its …` | Aerie Ouphes |
| 397 | 7 | `jump-start` | Chemister's Insight |
| 398 | 7 | `lieutenant — at the beginning of …` | Ironwill Forger |
| 399 | 7 | `morph {N}{b}` | Aphetto Exterminator |
| 400 | 7 | `morph {N}{r}` | Ainok Tracker |

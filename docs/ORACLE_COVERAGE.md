# Cobertura do texto de oráculo

Gerado por `mtg-import sync --coverage`. Não editar à mão.

- Bulk: `oracle_cards`, `2026-08-18T09:01:59.163+00:00`
- Linhas lidas: 38626
- Descartadas na entrada: 5108
- No catálogo: 33518
- Jogáveis: 8344 (24.9%)
- Não jogáveis: 25174 (75.1%)
- Travadas com trecho de texto: 18790 · sem trecho, só com motivo: 6384
- Tempo de importação: 44.5s
- SQLite gerado: 148.4 MB

## Cobertura por pool

A porcentagem crua do catálogo mede mal: ninguém monta deck com o catálogo inteiro. O que decide se dá para jogar é quanto de um **pool real** está coberto — e um pool pequeno e coerente como Pauper pode chegar perto de 100% enquanto o catálogo inteiro anda a 12%. Banida não conta como legal: ela inflaria o denominador sem mexer no numerador.

| Pool | No catálogo | Jogáveis | % jogável |
|---|---|---|---|
| Catálogo inteiro | 33518 | 8344 | 24.9% |
| Pauper | 10791 | 4793 | 44.4% |
| Standard | 4885 | 1037 | 21.2% |
| Modern | 22447 | 6276 | 28.0% |
| Comuns e incomuns | 20908 | 7037 | 33.7% |

## O que implementar agora

Agrupado por **capacidade faltante**, não por frase literal: a frase literal espalha o trabalho por milhares de linhas de contagem pequena, e a capacidade junta o que se implementa de uma vez só. As colunas de formato existem porque destravar 200 cartas de Un-set vale menos que destravar 80 de Pauper.

A carta é contada na capacidade do seu **primeiro** bloqueio. É o piso do que voltaria a compilar, não o teto: uma carta pode ter mais de um parágrafo travado, e só some da lista quando o último cair.

### Falta padrão no parser — 22 capacidades, sem tocar em `mtg-core`

O vocabulário do IR **já tem** a construção; falta o compilador reconhecer o texto. A coluna "Construção do IR" nomeia o que resolve, para a afirmação poder ser conferida em `ir.rs` antes de alguém começar.

| # | Capacidade | Cartas | Pauper | Standard | Modern | Construção do IR que resolve | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Substantivo, objeto ou sintagma de alvo não reconhecido | 2258 | 577 | 358 | 1484 | 'Selector' e 'Filter' já descrevem estes alvos; falta o parser mapear a palavra | "Brims" Barone, Midway Mobster |
| 2 | Condição de gatilho não reconhecida | 2023 | 301 | 381 | 1216 | 'TriggerCondition' já tem as variantes de gatilho; falta o parser casar a frase | A Girl and Her Dogs |
| 3 | P/T que depende do estado do jogo | 785 | 156 | 101 | 478 | 'StaticAbility { condition, modification: StaticMod::ModifyPT(Value, Value) }' com 'Value::Count' | Aang, A Lot to Learn |
| 4 | Quantidade não reconhecida | 645 | 170 | 101 | 443 | 'Value::Fixed' e 'Value::Count' já expressam a quantidade; falta o parser lê-la | Abolish |
| 5 | Pôr e tirar marcadores | 637 | 143 | 169 | 458 | 'Effect::AddCounters' e 'Effect::RemoveCounters' | Abomination, Terrifying Titan |
| 6 | Redução e aumento de custo de lançamento | 473 | 127 | 112 | 342 | 'StaticAbility' com 'StaticMod::CostReduction' / 'StaticMod::CostIncrease' (aplicadas em 'engine/cast.rs') | Academy Journeymage |
| 7 | Entra virado, entra com marcadores, substituição de entrada | 413 | 92 | 70 | 269 | 'ReplacementEvent::EntersTapped'/'EntersTappedUnless'/'EntersWithCounters' são executados por 'engine/replacement.rs'; o que sobra é variante de sintagma não parseada | Abandoned Campground |
| 8 | Causar dano | 390 | 119 | 52 | 274 | 'Effect::DealDamage', 'Effect::DealDamageToPlayer', 'Effect::DivideDamage' | Acidic Sliver |
| 9 | Sacrificar e descartar | 343 | 68 | 46 | 204 | 'Effect::Sacrifice' e 'Effect::Discard' | Abomination of Gudul |
| 10 | Não pode bloquear nem atacar até o fim do turno | 228 | 112 | 36 | 183 | 'Effect::CantBeBlocked' e 'Effect::CantAttackOrBlock', com 'Duration::EndOfTurn' | Abandon the Post |
| 11 | Ficha com habilidade ativada (Clue, Treasure, Food, …) | 209 | 45 | 55 | 120 | 'TokenSpec::abilities' carrega o corpo da ficha e o motor o executa; falta o produtor reconhecer a ficha predefinida | Academy Manufactor |
| 12 | Pump em alvo somado a palavra-chave, até o fim do turno | 193 | 94 | 41 | 154 | 'Effect::Sequence([Effect::ModifyPT, Effect::GrantKeywords])' com 'Duration::EndOfTurn' | Abnormal Endurance |
| 13 | Modo: escolha uma ou mais opções | 189 | 23 | 47 | 121 | 'Effect::Modal { choose, options }' | Aetheric Amplifier |
| 14 | Exilar | 167 | 40 | 24 | 137 | 'Effect::Exile { until_source_leaves }' | Agate Assault |
| 15 | Buscar na biblioteca e pôr direto no campo | 163 | 15 | 25 | 108 | 'Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped } }' — o IR existe e o motor executa; falta o produtor | Aang's Journey |
| 16 | Devolver do cemitério para a mão ou para o campo | 151 | 25 | 26 | 97 | 'Effect::ReturnToHand' e 'Effect::ReturnFromGraveyardToBattlefield' | A Good Day to Pie |
| 17 | Scry, surveil, moer | 130 | 35 | 35 | 105 | 'Effect::Scry', 'Effect::Surveil', 'Effect::Mill' | Anchor to Reality |
| 18 | Mana de qualquer cor | 115 | 27 | 25 | 76 | 'ManaProduction::AnyColor' e 'Effect::AddManaAnyColor' | A Realm Reborn |
| 19 | Pump ou debuff de massa | 102 | 21 | 17 | 73 | 'Effect::ModifyPT { target: ObjRef::All(Selector), … }' — 'ObjRef::All' já é resolvido em 'engine/query.rs' | Aardwolf's Advantage |
| 20 | Ganhar controle de permanente | 87 | 12 | 11 | 63 | 'Effect::GainControl { duration }' | Admiral Beckett Brass |
| 21 | Buscar na biblioteca e pôr na mão | 78 | 7 | 9 | 61 | 'Effect::SearchLibrary { dest: SearchDest::Hand }' seguido de 'Effect::ShuffleLibrary' | 70,000 Light-Years from Home |
| 22 | Virar e desvirar | 74 | 17 | 7 | 54 | 'Effect::Tap', 'Effect::Untap', 'Effect::Freeze' | Aboshan, Cephalid Emperor |

### Falta capacidade no IR — 23 capacidades, exige `mtg-core`

Não sai sem vocabulário novo no motor. São os **pedidos de IR**: enquanto não existirem, estas cartas continuam `Unsupported` de propósito — marcar como jogável algo que o motor não sabe executar quebra a partida em silêncio, que é bem pior que carta ausente.

| # | Capacidade | Cartas | Pauper | Standard | Modern | O que falta em `mtg-core` | Exemplo |
|---|---|---|---|---|---|---|---|
| 1 | Aura e equipamento: efeito estático sobre o que está anexado | 843 | 363 | 82 | 589 | falta 'Filter::Attached' — 'StaticAbility.affects' é um 'Selector', e nenhum filtro descreve "o que isto encanta" | Abduction |
| 2 | Palavra-chave sem variante em 'ir::Keyword' | 534 | 225 | 43 | 373 | variante nova em 'ir::Keyword' (devoid, changeling, infect, shadow, bushido, toxic, crew, …) | Adventurer's Airship |
| 3 | Olhar o topo da biblioteca e escolher | 412 | 111 | 89 | 325 | falta efeito de olhar-e-escolher: 'Effect::Scry' decide topo ou fundo, não põe carta na mão | Acclaimed Contender |
| 4 | Prevenir dano (parcial, de combate, do próximo) | 328 | 159 | 6 | 167 | só existe 'StaticMod::PreventAllDamage', contínua e total — falta escudo com quantidade e prevenção de uma vez só | Abuna Acolyte |
| 5 | Revelar cartas (mão, topo da biblioteca) | 302 | 66 | 36 | 221 | falta 'Effect::Reveal' — revelar é informação pública, e nenhum efeito a produz | Abundance |
| 6 | Ficha com corpo que 'TokenSpec' não descreve | 282 | 47 | 75 | 186 | 'TokenSpec' já tem 'abilities'; o que ainda não cabe é P/T variável ('*/*') e ficha que copia um objeto do jogo | A Killer Among Us |
| 7 | Escolher tipo ou cor ao entrar no campo | 259 | 26 | 29 | 125 | escolha registrada no objeto: 'Value::ChosenNumber' cobre número, não tipo nem cor | Adaptive Automaton |
| 8 | Não pode ser bloqueado (estático, permanente) | 161 | 67 | 23 | 110 | falta 'StaticMod::CantBeBlocked' — a variante existe em 'StaticModRuntime', não na de autoria | Amrou Kithkin |
| 9 | Custo de mana ou de ativação não representável | 141 | 37 | 49 | 107 | híbrido, Phyrexiano e {Q} não têm símbolo em 'ManaSymbol', nem custo de vida em 'Cost' | Ajani, Sleeper Agent |
| 10 | Tipo ou linha de tipo fora do modelo de carta | 122 | 0 | 0 | 0 | 'CardType' não tem o tipo (Stickers, Attraction, …), então a linha inteira não resolve | 1996 World Champion |
| 11 | Ficha que é cópia de outro permanente | 119 | 0 | 27 | 78 | 'TokenSpec' é ficha literal — não há como copiar um objeto do jogo | Anikthea, Hand of Erebos |
| 12 | Contadores de energia {E} | 114 | 35 | 0 | 85 | reserva de energia por jogador — 'CounterKind' é de permanente, não de jogador | Aether Chaser |
| 13 | Carta de mais de uma face (split, adventure, transform, MDFC) | 112 | 17 | 52 | 90 | 'CardDef' representa uma face só: falta modelo de face e de troca de face | Abigale, Poet Laureate // Heroic Stanza |
| 14 | Contramágica condicional ("a menos que pague") | 111 | 42 | 5 | 62 | 'Effect::CounterSpell' é incondicional: falta o ramo "a menos que" com custo | Avoid Fate |
| 15 | Cara ou coroa, dados | 106 | 15 | 1 | 40 | efeito de sorteio com resultado ramificado — nenhum 'Effect' produz aleatório observável | Aberrant Mind Sorcerer |
| 16 | Designações: monarca, iniciativa, bênção da cidade | 105 | 18 | 0 | 24 | estado de jogador designado — 'GameState' não tem monarca nem iniciativa | Aarakocra Sneak |
| 17 | Não desvira no passo de desvirar | 103 | 10 | 3 | 41 | falta 'StaticMod::DoesNotUntap' — existe em 'StaticModRuntime', não na de autoria | Ajani Vengeant |
| 18 | Não pode ser contraespelado | 103 | 4 | 20 | 89 | falta propriedade de objeto na pilha — 'Effect::CounterSpell' não consulta nada | Abrupt Decay |
| 19 | Regenerar | 93 | 30 | 0 | 36 | falta escudo de regeneração — 'Effect::Destroy { no_regeneration }' só sabe ignorá-lo | Afterlife |
| 20 | Ataca ou bloqueia se puder, precisa ser bloqueado | 88 | 34 | 9 | 71 | falta 'StaticMod::MustAttack' / 'MustBlock' — só existem 'CantAttack' e 'CantBlock' | Akoum Firebird |
| 21 | Velocidade / max speed | 45 | 13 | 40 | 40 | contador de velocidade por jogador e o gatilho que o incrementa | Aether Syphon |
| 22 | Custo adicional de lançamento | 9 | 1 | 1 | 7 | 'CardDef' não tem onde pendurar custo de lançamento: 'Cost' existe, o campo não | Chorus of the Conclave |
| 23 | P/T ou lealdade que depende do estado do jogo ('*') | 5 | 0 | 0 | 1 | 'CardDef.power' é um número: falta P/T característico, que se recalcula sozinho | B.O.B. (Bevy of Beebles) |

### Ainda sem nome: o buraco da própria taxonomia

**10824 cartas** (2452 em Pauper, 1510 em Standard, 6784 em Modern) travaram num texto que          nenhuma regra de `mtg_oracle::coverage` reconheceu. Elas NÃO são pedido de IR nem          padrão de parser: são cartas de que ainda não se sabe de quem é o trabalho. Exemplo:          "Ach! Hans, Run!".

Enquanto esta for a maior linha do relatório, a hora de trabalho mais valiosa é          **classificar**, não implementar — a tabela de prioridade só vale o que a taxonomia          cobre. As tabelas de padrão literal logo abaixo são a matéria-prima para isso.

## Evidência: os padrões literais por trás dos números

`~` é o nome da própria carta, `N` é qualquer número, `<tipo>` é subtipo de criatura, `<cor>` é cor e `<terreno>` é tipo de terreno básico. 11561 padrões distintos, 285 subtipos de criatura no vocabulário. Estas tabelas servem para **conferir** o agrupamento acima, não para priorizar.

### 50 padrões não suportados mais frequentes

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 185 | `look at the top N cards of your library` | Accumulate Wisdom |
| 2 | 98 | `pay {N}` | Ancestral Katana |
| 3 | 84 | `this spell can't be countered` | Abrupt Decay |
| 4 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 5 | 65 | `changeling` | Amoeboid Changeling |
| 6 | 56 | `investigate` | Agent 13, Sharon Carter |
| 7 | 54 | `~ can't be blocked` | Azorius Herald |
| 8 | 53 | `crew N` | Adventurer's Airship |
| 9 | 51 | `reveal the top N cards of your library` | Adéwalé, Breaker of Chains |
| 10 | 51 | `~ attacks each combat if able` | Akoum Firebird |
| 11 | 50 | `as ~ enters, choose a creature type` | Adaptive Automaton |
| 12 | 49 | `choose one or both —` | Against All Odds |
| 13 | 49 | `~ enters with x +N/+N counters on it` | Balduvian Hydra |
| 14 | 48 | `prevent the next N damage that would be dealt to any target this turn` | Abuna Acolyte |
| 15 | 48 | `you get {e}{e}` | Aether Chaser |
| 16 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 17 | 45 | `start your engines!` | Aether Syphon |
| 18 | 44 | `attach it to target creature you control` | Barbed Bloodletter |
| 19 | 43 | `infect` | Blackcleave Goblin |
| 20 | 42 | `you may look at the top card of your library any time` | All-You-Can-Eat Buffet |
| 21 | 40 | `as ~ enters, choose a color` | Alloy Golem |
| 22 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 23 | 40 | `you may choose not to untap ~ during your untap step` | Amber Prison |
| 24 | 39 | `enchanted creature doesn't untap during its controller's untap step` | Apathy |
| 25 | 39 | `proliferate` | Atomize |
| 26 | 39 | `shadow` | Augur il-Vec |
| 27 | 39 | `target creature can't block this turn` | Bola Warrior |
| 28 | 37 | `affinity for artifacts` | Assert Authority |
| 29 | 37 | `if you do, draw a card` | Academy Raider |
| 30 | 34 | `amass <tipo> N` | Aven Eternal |
| 31 | 34 | `bushido N` | Araba Mothrider |
| 32 | 34 | `flip a coin` | Boompile |
| 33 | 34 | `~ doesn't untap during your untap step` | Altar Golem |
| 34 | 32 | `cumulative upkeep {N}` | Ancestral Knowledge |
| 35 | 31 | `toxic N` | Annex Sentry |
| 36 | 30 | `~ can block only creatures with flying` | Ascending Aven |
| 37 | 29 | `it can't be regenerated` | Afterlife |
| 38 | 29 | `look at the top card of your library` | Amareth, the Lustrous |
| 39 | 28 | `ascend` | Andúril, Narsil Reforged |
| 40 | 27 | `aftermath` | Appeal // Authority |
| 41 | 27 | `horsemanship` | Barbarian General |
| 42 | 27 | `prevent all combat damage that would be dealt this turn` | Angelsong |
| 43 | 26 | `buyback {N}` | Allay |
| 44 | 26 | `flanking` | Benalish Cavalry |
| 45 | 26 | `wither` | Boggart Ram-Gang |
| 46 | 24 | `choose a creature type` | And They Shall Know No Fear |
| 47 | 24 | `roll a N-sided die` | Box of Free-Range Goblins |
| 48 | 24 | `roll a dN` | Ancient Brass Dragon |
| 49 | 24 | `soulbond` | Deadeye Navigator |
| 50 | 24 | `split second` | Angel's Grace |

### Por começo de frase (6 primeiras palavras, 7670 distintos)

| # | Cartas | Padrão normalizado | Exemplo |
|---|---|---|---|
| 1 | 230 | `look at the top N cards …` | Accumulate Wisdom |
| 2 | 195 | `this spell costs {N} less to …` | Academy Journeymage |
| 3 | 98 | `pay {N}` | Ancestral Katana |
| 4 | 84 | `this spell can't be countered` | Abrupt Decay |
| 5 | 81 | `prevent all combat damage that would …` | Angelsong |
| 6 | 77 | `prevent the next N damage that …` | Abuna Acolyte |
| 7 | 77 | `spend this mana only to cast …` | Abstract Paintmage |
| 8 | 67 | `target opponent reveals their hand` | Aggressive Negotiations |
| 9 | 66 | `until end of turn, target creature …` | Abnormal Endurance |
| 10 | 65 | `changeling` | Amoeboid Changeling |
| 11 | 64 | `~ enters with x +N/+N counters …` | Academy Elite |
| 12 | 62 | `create a token that's a copy …` | Anikthea, Hand of Erebos |
| 13 | 59 | `prevent all damage that would be …` | Al-abara's Carpet |
| 14 | 57 | `if you control N or more …` | Biovisionary |
| 15 | 57 | `reveal the top N cards of …` | Adéwalé, Breaker of Chains |
| 16 | 56 | `investigate` | Agent 13, Sharon Carter |
| 17 | 55 | `if there are N or more …` | Autumnal Gloom // Ancient of the Equinox |
| 18 | 54 | `~ can't be blocked` | Azorius Herald |
| 19 | 53 | `crew N` | Adventurer's Airship |
| 20 | 52 | `as ~ enters, choose a creature …` | Adaptive Automaton |
| 21 | 51 | `~ attacks each combat if able` | Akoum Firebird |
| 22 | 49 | `choose one or both —` | Against All Odds |
| 23 | 48 | `you get {e}{e}` | Aether Chaser |
| 24 | 47 | `target creature gets +N/+N and gains …` | Adaptive Sporesinger |
| 25 | 47 | `you may have ~ enter as …` | Activated Sleeper |
| 26 | 46 | `enchant player` | Accursed Witch // Infectious Curse |
| 27 | 46 | `equipped creature gets +N/+N and has …` | Aegis of the Legion |
| 28 | 45 | `look at the top card of …` | Amareth, the Lustrous |
| 29 | 45 | `start your engines!` | Aether Syphon |
| 30 | 45 | `~ can't be blocked by creatures …` | Amrou Kithkin |
| 31 | 44 | `attach it to target creature you …` | Barbed Bloodletter |
| 32 | 43 | `infect` | Blackcleave Goblin |
| 33 | 43 | `you may look at the top …` | All-You-Can-Eat Buffet |
| 34 | 42 | `create x N/N <cor> <tipo> creature …` | An Unexpected Party // At the Door |
| 35 | 42 | `you may choose not to untap …` | Amber Prison |
| 36 | 42 | `~ enters with a +N/+N counter …` | Ascendant Acolyte |
| 37 | 41 | `enchanted creature doesn't untap during its …` | Apathy |
| 38 | 41 | `it deals N damage to target …` | Annie Joins Up |
| 39 | 41 | `~ doesn't untap during your untap …` | Alirios, Enraptured |
| 40 | 40 | `as ~ enters, choose a color` | Alloy Golem |
| 41 | 40 | `you become the monarch` | Aragorn, King of Gondor |
| 42 | 39 | `proliferate` | Atomize |
| 43 | 39 | `search your library and/or graveyard for …` | Ajani's Aid |
| 44 | 39 | `shadow` | Augur il-Vec |
| 45 | 39 | `target creature can't block this turn` | Bola Warrior |
| 46 | 37 | `affinity for artifacts` | Assert Authority |
| 47 | 37 | `if you do, draw a card` | Academy Raider |
| 48 | 35 | `it deals N damage to each …` | Battle-Scarred Goblin |
| 49 | 34 | `amass <tipo> N` | Aven Eternal |
| 50 | 34 | `bushido N` | Araba Mothrider |

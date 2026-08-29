# Taxonomia: familia "topo da biblioteca"

Banco usado (somente leitura): C:/Users/gedasio.filho/.claude/jobs/8d9a5030/tmp/r8.db
Todas as contagens abaixo sao select count(*) from cards where playable=0 and ...,
consulta colada em cada capacidade.

## Aviso que vale a familia inteira (confirmado)

engine/query.rs::gather (linhas 317-331) ordena o resultado de qualquer Selector
por ObjectId (out.sort_unstable()), nunca pela posicao fisica na biblioteca:

    fn gather(game: &Game, sel: &Selector, ctx: &EvalCtx) -> Vec<ObjectId> {
        ...
        out.sort_unstable();   // ordem de ID, nao ordem de topo
        out.dedup();
        out
    }

O comentario no proprio codigo admite isso: "Ordem de zona nao e estavel entre
execucoes (...) ordem de id e." Ou seja: nao existe hoje, na estrutura de dados do
motor, o conceito de "ordem fisica de topo a fundo" de uma biblioteca. Selector
com zone: Library, max: N nao devolve "as N cartas do topo" -- devolve "N objetos
quaisquer da biblioteca, na ordem em que foram criados/embaralhados por ultimo,
que so por acidente as vezes coincide com o topo real". Depois de qualquer
embaralhada anterior (ou de duas resolucoes na mesma partida), isso pega carta
arbitraria.

O que resolve de verdade: a familia "reveal the top N" ja fugiu desse problema
por outro caminho -- Effect::RevealTopOfLibrary e Effect::SortRevealed
(ir.rs:662,672) nao usam Selector nenhum. Eles guardam o lote revelado em
ctx.remembered no momento da resolucao (ainda com a ordem fisica correta, porque
a biblioteca em si mantem ordem -- so o Selector/gather que a descarta) e operam
sobre essa lista lembrada, nao sobre uma nova consulta por zona. Qualquer capacidade
nova desta familia tem que seguir o mesmo padrao: ler o topo fisico da Zone::Library
diretamente (a estrutura de zona por si so parece preservar ordem -- e o gather que
reordena por cima dela) e devolver ao ctx.remembered, nunca montar um Selector
com zone: Library, max: N e confiar no gather.

A armadilha concreta: um implementador apressado ve Selector { zone: Library, max: 1 }
funcionando em teste (biblioteca fresca, IDs crescentes = ordem de topo por
coincidencia), aprova, e a carta so quebra em partida real depois da primeira
embaralhada -- exatamente o "compila e mente" que este projeto ja levou quatro vezes.

---

## Capacidade 1 -- Look-and-reorder privado (Ponder)

Nome: LookAtTopAndReorder -- olhar as N cartas do topo em privado e devolve-las
na ordem que o jogador escolher (sem revelar, sem tirar nenhuma).

Cartas: 29

    select count(*) from cards where playable=0
      and oracle_text like '%put them back in any order%';
    -- resultado: 29

O que resolve / o que falta no IR: NADA existe hoje. Nao ha Effect::LookAtTop,
nao ha nocao de "reordenar sem mudar zona" no IR (ir.rs grep por LookAt,
Rearrange, Reorder = zero ocorrencias). RevealTopOfLibrary/SortRevealed
nao servem porque aqui NADA e revelado publicamente e NADA sai da biblioteca --
so a ordem muda, e a escolha de ordem e privada (so o controlador ve as cartas).
Isso e trabalho de motor: precisa (a) um efeito que leia o topo fisico da biblioteca
sem publicar as cartas (visibilidade privada, diferente de Reveal), e (b) a nocao
de "player escolhe uma permutacao das N cartas e elas voltam ao topo nessa ordem" --
que hoje nao tem representacao nem para IA nem para o motor decidir.

Onde mora: crates/mtg-import/src/compile/effect_player.rs (mesmo arquivo de
reveal_top_of_library/sort_revealed, linhas ~695-760) -- mas so depois que o IR
ganhar a variante. Nao adianta escrever reconhecedor de parser para um Effect
que nao existe.

Exemplos:
- Ponder -- "Look at the top three cards of your library, then put them back in any order. You may shuffle."
- Sensei's Divining Top -- "1 mana: Look at the top three cards of your library, then put them back in any order."
- Second Sight -- "Look at the top five cards of target opponent's library, then put them back in any order."
- Descendant of Soramaro -- "look at the top X cards of your library ... then put them back in any order."
- Pondering Mage -- "look at the top three cards of your library, then put them back in any order."

Armadilha: exatamente a do aviso geral -- implementar via Selector com zone Library
e max N faz a carta "compilar" e jogar errado apos a primeira embaralhada. Alem disso,
Second Sight e Tahngarth's Glare fazem isso na biblioteca do OPONENTE (nao so you) --
um reconhecedor que assume PlayerRef::You fixo (como sort_revealed faz de proposito)
erraria essas duas silenciosamente se fosse copiado sem revisao.

---

## Capacidade 2 -- Look privado + escolha unica opcional + resto por ordem livre

Nome: LookAtTopRevealOneOptional -- olhar N cartas do topo em privado; PODE
revelar UMA carta que bate um filtro e coloca-la na mao; o resto vai para o fundo
(ou outro destino) EM QUALQUER ORDEM escolhida pelo jogador.

Cartas: 142

    select count(*) from cards where playable=0
      and oracle_text like '%look at the top%'
      and oracle_text like '%may reveal%'
      and oracle_text like '%put it into your hand%';
    -- resultado: 142

O que resolve / o que falta: Effect::SortRevealed (ir.rs:672) NAO serve, e a
diferenca importa: SortRevealed reparte TODAS as cartas que casam o filtro
para um destino e o resto para outro -- e opera sobre um lote que ja foi
RevealTopOfLibrary (revelado PUBLICAMENTE). Aqui: (1) a escolha e de UMA UNICA
carta, nao "todas as que casam" (se olhar 4 cartas e 2 forem Human, Courageous
Outrider so pega uma, a escolhida); (2) a acao inteira e opcional (may); (3) as
cartas nunca sao reveladas ao adversario a nao ser a escolhida; (4) o resto volta
numa ORDEM ESCOLHIDA (nao empilhado em ordem arbitraria como SortRevealed faz).
Falta IR: um efeito de "olhar N, escolher ate 1 que bate filtro para um destino,
resto reordenado para outro destino" -- parente de SortRevealed mas com escolha
singular e visibilidade privada nas nao-escolhidas.

Onde mora: crates/mtg-import/src/compile/effect_player.rs, junto da familia
reveal_top_of_library/sort_revealed -- mas o Effect novo precisa nascer em
ir.rs primeiro.

Exemplos:
- Harald, King of Skemfar -- "look at the top five cards... You may reveal an Elf, Warrior, or Tyvar card... put it into your hand. Put the rest on the bottom... in any order."
- Courageous Outrider -- "look at the top four cards... You may reveal a Human card from among them and put it into your hand. Put the rest on the bottom of your library in any order."
- Foul Emissary -- mesmo padrao, filtro "creature card".
- Domri Rade -- mesmo padrao (planeswalker, +1).
- (nomes adicionais disponiveis rodando a query acima com limit maior)

Armadilha: confundir com a Capacidade 3 abaixo (que e PUBLICA) e reusar o mesmo
Effect faria o motor revelar informacao que deveria ser privada -- o adversario
saberia quais cartas o jogador viu e descartou da escolha, dando informacao que a
carta real nao da. Tambem: "put it into your hand" e SINGULAR aqui (uma carta),
enquanto SortRevealed usa "put all X cards ... into your hand" (plural, todas as
que casam) -- um implementador que reusar a funcao sort_revealed existente sem ler
o singular/plural aprovaria essas 142 cartas com semantica errada silenciosamente.

---

## Capacidade 3 -- Reveal publico + escolha unica opcional + resto fixo

Nome: RevealTopChooseOneOptional -- revelar N cartas do topo PUBLICAMENTE;
PODE colocar UMA carta que bate um filtro na mao; o resto vai para um destino FIXO
(cemiterio), sem escolha de ordem (porque nao ha ordem a preservar -- vao todas
juntas para o cemiterio).

Cartas: 21

    select count(*) from cards where playable=0
      and oracle_text like '%reveal the top%'
      and oracle_text like '%may put a%'
      and oracle_text like '%into your hand%';
    -- resultado: 21

O que resolve / o que falta: aqui a visibilidade JA e publica (Reveal real),
entao a diferenca para SortRevealed e so a cardinalidade da escolha (uma carta
escolhida dentre as que casam, nao todas as que casam) e o destino do resto ser
fixo/sem-ordem (ok para SortRevealed, que ja aceita rest RevealDest Graveyard).
RevealTopOfLibrary (para a revelacao) ja serve sem mudanca. O que falta e uma
variante de "particao" que pegue ATE 1 elemento do filtro para matched, nao
o subconjunto inteiro -- pode ser um SortRevealed com um modo at_most_one bool,
ou um Effect irmao novo. Mais barato que a Capacidade 2 porque a visibilidade ja
e publica; o motor so precisa de escolha de cardinalidade 0-ou-1 sobre um lote ja
revelado, que e proximo do que choose_from_revealed_hand/choose_from_zone
(citados nos comentarios de effect_player.rs) provavelmente ja fazem para outras
familias -- vale checar se da para reusar a mecanica de escolha deles antes de criar
Effect do zero.

Onde mora: crates/mtg-import/src/compile/effect_player.rs, ao lado de
sort_revealed (mesma funcao pode ganhar um ramo, ou funcao irma
sort_revealed_choose_one).

Exemplos:
- Benefaction of Rhonas -- "Reveal the top five cards of your library. You may put a creature card and/or an enchantment card from among them into your hand. Put the rest into your graveyard."
- Scout the Borders -- "Reveal the top five cards of your library. You may put a creature or land card from among them into your hand. Put the rest into your graveyard."
- Kiora, Master of the Depths (-2) -- mesmo padrao ("creature card and/or a land card").
- In the Presence of Ages -- mesmo padrao.
- (Urza Assembles the Titans usa saga + "you may reveal" -- capitulo de saga, familia adjacente, nao contar aqui sem revisar o capitulo por completo)

Armadilha: "a creature card AND/OR an enchantment card" nao e "ate uma
carta" no sentido estrito -- e "ate uma carta de CADA filtro" (pode levar uma
criatura E um encantamento se ambos aparecerem, ate 2 cartas no total, nao 1).
Um implementador que ler "may put a X card" e assumir cardinalidade fixa 1 erra
Benefaction of Rhonas e Kiora especificamente (ambas usam and/or com dois
filtros); Scout the Borders usa or simples (um filtro, cardinalidade 1 real).
Tratar and/or e or como sinonimos no reconhecedor produziria essas cartas
pegando so 1 carta quando a regra real permite 2.

---

## Capacidade 4 -- Jogar direto do topo (fora do escopo de reconhecedor simples)

Nome: PlayFromTopOfLibrary -- permissao continua/estatica de olhar o topo a
qualquer momento e jogar terrenos/conjurar feiticos a partir dali.

Cartas: 52 com "look at the top card of your library any time"; 47 com "play
... from the top of your library" (sobreposicao alta, mesmo grupo de cartas).

    select count(*) from cards where playable=0
      and oracle_text like '%look at the top card of your library any time%';
    -- resultado: 52

O que resolve / o que falta: nao investiguei a fundo (fora do escopo desta
rodada, que e sobre look/reveal do topo, nao sobre alternativas de custo de
conjurar) -- sinalizando para a proxima rodada classificar separadamente. E claro
que nao e RevealTopOfLibrary/SortRevealed (nao ha revelacao nem particao --
e permissao continua de jogar a partir de uma zona nao-mao). Provavelmente exige
verificar se o motor ja tem "zona alternativa de onde se pode jogar" (a mecanica
existe para exilados de "impulse draw"? nao confirmado -- precisa de outra
investigacao dedicada a Effect::Exile mais "pode jogar" e a PlayerRef/legalidade
de jogar carta fora da mao).

Onde mora: nao determinado nesta rodada -- provavelmente static_ability.rs
(e uma HABILIDADE ESTATICA continua, nao um efeito de sentenca), nao
effect_player.rs.

Exemplos:
- One with the Multiverse
- The Lunar Whale
- Cemetery Illuminator
- Assemble the Players
- Fortune Teller's Talent
- Nalia de'Arnise

Armadilha: NAO e a mesma familia das capacidades 1-3 acima, apesar de comecar
com a mesma frase "look at the top card of your library". Um reconhecedor que
tentasse encaixar isso em LookAtTopAndReorder (Capacidade 1) trataria uma
habilidade ESTATICA continua como um EFEITO de sentenca unica, e erraria o timing
inteiro (isso vale para toda a partida / todo turno, nao dispara uma vez).
Recomendo que a proxima rodada trate como familia separada, nao como sub-item
desta.

---

## Familias adjacentes vistas na amostragem, fora do escopo desta familia

Apareceram nos resultados de "look at the top" / "reveal the top" mas sao
mecanicas com nome proprio e devem ser contadas na taxonomia delas, nao aqui:

- Kinship (~12 cartas na amostra) -- "look at the top card... if it shares a
  creature type..." e mecanica nomeada, capitulo proprio.
- Manifest (~11) e Hideaway (~14 juntando 4 e 5) -- mecanicas nomeadas com
  zona/destino proprios (tocar face para baixo, exilar sob permanente).
- Discover X (Hurl into History, Ashaya's Enduring Bond) -- mecanica nomeada
  recente, tem reconhecedor proprio esperado em outro arquivo.
- Bargain -- mecanica de custo alternativo, nao e sobre o topo da biblioteca
  em si.
- Surveil (Twilight Diviner, Fangkeeper's Familiar) -- JA IMPLEMENTADO
  (Effect::Surveil, ir.rs:642); essas cartas so aparecem na amostra porque o
  reminder text de Surveil MENCIONA "look at the top", nao porque falte suporte.
  Confirmar: se travarem, o motivo real e outro paragrafo da carta, nao o surveil.

## Veredito

A familia "topo da biblioteca" NAO e um monolito, mas tambem nao e cauda longa
de 50 capacidades de 20 cartas: e 3 capacidades genuinamente novas de IR
(1: 29 cartas, 2: 142 cartas, 3: 21 cartas = 192 cartas), mais 1 capacidade grande
mas de natureza diferente (4: cerca de 52 cartas, habilidade estatica, precisa
de investigacao propria antes de virar trabalho), mais varias mecanicas nomeadas
adjacentes que ja tem (ou deveriam ter) taxonomia propria em outro lugar. As tres
capacidades de sentenca (1-3) sao progressivamente mais baratas na ordem 3, 1, 2
(3 reusa mais IR existente; 2 e a mais cara porque exige visibilidade privada mais
escolha singular). Nenhuma delas fecha com o Selector/gather atual -- todas
exigem ou um Effect novo, ou extensao de SortRevealed, e a implementacao tem
que ler o topo fisico da biblioteca diretamente, nunca via Selector com zone Library.

/**
 * O cardapio que o painel de prompt mostra, e as acoes onipresentes que
 * NAO devem entrar nele.
 *
 * Mora fora de matchStore de proposito: e logica pura sobre o quadro que o
 * servidor mandou, sem socket e sem estado, entao da para testar sem montar
 * a tela. Enquanto morava dentro do componente nao havia onde escrever o
 * teste, e duas acoes onipresentes ja sequestraram o botao de seguir em
 * frente por causa disso.
 */
import type { ChoiceFrame, ChoiceOption, ObjectId, Step } from '../types/protocol'

/**
 * `true` quando a pergunta que acabou de chegar prova que a da tela já fechou.
 *
 * O servidor só manda pergunta nova depois de resolver a anterior, então `seq`
 * diferente quer dizer que a da tela morreu — respondida por nós ou decidida
 * pela reserva no prazo. Normalmente quem avisa isso é o quadro `events`, mas
 * ele só existe quando algo aconteceu na mesa: declarar zero atacantes não gera
 * evento, e a pergunta seguinte chegava sem nada destravando a fila.
 */
export function encerraPerguntaNaTela(naTela: ChoiceFrame | null, chegou: ChoiceFrame): boolean {
  return naTela !== null && naTela.seq !== chegou.seq
}

/**
 * A opção cujo `index` é este — ou `null` se nenhuma tem.
 *
 * `index` é a posição da AÇÃO na lista legal do motor, não a posição em
 * `choice.options`: o servidor dobra opções de rótulo igual
 * (`human.rs::dobrar_opcoes`), e a lista que chega tem buracos. Com três
 * Mountains na mão, `options[3]` não existe e o Bolt de `index` 3 mora em
 * `options[2]`. O macro (gravar e reproduzir) indexava por posição e errava a
 * opção, ou desistia, sempre que havia dobra (achado R1).
 */
export function opcaoPeloIndice(choice: ChoiceFrame | null, index: number): ChoiceOption | null {
  if (choice === null) return null
  return choice.options.find((opcao) => opcao.index === index) ?? null
}

/**
 * Rótulo exato que `human.rs::rotular` devolve para `Action::PassPriority` —
 * a única ação que produz este texto (`rotular`, linha "PassPriority =>
 * \"Passar\""). Não é um chute em cima de texto solto: é o valor que o motor
 * sempre manda para essa ação específica, então casar por igualdade é seguro.
 */
const PASS_LABEL = 'Passar'

/**
 * A opção que passa a vez, dentro da pergunta em aberto — ou `null` quando
 * esta pergunta não tem uma (mulligan, cor, ordem de bloqueio: essas não se
 * "passam", se decidem, e ficam inteiras no painel).
 *
 * Existe para que "Passar" saia da lista de botões e vire o botão flutuante
 * de Continuar — DotP nunca mistura os dois no mesmo lugar.
 */
export function findPassOption(choice: ChoiceFrame | null): ChoiceOption | null {
  if (choice === null) return null
  return choice.options.find((o) => o.label === PASS_LABEL && o.objects.length === 0) ?? null
}

/**
 * Rótulo exato que `human.rs::rotular` devolve para `Action::OfferDraw` —
 * mesma garantia de `PASS_LABEL` acima: é o valor fixo que o motor sempre
 * manda para essa ação específica.
 */
const OFFER_DRAW_LABEL = 'Propor empate'

/**
 * A opção que propõe empate, dentro da pergunta em aberto — ou `null` quando
 * esta pergunta não tem uma. Só existe durante `Priority`, e só para o
 * assento humano com mais de um jogador vivo
 * (`engine::cast::enumerate_priority`, defeito 8): nas demais perguntas, ou
 * no assento do bot, a opção simplesmente não está em `choice.options`.
 */
export function findOfferDrawOption(choice: ChoiceFrame | null): ChoiceOption | null {
  if (choice === null) return null
  return choice.options.find((o) => o.label === OFFER_DRAW_LABEL && o.objects.length === 0) ?? null
}

/**
 * Rótulo exato de `Action::Concede` em `human.rs::rotular` — mesma garantia
 * fixa de `PASS_LABEL` e `OFFER_DRAW_LABEL`.
 */
const CONCEDE_LABEL = 'Conceder'

/**
 * A opção que desiste da partida, dentro da pergunta em aberto.
 *
 * Existe pelo mesmo motivo de `findOfferDrawOption`: conceder tem
 * representação PRÓPRIA, o botão "Concede" do dock, com canal próprio
 * (`ClientMessage::Concede`, ver o cabeçalho de `ForgeMatch.tsx`). Deixá-la
 * também no cardápio do painel repete o menu — e, pior, sequestra o botão de
 * seguir em frente: como "Conceder" não toca carta e não é passar, ela
 * sobrevive ao filtro de `panelOptions` e vira `panelOptions[0]`, ou seja,
 * `okOption`. O botão grande do prompt, o que responde ao Enter, passa a
 * DESISTIR da partida.
 *
 * É o mesmo defeito que "Propor empate" teve em 28/08/2026, com outro ator:
 * lá o botão virou "Propor empate", aqui vira "Conceder". A oferta de empate
 * foi filtrada na época e a concessão passou batido porque, na ordem de
 * `enumerate_priority`, ela vinha atrás — só aparece quando a oferta some do
 * cardápio, que é o caso de toda janela em que ela não é oferecida.
 */
export function findConcedeOption(choice: ChoiceFrame | null): ChoiceOption | null {
  if (choice === null) return null
  return choice.options.find((o) => o.label === CONCEDE_LABEL && o.objects.length === 0) ?? null
}

/**
 * `ChoiceFrame.kind` das perguntas de diálogo do Forge: `GuiPonte.escolherUm`
 * (pickOne), `escolherVarios` (pickMany) e `confirm`. Nelas a carta em
 * `objects` é a fonte da pergunta; na prioridade, no combate e no alvo ela é o
 * gesto da mesa.
 */
const PERGUNTAS_DE_DIALOGO = new Set(['pickOne', 'pickMany', 'confirm'])

/**
 * Os índices das opções que são escolhas DENTRO de uma mesma carta: duas ou
 * mais opções de uma pergunta de diálogo que apontam para a mesma carta, e só
 * para ela.
 *
 * É o formato que a ponte manda para escolher o modo de um gatilho modal, votar
 * (Expropriate) e escolher a mágica de um efeito: cada item é uma habilidade da
 * mesma fonte, e `GuiPonte.opcaoDe` põe a fonte em `objects`. O painel tirava
 * essas opções esperando o clique na carta, e com a carta no campo elas nem
 * viravam órfãs: o gatilho do Felidar Retreat chegava sem botão nenhum, e o
 * único gesto era clicar na carta para abrir o menuzinho de desempate.
 *
 * Fora das perguntas de diálogo a mesma carta em várias opções continua sendo
 * gesto da mesa: as duas "Gerar mana" do Cataracts na prioridade (o menuzinho,
 * e virar botão poria uma delas no lugar do OK) e o mesmo atacante contra dois
 * defensores (o modo de combate). O motor MTGPRO não manda `kind`, e lá modo e
 * confirmação já chegam sem carta.
 */
function indicesDaMesmaCarta(choice: ChoiceFrame): ReadonlySet<number> {
  if (choice.kind === undefined || !PERGUNTAS_DE_DIALOGO.has(choice.kind)) return new Set()
  const soDeUmaCarta = choice.options.filter((o) => o.objects.length === 1 && (o.players ?? []).length === 0)
  const quantasPorCarta = new Map<ObjectId, number>()
  for (const o of soDeUmaCarta) quantasPorCarta.set(o.objects[0], (quantasPorCarta.get(o.objects[0]) ?? 0) + 1)
  return new Set(soDeUmaCarta.filter((o) => (quantasPorCarta.get(o.objects[0]) ?? 0) > 1).map((o) => o.index))
}

/**
 * As opções que o painel de prompt mostra como decisão de verdade.
 *
 * Fica aqui, e não dentro do componente, para poder ser testada sem montar a
 * tela: é dela que sai `okOption` (o botão grande, o que o Enter aciona), e
 * cada vez que uma ação onipresente escapou deste filtro o jogador perdeu o
 * botão de seguir em frente — "Propor empate" em 28/08 e "Conceder" em 30/08.
 * Enquanto a regra morava inline no componente não havia onde escrever o
 * teste que teria pegado os dois.
 *
 * Sai daqui tudo que já tem representação própria em outro lugar da tela:
 * opção que toca carta (realce na própria carta), passar (botão da direita),
 * propor empate e conceder (botões do dock, com canal próprio). A exceção são
 * as várias opções da mesma carta numa pergunta de diálogo
 * (`indicesDaMesmaCarta`): o modo é texto, e o clique na carta não diz qual.
 */
export function opcoesDoPainel(
  choice: ChoiceFrame | null,
  passOption: ChoiceOption | null,
): ChoiceOption[] {
  if (choice === null) return []
  const empate = findOfferDrawOption(choice)
  const concessao = findConcedeOption(choice)
  const daMesmaCarta = indicesDaMesmaCarta(choice)
  return choice.options.filter(
    (o) =>
      (o.objects.length === 0 || daMesmaCarta.has(o.index)) &&
      o.index !== passOption?.index &&
      o.index !== empate?.index &&
      o.index !== concessao?.index,
  )
}

/**
 * Os passos do SEU turno em que passar automaticamente custa uma jogada.
 *
 * As duas fases principais (CR 505) são onde se joga terreno e se lança
 * feitiço. Os dois passos de combate entraram depois, e por um motivo medido:
 * declarar atacantes é a jogada mais importante do turno, e a primeira versão
 * desta guarda cobria só as mains — jogando o turno 13 de um Commander, com
 * seis criaturas prontas contra um oponente em 4 de vida, foi preciso desligar
 * o Auto-Pass à mão para não perder o combate inteiro.
 *
 * `DeclareBlockers` entra pelo mesmo argumento, do lado defensivo: deixar de
 * bloquear é decisão tão cara quanto deixar de atacar, e acontece no turno do
 * oponente — onde a checagem de "é o meu turno" não protege.
 */
const PASSOS_QUE_CUSTAM_JOGADA: readonly Step[] = [
  'PrecombatMain',
  'PostcombatMain',
  'DeclareAttackers',
]

/**
 * Rótulo de habilidade de mana, como `human.rs::rotular` monta: "Ativar Forest
 * (mana)" sem cor declarada, "Ativar Birds of Paradise (mana: verde)" com cor.
 */
const ATIVAR_MANA = /\(mana(:[^)]*)?\)$/

/**
 * Há alguma jogada de verdade nesta pergunta?
 *
 * "De verdade" exclui quatro coisas:
 *
 * - passar, propor empate e conceder, que existem em TODA janela de prioridade
 *   e não constroem nada;
 * - **ativar mana**, que sozinha não é jogada: tapar terreno sem ter o que
 *   lançar não avança o turno. O motor já trata mana-pura como não-pergunta
 *   (`human.rs::cardapio_so_mana` suprime a janela depois da primeira recusa
 *   no turno); sem espelhar isso aqui, a guarda do Auto-Pass pararia em toda
 *   fase principal só por existir um terreno desvirado no campo — trocando os
 *   três turnos perdidos por um incômodo a cada turno.
 *
 * Sobrando qualquer outra coisa — jogar terreno, lançar mágica, ativar uma
 * habilidade que não seja de mana — o jogador tem o que fazer aqui.
 */
export function temJogadaReal(
  choice: ChoiceFrame | null,
  passOption: ChoiceOption | null,
  zonaDaCarta?: (id: ObjectId) => string | undefined,
): boolean {
  if (choice === null) return false
  const empate = findOfferDrawOption(choice)
  const concessao = findConcedeOption(choice)
  return choice.options.some((o) => {
    if (o.index === passOption?.index) return false
    if (o.index === empate?.index || o.index === concessao?.index) return false
    if (ATIVAR_MANA.test(o.label)) return false
    // Sem a tabela de zonas, cai no critério antigo — qualquer opção que sobre
    // conta. É o que os testes de unidade usam.
    if (zonaDaCarta === undefined || o.objects.length === 0) return true
    // Com ela: só DESENVOLVER conta. Ver o comentário de
    // `PERMANENTE_JA_EM_JOGO` abaixo.
    return !o.objects.every((id) => zonaDaCarta(id) === 'Battlefield')
  })
}

/**
 * Habilidade de permanente que já está no campo NÃO segura o Auto-Pass.
 *
 * O critério anterior era "sobrou alguma opção além de passar/empate/conceder/
 * mana", e ele é largo demais: medido jogando o turno 11 de um Commander, com
 * um Arbor Elf ("{T}: desvira uma Forest") e o próprio Ezuri ("{G}: regenera
 * outro Elfo") no campo, a guarda segurava em TODA fase principal e o Auto-Pass
 * nunca mais passava — o botão virava inútil, que é o oposto do conserto.
 *
 * A distinção que importa: jogar terreno e lançar mágica são jogadas que se
 * PERDEM se a janela passar (terreno é um por turno; feitiço só na sua main).
 * Habilidade de permanente no campo continua disponível na janela seguinte, e
 * quem ligou o Auto-Pass ligou justamente para atravessar essas.
 *
 * Por isso a carta é olhada pela ZONA: mão e zona de comando desenvolvem o
 * jogo e seguram; campo de batalha não.
 */

/**
 * O Auto-Pass deve SEGURAR esta pergunta em vez de responder por você?
 *
 * O Auto-Pass responde "Passar" continuamente e não se desliga na virada de
 * turno — isso é decisão do dono do projeto e continua valendo. O que não
 * pode continuar valendo é o efeito colateral medido JOGANDO em 30/08/2026:
 * ligado para atravessar o turno do oponente, ele seguiu ligado nos turnos
 * SEGUINTES do próprio jogador e passou os turnos 3, 4 e 5 inteiros — nenhum
 * terreno jogado, três de dano levados, uma Forest solitária no campo.
 *
 * A guarda é a menor possível: ele continua LIGADO (não se desarma, como
 * pedido), só não responde sozinho na janela em que a resposta custa uma
 * jogada — o seu próprio turno, numa fase principal, com algo real a fazer.
 * Fora disso ele passa como sempre, que é o trabalho para o qual existe:
 * atravessar o turno do oponente e os passos vazios.
 */
export function autoPassDeveSegurar(
  choice: ChoiceFrame | null,
  passOption: ChoiceOption | null,
  step: Step,
  activePlayer: number,
  meuAssento: number,
  zonaDaCarta?: (id: ObjectId) => string | undefined,
): boolean {
  if (activePlayer !== meuAssento) return false
  if (!PASSOS_QUE_CUSTAM_JOGADA.includes(step)) return false
  return temJogadaReal(choice, passOption, zonaDaCarta)
}

/**
 * A opção que Auto-Pass ou Auto Yields respondem sozinhos nesta pergunta — ou
 * `null` quando nenhum dos dois deve responder.
 *
 * Os dois fazem a mesma coisa (passar quando há opção de passar), e a guarda de
 * `autoPassDeveSegurar` vale para os dois. Enquanto só o Auto-Pass a consultava,
 * Auto Yields passava a main com terreno na mão — o mesmo defeito dos turnos 3,
 * 4 e 5 — e, com os dois ligados, a anulava: o Auto-Pass segurava e o Auto
 * Yields respondia "Passar" logo em seguida (achado V4).
 *
 * `mesa` nula (o `view` ainda não chegou) não segura: sem passo nem jogador
 * ativo não há como saber se a janela custa jogada.
 */
export function passeAutomatico(
  choice: ChoiceFrame | null,
  ligados: { autoPass: boolean; autoYields: boolean },
  mesa: { step: Step; activePlayer: number } | null,
  meuAssento: number,
  zonaDaCarta?: (id: ObjectId) => string | undefined,
): ChoiceOption | null {
  if (!ligados.autoPass && !ligados.autoYields) return null
  // Sem opção de passar não é janela de prioridade, é a própria decisão
  // (`ConfirmOptional`, mulligan, ordem de bloqueio): cabe ao jogador.
  const pass = findPassOption(choice)
  if (pass === null) return null
  if (mesa === null) return pass
  const segurar = autoPassDeveSegurar(choice, pass, mesa.step, mesa.activePlayer, meuAssento, zonaDaCarta)
  return segurar ? null : pass
}

/**
 * Quais criaturas a tela deve deixar clicar numa janela de declarar atacantes
 * (ou bloqueadores).
 *
 * O motor NÃO manda uma opção por criatura: manda PLANOS INTEIROS. Cada opção
 * traz em `objects` o conjunto de atacantes daquele plano, e vários
 * subconjuntos são enumerados — "ataca com as seis", "ataca só com o
 * Archdruid", "ataca com Warrior mais Archdruid", e assim por diante.
 *
 * Logo, a lista de elegíveis é a UNIÃO dos objetos de todos os planos. Filtrar
 * pelos planos de tamanho 1, como se cada opção fosse uma criatura, deixa de
 * fora toda criatura que só aparece acompanhada — e sobra na tela exatamente a
 * que por acaso tem um plano solo.
 *
 * Medido JOGANDO em 30/08/2026: seis criaturas prontas, sete planos oferecidos,
 * e a tela deixando clicar em UMA. O mesmo cálculo alimenta o Alpha Strike, que
 * por isso atacava com uma criatura só em vez de com tudo.
 */
export function atacantesElegiveis(
  choice: ChoiceFrame | null,
  passOption: ChoiceOption | null,
): ObjectId[] {
  if (choice === null) return []
  const vistos = new Set<ObjectId>()
  for (const o of choice.options) {
    if (o.index === passOption?.index) continue
    for (const id of o.objects) vistos.add(id)
  }
  return [...vistos]
}

/**
 * Quem pode bloquear e quem pode ser bloqueado, lido das opções da pergunta de
 * bloqueio — o irmão de `atacantesElegiveis` para o lado de quem defende.
 *
 * Cada opção de bloqueio traz em `objects` pares `[bloqueador, atacante]` em
 * sequência (`human.rs::objetos_de`, `Action::Block`; `Entradas.bloqueio` na
 * ponte do Forge, mesma ordem). Posição par é bloqueador, ímpar é atacante.
 *
 * Existe porque o modo de bloqueio acendia só o que o `view` marcava com
 * `isLegalTarget`, e só o motor MTGPRO marca (`pending_highlights`). Com o
 * Forge nada acendia, e bloquear era impossível pela mesa: a opção "Bloquear
 * Centaur Courser com Goblin Brigand" existia e não havia gesto para ela
 * (jogando em 12/10/2026).
 */
export function participantesDoBloqueio(
  choice: ChoiceFrame | null,
  passOption: ChoiceOption | null,
): { bloqueadores: ObjectId[]; atacantes: ObjectId[] } {
  const bloqueadores = new Set<ObjectId>()
  const atacantes = new Set<ObjectId>()
  if (choice === null) return { bloqueadores: [], atacantes: [] }
  for (const o of choice.options) {
    if (o.index === passOption?.index) continue
    o.objects.forEach((id, posicao) => (posicao % 2 === 0 ? bloqueadores : atacantes).add(id))
  }
  return { bloqueadores: [...bloqueadores], atacantes: [...atacantes] }
}

/**
 * As zonas cujas cartas a mesa desenha como alvo clicável.
 *
 * A mão e o campo de batalha desenham carta por carta, com `data-card-id`, e é
 * nelas que o realce de "esta carta está acionável" aparece. As demais zonas —
 * zona de comando, cemitério, exílio, biblioteca — só têm o contador do dock e,
 * quando muito, um modal de LEITURA.
 */
const ZONAS_COM_CARTA_CLICAVEL = new Set(['Hand', 'Battlefield'])

/**
 * As opções que tocam carta mas cuja carta o jogador NÃO consegue clicar.
 *
 * `opcoesDoPainel` tira do painel toda opção com `objects` não-vazio, na
 * premissa de que ela tem representação própria: o realce na própria carta.
 * A premissa vale para mão e campo, e falha para a zona de comando.
 *
 * O efeito medido JOGANDO em 30/08/2026, mesa de 4, turno 9: o motor oferecia
 * "Conjurar Ezuri, Renegade Leader" (o comandante, na zona de comando), o
 * painel não mostrava a opção porque ela toca carta, e não havia elemento
 * nenhum com aquele id na tela. O modal da zona de comando é só leitura. Ou
 * seja: **nenhum gesto na interface lançava o comandante** — a carta central
 * do formato ficava injogável.
 *
 * Estas opções voltam para o painel como botão, que é a representação que
 * sobrou para elas.
 */
export function opcoesSemCartaClicavel(
  choice: ChoiceFrame | null,
  passOption: ChoiceOption | null,
  zonaDaCarta: (id: ObjectId) => string | undefined,
): ChoiceOption[] {
  if (choice === null) return []
  const empate = findOfferDrawOption(choice)
  const concessao = findConcedeOption(choice)
  const daMesmaCarta = indicesDaMesmaCarta(choice)
  return choice.options.filter((o) => {
    if (o.objects.length === 0) return false
    if (o.index === passOption?.index) return false
    if (o.index === empate?.index || o.index === concessao?.index) return false
    // Já são botão do painel (`opcoesDoPainel`); voltar como órfã repetiria.
    if (daMesmaCarta.has(o.index)) return false
    // Basta UM objeto alcançável para o realce funcionar; a opção só fica
    // órfã quando nenhum dos objetos dela pode ser clicado.
    //
    // Id que a view NÃO conhece conta como inalcançável, não como alcançável.
    // A biblioteca é oculta por definição: uma busca ("procure um terreno
    // básico") chega com dezenas de objetos que não existem em `view.cards`,
    // e portanto não há nada na tela para clicar. Medido JOGANDO em
    // 30/08/2026: o District Guide ofereceu "Nenhuma" e "Forest", e só
    // "Nenhuma" tinha botão — buscar era impossível, o que mata a categoria
    // inteira de tutores.
    return o.objects.every((id) => {
      const zona = zonaDaCarta(id)
      if (zona === undefined) return true
      return !ZONAS_COM_CARTA_CLICAVEL.has(zona)
    })
  })
}

/**
 * As órfãs que continuam como botão DURANTE o modo de alvo.
 *
 * Alvo de jogador tem representação própria no modo: o retrato do jogador
 * acende e o clique nele responde (`modoAlvo.ts`). No motor do Forge a mágica
 * some da mão enquanto se escolhe o alvo (ela está sendo conjurada, ainda fora
 * da pilha), então "Alvo: Selesnya Valor" virava órfã e aparecia DE NOVO como
 * botão, ao lado do retrato aceso — o mesmo menu duas vezes (12/10/2026). Alvo
 * de carta inalcançável continua: ali o botão é o único gesto.
 */
export function orfasDuranteOModoDeAlvo(orfas: readonly ChoiceOption[]): ChoiceOption[] {
  return orfas.filter((o) => (o.players ?? []).length === 0)
}

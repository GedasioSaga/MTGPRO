/**
 * O modo de escolher alvo, portado de `InputSelectTargets.java`.
 *
 * # O problema que isto resolve
 *
 * O motor gera **uma `Action::CastSpell` por combinação de alvo**
 * (`cast.rs:1639-1648`). Lightning Bolt com quatro alvos possíveis chega ao
 * cliente como quatro opções, cada uma já com o alvo dentro. A informação
 * está toda aqui — o cliente é que a tratava como cardápio de texto, e o
 * jogador reportou o resultado: "to tentando jogar o lightning bolt e não
 * consigo, não consigo escolher o alvo".
 *
 * # A virada
 *
 * A lista de opções não é um cardápio, é um **índice de alvos**. A união dos
 * alvos das opções de uma carta É a lista de alvos legais daquela carta. O
 * clique no ALVO seleciona a opção, em vez de o jogador ler quatro linhas de
 * texto quase iguais.
 *
 * # Por que é função pura
 *
 * Nada de React, nada de DOM, nada de rede. Entra estado e evento, sai estado.
 * É o que torna a coisa testável sem subir navegador — e o que impede que a
 * regra de "o que é alvo legal" se espalhe por três componentes.
 */

import type { ChoiceFrame, ChoiceOption } from '../../../types/protocol'

/** Um alvo clicável: uma carta na mesa ou o avatar de um jogador. */
export type Alvo =
  | { readonly tipo: 'carta'; readonly id: number }
  | { readonly tipo: 'jogador'; readonly id: number }

export interface ModoAlvo {
  /** A carta que o jogador clicou primeiro (a mágica, ou a fonte da habilidade). */
  readonly fonte: number
  /** Só as opções que envolvem esta fonte. */
  readonly opcoes: readonly ChoiceOption[]
  /** Alvos já escolhidos, na ordem dos cliques. */
  readonly escolhidos: readonly Alvo[]
}

/** O que o modo manda o chamador fazer depois de um clique. */
export type Efeito =
  /** Nada mudou de fora: só o realce. */
  | { readonly tipo: 'segue'; readonly modo: ModoAlvo }
  /** Alvos completos: responda a pergunta com este índice. */
  | { readonly tipo: 'responde'; readonly index: number }
  /** Saiu do modo sem responder nada. */
  | { readonly tipo: 'cancela' }

function mesmoAlvo(a: Alvo, b: Alvo): boolean {
  return a.tipo === b.tipo && a.id === b.id
}

/** Os alvos que uma opção mira, sem contar a fonte. */
function alvosDaOpcao(opcao: ChoiceOption, fonte: number): readonly Alvo[] {
  const cartas: Alvo[] = opcao.objects
    .filter((id) => id !== fonte)
    .map((id) => ({ tipo: 'carta', id }))
  const jogadores: Alvo[] = (opcao.players ?? []).map((id) => ({ tipo: 'jogador', id }))
  return [...cartas, ...jogadores]
}

/**
 * As opções ainda compatíveis com os alvos já escolhidos.
 *
 * "Compatível" é conter TODOS os escolhidos — e não ser igual a eles. Uma
 * mágica de dois alvos tem opções com dois alvos cada; depois do primeiro
 * clique sobram as que contêm aquele primeiro, e o segundo clique escolhe
 * entre elas.
 */
function compativeis(modo: ModoAlvo): readonly ChoiceOption[] {
  return modo.opcoes.filter((o) => {
    const dela = alvosDaOpcao(o, modo.fonte)
    return modo.escolhidos.every((e) => dela.some((d) => mesmoAlvo(d, e)))
  })
}

/**
 * Todo alvo que ainda pode ser clicado, dado o que já foi escolhido.
 *
 * É isto que a tela acende. Note que já-escolhidos saem da lista: clicar duas
 * vezes no mesmo alvo não é escolher dois alvos, e deixar ele aceso convidaria
 * exatamente esse erro.
 */
export function alvosCandidatos(modo: ModoAlvo): readonly Alvo[] {
  const vistos: Alvo[] = []
  for (const opcao of compativeis(modo)) {
    for (const alvo of alvosDaOpcao(opcao, modo.fonte)) {
      const jaEscolhido = modo.escolhidos.some((e) => mesmoAlvo(e, alvo))
      const jaListado = vistos.some((v) => mesmoAlvo(v, alvo))
      if (!jaEscolhido && !jaListado) vistos.push(alvo)
    }
  }
  return vistos
}

/** A opção desta fonte que não pede alvo nenhum — a que o clique na própria fonte escolhe. */
function opcaoSemAlvo(modo: ModoAlvo): ChoiceOption | undefined {
  return modo.opcoes.find((o) => alvosDaOpcao(o, modo.fonte).length === 0)
}

/**
 * As cartas que a mesa acende durante o modo, cada uma com as opções que ela
 * representa — o `choiceLinks` que `Hand`/`PlayArea` já consomem.
 *
 * São os alvos candidatos E, quando existe habilidade sem alvo, a própria
 * fonte. Sem a fonte aqui o gesto de `escolher` existia mas não tinha onde
 * acontecer: a carta não acendia nem era clicável (revisão R2,
 * `ForgeMatch.tsx:921`), e o overrun do Ezuri voltava a ser injogável.
 *
 * Nos alvos o valor não é lido (o clique vai para a máquina), só o `length > 0`
 * que faz a carta acender; o `label` vira a dica de hover. Na fonte, a opção é
 * a sem alvo — a dica diz exatamente o que o clique faz.
 */
export function cartasAcesas(modo: ModoAlvo): Map<number, ChoiceOption[]> {
  const acesas = new Map<number, ChoiceOption[]>()
  for (const alvo of alvosCandidatos(modo)) {
    if (alvo.tipo === 'carta') acesas.set(alvo.id, [...modo.opcoes])
  }
  const semAlvo = opcaoSemAlvo(modo)
  if (semAlvo !== undefined) acesas.set(modo.fonte, [semAlvo])
  return acesas
}

/** Esta carta/jogador está aceso agora? */
export function estaAceso(modo: ModoAlvo | null, alvo: Alvo): boolean {
  if (modo === null) return false
  return alvosCandidatos(modo).some((a) => mesmoAlvo(a, alvo))
}

/**
 * Começa o modo a partir do clique numa carta.
 *
 * Devolve `responde` na hora quando não há escolha nenhuma a fazer — uma opção
 * só, ou uma opção sem alvo além da própria fonte. **Fazer o jogador clicar
 * duas vezes para confirmar o óbvio é o mesmo tipo de atrito que o cardápio de
 * texto criava**, só que menor.
 *
 * Devolve `cancela` quando a carta não participa de opção nenhuma — não é erro,
 * é clique em carta morta.
 */
export function abrir(fonte: number, opcoes: readonly ChoiceOption[]): Efeito {
  if (opcoes.length === 0) return { tipo: 'cancela' }
  if (opcoes.length === 1) return { tipo: 'responde', index: opcoes[0].index }

  const modo: ModoAlvo = { fonte, opcoes, escolhidos: [] }
  const candidatos = alvosCandidatos(modo)
  // Várias opções, mas nenhuma se distingue por alvo (ex.: dois caminhos de
  // conjurar a mesma carta). Aqui o modo de alvo não ajuda — quem resolve é o
  // menuzinho de desempate, que continua existindo para este caso.
  if (candidatos.length === 0) return { tipo: 'segue', modo }
  return { tipo: 'segue', modo }
}

/**
 * Clique num alvo.
 *
 * Alvo fora da lista de candidatos é IGNORADO, não é erro: durante o modo, a
 * mesa inteira continua clicável, e clicar numa carta que não é alvo legal é
 * uma coisa que o jogador faz o tempo todo. O Forge trata igual
 * (`InputSelectTargets.java:165-320` valida e simplesmente não adiciona).
 */
export function escolher(modo: ModoAlvo, alvo: Alvo): Efeito {
  // Clique na PRÓPRIA fonte escolhe a habilidade que não pede alvo.
  //
  // O comentário de `abrir` já prometia tratar "uma opção sem alvo além da
  // própria fonte", mas só o caso de opção única estava implementado. Com duas
  // ou mais opções — uma que pede alvo e outra que não — a que não pede ficava
  // inalcançável: `alvosDaOpcao` filtra a fonte fora, então ela não produz
  // candidato nenhum, e o modo de alvo só aceita clique em candidato.
  //
  // Medido JOGANDO em 30/08/2026, turno 13: Ezuri com "{G}: regenera outro
  // Elfo" (pede alvo) e "{2}{G}{G}{G}: Elfos ganham +3/+3 e atropelar" (não
  // pede). O overrun — a habilidade que ganha a partida — não tinha gesto
  // nenhum na tela. Clicar na fonte de novo é o gesto que o jogador tenta
  // primeiro, e agora é o que resolve.
  const semAlvo = opcaoSemAlvo(modo)
  if (semAlvo !== undefined && alvo.tipo === 'carta' && alvo.id === modo.fonte) {
    return { tipo: 'responde', index: semAlvo.index }
  }
  if (!estaAceso(modo, alvo)) return { tipo: 'segue', modo }

  const escolhidos = [...modo.escolhidos, alvo]
  const proximo: ModoAlvo = { ...modo, escolhidos }
  const restantes = compativeis(proximo)

  // Uma opção compatível e nada mais para escolher: acabou, responde.
  if (restantes.length === 1 && alvosCandidatos(proximo).length === 0) {
    return { tipo: 'responde', index: restantes[0].index }
  }
  // Nenhuma opção sobrou: o clique levou a um beco. Não deveria acontecer
  // (só acendemos alvo de opção compatível), mas cair fora é melhor que
  // travar o jogador num modo sem saída.
  if (restantes.length === 0) return { tipo: 'cancela' }
  // Exatamente uma opção sobrou mas ainda há alvo para escolher: a mágica
  // tem mais de um alvo e o jogador está no meio. Segue.
  return { tipo: 'segue', modo: proximo }
}

/**
 * O `kind` da pergunta de ALVO do motor do Forge (`ChoiceFrame.kind`).
 *
 * No motor MTGPRO o alvo vem dentro da opção de conjurar, e o modo abre com o
 * clique na mágica. No Forge a escolha de alvo é uma pergunta PRÓPRIA, que
 * chega depois do clique que conjurou: esperar outro clique na mágica seria
 * pedir o mesmo gesto duas vezes, e foi pior — sem o modo, "Alvo: você" virava
 * o botão grande e o Enter causava dano em você (achado jogando em 12/10/2026).
 */
export const PERGUNTA_DE_ALVO = 'targets'

/**
 * O modo de alvo que uma pergunta de alvo do Forge já abre sozinha, ou `null`.
 *
 * As opções chegam no formato do MTGPRO (`Cardapio.addAlvo` na ponte): fonte
 * primeiro em `objects`, alvo de carta depois, alvo de jogador em `players`.
 * A fonte é a de quem conjurou; os botões ("Concluir", "Cancelar") não têm
 * carta e ficam de fora — são os botões do prompt (`botoesDaPerguntaDeAlvo`).
 * Pergunta de outro tipo, ou sem alvo nenhum para acender, não abre nada.
 */
export function modoAlvoDaPergunta(choice: ChoiceFrame | null): ModoAlvo | null {
  if (choice === null || choice.kind !== PERGUNTA_DE_ALVO) return null
  const fonte = choice.options.find((o) => o.objects.length > 0)?.objects[0]
  if (fonte === undefined) return null
  // Toda opção que mira (carta ou jogador) tem de começar pela MESMA fonte. Uma
  // ponte antiga mandava o alvo sem a fonte ([alvo] ou só `players`): ler o
  // primeiro alvo como fonte abriria um modo errado, e é melhor não abrir nada.
  const miram = choice.options.filter((o) => o.objects.length > 0 || (o.players ?? []).length > 0)
  if (!miram.every((o) => o.objects[0] === fonte)) return null
  const modo: ModoAlvo = { fonte, opcoes: opcoesComoFonte(fonte, choice.options), escolhidos: [] }
  if (alvosCandidatos(modo).length === 0 && opcaoSemAlvo(modo) === undefined) return null
  return modo
}

/** Os botões de uma pergunta de alvo do Forge. */
export interface BotoesDoAlvo {
  /** "Concluir": fecha a escolha com os alvos já marcados (alvo opcional). */
  readonly confirmar: ChoiceOption | null
  /** "Cancelar": desiste da mágica — o Forge volta a perguntar a prioridade. */
  readonly cancelar: ChoiceOption | null
}

/**
 * As opções sem carta e sem jogador de uma pergunta de alvo: os botões que a
 * ponte põe por ÚLTIMO, na ordem do Forge (OK antes de Cancel). Com as duas, a
 * primeira confirma e a segunda cancela; com uma só, ela é o cancelar — o
 * Forge só deixa o OK quando já há alvo bastante, e o Cancel quase sempre —
 * menos quando ela é o "Concluir" da ponte (`Entradas.alvos`).
 */
export function botoesDaPerguntaDeAlvo(choice: ChoiceFrame | null): BotoesDoAlvo {
  if (choice === null || choice.kind !== PERGUNTA_DE_ALVO) return { confirmar: null, cancelar: null }
  const botoes = choice.options.filter((o) => o.objects.length === 0 && (o.players ?? []).length === 0)
  if (botoes.length === 0) return { confirmar: null, cancelar: null }
  if (botoes.length === 1) {
    return botoes[0].label === ROTULO_CONCLUIR ? { confirmar: botoes[0], cancelar: null } : { confirmar: null, cancelar: botoes[0] }
  }
  return { confirmar: botoes[0], cancelar: botoes[botoes.length - 1] }
}

/** O rótulo do OK da pergunta de alvo, como a ponte o escreve (`Entradas.alvos`). */
const ROTULO_CONCLUIR = 'Concluir'

/**
 * As opções de uma pergunta que envolvem esta carta como FONTE.
 *
 * Fonte é o primeiro objeto de `objects` — `objetos_de` em `human.rs` monta a
 * lista começando pela fonte e depois os alvos. Filtrar por "a carta aparece
 * em `objects`" pegaria também as opções em que ela é ALVO de outra coisa, e
 * aí clicar num alvo abriria o modo da mágica errada.
 */
export function opcoesComoFonte(
  cardId: number,
  opcoes: readonly ChoiceOption[],
): readonly ChoiceOption[] {
  return opcoes.filter((o) => o.objects.length > 0 && o.objects[0] === cardId)
}

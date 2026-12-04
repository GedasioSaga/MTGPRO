/**
 * Pré-carga da carta impressa (`/normal/`, ver `cardImage.ts`) da mão do humano
 * e dos comandantes, na CHEGADA do quadro do servidor — não quando a carta é
 * desenhada.
 *
 * Medido no app 0.2.2 (04/12/2026, Resource Timing): o quadro com as mãos
 * chegava segundos antes de a mão aparecer, e o download só começava quando
 * `CardFace` montava a `<img>` — render da mesa, efeito do `useCardArtUrl`, os
 * 30 ms do lote, a ida ao `/api/cards/lookup`, outro render, e só então 470 a
 * 780 ms por carta nunca vista, 8 a 14 de uma vez. O quadro já diz quais cartas
 * são essas: o `init` traz os comandantes; o `events` das mãos iniciais, a mão;
 * no meio da partida, o quadro de uma compra chega antes de a fila tocá-la.
 *
 * Fábrica com as dependências injetadas, como `buscaDeFicha.ts`: o lote
 * (`artLookup.ts`) lê `import.meta.env`, e o `node --test` não o carrega. A
 * instância do app mora em `cardImage.ts`.
 *
 * Os imports de VALOR levam `.ts` (o carregador do Node não completa extensão).
 */
import { visualDaCarta } from './visualNaMesa.ts'
import type { VisualDoJogador } from './visualNaMesa'
import type { TableSetup } from '../../state/matchStore'
import type { CardView, GameView, ObjectId, PlayerId, ServerFrame } from '../../types/protocol'

/**
 * As cartas que valem pré-carga num quadro: a mão do humano e os comandantes
 * na zona de comando de cada assento — o que a mesa desenha logo de cara.
 *
 * Carta oculta (mão do oponente, sem `name` nem `artKey`) e carta virada ficam
 * de fora: `CardFace` mostra o verso nelas, e nunca se pede imagem do que o
 * observador não pode ver. Comandante fora da zona de comando também: no campo
 * ele já está desenhado, e a pré-carga só ganha tempo no que ainda não está.
 */
export function cartasParaPreCarregar(view: GameView, humano: PlayerId | null): CardView[] {
  // `?? []`: o quadro vem do servidor, e um assento sem lista de mão (mesa
  // que ainda não distribuiu, ou índice além dela) é dado possível, não bug.
  const naMao = new Set<ObjectId>(humano === null ? [] : (view.hands[humano] ?? []))
  const noComando = new Set<ObjectId>(view.command.flat())
  return view.cards.filter(
    (carta) =>
      carta.name !== null &&
      !carta.faceDown &&
      (naMao.has(carta.id) || (carta.isCommander && noComando.has(carta.id))),
  )
}

export interface DependenciasDaPreCarga {
  /** Põe o nome no lote de `/api/cards/lookup` (`pedirArtePorNome`); sem efeito se já pedido. */
  pedirArte: (nome: string) => void
  /** O lote deste nome ainda não voltou (`arteEmEspera`). Falso também se ele falhou. */
  emEspera: (nome: string) => boolean
  /**
   * A impressa do nome já resolvido, ou `null` quando a carta não vai ter
   * impressa do catálogo (fora do catálogo, face de trás — `cardImage.ts`).
   */
  urlImpressa: (nome: string) => string | null
  /** Avisa a cada lote que volta (`assinarArte`); devolve o cancelamento. */
  assinar: (ouvinte: () => void) => () => void
  /** A arte escolhida no Editor para esta mesa (`visualDoJogador`). */
  visualDaMesa: (setup: TableSetup) => VisualDoJogador | null
  /** Começa o download sem esperar por ele (um `new Image()` no app). */
  baixar: (url: string) => void
}

/** Recebe cada quadro do servidor e a mesa que o originou (`aoReceberQuadro` em `partida.ts`). */
export type PreCarga = (frame: ServerFrame, setup: TableSetup | null) => void

function assentoHumano(setup: TableSetup | null): PlayerId | null {
  if (setup === null) return null
  const assento = setup.seats.findIndex((s) => s.human === true)
  return assento < 0 ? null : assento
}

export function criarPreCarga(deps: DependenciasDaPreCarga): PreCarga {
  /** Cada URL sai uma vez por sessão: o quadro seguinte repete a mesma mão, e a
   *  `<img>` da carta reaproveita o pedido em voo ou o cache do navegador. */
  const baixadas = new Set<string>()
  /** Nomes cujo lote ainda não voltou. */
  const aguardando = new Set<string>()
  let cancelarAssinatura: (() => void) | null = null

  function baixarUmaVez(url: string | null): void {
    if (url === null || baixadas.has(url)) return
    baixadas.add(url)
    deps.baixar(url)
  }

  function aoVoltarUmLote(): void {
    for (const nome of aguardando) {
      if (deps.emEspera(nome)) continue
      aguardando.delete(nome)
      baixarUmaVez(deps.urlImpressa(nome))
    }
    // Lote que falhou também sai de "em espera": sem isto a assinatura ficaria
    // pendurada para sempre por um nome que ninguém mais vai resolver.
    if (aguardando.size > 0 || cancelarAssinatura === null) return
    cancelarAssinatura()
    cancelarAssinatura = null
  }

  function aguardar(nome: string): void {
    aguardando.add(nome)
    if (cancelarAssinatura === null) cancelarAssinatura = deps.assinar(aoVoltarUmLote)
  }

  return (frame, setup) => {
    if (frame.type !== 'init' && frame.type !== 'events') return
    const visual = setup === null ? null : deps.visualDaMesa(setup)
    for (const carta of cartasParaPreCarregar(frame.view, assentoHumano(setup))) {
      // A arte escolhida no Editor vence a do catálogo (`CardFace.tsx`): é ela
      // que a mesa mostra, e baixar a outra seria a banda gasta à toa.
      const escolhida = visualDaCarta(visual, carta)?.imagem ?? null
      if (escolhida !== null) {
        baixarUmaVez(escolhida)
        continue
      }
      const nome = carta.artKey ?? carta.name
      if (nome === null) continue
      deps.pedirArte(nome)
      if (deps.emEspera(nome)) aguardar(nome)
      else baixarUmaVez(deps.urlImpressa(nome))
    }
  }
}

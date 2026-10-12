import { clsx } from 'clsx'
import { motion, useSpring, useTransform } from 'motion/react'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { PointerEvent, ReactElement, ReactNode, SyntheticEvent } from 'react'
import type { MotionValue, SpringOptions } from 'motion/react'
import {
  ALTURA_NATIVA_CARTA,
  LARGURA_NATIVA_CARTA,
  alturaProporcional,
  calcularInclinacao,
  escalaSemAmpliar,
  larguraSegura,
} from './contas'
import { useMovimentoReduzido } from './useMovimentoReduzido'

/** Distância do olho, em px. Menor exagera a quina; maior achata a carta. */
const PERSPECTIVA = 1000
/** Quanto o reflexo anda dentro da carta, em % do próprio tamanho. */
const CURSO_REFLEXO = 22
/**
 * Quanto anda a luz de uma camada encaixada (`renderCamada`), em % do próprio
 * tamanho. Menor que o do reflexo porque a camada é 180% da carta, não 200%:
 * 12% dela são ~22% da carta, o mesmo curso que o olho vê no reflexo.
 */
const CURSO_CAMADA = 12

/**
 * Amortecimento crítico (24 ≈ 2·√(200·0,7)): a carta segue o ponteiro com um
 * fio de atraso e assenta sem quicar. Decorativo, então pode ter mola.
 */
const MOLA_CARTA: SpringOptions = { stiffness: 200, damping: 24, mass: 0.7 }
const MOLA_REFLEXO: SpringOptions = { stiffness: 160, damping: 26, mass: 0.6 }

export interface CartaVitrineProps {
  src: string
  /** Nome da carta: vira `alt` e o texto do quadro quando a imagem falha. */
  alt: string
  /** Largura desejada em px. Nunca passa da largura nativa da imagem. */
  largura: number
  /** Largura nativa declarada. Padrão 488 (Scryfall `normal`). */
  larguraNativa?: number
  /** Altura nativa declarada. Padrão 680. */
  alturaNativa?: number
  /** Inclinação 3D no hover. Padrão `true`; desliga sozinha com movimento reduzido. */
  inclinar?: boolean
  /** Inclinação máxima, em graus. Padrão 8. */
  grausMax?: number
  /** `eager` para a carta que aparece na abertura. Padrão `lazy`. */
  carregamento?: 'lazy' | 'eager'
  className?: string
  /**
   * Camada desenhada por cima da imagem, dentro da carta inclinada — o brilho
   * de uma carta foil, por exemplo. Recebe o `transform` de uma luz que segue
   * o ponteiro com a mesma mola do reflexo (parado no centro sem ponteiro ou
   * com movimento reduzido). A vitrine não sabe o que é a camada.
   */
  renderCamada?: (transformDaLuz: MotionValue<string>) => ReactNode
}

interface Natural {
  src: string
  largura: number
  altura: number
}

/**
 * Carta de vitrine: imagem real no tamanho dado, NUNCA acima do nativo.
 *
 * O teto é a largura nativa declarada até a imagem chegar, e a largura real
 * (`naturalWidth`) depois — arte local menor que o Scryfall também não é
 * ampliada. Inclinada, a quina que vem para a frente cresceria pela
 * perspectiva; `escalaSemAmpliar` encolhe o quanto for preciso para ela nunca
 * passar do nativo.
 *
 * Hover só com mouse; com movimento reduzido a carta fica parada. Enquanto
 * carrega, um quadro de vidro do tamanho certo segura o espaço; se a imagem
 * falha, o quadro mostra o nome da carta.
 */
export function CartaVitrine({
  src,
  alt,
  largura: larguraPedida,
  larguraNativa = LARGURA_NATIVA_CARTA,
  alturaNativa = ALTURA_NATIVA_CARTA,
  inclinar = true,
  grausMax = 8,
  carregamento = 'lazy',
  className,
  renderCamada,
}: CartaVitrineProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  const interativa = inclinar && !reduzido

  const [natural, setNatural] = useState<Natural | null>(null)
  const [falhou, setFalhou] = useState<string | null>(null)
  const real = natural !== null && natural.src === src ? natural : null
  const teto = real?.largura ?? larguraNativa
  const largura = larguraSegura(larguraPedida, teto)
  const altura = alturaProporcional(
    largura,
    real?.largura ?? larguraNativa,
    real?.altura ?? alturaNativa,
  )
  const quebrada = falhou === src

  // O `transform` lê a geometria daqui, não do fechamento do primeiro render.
  // Em repouso a escala é 1 qualquer que seja a geometria, então atualizar
  // depois da pintura nunca mostra um quadro errado.
  const geometria = useRef({ largura, altura, margem: 1 })
  useLayoutEffect(() => {
    geometria.current = { largura, altura, margem: largura > 0 ? teto / largura : 1 }
  }, [largura, altura, teto])

  const rotX = useSpring(0, MOLA_CARTA)
  const rotY = useSpring(0, MOLA_CARTA)
  const brilhoX = useSpring(0, MOLA_REFLEXO)
  const brilhoY = useSpring(0, MOLA_REFLEXO)
  const luz = useSpring(0, MOLA_REFLEXO)

  const transform = useTransform(() => {
    const rx = rotX.get()
    const ry = rotY.get()
    const g = geometria.current
    const escala = escalaSemAmpliar(g.largura, g.altura, rx, ry, PERSPECTIVA, g.margem)
    return `perspective(${PERSPECTIVA}px) rotateX(${rx}deg) rotateY(${ry}deg) scale(${escala})`
  })
  const transformReflexo = useTransform(
    () => `translate3d(${brilhoX.get() * CURSO_REFLEXO}%, ${brilhoY.get() * CURSO_REFLEXO}%, 0)`,
  )
  // A luz da camada anda no sentido OPOSTO ao do reflexo: o reflexo é a luz
  // que bate, o brilho do foil é o que a superfície devolve ao inclinar.
  const transformCamada = useTransform(
    () => `translate3d(${-brilhoX.get() * CURSO_CAMADA}%, ${-brilhoY.get() * CURSO_CAMADA}%, 0)`,
  )

  // Movimento reduzido ligado no meio do hover: a carta volta reta na hora.
  useEffect(() => {
    if (interativa) return
    rotX.jump(0)
    rotY.jump(0)
    luz.jump(0)
  }, [interativa, rotX, rotY, luz])

  function aoMover(evento: PointerEvent<HTMLDivElement>): void {
    if (!interativa || evento.pointerType !== 'mouse') return
    const caixa = evento.currentTarget.getBoundingClientRect()
    const inclinacao = calcularInclinacao(
      evento.clientX - caixa.left,
      evento.clientY - caixa.top,
      caixa.width,
      caixa.height,
      grausMax,
    )
    rotX.set(inclinacao.rotX)
    rotY.set(inclinacao.rotY)
    brilhoX.set(inclinacao.brilhoX)
    brilhoY.set(inclinacao.brilhoY)
    luz.set(1)
  }

  function aoSair(): void {
    rotX.set(0)
    rotY.set(0)
    luz.set(0)
  }

  function aoCarregar(evento: SyntheticEvent<HTMLImageElement>): void {
    const img = evento.currentTarget
    if (img.naturalWidth > 0 && img.naturalHeight > 0) {
      setNatural({ src, largura: img.naturalWidth, altura: img.naturalHeight })
    }
  }

  return (
    <motion.div
      className={clsx('mod-carta', className)}
      style={{ width: largura, height: altura, transform }}
      onPointerMove={aoMover}
      onPointerLeave={aoSair}
    >
      {quebrada ? (
        <span className="mod-carta__vazia">{alt}</span>
      ) : (
        <img
          className="mod-carta__img"
          src={src}
          alt={alt}
          width={largura}
          height={altura}
          loading={carregamento}
          decoding="async"
          draggable={false}
          onLoad={aoCarregar}
          onError={() => setFalhou(src)}
        />
      )}
      {renderCamada !== undefined && !quebrada ? renderCamada(transformCamada) : null}
      {interativa && !quebrada ? (
        <span className="mod-carta__reflexo" aria-hidden="true">
          <motion.span
            className="mod-carta__reflexo-luz"
            style={{ transform: transformReflexo, opacity: luz }}
          />
        </span>
      ) : null}
    </motion.div>
  )
}

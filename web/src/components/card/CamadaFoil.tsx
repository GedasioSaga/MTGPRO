import { motion } from 'motion/react'
import type { MotionValue } from 'motion/react'
import type { ReactElement } from 'react'
import { estiloDoAcabamento } from './acabamento'
import type { Acabamento } from './acabamento'
import './foil.css'

/**
 * Onde a camada está:
 *
 * - `mesa`: carta da partida. Parada; anima só no hover ou foco de quem tem a
 *   classe `foil-gatilho` (a raiz da carta), e o raio vem de `--r`.
 * - `carta`: carta fora da mesa que NÃO segue o ponteiro (lista em grade,
 *   ficha). Mesma regra de hover; o raio é herdado de quem a contém.
 * - `ponteiro`: carta de vitrine (`CartaVitrine`). A luz segue o ponteiro com
 *   mola, pelo `transformDaLuz`, em vez de derivar sozinha.
 */
export type ContextoDoFoil = 'mesa' | 'carta' | 'ponteiro'

export interface CamadaFoilProps {
  /** `null`/ausente = carta normal: a camada nem monta. */
  acabamento: Acabamento | null | undefined
  contexto: ContextoDoFoil
  /** Só em `ponteiro`: o `transform` inteiro da luz, já com mola. */
  transformDaLuz?: MotionValue<string>
}

/**
 * O brilho de uma carta foil, desenhado por tipo (`foil.css`).
 *
 * Vai DEPOIS da imagem, no mesmo contexto de empilhamento dela: o
 * `mix-blend-mode` das camadas mistura com o que está pintado embaixo, e é isso
 * que faz o arco-íris acender nas partes claras da arte e sumir nas escuras,
 * como num foil de verdade. Decorativo para leitor de tela — quem diz o
 * acabamento em texto é a lista do deck e a troca de arte.
 */
export function CamadaFoil({ acabamento, contexto, transformDaLuz }: CamadaFoilProps): ReactElement | null {
  const estilo = estiloDoAcabamento(acabamento ?? null)
  if (estilo === null) return null
  return (
    <span className="foil" data-foil={estilo} data-contexto={contexto} aria-hidden="true">
      {transformDaLuz === undefined ? (
        <span className="foil__brilho" />
      ) : (
        <motion.span className="foil__brilho" style={{ transform: transformDaLuz }} />
      )}
      <span className="foil__textura" />
    </span>
  )
}

/**
 * O acabamento em miniatura (12 px), ao lado do nome: chip de escolha, linha da
 * lista. Normal não tem amostra — a ausência de brilho é o normal.
 */
export function AmostraDeFoil({ acabamento }: { acabamento: Acabamento | null | undefined }): ReactElement | null {
  const estilo = estiloDoAcabamento(acabamento ?? null)
  if (estilo === null) return null
  return <span className="foil-amostra" data-foil-amostra={estilo} aria-hidden="true" />
}

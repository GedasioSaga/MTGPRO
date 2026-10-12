import { clsx } from 'clsx'
import { useState } from 'react'
import type { ReactElement } from 'react'
import { posicaoDaImagem } from './retratos'
import type { RetratoVisivel } from './retratos'
import './retrato.css'

/** URLs que já chegaram ao navegador nesta sessão (estão no cache dele). */
const JA_CARREGADAS = new Set<string>()

export interface ImagemDoRetratoProps {
  retrato: RetratoVisivel | null
  className?: string
}

/**
 * A imagem do retrato, cobrindo o pai inteiro por cima do que estiver nele
 * (as iniciais, o número do assento). Sem retrato, ou se a imagem falhar
 * (offline, arte que saiu do CDN), não desenha nada e o pai aparece.
 *
 * O pai precisa de `position: relative` e da forma (círculo, cantos); a
 * imagem herda o arredondamento.
 *
 * Funciona em caixa de qualquer proporção: um quadrado do lado do MAIOR lado
 * da caixa fica centrado nela (`retrato.css`, unidades de contêiner), e a
 * imagem se posiciona dentro do quadrado em porcentagem — então o painel
 * baixo e largo da mesa de 4 mostra o miolo do mesmo enquadramento que o
 * círculo do lobby, sem esticar.
 */
export function ImagemDoRetrato({ retrato, className }: ImagemDoRetratoProps): ReactElement | null {
  const [falhou, setFalhou] = useState<string | null>(null)
  const [pronta, setPronta] = useState<string | null>(null)
  if (retrato === null || falhou === retrato.src) return null
  const { src } = retrato
  // Imagem que já carregou uma vez nesta sessão aparece na hora: o fade é
  // para a chegada, não para cada troca de aba da mesa que remonta o painel.
  const jaVista = JA_CARREGADAS.has(src)
  return (
    <span className={clsx('retrato', className)} aria-hidden="true">
      <span className="retrato__quadro">
        <img
          className="retrato__img"
          src={src}
          alt=""
          draggable={false}
          decoding="async"
          style={posicaoDaImagem(retrato.aspecto, retrato.enquadramento)}
          data-pronta={jaVista || pronta === src ? '' : undefined}
          data-instantanea={jaVista ? '' : undefined}
          onLoad={() => {
            JA_CARREGADAS.add(src)
            setPronta(src)
          }}
          onError={() => setFalhou(src)}
        />
      </span>
    </span>
  )
}

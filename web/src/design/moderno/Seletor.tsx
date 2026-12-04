import { clsx } from 'clsx'
import { useEffect, useLayoutEffect, useRef } from 'react'
import type { KeyboardEvent, MouseEvent, ReactElement } from 'react'
import {
  primeiroHabilitado,
  proximoHabilitado,
  recorteDoSeletor,
  ultimoHabilitado,
} from './contas'

export interface OpcaoSeletor<T> {
  valor: T
  rotulo: string
  desabilitada?: boolean
  /** Vira `title`: por que a opção está desabilitada, por exemplo. */
  dica?: string
  /** Número curto ao lado do rótulo ("2" problemas). Ausente não desenha nada. */
  selo?: string
  /** O que o leitor de tela lê no lugar do selo ("2 problemas"). */
  rotuloDoSelo?: string
}

/** Rótulo e selo, iguais na opção real e na cópia: o recorte depende das duas caixas baterem. */
function ConteudoDaOpcao<T>({ opcao, leitor }: { opcao: OpcaoSeletor<T>; leitor: boolean }): ReactElement {
  if (opcao.selo === undefined) return <>{opcao.rotulo}</>
  return (
    <>
      {opcao.rotulo}
      <span className="mod-seletor__selo" aria-hidden="true">
        {opcao.selo}
      </span>
      {leitor ? <span className="sr-only">, {opcao.rotuloDoSelo ?? opcao.selo}</span> : null}
    </>
  )
}

export interface SeletorProps<T extends string | number | boolean> {
  /**
   * Nome do grupo para leitor de tela (`aria-label`). Com `aria-labelledby`
   * fica de reserva: o rótulo visível ligado por id vence.
   */
  rotulo: string
  /** Id(s) do rótulo visível do grupo; vira o nome no lugar de `rotulo`. */
  'aria-labelledby'?: string
  /** Id(s) do texto que explica o grupo — lido depois do nome. */
  'aria-describedby'?: string
  opcoes: readonly OpcaoSeletor<T>[]
  valor: T
  onEscolher: (valor: T) => void
  /** O grupo inteiro fica inerte e esmaecido. */
  desabilitado?: boolean
  /** Opções de 30 px em vez de 36 (contador de jogadores, velocidade). */
  compacto?: boolean
  /** Ocupa a largura do contêiner, opções de largura igual. */
  cheio?: boolean
  className?: string
  id?: string
}

/**
 * Seletor segmentado: um grupo de rádio acessível.
 *
 * Teclado no padrão ARIA de rádio: só a opção marcada entra no Tab, as setas
 * andam (e marcam) pulando as desabilitadas e dando a volta, Home e End vão às
 * pontas.
 *
 * O destaque ciano é uma CÓPIA do grupo pintada no estado ativo, recortada com
 * `clip-path` até a opção marcada: texto e fundo trocam juntos porque são um
 * elemento só sendo revelado. O recorte anda em 220 ms quando a troca vem do
 * ponteiro; vinda do teclado ela é instantânea — ação de teclado não anima.
 */
export function Seletor<T extends string | number | boolean>({
  rotulo,
  'aria-labelledby': rotuladoPor,
  'aria-describedby': descritoPor,
  opcoes,
  valor,
  onEscolher,
  desabilitado = false,
  compacto = false,
  cheio = false,
  className,
  id,
}: SeletorProps<T>): ReactElement {
  const raizRef = useRef<HTMLDivElement | null>(null)
  const copiaRef = useRef<HTMLDivElement | null>(null)
  const botoesRef = useRef<(HTMLButtonElement | null)[]>([])
  const medidoRef = useRef(false)
  const peloTecladoRef = useRef(false)

  const indiceAtivo = opcoes.findIndex((o) => o.valor === valor)
  const desabilitados = opcoes.map((o) => desabilitado || o.desabilitada === true)
  const naTabulacao =
    indiceAtivo >= 0 && !desabilitados[indiceAtivo] ? indiceAtivo : primeiroHabilitado(desabilitados)

  // Rótulos entram na dependência: mudar o texto muda a largura da opção.
  const assinatura = opcoes.map((o) => o.rotulo).join('\u0000')

  const medirRef = useRef<(animar: boolean) => void>(() => {})

  useLayoutEffect(() => {
    medirRef.current = (animar: boolean): void => {
      const raiz = raizRef.current
      const copia = copiaRef.current
      if (raiz === null || copia === null) return
      const alvo = indiceAtivo >= 0 ? botoesRef.current[indiceAtivo] : null
      if (alvo == null) {
        copia.removeAttribute('data-medido')
        medidoRef.current = false
        return
      }
      // Atributo e recorte no MESMO quadro: a transição usa o estilo de
      // depois da troca, então presença ou ausência de `data-animar` decide.
      if (animar) copia.setAttribute('data-animar', '')
      else copia.removeAttribute('data-animar')
      const raio = Number.parseFloat(getComputedStyle(alvo).borderTopLeftRadius) || 0
      copia.style.clipPath = recorteDoSeletor(
        raiz.clientWidth,
        raiz.clientHeight,
        { esquerda: alvo.offsetLeft, topo: alvo.offsetTop, largura: alvo.offsetWidth, altura: alvo.offsetHeight },
        raio,
      )
      copia.setAttribute('data-medido', '')
      medidoRef.current = true
    }
    // A primeira medida e a que vem do teclado são instantâneas.
    medirRef.current(medidoRef.current && !peloTecladoRef.current)
  }, [indiceAtivo, assinatura, compacto, cheio])

  // Fonte que termina de carregar ou contêiner que muda de largura: remede sem
  // animar, senão o destaque "escorrega" sozinho. Só quando o tamanho MUDA — o
  // observador dispara uma vez ao começar a observar, e aquele disparo apagaria
  // a transição da troca que acabou de ser medida.
  useEffect(() => {
    const raiz = raizRef.current
    if (raiz === null) return
    let anterior: { largura: number; altura: number } | null = null
    const observador = new ResizeObserver(([entrada]) => {
      if (entrada === undefined) return
      const { width: largura, height: altura } = entrada.contentRect
      if (anterior !== null && (anterior.largura !== largura || anterior.altura !== altura)) {
        medirRef.current(false)
      }
      anterior = { largura, altura }
    })
    observador.observe(raiz)
    return () => observador.disconnect()
  }, [])

  function escolher(indice: number): void {
    const opcao = opcoes[indice]
    if (opcao === undefined || desabilitados[indice]) return
    if (opcao.valor !== valor) onEscolher(opcao.valor)
  }

  function aoClicar(indice: number, evento: MouseEvent<HTMLButtonElement>): void {
    // `detail === 0`: clique sintetizado por Enter/Espaço, não pelo ponteiro.
    peloTecladoRef.current = evento.detail === 0
    escolher(indice)
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>): void {
    const focado = botoesRef.current.findIndex((b) => b === document.activeElement)
    const atual = focado >= 0 ? focado : naTabulacao
    let destino: number
    switch (evento.key) {
      case 'ArrowRight':
      case 'ArrowDown':
        destino = proximoHabilitado(atual, 1, desabilitados)
        break
      case 'ArrowLeft':
      case 'ArrowUp':
        destino = proximoHabilitado(atual, -1, desabilitados)
        break
      case 'Home':
        destino = primeiroHabilitado(desabilitados)
        break
      case 'End':
        destino = ultimoHabilitado(desabilitados)
        break
      default:
        return
    }
    evento.preventDefault()
    if (destino < 0) return
    peloTecladoRef.current = true
    botoesRef.current[destino]?.focus()
    escolher(destino)
  }

  return (
    <div
      ref={raizRef}
      id={id}
      role="radiogroup"
      aria-label={rotuladoPor === undefined ? rotulo : undefined}
      aria-labelledby={rotuladoPor}
      aria-describedby={descritoPor}
      aria-disabled={desabilitado || undefined}
      onKeyDown={aoTeclar}
      className={clsx(
        'mod-seletor',
        compacto && 'mod-seletor--compacto',
        cheio && 'mod-seletor--cheio',
        className,
      )}
    >
      {opcoes.map((opcao, i) => (
        <button
          key={String(opcao.valor)}
          ref={(no) => {
            botoesRef.current[i] = no
          }}
          type="button"
          role="radio"
          aria-checked={i === indiceAtivo}
          tabIndex={i === naTabulacao ? 0 : -1}
          disabled={desabilitados[i]}
          title={opcao.dica}
          onClick={(evento) => aoClicar(i, evento)}
          className="mod-seletor__opcao"
        >
          <ConteudoDaOpcao opcao={opcao} leitor />
        </button>
      ))}
      <div ref={copiaRef} className="mod-seletor__ativo" aria-hidden="true">
        {opcoes.map((opcao) => (
          <span key={String(opcao.valor)} className="mod-seletor__opcao">
            <ConteudoDaOpcao opcao={opcao} leitor={false} />
          </span>
        ))}
      </div>
    </div>
  )
}

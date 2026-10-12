import { clsx } from 'clsx'
import { useEffect, useId, useState } from 'react'
import type { KeyboardEvent, ReactElement } from 'react'
import { fetchCardPage } from '../../net/api'
import { ordenarPorNome } from './retratos'

/** Espera depois da última tecla antes de perguntar ao servidor. */
const ESPERA_MS = 250
/** Uma tela de resultados; quem quer outra arte refina o nome. */
const POR_PAGINA = 30

/** Ponto de partida antes de digitar: cartas de arte marcante, uma por cor. */
const SUGESTOES = ['Serra Angel', 'Shivan Dragon', 'Llanowar Elves', 'Counterspell', 'Dark Ritual', 'Goblin Guide']

export interface ArteDeCarta {
  url: string
  nome: string
}

type Resultado =
  | { estado: 'ocioso' }
  | { estado: 'buscando'; termo: string; anteriores: ArteDeCarta[] }
  | { estado: 'pronto'; termo: string; itens: ArteDeCarta[]; total: number }
  | { estado: 'erro'; termo: string }

export interface BuscaDeArteProps {
  /** URL da arte escolhida agora, para marcar na grade. */
  escolhida: string | null
  onEscolher: (arte: ArteDeCarta) => void
}

/**
 * Busca no catálogo inteiro (`GET /api/cards`) e mostra o `art_crop` de cada
 * carta — só a arte, sem moldura, que é o que serve de retrato. Carta curada
 * em Lua não tem arte no Scryfall e fica fora da grade.
 */
export function BuscaDeArte({ escolhida, onEscolher }: BuscaDeArteProps): ReactElement {
  const campoId = useId()
  const situacaoId = useId()
  const [texto, setTexto] = useState('')
  const [termo, setTermo] = useState('')
  const [tentativa, setTentativa] = useState(0)
  const [resultado, setResultado] = useState<Resultado>({ estado: 'ocioso' })

  useEffect(() => {
    const timer = window.setTimeout(() => setTermo(texto.trim()), ESPERA_MS)
    return () => window.clearTimeout(timer)
  }, [texto])

  useEffect(() => {
    if (termo.length === 0) {
      setResultado({ estado: 'ocioso' })
      return
    }
    const controle = new AbortController()
    // Os resultados velhos ficam na tela, esmaecidos, enquanto os novos não
    // chegam: a grade não pisca a cada tecla.
    setResultado((r) => ({
      estado: 'buscando',
      termo,
      anteriores: r.estado === 'pronto' ? r.itens : r.estado === 'buscando' ? r.anteriores : [],
    }))
    fetchCardPage({ text: termo, limit: POR_PAGINA, offset: 0 }, controle.signal)
      .then((pagina) => {
        const itens: ArteDeCarta[] = []
        const vistos = new Set<string>()
        for (const carta of pagina.items) {
          if (carta.imageArtCrop === null || vistos.has(carta.imageArtCrop)) continue
          vistos.add(carta.imageArtCrop)
          itens.push({ url: carta.imageArtCrop, nome: carta.name })
        }
        setResultado({ estado: 'pronto', termo, itens: ordenarPorNome(itens, termo), total: pagina.total })
      })
      .catch(() => {
        if (!controle.signal.aborted) setResultado({ estado: 'erro', termo })
      })
    return () => controle.abort()
  }, [termo, tentativa])

  function aoTeclar(evento: KeyboardEvent<HTMLInputElement>): void {
    // Enter escolhe a primeira arte da lista: digitar o nome inteiro e
    // confirmar é o caminho mais curto de quem já sabe o que quer.
    if (evento.key !== 'Enter') return
    evento.preventDefault()
    if (resultado.estado === 'pronto' && resultado.itens.length > 0) onEscolher(resultado.itens[0])
  }

  const itens =
    resultado.estado === 'pronto' ? resultado.itens : resultado.estado === 'buscando' ? resultado.anteriores : []

  return (
    <div className="buscaArte">
      <label htmlFor={campoId} className="buscaArte__rotulo">
        Nome da carta
      </label>
      <input
        id={campoId}
        type="search"
        className="mod-campo buscaArte__campo"
        placeholder="ex.: Shivan Dragon"
        autoComplete="off"
        spellCheck={false}
        value={texto}
        aria-describedby={situacaoId}
        onChange={(e) => setTexto(e.currentTarget.value)}
        onKeyDown={aoTeclar}
      />

      <p id={situacaoId} className="buscaArte__situacao" aria-live="polite">
        {situacao(resultado)}
      </p>

      {resultado.estado === 'ocioso' ? (
        <div className="buscaArte__sugestoes">
          {SUGESTOES.map((nome) => (
            <button
              key={nome}
              type="button"
              className="mod-pilula mod-pressionavel buscaArte__sugestao"
              onClick={() => setTexto(nome)}
            >
              {nome}
            </button>
          ))}
        </div>
      ) : null}

      {resultado.estado === 'erro' ? (
        <button type="button" className="mod-botao mod-botao--secundario mod-botao--compacto" onClick={() => setTentativa((n) => n + 1)}>
          Tentar de novo
        </button>
      ) : null}

      {itens.length > 0 ? (
        <ul className={clsx('buscaArte__grade', resultado.estado === 'buscando' && 'buscaArte__grade--velha')}>
          {itens.map((arte) => (
            <li key={arte.url}>
              <button
                type="button"
                className="buscaArte__item"
                aria-pressed={arte.url === escolhida}
                title={arte.nome}
                onClick={() => onEscolher(arte)}
              >
                <img className="buscaArte__img" src={arte.url} alt="" loading="lazy" decoding="async" draggable={false} />
                <span className="buscaArte__nome">{arte.nome}</span>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}

function situacao(r: Resultado): string {
  switch (r.estado) {
    case 'ocioso':
      return 'Digite o nome de uma carta, ou comece por uma destas:'
    case 'buscando':
      return 'Buscando…'
    case 'erro':
      return 'Não deu para buscar no catálogo. O servidor do jogo está no ar?'
    case 'pronto':
      if (r.itens.length === 0) return `Nenhuma carta com arte para “${r.termo}”. Tente parte do nome, em inglês.`
      return r.total > r.itens.length
        ? `${r.itens.length} de ${r.total.toLocaleString('pt-BR')} cartas — refine o nome para ver outras. Enter escolhe a primeira.`
        : `${r.itens.length} ${r.itens.length === 1 ? 'carta' : 'cartas'}. Enter escolhe a primeira.`
  }
}

import { clsx } from 'clsx'
import { useEffect, useState } from 'react'
import type { KeyboardEvent as ReactKeyboardEvent, ReactElement } from 'react'
import { Pilula, PontosDeMana, estiloCascata } from '../../design/moderno'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
import type { Baralho, CartaCatalogo } from './deckModel'
import { baralhoVazio, identidadeDoBaralho, tamanhoDoDeck } from './deckModel'
import { apagarBaralho, listarBaralhos } from './deckStorage'

export interface BaralhosSalvosProps {
  /** Para marcar qual está aberto — abrir o mesmo de novo perderia edições. */
  idAtual: string
  onAbrir: (baralho: Baralho) => void
  onFechar: () => void
}

/**
 * Formato do baralho novo criado a partir do tile "+". `EditorScreen` guarda o
 * próprio padrão (`modern`) para o botão dele; aqui não há acesso a esse
 * estado, e um baralho recém-criado troca de formato no próprio editor em um
 * clique — não vale duplicar prop só para isso.
 */
const FORMATO_DO_BARALHO_NOVO = 'modern'

/** Pontos por raridade — maior pontua mais alto. Fora da lista (bônus, etc.) fica com o peso de comum. */
const PESO_RARIDADE: Record<string, number> = { mythic: 4, rare: 3, uncommon: 2, common: 1 }

function pesoDaRaridade(raridade: string): number {
  return PESO_RARIDADE[raridade.toLowerCase()] ?? 1
}

/**
 * A carta que representa o baralho na grade.
 *
 * Comandante primeiro, sempre — é a carta que define o baralho em Commander e
 * é a única zona onde só existe UMA carta possível, então não há heurística a
 * escolher. Sem comandante, a carta de maior raridade é o desempate mais
 * estável: "primeira carta da lista" muda toda vez que a lista é reordenada, e
 * maior custo de mana às vezes elege um terreno caro em vez da bomba do deck.
 * Empate de raridade cai para maior custo de mana, e por fim para o nome —
 * determinístico do início ao fim.
 */
function cartaDeCapa(baralho: Baralho): CartaCatalogo | null {
  if (baralho.comandante !== null) return baralho.comandante.carta

  let melhor: CartaCatalogo | null = null
  for (const entrada of baralho.principal) {
    const carta = entrada.carta
    if (melhor === null) {
      melhor = carta
      continue
    }
    const diferenca = pesoDaRaridade(carta.rarity) - pesoDaRaridade(melhor.rarity)
    if (diferenca > 0) melhor = carta
    else if (diferenca === 0 && carta.manaValue > melhor.manaValue) melhor = carta
    else if (
      diferenca === 0 &&
      carta.manaValue === melhor.manaValue &&
      carta.nome.localeCompare(melhor.nome, 'en') < 0
    ) {
      melhor = carta
    }
  }
  return melhor
}

/** Arte recortada é o certo para um tile — a carta inteira sobra moldura à toa. */
function arteDeCapa(baralho: Baralho): string | null {
  const carta = cartaDeCapa(baralho)
  return carta?.imageArtCrop ?? carta?.imageNormal ?? null
}

/**
 * Os baralhos guardados neste navegador, em grade — a mesma ideia da tela
 * "My Decks" do Arena: arte do baralho em cima, nome na faixa embaixo, pontos
 * de cor. Um tile de "+" cria um baralho novo sem sair da grade.
 *
 * Apagar pede confirmação no próprio botão (dois cliques), como `VoltarAoMenu`
 * faz para sair da partida: um diálogo de confirmação por tile seria mais
 * interrupção do que proteção, e um clique só apagaria trabalho de horas.
 */
export function BaralhosSalvos({ idAtual, onAbrir, onFechar }: BaralhosSalvosProps): ReactElement {
  const [baralhos, setBaralhos] = useState<readonly Baralho[]>(() => listarBaralhos())
  const [armado, setArmado] = useState<string | null>(null)

  useEffect(() => {
    function aoTeclar(evento: KeyboardEvent): void {
      if (evento.key !== 'Escape') return
      evento.preventDefault()
      evento.stopPropagation()
      if (armado !== null) {
        setArmado(null)
        return
      }
      onFechar()
    }
    window.addEventListener('keydown', aoTeclar, true)
    return () => window.removeEventListener('keydown', aoTeclar, true)
  }, [onFechar, armado])

  function apagar(id: string): void {
    if (armado !== id) {
      setArmado(id)
      return
    }
    apagarBaralho(id)
    setArmado(null)
    setBaralhos(listarBaralhos())
  }

  function criarENavegar(): void {
    onAbrir(baralhoVazio(FORMATO_DO_BARALHO_NOVO))
    onFechar()
  }

  function aoTeclarNoTile(evento: ReactKeyboardEvent<HTMLDivElement>, baralho: Baralho): void {
    if (evento.key !== 'Enter' && evento.key !== ' ') return
    evento.preventDefault()
    onAbrir(baralho)
  }

  return (
    <ModalVidro rotulo="Meus baralhos" largura="larga">
      <CabecalhoDoModal
        titulo={
          <div className="editor-modal__titulos">
            <h2 className="editor-modal__titulo">Meus baralhos</h2>
            <p className="editor-modal__apoio">
              {baralhos.length === 0
                ? 'Nenhum baralho salvo ainda. Comece por um novo baralho abaixo.'
                : `${baralhos.length} salvo(s) neste navegador`}
            </p>
          </div>
        }
        onFechar={onFechar}
      />

      <div className="editor-modal__rolagem">
        {/* A cascata mora numa casca por tile: o `fill-mode` da entrada
            seguraria `transform: none` e mataria o `scale(0.97)` da pressão
            se os dois estivessem no mesmo elemento. */}
        <div className="editor-grade-baralhos">
          <div className="mod-entrada" style={estiloCascata(0)}>
            <div
              role="button"
              tabIndex={0}
              onClick={criarENavegar}
              onKeyDown={(evento) => {
                if (evento.key !== 'Enter' && evento.key !== ' ') return
                evento.preventDefault()
                criarENavegar()
              }}
              className="editor-baralho editor-baralho--novo mod-pressionavel"
              aria-label="Criar baralho novo"
            >
              <span className="editor-baralho__sinal" aria-hidden="true">
                <svg viewBox="0 0 20 20" focusable="false">
                  <path
                    d="M10 4v12M4 10h12"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.6"
                    strokeLinecap="round"
                  />
                </svg>
              </span>
              <span className="editor-baralho__novo-rotulo">Baralho novo</span>
            </div>
          </div>

          {baralhos.map((baralho, i) => {
            const arte = arteDeCapa(baralho)
            const identidade = identidadeDoBaralho(baralho)
            const aberto = baralho.id === idAtual
            const armadoAqui = armado === baralho.id
            const rotulo =
              `Abrir baralho ${baralho.nome}, ${baralho.formato}, ${tamanhoDoDeck(baralho)} cartas` +
              (aberto ? ', já aberto' : '')

            return (
              <div key={baralho.id} className="mod-entrada" style={estiloCascata(i + 1)}>
                <div
                  role="button"
                  tabIndex={0}
                  onClick={() => onAbrir(baralho)}
                  onKeyDown={(evento) => aoTeclarNoTile(evento, baralho)}
                  className={clsx(
                    'mod-vidro mod-vidro--item mod-vidro--interativo editor-baralho',
                    aberto && 'mod-vidro--realce',
                  )}
                  aria-label={rotulo}
                >
                  <div
                    className="editor-baralho__arte"
                    style={arte !== null ? { backgroundImage: `url(${arte})` } : undefined}
                  >
                    {arte === null ? (
                      <span className="editor-baralho__inicial" aria-hidden="true">
                        {baralho.nome.slice(0, 1).toUpperCase()}
                      </span>
                    ) : null}
                    {aberto ? (
                      <Pilula tom="ciano" className="editor-baralho__selo">
                        aberto
                      </Pilula>
                    ) : null}
                  </div>

                  <div className="editor-baralho__faixa">
                    <div className="min-w-0">
                      <p className="editor-baralho__nome">{baralho.nome}</p>
                      <p className="editor-baralho__meta">
                        {baralho.formato} · {tamanhoDoDeck(baralho)} cartas
                      </p>
                    </div>
                    <PontosDeMana cores={identidade} tamanho={9} className="editor-baralho__cores" />
                  </div>

                  <button
                    type="button"
                    onClick={(evento) => {
                      evento.stopPropagation()
                      apagar(baralho.id)
                    }}
                    onBlur={() => setArmado(null)}
                    aria-label={
                      armadoAqui ? `Confirmar exclusão de ${baralho.nome}` : `Apagar ${baralho.nome}`
                    }
                    data-armado={armadoAqui ? '' : undefined}
                    className="editor-baralho__apagar mod-pressionavel"
                  >
                    {armadoAqui ? 'Confirmar' : 'Apagar'}
                  </button>
                </div>
              </div>
            )
          })}
        </div>
      </div>
    </ModalVidro>
  )
}

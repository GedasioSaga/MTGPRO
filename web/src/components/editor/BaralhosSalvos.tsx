import { useEffect, useState } from 'react'
import type { KeyboardEvent as ReactKeyboardEvent, ReactElement } from 'react'
import { COLOR_CHIPS } from '../hud/CardBrowser'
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
 * "My Decks" do Arena: arte do baralho em cima, nome na faixa embaixo, pips de
 * cor. Um tile de "+" cria um baralho novo sem sair da grade.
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
    <div className="editor-sobreposicao" role="dialog" aria-modal="true" aria-label="Meus baralhos">
      <div className="editor-painel editor-painel-baralhos">
        <header className="flex items-center gap-3 border-b border-edge-hair px-5 py-3">
          <h2 className="caps text-[13px] tracking-wide-caps text-ink-strong">Meus baralhos</h2>
          <button
            type="button"
            onClick={onFechar}
            className="metal-plate caps ml-auto cursor-pointer rounded-md px-4 py-2 text-[11px] text-ink hover:brightness-125"
          >
            Fechar
          </button>
        </header>

        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          {baralhos.length === 0 ? (
            <p className="mb-3 text-[12.5px] text-ink-muted">
              Nenhum baralho salvo ainda. Comece por um novo baralho abaixo.
            </p>
          ) : null}

          <div className="editor-grade-baralhos">
            <div
              role="button"
              tabIndex={0}
              onClick={criarENavegar}
              onKeyDown={(evento) => {
                if (evento.key !== 'Enter' && evento.key !== ' ') return
                evento.preventDefault()
                criarENavegar()
              }}
              className="editor-baralho-tile editor-baralho-tile-novo"
              aria-label="Criar baralho novo"
            >
              <span className="editor-baralho-tile-novo-sinal" aria-hidden="true">
                +
              </span>
              <span className="editor-baralho-tile-novo-rotulo">Baralho novo</span>
            </div>

            {baralhos.map((baralho) => {
              const arte = arteDeCapa(baralho)
              const identidade = identidadeDoBaralho(baralho)
              const aberto = baralho.id === idAtual
              const rotulo =
                `Abrir baralho ${baralho.nome}, ${baralho.formato}, ${tamanhoDoDeck(baralho)} cartas` +
                (aberto ? ', já aberto' : '')

              return (
                <div
                  key={baralho.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => onAbrir(baralho)}
                  onKeyDown={(evento) => aoTeclarNoTile(evento, baralho)}
                  className="editor-baralho-tile"
                  aria-label={rotulo}
                >
                  <div
                    className="editor-baralho-tile-arte"
                    style={arte !== null ? { backgroundImage: `url(${arte})` } : undefined}
                  >
                    {arte === null ? (
                      <span className="editor-baralho-tile-sem-arte" aria-hidden="true">
                        {baralho.nome.slice(0, 1).toUpperCase()}
                      </span>
                    ) : null}
                    {aberto ? <span className="editor-baralho-tile-selo">aberto</span> : null}
                  </div>

                  <div className="editor-baralho-tile-faixa">
                    <div className="min-w-0">
                      <p className="editor-baralho-tile-nome">{baralho.nome}</p>
                      <p className="editor-baralho-tile-meta">
                        {baralho.formato} · {tamanhoDoDeck(baralho)} cartas
                      </p>
                    </div>

                    <div className="editor-baralho-tile-pips" aria-hidden="true">
                      {identidade.length === 0
                        ? null
                        : identidade.map((letra) => {
                            const chip = COLOR_CHIPS.find((c) => c.letter === letra)
                            return (
                              <span
                                key={letra}
                                className="editor-baralho-tile-pip"
                                style={{ background: chip?.ink ?? '#888' }}
                              />
                            )
                          })}
                    </div>
                  </div>

                  <button
                    type="button"
                    onClick={(evento) => {
                      evento.stopPropagation()
                      apagar(baralho.id)
                    }}
                    onBlur={() => setArmado(null)}
                    aria-label={
                      armado === baralho.id
                        ? `Confirmar exclusão de ${baralho.nome}`
                        : `Apagar ${baralho.nome}`
                    }
                    className="editor-baralho-tile-apagar"
                  >
                    {armado === baralho.id ? 'Confirmar' : 'Apagar'}
                  </button>
                </div>
              )
            })}
          </div>
        </div>
      </div>
    </div>
  )
}

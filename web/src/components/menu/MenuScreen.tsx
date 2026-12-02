import { clsx } from 'clsx'
import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { Brasas, FundoAurora, estiloCascata, useMovimentoReduzido } from '../../design/moderno'
import { AvisoDeAtualizacao, BotaoProcurarAtualizacao } from './AvisoDeAtualizacao'
import { MenuNav } from './MenuNav'
import { useAtualizacao } from './useAtualizacao'
import { MenuStatus } from './MenuStatus'
import { VitrineDeCartas } from './VitrineDeCartas'
import type { MenuId } from './menuItems'
import './menu.css'

/**
 * A tela de entrada do MTGPRO, no redesign moderno.
 *
 * Fundo vivo procedural (aurora + brasas da base, nunca imagem esticada), a
 * marca e o menu à esquerda, a vitrine de cartas reais à direita e o rodapé
 * com os números que o motor responde.
 *
 * Entrada: uma cascata só, em ordem de leitura — sobrelinha, marca,
 * subtítulo, os cinco itens 50 ms entre si, a legenda da vitrine e o rodapé —
 * enquanto o leque abre com mola. Nada espera por ela: o clique funciona desde
 * o primeiro quadro.
 *
 * Ignição (`igniting`): a mesa já está montando por baixo e o `App` desmonta
 * o menu em 700 ms. O menu se RESOLVE na escolha — os outros quatro saem pela
 * esquerda, o escolhido acende em ciano, a vitrine recua — e a tela inteira se
 * dissolve sobre a mesa antes do corte. Com movimento reduzido sobra um fade
 * de 120 ms.
 */

/** Teto de espera pela fonte. Jost vem com `display=swap`: sem este portão o
 *  título trocaria de fonte no meio do fade, e a 76 px isso é visível. */
const FONT_GATE_MS = 400

/** Céu próprio do menu: outras telas usam outras sementes e não se repetem. */
const SEMENTE_BRASAS = 11

/** Ordem da cascata de entrada. */
const CASCATA_ITENS = 3
const CASCATA_LEGENDA = 8
const CASCATA_RODAPE = 9

export interface MenuScreenProps {
  /** Fase em que a mesa já monta por baixo e o menu se resolve na escolha. */
  igniting: boolean
  /** Item que reconquista o foco quando o menu volta de uma sala. */
  returnFocus: MenuId | null
  onChoose: (id: MenuId) => void
  onFarewell: () => void
}

export function MenuScreen({
  igniting,
  returnFocus,
  onChoose,
  onFarewell,
}: MenuScreenProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  // Sob movimento reduzido a entrada é marcada no MESMO quadro: a cascata vira
  // um fade curto e não há troca de fonte para esconder.
  const [entrou, setEntrou] = useState(reduzido)
  const [chosen, setChosen] = useState<MenuId | null>(null)
  // Só dentro do exe. A ignição do Duelo conta como partida: instalar agora
  // fecharia o app com a mesa montando.
  const atualizacao = useAtualizacao(igniting)

  useEffect(() => {
    if (entrou) return
    let live = true
    const ready = Promise.race([
      document.fonts.ready,
      new Promise((resolve) => window.setTimeout(resolve, FONT_GATE_MS)),
    ])
    void ready.then(() => {
      if (live) setEntrou(true)
    })
    return () => {
      live = false
    }
  }, [entrou])

  function choose(id: MenuId): void {
    setChosen(id)
    onChoose(id)
  }

  const entrada = entrou ? 'mod-entrada' : 'menu-espera'

  return (
    <div
      className="mod-tela menu-tela"
      data-entrou={entrou}
      data-igniting={igniting}
      data-reduzido={reduzido}
    >
      {/* O parallax continua ligado na ignição: desligar o devolve ao centro
          num salto, justo no beat que devia ser o mais limpo. */}
      <FundoAurora parallax />
      <Brasas semente={SEMENTE_BRASAS} />

      <div className="menu-palco">
        <div className="menu-coluna">
          <p className={clsx('mod-rotulo menu-sobrelinha', entrada)} style={estiloCascata(0)}>
            Magic: The Gathering
          </p>
          <h1 className={clsx('mod-marca menu-marca', entrada)} style={estiloCascata(1)}>
            MTGPRO
          </h1>
          <p className={clsx('menu-subtitulo', entrada)} style={estiloCascata(2)}>
            Simulador de duelos
          </p>

          <MenuNav
            chosen={chosen}
            returnFocus={returnFocus}
            onChoose={choose}
            onFarewell={onFarewell}
            entrou={entrou}
            cascata={CASCATA_ITENS}
          />
        </div>

        <VitrineDeCartas entrou={entrou} parado={igniting} cascata={CASCATA_LEGENDA} />
      </div>

      <AvisoDeAtualizacao atualizacao={atualizacao} />

      <footer className={clsx('menu-rodape', entrada)} style={estiloCascata(CASCATA_RODAPE)}>
        <span className="menu-rodape__dica">↑↓ navegar · Enter escolher</span>
        <MenuStatus />
        {atualizacao.disponivel ? (
          <span className="menu-rodape__marca menu-rodape__marca--atualizacao">
            <BotaoProcurarAtualizacao atualizacao={atualizacao} />
          </span>
        ) : (
          <span className="menu-rodape__marca">MTGPRO · motor Rust</span>
        )}
      </footer>
    </div>
  )
}

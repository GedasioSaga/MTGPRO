import { useEffect, useRef } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { Botao, PainelVidro, estiloCascata } from '../../design/moderno'
import { ManaSymbol } from '../card/ManaCost'
import type { ManaColor } from '../card/cardVisuals'

/**
 * O estado vazio.
 *
 * Não há fichas zeradas aqui de propósito: "0 partidas · 0% de aproveitamento"
 * parece dado e não é — é a ausência dele, desenhada como se fosse resultado. O
 * vazio honesto diz o que falta e o caminho exato para preencher.
 *
 * A roda das cinco cores é o único enfeite, e é do assunto: é o que a mesa vai
 * ter depois que a primeira partida terminar. Cada cor é o símbolo oficial de
 * mana (Mana font), como no resto do app.
 */

/** WUBRG, no sentido da roda de cores do Magic. */
const RODA: readonly ManaColor[] = ['W', 'U', 'B', 'R', 'G']

/** Em px; o mesmo de `.perfil-vazio__cor` em `profile.css`. */
const DIAMETRO_DO_SIMBOLO = 18

export interface PerfilVazioProps {
  /** O caminho para o menu, onde está o Duelo. */
  onVoltar: () => void
  /**
   * Recebe o foco na montagem. Só quando o vazio nasce de "Apagar histórico":
   * o botão que tinha o foco acabou de sumir, e foco no `body` é teclado
   * perdido. Na abertura da tela quem recebe o foco é a pílula "Menu".
   */
  focar?: boolean
}

export function PerfilVazio({ onVoltar, focar = false }: PerfilVazioProps): ReactElement {
  const tituloRef = useRef<HTMLHeadingElement | null>(null)

  useEffect(() => {
    if (focar) tituloRef.current?.focus()
  }, [focar])

  return (
    <PainelVidro
      elemento="section"
      className="perfil-vazio mod-entrada"
      style={estiloCascata(1)}
      aria-labelledby="perfil-vazio-titulo"
    >
      <span className="perfil-vazio__roda mod-entrada" style={estiloCascata(1)} aria-hidden="true">
        {RODA.map((cor, k) => (
          <span
            key={cor}
            className="perfil-vazio__cor"
            style={{ '--cor': `var(--mod-mana-${cor.toLowerCase()})`, '--k': String(k) } as CSSProperties}
          >
            <ManaSymbol token={{ kind: 'color', color: cor }} size={`${DIAMETRO_DO_SIMBOLO}px`} />
          </span>
        ))}
      </span>

      <h2
        id="perfil-vazio-titulo"
        ref={tituloRef}
        tabIndex={-1}
        className="perfil-vazio__titulo mod-titulo-secao mod-entrada"
        style={estiloCascata(2)}
      >
        Nenhuma partida ainda
      </h2>
      <p className="perfil-vazio__corpo mod-entrada" style={estiloCascata(3)}>
        O histórico é escrito quando um duelo chega ao fim. Nada foi simulado até
        agora nesta máquina, então não há o que somar.
      </p>

      <ol className="perfil-vazio__caminho">
        <li className="mod-entrada" style={estiloCascata(4)}>
          <span className="perfil-vazio__passo">1</span>
          <span>
            Volte ao menu e escolha <strong>Duelo</strong>.
          </span>
        </li>
        <li className="mod-entrada" style={estiloCascata(5)}>
          <span className="perfil-vazio__passo">2</span>
          <span>Monte a mesa: formato, assentos, baralhos e a semente.</span>
        </li>
        <li className="mod-entrada" style={estiloCascata(6)}>
          <span className="perfil-vazio__passo">3</span>
          <span>Deixe a partida terminar — o registro entra aqui no fim dela.</span>
        </li>
      </ol>

      <Botao variante="primario" className="mod-entrada" style={estiloCascata(7)} onClick={onVoltar}>
        Voltar ao menu
      </Botao>

      <p className="perfil-vazio__nota mod-apoio mod-entrada" style={estiloCascata(8)}>
        Com o motor fora do ar a mesa cai no replay de demonstração, que são
        frames enlatados. Esse replay não entra no histórico: a semente dele não
        reproduz nada, e um registro que não se rejoga não é registro.
      </p>
    </PainelVidro>
  )
}

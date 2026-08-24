import type { ReactElement } from 'react'

/**
 * O estado vazio.
 *
 * Não há fichas zeradas aqui de propósito: "0 partidas · 0% de aproveitamento"
 * parece dado e não é — é a ausência dele, desenhada como se fosse resultado. O
 * vazio honesto diz o que falta e o caminho exato para preencher.
 */

export function PerfilVazio(): ReactElement {
  return (
    <div className="perfil-vazio">
      <h2 className="perfil-vazio__titulo">Nenhuma partida ainda</h2>
      <p className="perfil-vazio__corpo">
        O histórico é escrito quando um duelo chega ao fim. Nada foi simulado até
        agora nesta máquina, então não há o que somar.
      </p>

      <ol className="perfil-vazio__caminho">
        <li>
          <span className="perfil-vazio__passo">1</span>
          Volte ao menu e escolha <strong>Duelo</strong>.
        </li>
        <li>
          <span className="perfil-vazio__passo">2</span>
          Monte a mesa: formato, assentos, baralhos e a semente.
        </li>
        <li>
          <span className="perfil-vazio__passo">3</span>
          Deixe a partida terminar — o registro entra aqui no fim dela.
        </li>
      </ol>

      <p className="perfil-vazio__nota">
        Com o motor fora do ar a mesa cai no replay de demonstração, que são
        frames enlatados. Esse replay não entra no histórico: a semente dele não
        reproduz nada, e um registro que não se rejoga não é registro.
      </p>
    </div>
  )
}

/**
 * O dano de comandante que um jogador já recebeu (CR 903.10a: 21 do MESMO
 * comandante e ele perde), na faixa do assento: um selo por comandante que já
 * o acertou, "Glissa 12/21", com o dono no `title`. A partir de 15 o selo
 * acende em âmbar; em 21, vermelho — é o segundo relógio de vida da mesa de
 * Commander, e precisa ser lido de longe como a vida.
 *
 * Mora no canto do campo de batalha, por cima das cartas e sem capturar
 * clique: na mesa de 4 a 1280x720 a coluna do retrato tem ~70 px e não cabe
 * nem um número a mais. Sem dano nenhum, não desenha nada.
 *
 * Serve aos dois motores: o `PlayerView.commanderDamage` vem do Forge (ponte)
 * e do MTGPRO (`viewgen.rs`) no mesmo formato.
 */
import { clsx } from 'clsx'
import type { ReactElement } from 'react'
import type { DanoDeComandante as Dano } from '../types'
import { DANO_LETAL_DE_COMANDANTE, descricaoDoDano, nivelDoDano, nomeCurtoDoComandante } from './textoDoDanoDeComandante'
import './danoDeComandante.css'

export interface DanoDeComandanteProps {
  danos: readonly Dano[]
  /** Nome do assento pelo id, para dizer de quem é o comandante. */
  nomeDoAssento: (id: number) => string
  /** Campo espelhado (oponente, no alto da tela): o selo vai para o canto de baixo, perto do meio. */
  espelhado?: boolean
}

export function DanoDeComandante({ danos, nomeDoAssento, espelhado = false }: DanoDeComandanteProps): ReactElement | null {
  if (danos.length === 0) return null
  return (
    <ul className={clsx('danoCmd', espelhado && 'danoCmd--espelhado')} aria-label="Dano de comandante recebido">
      {danos.map((d) => {
        const descricao = descricaoDoDano(d.nome, d.dono === null ? null : nomeDoAssento(d.dono), d.dano)
        return (
          <li
            key={d.fonte}
            className={clsx('danoCmd__item', `danoCmd__item--${nivelDoDano(d.dano)}`)}
            title={descricao}
            aria-label={descricao}
          >
            <i className="ms ms-commander danoCmd__icone" aria-hidden="true" />
            <span className="danoCmd__nome">{nomeCurtoDoComandante(d.nome)}</span>
            <span className="danoCmd__valor">
              {d.dano}
              <span className="danoCmd__teto">/{DANO_LETAL_DE_COMANDANTE}</span>
            </span>
          </li>
        )
      })}
    </ul>
  )
}

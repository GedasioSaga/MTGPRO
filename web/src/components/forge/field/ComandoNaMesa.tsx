/**
 * A zona de comando à vista, no canto do campo de batalha: o comandante que
 * está lá (arte em miniatura + imposto, "Krenko +4") e os selos de estado que
 * o motor guarda ali como carta de efeito — Monarca, Iniciativa, masmorra,
 * Bênção da Cidade e emblemas (`zonaDeComando.ts`).
 *
 * Antes isso tudo era só um número na célula da coroa, e inflado pelos
 * efeitos: ninguém via quem era o Monarca depois de um Palace Jailer, e o
 * imposto só aparecia abrindo o comandante no zoom.
 *
 * Mora no mesmo canto do selo de dano de comandante (`DanoDeComandante.tsx`),
 * pelo mesmo motivo: na mesa de 4 a coluna do retrato tem ~70 px e não cabe
 * nada a mais. O comandante é botão — clicar abre a zona de comando, onde
 * está o "Conjurar"; passar o mouse abre o zoom da carta, como no campo.
 *
 * As maldições presas a este jogador (Curse of Opulence...) também moram
 * aqui: a carta fica no campo de quem lançou, e sem a pílula não se sabia
 * qual oponente estava amaldiçoado (`estadoNaMesa.ts`).
 *
 * Os marcadores do jogador além do veneno (energia, experiência, rad,
 * ingresso) também: antes só o veneno chegava à mesa (`infoDaCarta.ts`).
 */
import { clsx } from 'clsx'
import { useState } from 'react'
import type { PointerEvent, ReactElement } from 'react'
import type { CardView } from '../../../types/protocol'
import { CardDetail } from '../../card/CardDetail'
import { useCardArtUrl } from '../../card/artLookup'
import { descricaoDaMaldicao } from '../estadoNaMesa'
import type { NomesDaMesa } from '../estadoNaMesa'
import type { MarcadorDoJogador, SeloDeComando } from '../types'
import { descricaoDoSelo, rotuloDoSelo, textoDoImposto } from '../zonaDeComando'
import { nomeCurtoDoComandante } from './textoDoDanoDeComandante'
import './comandoNaMesa.css'

export interface ComandoNaMesaProps {
  comandantes: readonly CardView[]
  selos: readonly SeloDeComando[]
  /** Nome do jogador, para o `title` e o leitor de tela. */
  jogador: string
  /** Clicar no comandante abre a zona de comando. Sem isto a pílula é só leitura. */
  onAbrirComando?: () => void
  /** A zona de comando tem jogada agora (`zonasComAcao`): o comandante acende como jogável. */
  acesa?: boolean
  /** Campo espelhado (oponente, no alto da tela). */
  espelhado?: boolean
  /** Auras presas a este jogador (`Seat.maldicoes`). */
  maldicoes?: readonly CardView[]
  /** Nome de cada assento, para a dica dizer quem lançou a maldição. */
  nomeDoAssento?: NomesDaMesa
  /** Marcadores deste jogador, menos o veneno (`Seat.marcadores`). */
  marcadores?: readonly MarcadorDoJogador[]
}

export function ComandoNaMesa({
  comandantes,
  selos,
  jogador,
  onAbrirComando,
  acesa = false,
  espelhado = false,
  maldicoes = SEM_MALDICOES,
  nomeDoAssento,
  marcadores = SEM_MARCADORES,
}: ComandoNaMesaProps): ReactElement | null {
  if (comandantes.length === 0 && selos.length === 0 && maldicoes.length === 0 && marcadores.length === 0) return null
  return (
    <ul className={clsx('cmdMesa', espelhado && 'cmdMesa--espelhado')} aria-label={`Zona de comando de ${jogador}`}>
      {comandantes.map((c) => (
        <PilulaDoComandante key={c.id} carta={c} jogador={jogador} onAbrir={onAbrirComando} acesa={acesa} />
      ))}
      {selos.map((selo) => {
        const descricao = descricaoDoSelo(selo, jogador)
        return (
          <li
            key={chaveDoSelo(selo)}
            className={clsx('cmdMesa__item', 'cmdMesa__selo', `cmdMesa__selo--${selo.tipo}`)}
            title={descricao}
            aria-label={descricao}
          >
            <IconeDoSelo tipo={selo.tipo} />
            <span className="cmdMesa__nome">{rotuloDoSelo(selo)}</span>
          </li>
        )
      })}
      {maldicoes.map((m) => (
        <PilulaDaMaldicao key={m.id} carta={m} descricao={descricaoDaMaldicao(m, nomeDoAssento)} />
      ))}
      {marcadores.map((m) => {
        const descricao = `${jogador} tem ${m.valor} de ${m.rotulo.toLowerCase()}`
        return (
          <li
            key={m.chave}
            className={clsx('cmdMesa__item', 'cmdMesa__selo', 'cmdMesa__selo--marcador')}
            title={descricao}
            aria-label={descricao}
          >
            <span className="cmdMesa__nome">{m.rotulo}</span>
            <span className="cmdMesa__valor">{m.valor}</span>
          </li>
        )
      })}
    </ul>
  )
}

const SEM_MALDICOES: readonly CardView[] = []
const SEM_MARCADORES: readonly MarcadorDoJogador[] = []

/** Só leitura: a carta de verdade (alvo, habilidade) está no campo de quem lançou. */
function PilulaDaMaldicao({ carta, descricao }: { carta: CardView; descricao: string }): ReactElement {
  const [ancora, setAncora] = useState<DOMRect | null>(null)

  function abrirZoom(event: PointerEvent<HTMLLIElement>): void {
    if (event.pointerType === 'touch') return
    setAncora(event.currentTarget.getBoundingClientRect())
  }

  return (
    <li
      className={clsx('cmdMesa__item', 'cmdMesa__selo', 'cmdMesa__selo--maldicao', carta.phasedOut === true && 'cmdMesa__selo--emFase')}
      title={descricao}
      aria-label={descricao}
      onPointerEnter={abrirZoom}
      onPointerLeave={() => setAncora(null)}
    >
      <i className="ms ms-enchantment cmdMesa__icone" aria-hidden="true" />
      <span className="cmdMesa__nome">{carta.name ?? 'Maldição'}</span>
      {ancora !== null ? <CardDetail card={carta} anchor={ancora} /> : null}
    </li>
  )
}

/** Estável entre quadros: a quantidade de um emblema muda sem remontar a pílula. */
function chaveDoSelo(selo: SeloDeComando): string {
  if (selo.tipo === 'masmorra' || selo.tipo === 'emblema') return `${selo.tipo}:${selo.nome ?? ''}`
  return selo.tipo
}

function PilulaDoComandante({
  carta,
  jogador,
  onAbrir,
  acesa,
}: {
  carta: CardView
  jogador: string
  onAbrir?: () => void
  acesa: boolean
}): ReactElement {
  const arte = useCardArtUrl(carta)
  const [ancora, setAncora] = useState<DOMRect | null>(null)
  // Guarda QUAL url falhou, não um "falhou" solto: outra url (a busca por nome
  // que volta depois) ganha a chance dela sem precisar de efeito de reset.
  const [arteQueFalhou, setArteQueFalhou] = useState<string | null>(null)
  const imposto = textoDoImposto(carta.commanderTax)
  const nome = carta.name ?? 'Comandante'
  const descricao =
    `${nome}, comandante de ${jogador}, na zona de comando` +
    (imposto === null ? '' : `: custa ${imposto} de imposto`) +
    (acesa ? ' (tem jogada agora)' : '')

  function abrirZoom(event: PointerEvent<HTMLButtonElement>): void {
    // Toque não tem hover: o zoom ficaria preso aberto depois do toque.
    if (event.pointerType === 'touch') return
    setAncora(event.currentTarget.getBoundingClientRect())
  }

  return (
    <li className="cmdMesa__item cmdMesa__item--comandante">
      <button
        type="button"
        className={clsx('cmdMesa__comandante', acesa && 'cmdMesa__comandante--acesa')}
        onClick={onAbrir}
        disabled={onAbrir === undefined}
        aria-label={descricao}
        onPointerEnter={abrirZoom}
        onPointerLeave={() => setAncora(null)}
      >
        <span className="cmdMesa__arte" aria-hidden="true">
          <i className="ms ms-commander" />
          {arte !== null && arte !== arteQueFalhou ? (
            <img src={arte} alt="" decoding="async" onError={() => setArteQueFalhou(arte)} />
          ) : null}
        </span>
        <span className="cmdMesa__nome">{nomeCurtoDoComandante(carta.name)}</span>
        {imposto !== null ? <span className="cmdMesa__imposto">{imposto}</span> : null}
      </button>
      {ancora !== null ? <CardDetail card={carta} anchor={ancora} /> : null}
    </li>
  )
}

function IconeDoSelo({ tipo }: { tipo: SeloDeComando['tipo'] }): ReactElement {
  switch (tipo) {
    case 'masmorra':
      return <i className="ms ms-dungeon cmdMesa__icone" aria-hidden="true" />
    case 'emblema':
      // Emblema é o que sobra do planeswalker que o deu.
      return <i className="ms ms-planeswalker cmdMesa__icone" aria-hidden="true" />
    case 'monarca':
      return (
        <svg viewBox="0 0 24 24" fill="none" className="cmdMesa__icone" aria-hidden="true">
          <path
            d="M4.5 17.5 3 7.5l5 4.2L12 5l4 6.7 5-4.2-1.5 10Z"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinejoin="round"
          />
          <path d="M5 20.5h14" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
        </svg>
      )
    case 'iniciativa':
      return (
        <svg viewBox="0 0 24 24" fill="none" className="cmdMesa__icone" aria-hidden="true">
          <path d="M6 21V3.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
          <path d="M6 4.5h12l-3 4 3 4H6" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
        </svg>
      )
    case 'bencao':
      return (
        <svg viewBox="0 0 24 24" fill="none" className="cmdMesa__icone" aria-hidden="true">
          <path
            d="M12 3c.7 4.4 2.6 6.3 7 7-4.4.7-6.3 2.6-7 7-.7-4.4-2.6-6.3-7-7 4.4-.7 6.3-2.6 7-7Z"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinejoin="round"
          />
        </svg>
      )
  }
}

/**
 * Os três painéis de pergunta rica do motor do Forge (Fase 3 da ponte), que
 * o `PromptPanel` desenha no lugar da lista de opções:
 *
 *  - `PainelDeDivisao`: +/− por alvo e o total que fecha (Arc Lightning em
 *    dois alvos, marcadores divididos, mana em qualquer combinação);
 *  - `PainelDeOrdem`: arrastar e soltar, OU teclado (↑↓ movem o foco,
 *    Alt+↑↓ movem a carta) e botões ↑↓ e Topo/Fundo por carta;
 *  - `PainelDePagamento`: as fontes que ainda pagam (o clique na mesa
 *    também paga), a mana flutuando e a vida pelo phyrexiano.
 *
 * O estado mora no `PromptPanel` (o Enter e o botão grande confirmam com ele);
 * aqui só se desenha e se avisa o que mudou. As contas estão em
 * `perguntasRicas.ts`. Movimento: nenhum além do aperto dos botões — o painel
 * é usado com o teclado, e animação em ação de teclado só atrasa.
 */

import { useEffect, useRef, useState } from 'react'
import type { DragEvent, KeyboardEvent, ReactElement } from 'react'
import { clsx } from 'clsx'
import type { CardView, ChoiceOption, PedidoDeDivisao, PedidoDeOrdem } from '../../../types/protocol'
import { useCardArtUrl } from '../../card/artLookup'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import type { GrupoDeFontes, Ordem, PainelDePagamento as Pagamento, Posicao } from './perguntasRicas'
import { itemEm, motivoDaDivisao, restanteDaDivisao } from './perguntasRicas'
import './perguntasRicas.css'

/** A arte pequena da carta (ou a inicial, sem arte). */
function Miniatura({ card, rotulo }: { card: CardView | null; rotulo: string }): ReactElement {
  const url = useCardArtUrl({ artKey: card?.artKey ?? null, name: card?.name ?? null })
  return (
    <span className="perguntaRica__mini" aria-hidden="true">
      {url !== null ? (
        <img src={url} alt="" loading="lazy" decoding="async" draggable={false} />
      ) : (
        <span className="perguntaRica__inicial">{rotulo.replace(/^\{.\}\s*/, '').charAt(0)}</span>
      )}
    </span>
  )
}

// ---------------------------------------------------------------------------
// Dividir
// ---------------------------------------------------------------------------

export interface PainelDeDivisaoProps {
  pedido: PedidoDeDivisao
  quantias: readonly number[]
  /** A carta de um alvo, quando ela está na mesa (para a miniatura e o foco). */
  cartaDe: (id: number) => CardView | null
  onAjustar: (alvo: number, delta: number) => void
  onTudo: (alvo: number) => void
  onFocus: (card: CardView | null) => void
}

export function PainelDeDivisao({ pedido, quantias, cartaDe, onAjustar, onTudo, onFocus }: PainelDeDivisaoProps): ReactElement {
  const resta = restanteDaDivisao(pedido, quantias)
  const motivo = motivoDaDivisao(pedido, quantias)
  const estado = motivo === null ? 'fechou' : resta < 0 ? 'passou' : 'falta'

  function aoTeclar(evento: KeyboardEvent<HTMLLIElement>, alvo: number): void {
    // As setas de lado (e + / −) mexem na quantia do alvo com foco. Sem
    // modificador: Alt/Ctrl+seta é do navegador.
    if (evento.altKey || evento.ctrlKey || evento.metaKey) return
    const delta = evento.key === 'ArrowRight' || evento.key === '+' ? 1 : evento.key === 'ArrowLeft' || evento.key === '-' ? -1 : 0
    if (delta === 0) return
    evento.preventDefault()
    onAjustar(alvo, delta)
  }

  return (
    <div className="perguntaRica">
      <p className={clsx('perguntaRica__total', `perguntaRica__total--${estado}`)} role="status">
        {estado === 'fechou'
          ? `${pedido.total} de ${pedido.unit} distribuídos`
          : estado === 'passou'
            ? `Passou ${-resta} do total de ${pedido.total}`
            : `Falta distribuir ${resta} de ${pedido.total}`}
      </p>
      <ul className="perguntaRica__lista" aria-label={`Dividir ${pedido.total} de ${pedido.unit}`}>
        {pedido.targets.map((alvo, i) => {
          const q = quantias[i] ?? 0
          const id = alvo.objects[0]
          const carta = id === undefined ? null : cartaDe(id)
          const podeMenos = q > pedido.min
          const podeMais = q < alvo.max && resta > 0
          return (
            <li
              key={`${i}-${alvo.label}`}
              className="perguntaRica__linha"
              tabIndex={0}
              aria-label={`${alvo.label}: ${q}`}
              onKeyDown={(e) => aoTeclar(e, i)}
              onMouseEnter={() => onFocus(carta)}
            >
              {alvo.players.length > 0 ? (
                <span className="perguntaRica__mini perguntaRica__mini--jogador" aria-hidden="true">
                  {alvo.label.charAt(0)}
                </span>
              ) : (
                <Miniatura card={carta} rotulo={alvo.label} />
              )}
              <span className="perguntaRica__nome">
                <TextoComSimbolos texto={alvo.label} lembretes={false} />
              </span>
              <span className="perguntaRica__passo">
                <button
                  type="button"
                  className="perguntaRica__mini-btn"
                  aria-label={`Menos em ${alvo.label}`}
                  disabled={!podeMenos}
                  onClick={() => onAjustar(i, -1)}
                >
                  −
                </button>
                <span className="perguntaRica__qtd" aria-hidden="true">
                  {q}
                </span>
                <button
                  type="button"
                  className="perguntaRica__mini-btn"
                  aria-label={`Mais em ${alvo.label}`}
                  disabled={!podeMais}
                  onClick={() => onAjustar(i, 1)}
                  // Duplo clique: o que sobra vai todo para este alvo.
                  onDoubleClick={() => onTudo(i)}
                >
                  +
                </button>
              </span>
            </li>
          )
        })}
      </ul>
      <p className="perguntaRica__dica">
        {pedido.min > 0 ? `Cada alvo recebe pelo menos ${pedido.min}. ` : ''}
        ← → ajustam o alvo com foco · Enter confirma
      </p>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Reordenar
// ---------------------------------------------------------------------------

export interface PainelDeOrdemProps {
  pedido: PedidoDeOrdem
  ordem: Ordem
  onMover: (de: Posicao, delta: -1 | 1) => void
  onSoltar: (de: Posicao, para: Posicao) => void
  onTrocarGrupo: (de: Posicao) => void
  onFocus: (card: CardView | null) => void
}

export function PainelDeOrdem({ pedido, ordem, onMover, onSoltar, onTrocarGrupo, onFocus }: PainelDeOrdemProps): ReactElement {
  const temFundo = pedido.mode === 'topBottom'
  // Arrastando: de onde saiu e onde a linha-guia está (posição ANTES de tirar).
  const [arrasto, setArrasto] = useState<{ de: Posicao; guia: Posicao | null } | null>(null)
  // O item com foco de teclado; depois de mover, o foco segue a carta.
  const [focado, setFocado] = useState<number | null>(null)
  const linhas = useRef(new Map<number, HTMLLIElement>())

  useEffect(() => {
    if (focado === null) return
    const el = linhas.current.get(focado)
    if (el !== undefined && document.activeElement !== el && el.contains(document.activeElement) === false) el.focus()
  }, [ordem, focado])

  function mover(de: Posicao, delta: -1 | 1): void {
    const item = itemEm(ordem, de)
    if (item !== undefined) setFocado(item)
    onMover(de, delta)
  }

  function aoTeclar(evento: KeyboardEvent<HTMLLIElement>, de: Posicao): void {
    if (evento.key !== 'ArrowUp' && evento.key !== 'ArrowDown') return
    const delta: -1 | 1 = evento.key === 'ArrowUp' ? -1 : 1
    evento.preventDefault()
    if (evento.altKey) {
      mover(de, delta)
      return
    }
    // Sem Alt: só o foco anda, pela ordem da tela (topo e depois fundo).
    const todas = [...ordem.topo, ...ordem.fundo]
    const aqui = todas.indexOf(itemEm(ordem, de) ?? -1)
    const proximo = todas[aqui + delta]
    if (proximo !== undefined) linhas.current.get(proximo)?.focus()
  }

  /** A posição de inserção (antes de tirar) pela metade da linha em que o ponteiro está. */
  function guiaPelaLinha(evento: DragEvent<HTMLLIElement>, alvo: Posicao): Posicao {
    const r = evento.currentTarget.getBoundingClientRect()
    const depois = evento.clientY > r.top + r.height / 2
    return { grupo: alvo.grupo, pos: alvo.pos + (depois ? 1 : 0) }
  }

  function soltar(guia: Posicao): void {
    if (arrasto === null) return
    const { de } = arrasto
    // `guia` conta a linha que sai; `moverPara` quer a posição depois de tirar.
    const pos = de.grupo === guia.grupo && de.pos < guia.pos ? guia.pos - 1 : guia.pos
    const item = itemEm(ordem, de)
    if (item !== undefined) setFocado(item)
    onSoltar(de, { grupo: guia.grupo, pos })
    setArrasto(null)
  }

  function grupo(nome: 'topo' | 'fundo', itens: readonly number[]): ReactElement {
    const titulo = nome === 'topo' ? (pedido.topLabel ?? pedido.firstLabel) : (pedido.bottomLabel ?? 'Fundo')
    const guiaAqui = arrasto?.guia?.grupo === nome ? arrasto.guia.pos : null
    return (
      <section className="perguntaRica__grupo" aria-label={titulo}>
        {temFundo ? (
          <h3 className="perguntaRica__grupoTitulo">
            {titulo}
            <span className="perguntaRica__grupoConta">{itens.length}</span>
          </h3>
        ) : null}
        <ol
          className={clsx('perguntaRica__lista', itens.length === 0 && 'perguntaRica__lista--vazia')}
          onDragOver={(e) => {
            if (arrasto === null || itens.length > 0) return
            e.preventDefault()
            setArrasto({ ...arrasto, guia: { grupo: nome, pos: 0 } })
          }}
          onDrop={(e) => {
            if (itens.length > 0) return
            e.preventDefault()
            soltar({ grupo: nome, pos: 0 })
          }}
        >
          {itens.length === 0 ? (
            <li className="perguntaRica__vazio">
              {nome === 'fundo' ? `Arraste para cá, ou use “${pedido.bottomLabel ?? 'Fundo'}” na carta` : 'Nenhuma carta no topo'}
            </li>
          ) : null}
          {itens.map((item, pos) => {
            const de: Posicao = { grupo: nome, pos }
            const it = pedido.items[item]
            if (it === undefined) return null
            const numero = nome === 'topo' ? pos + 1 : null
            const primeiraNaTela = nome === 'topo' && pos === 0
            const ultimaNaTela = temFundo ? nome === 'fundo' && pos === itens.length - 1 : pos === itens.length - 1
            return (
              <li
                key={item}
                ref={(el) => {
                  if (el === null) linhas.current.delete(item)
                  else linhas.current.set(item, el)
                }}
                className={clsx(
                  'perguntaRica__linha perguntaRica__linha--arrastavel',
                  arrasto !== null && itemEm(ordem, arrasto.de) === item && 'perguntaRica__linha--arrastando',
                  guiaAqui === pos && 'perguntaRica__linha--guiaAntes',
                  guiaAqui === pos + 1 && pos === itens.length - 1 && 'perguntaRica__linha--guiaDepois',
                )}
                tabIndex={0}
                draggable
                aria-label={`${numero !== null ? `${numero}º: ` : ''}${it.label}`}
                onFocus={() => setFocado(item)}
                onKeyDown={(e) => aoTeclar(e, de)}
                onMouseEnter={() => onFocus(it.card)}
                onDragStart={(e) => {
                  e.dataTransfer.effectAllowed = 'move'
                  e.dataTransfer.setData('text/plain', String(item))
                  setArrasto({ de, guia: null })
                }}
                onDragOver={(e) => {
                  if (arrasto === null) return
                  e.preventDefault()
                  e.dataTransfer.dropEffect = 'move'
                  const guia = guiaPelaLinha(e, de)
                  if (arrasto.guia?.grupo !== guia.grupo || arrasto.guia.pos !== guia.pos) setArrasto({ ...arrasto, guia })
                }}
                onDrop={(e) => {
                  e.preventDefault()
                  soltar(guiaPelaLinha(e, de))
                }}
                onDragEnd={() => setArrasto(null)}
              >
                <span className="perguntaRica__alca" aria-hidden="true">
                  ⋮⋮
                </span>
                <span className="perguntaRica__posicao" aria-hidden="true">
                  {numero ?? '·'}
                </span>
                <Miniatura card={it.card} rotulo={it.label} />
                <span className="perguntaRica__nome" title={it.card?.oracleText ?? it.label}>
                  <TextoComSimbolos texto={it.label} lembretes={false} />
                </span>
                <span className="perguntaRica__passo">
                  <button
                    type="button"
                    className="perguntaRica__mini-btn"
                    aria-label={`Subir ${it.label}`}
                    disabled={primeiraNaTela}
                    onClick={() => mover(de, -1)}
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    className="perguntaRica__mini-btn"
                    aria-label={`Descer ${it.label}`}
                    disabled={ultimaNaTela}
                    onClick={() => mover(de, 1)}
                  >
                    ↓
                  </button>
                  {temFundo ? (
                    <button
                      type="button"
                      className="perguntaRica__grupo-btn"
                      aria-label={nome === 'topo' ? `Mandar ${it.label} para ${pedido.bottomLabel ?? 'o fundo'}` : `Voltar ${it.label} ao topo`}
                      onClick={() => {
                        setFocado(item)
                        onTrocarGrupo(de)
                      }}
                    >
                      {nome === 'topo' ? (pedido.bottomLabel === 'Cemitério' ? 'Cemit.' : 'Fundo') : 'Topo'}
                    </button>
                  ) : null}
                </span>
              </li>
            )
          })}
        </ol>
      </section>
    )
  }

  return (
    <div className="perguntaRica">
      {temFundo ? null : (
        <p className="perguntaRica__legenda">
          <span className="perguntaRica__seta" aria-hidden="true">
            ▲
          </span>
          1º = {pedido.firstLabel.toLowerCase()}
        </p>
      )}
      {grupo('topo', ordem.topo)}
      {temFundo ? grupo('fundo', ordem.fundo) : null}
      <p className="perguntaRica__dica">
        Arraste as cartas · ↑↓ andam · Alt+↑↓ movem a carta{temFundo ? ' · botão leva ao outro grupo' : ''} · Enter confirma
      </p>
      {temFundo && !pedido.bottomOrdered ? (
        <p className="perguntaRica__dica">A ordem em {pedido.bottomLabel?.toLowerCase() ?? 'baixo'} não importa.</p>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Pagar com o modo manual
// ---------------------------------------------------------------------------

export interface PainelDePagamentoProps {
  pagamento: Pagamento
  /** Número de atalho (1..9) de cada índice da lista, como o teclado do prompt usa. */
  atalhoDe: (index: number) => number | null
  onPagar: (option: ChoiceOption) => void
  cartaDe: (id: number) => CardView | null
  onFocus: (card: CardView | null) => void
}

export function PainelDePagamento({ pagamento, atalhoDe, onPagar, cartaDe, onFocus }: PainelDePagamentoProps): ReactElement {
  const linha = (o: ChoiceOption, rotulo: string, conta: number | null, carta: CardView | null): ReactElement => {
    const atalho = atalhoDe(o.index)
    return (
      <li key={o.index}>
        <button
          type="button"
          className="perguntaRica__fonte"
          onClick={() => onPagar(o)}
          onMouseEnter={() => onFocus(carta)}
        >
          <span className="forgePrompt__optionNum">{atalho ?? ''}</span>
          {carta !== null ? <Miniatura card={carta} rotulo={rotulo} /> : null}
          <span className="perguntaRica__nome">
            <TextoComSimbolos texto={rotulo} lembretes={false} />
          </span>
          {conta !== null && conta > 1 ? <span className="perguntaRica__conta">×{conta}</span> : null}
        </button>
      </li>
    )
  }
  const cartaDaFonte = (g: GrupoDeFontes): CardView | null => {
    const id = g.opcoes[0]?.objects[0]
    return id === undefined ? null : cartaDe(id)
  }
  return (
    <div className="perguntaRica">
      <p className="perguntaRica__total perguntaRica__total--falta">
        Falta pagar <TextoComSimbolos texto={pagamento.falta} lembretes={false} />
      </p>
      {pagamento.fontes.length + pagamento.pool.length > 0 || pagamento.vida !== null ? (
        <ul className="perguntaRica__lista" aria-label="Fontes de mana">
          {pagamento.fontes.map((g) => linha(g.opcoes[0], g.nome, g.opcoes.length, cartaDaFonte(g)))}
          {pagamento.pool.map((o) => linha(o, o.label, null, null))}
          {pagamento.vida !== null ? linha(pagamento.vida, pagamento.vida.label, null, null) : null}
        </ul>
      ) : (
        <p className="perguntaRica__dica">Nenhuma fonte desvirada paga o que falta.</p>
      )}
      <p className="perguntaRica__dica">
        Clique numa fonte (aqui ou na mesa) para pagar à mão; fonte de várias cores pergunta a cor. Enter paga no automático.
      </p>
    </div>
  )
}

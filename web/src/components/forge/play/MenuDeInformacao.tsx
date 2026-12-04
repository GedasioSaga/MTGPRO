/**
 * O menu do clique direito na carta: informação, não ação. Antes o botão
 * direito abria o menu do navegador (Voltar, Atualizar, Salvar como,
 * Imprimir), que não diz nada da carta (pedido de 04/12/2026).
 *
 * Quatro itens (`itensDoMenuDeInformacao.ts`): ver a carta grande, o texto de
 * regras com os símbolos, o que cada símbolo e palavra-chave quer dizer
 * (`card/glossarioDeSimbolos.ts`) e de quem é a carta. Escolher um item troca
 * o menu pelo painel daquele item, no mesmo lugar; "Voltar" devolve a lista.
 *
 * Mesma casca do menu de desempate (`MenuDeDesempate.tsx`): portal no `body`,
 * posição por `posicaoDoMenu`, setas entre os itens. Por cima também da
 * janela de zona (a carta do cemitério tem menu): por isso entra na pilha do
 * Esc como janela (`useEscDaMesa`), e um Esc fecha só o menu.
 */

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { KeyboardEvent as KeyboardEventReact, ReactElement, SyntheticEvent } from 'react'
import { createPortal } from 'react-dom'
import clsx from 'clsx'
import type { AssentoComNome } from '../../card/donoDaCarta'
import { TextoComSimbolos, TrechosComSimbolos } from '../../card/TextoComSimbolos'
import { ATRIBUTO_DA_JANELA, useEscDaMesa } from '../input/useEscDaMesa'
import { CardFace } from './CardFace'
import { deQuemE, itensDoMenuDeInformacao, simbolosEPalavras } from './itensDoMenuDeInformacao'
import type { SecaoDeInformacao } from './itensDoMenuDeInformacao'
import { fecharMenuDeInformacao, useMenuDeInformacao } from './menuDeInformacaoAberto'
import type { MenuDeInformacaoAberto } from './menuDeInformacaoAberto'
import { posicaoDoMenu } from './posicaoDoMenu'
import { vigiarSaidaDaAncora } from './vigiaDaAncora'
import './play.css'

/** Onde o menu do navegador continua: colar e corrigir ortografia moram nele. */
const SELETOR_CAMPO_DE_TEXTO = 'input, textarea, [contenteditable]:not([contenteditable="false"])'

function campoDeTexto(alvo: EventTarget | null): boolean {
  return alvo instanceof Element && alvo.closest(SELETOR_CAMPO_DE_TEXTO) !== null
}

export interface MenuDeInformacaoDaMesaProps {
  /** Os assentos da partida, para "De quem é" responder com os nomes da mesa. */
  assentos: readonly AssentoComNome[]
}

/**
 * Montado uma vez na mesa (`ForgeMatch`). Enquanto a mesa existe, o botão
 * direito nunca abre o menu do navegador, nem fora de carta: ali ele não tem
 * nada a oferecer, e "Voltar" tirava o jogador da partida.
 */
export function MenuDeInformacaoDaMesa({ assentos }: MenuDeInformacaoDaMesaProps): ReactElement | null {
  const aberto = useMenuDeInformacao((s) => s.aberto)

  useEffect(() => {
    function bloquear(event: MouseEvent): void {
      if (!campoDeTexto(event.target)) event.preventDefault()
    }
    window.addEventListener('contextmenu', bloquear)
    return () => {
      window.removeEventListener('contextmenu', bloquear)
      // O store vive fora do React: a próxima partida não pode nascer com o menu desta aberto.
      fecharMenuDeInformacao()
    }
  }, [])

  if (aberto === null) return null
  return <MenuDeInformacao key={aberto.vez} aberto={aberto} assentos={assentos} onFechar={fecharMenuDeInformacao} />
}

interface MenuDeInformacaoProps {
  aberto: MenuDeInformacaoAberto
  assentos: readonly AssentoComNome[]
  onFechar: () => void
}

const ROTULO_DA_SECAO: Readonly<Record<SecaoDeInformacao, string>> = {
  carta: 'Carta grande',
  regras: 'Regras da carta',
  simbolos: 'Símbolos e palavras-chave',
  dono: 'De quem é',
}

const SELETOR_ITEM_ATIVO = '[role="menuitem"]:not(:disabled)'

function MenuDeInformacao({ aberto, assentos, onFechar }: MenuDeInformacaoProps): ReactElement {
  const { carta, ancora, ponto } = aberto
  const raizRef = useRef<HTMLDivElement | null>(null)
  const [secao, setSecao] = useState<SecaoDeInformacao | null>(null)
  // A seção de onde o "Voltar" veio: o foco volta ao item dela, não ao primeiro.
  const voltouDe = useRef<SecaoDeInformacao | null>(null)
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null)
  const itens = useMemo(() => itensDoMenuDeInformacao(carta, assentos), [carta, assentos])
  const nome = carta.name ?? 'Carta oculta'

  // `secao` nas dependências: o painel tem outro tamanho que o menu, e a
  // conta de posição precisa do tamanho novo.
  useLayoutEffect(() => {
    function posicionar(): void {
      const raiz = raizRef.current
      // Carta fora da tela não tem onde medir; quem fecha o menu é a vigia abaixo.
      if (raiz === null || !ancora.isConnected) return
      const tamanho = { w: raiz.offsetWidth, h: raiz.offsetHeight }
      // Do mouse, o canto do menu no ponteiro, como todo menu de botão
      // direito; do teclado, colado na carta, como o de desempate.
      const caixa =
        ponto === null
          ? ancora.getBoundingClientRect()
          : { left: ponto.x, right: ponto.x + tamanho.w, top: ponto.y, bottom: ponto.y }
      const nova = posicaoDoMenu(caixa, tamanho, { w: window.innerWidth, h: window.innerHeight })
      setPos((velha) => (velha !== null && velha.left === nova.left && velha.top === nova.top ? velha : nova))
    }
    posicionar()
    window.addEventListener('resize', posicionar)
    // `true`: campo e mão rolam por dentro, e rolagem de elemento não sobe
    // até a janela sem a fase de captura.
    window.addEventListener('scroll', posicionar, true)
    return () => {
      window.removeEventListener('resize', posicionar)
      window.removeEventListener('scroll', posicionar, true)
    }
  }, [ancora, ponto, secao])

  // A carta saiu da mesa (morreu, voltou para a mão) com o menu aberto.
  useEffect(() => vigiarSaidaDaAncora(ancora, onFechar), [ancora, onFechar])

  // Foco só depois da primeira medida: antes dela o menu está
  // `visibility: hidden`, e `focus()` em elemento escondido não faz nada.
  const medido = pos !== null
  useEffect(() => {
    if (!medido) return
    const raiz = raizRef.current
    if (raiz === null) return
    if (secao !== null) {
      raiz.focus({ preventScroll: true })
      return
    }
    const deVolta = voltouDe.current === null ? null : raiz.querySelector<HTMLElement>(`[data-secao="${voltouDe.current}"]`)
    ;(deVolta ?? raiz.querySelector<HTMLElement>(SELETOR_ITEM_ATIVO))?.focus({ preventScroll: true })
  }, [medido, secao])

  // Clique fora fecha. Em captura: a mesa tem quem pare a propagação do
  // `pointerdown` (arrastar do dock), e o menu ficaria aberto por baixo disso.
  useEffect(() => {
    function aoApontar(event: PointerEvent): void {
      const alvo = event.target
      if (alvo instanceof Node && raizRef.current?.contains(alvo) === true) return
      onFechar()
    }
    window.addEventListener('pointerdown', aoApontar, true)
    return () => window.removeEventListener('pointerdown', aoApontar, true)
  }, [onFechar])

  // Fechado pelo teclado de dentro do menu: o foco volta à carta que o abriu,
  // e não ao fim do `body` (o menu é portal).
  const fecharPeloEsc = useCallback(() => {
    const voltar = raizRef.current?.contains(document.activeElement) === true
    onFechar()
    if (voltar) ancora.focus({ preventScroll: true })
  }, [ancora, onFechar])
  useEscDaMesa('janela', fecharPeloEsc)

  function voltarAoMenu(): void {
    voltouDe.current = secao
    setSecao(null)
  }

  /** ↑↓ andam entre os itens que se aplicam (dando a volta), Home/End vão às pontas. */
  function andarComSetas(event: KeyboardEventReact<HTMLDivElement>): void {
    const itensAtivos = [...(raizRef.current?.querySelectorAll<HTMLElement>(SELETOR_ITEM_ATIVO) ?? [])]
    if (itensAtivos.length === 0) return
    const achado = itensAtivos.findIndex((el) => el === document.activeElement)
    const aqui = achado >= 0 ? achado : event.key === 'ArrowUp' ? 0 : -1
    const proximo =
      event.key === 'ArrowDown'
        ? (aqui + 1) % itensAtivos.length
        : event.key === 'ArrowUp'
          ? (aqui - 1 + itensAtivos.length) % itensAtivos.length
          : event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? itensAtivos.length - 1
              : null
    if (proximo === null) return
    event.preventDefault()
    itensAtivos[proximo]?.focus({ preventScroll: true })
  }

  return createPortal(
    <div
      ref={raizRef}
      className={clsx('forgePlayPicker', 'forgeInfoCarta', secao !== null && 'forgeInfoCarta--painel')}
      role={secao === null ? 'menu' : 'dialog'}
      aria-label={secao === null ? `Informações de ${nome}` : `${ROTULO_DA_SECAO[secao]}: ${nome}`}
      tabIndex={-1}
      // Camada por cima da mesa: com o menu aberto, Esc e Enter são dele, não
      // do prompt (`panels/tecladoDoPrompt.ts`). E é nossa: entra na pilha do
      // Esc acima da janela de zona.
      data-camada-aberta=""
      {...{ [ATRIBUTO_DA_JANELA]: '' }}
      style={{ left: pos?.left ?? 0, top: pos?.top ?? 0, visibility: pos === null ? 'hidden' : undefined }}
      onKeyDown={secao === null ? andarComSetas : undefined}
    >
      <p className="forgePlayPicker__titulo" aria-hidden="true">
        {nome}
      </p>
      {secao === null ? (
        itens.map((item) => (
          <button
            key={item.secao}
            type="button"
            role="menuitem"
            className="forgePlayPicker__item"
            data-secao={item.secao}
            // Apagado no lugar de sempre, em vez de sumir: o jogador aprende
            // onde cada coisa mora mesmo na carta que não tem aquilo.
            disabled={!item.disponivel}
            onClick={() => setSecao(item.secao)}
          >
            <span className="forgePlayPicker__acao">{item.rotulo}</span>
            {item.detalhe !== null ? <span className="forgePlayPicker__detalhe">{item.detalhe}</span> : null}
          </button>
        ))
      ) : (
        <>
          <div className="forgeInfoCarta__topo">
            <button type="button" className="forgeInfoCarta__voltar" onClick={voltarAoMenu}>
              <span aria-hidden="true">‹</span> Voltar
            </button>
            <h3 className="forgeInfoCarta__secao">{ROTULO_DA_SECAO[secao]}</h3>
          </div>
          <div className="forgeInfoCarta__corpo">
            <ConteudoDaSecao secao={secao} aberto={aberto} assentos={assentos} />
          </div>
        </>
      )}
    </div>,
    document.body,
  )
}

/** A carta do zoom é a mesma `CardFace` da mesa: o botão direito nela não reabre o menu por cima dele mesmo. */
function conterMenu(event: SyntheticEvent): void {
  event.preventDefault()
  event.stopPropagation()
}

function ConteudoDaSecao({
  secao,
  aberto,
  assentos,
}: {
  secao: SecaoDeInformacao
  aberto: MenuDeInformacaoAberto
  assentos: readonly AssentoComNome[]
}): ReactElement {
  const { carta } = aberto
  switch (secao) {
    case 'carta':
      return (
        <div className="forgeInfoCarta__zoom" onContextMenuCapture={conterMenu}>
          <CardFace card={carta} size="large" fill detailOnHover={false} />
        </div>
      )
    case 'regras':
      return (
        <>
          {carta.typeLine !== null ? <p className="forgeInfoCarta__tipo">{carta.typeLine}</p> : null}
          <p className="forgeInfoCarta__regras">
            <TextoComSimbolos texto={carta.oracleText ?? ''} tamanho="1.15em" />
          </p>
        </>
      )
    case 'simbolos':
      return <SimbolosEPalavras aberto={aberto} />
    case 'dono':
      return (
        <>
          {deQuemE(carta, assentos).linhas.map((linha) => (
            <p key={linha} className="forgeInfoCarta__texto">
              {linha}
            </p>
          ))}
        </>
      )
  }
}

/** Texto para a palavra-chave que a mesa ainda não sabe explicar. */
const SEM_EXPLICACAO = 'A mesa ainda não sabe explicar esta. O texto de regras da carta diz o que ela faz.'

function SimbolosEPalavras({ aberto }: { aberto: MenuDeInformacaoAberto }): ReactElement {
  const { simbolos, palavras } = useMemo(() => simbolosEPalavras(aberto.carta), [aberto.carta])
  return (
    <>
      {simbolos.length > 0 ? (
        <section className="forgeInfoCarta__grupo" aria-label="Símbolos">
          <h4 className="forgeInfoCarta__subtitulo">Símbolos</h4>
          <dl className="forgeInfoCarta__lista">
            {simbolos.map((simbolo) => (
              <div key={simbolo.chave} className="forgeInfoCarta__entrada">
                <dt className="forgeInfoCarta__termo">
                  <span className="forgeInfoCarta__glifo">
                    <TrechosComSimbolos runs={[simbolo.trecho]} />
                  </span>
                  {simbolo.nome}
                </dt>
                <dd className="forgeInfoCarta__explicacao">
                  <TextoComSimbolos texto={simbolo.explicacao} lembretes={false} />
                </dd>
              </div>
            ))}
          </dl>
        </section>
      ) : null}
      {palavras.length > 0 ? (
        <section className="forgeInfoCarta__grupo" aria-label="Palavras-chave">
          <h4 className="forgeInfoCarta__subtitulo">Palavras-chave</h4>
          <dl className="forgeInfoCarta__lista">
            {palavras.map((palavra) => (
              <div key={palavra.nome} className="forgeInfoCarta__entrada">
                <dt className="forgeInfoCarta__termo">
                  <TextoComSimbolos texto={palavra.nome} lembretes={false} />
                </dt>
                <dd className="forgeInfoCarta__explicacao">{palavra.explicacao ?? SEM_EXPLICACAO}</dd>
              </div>
            ))}
          </dl>
        </section>
      ) : null}
    </>
  )
}

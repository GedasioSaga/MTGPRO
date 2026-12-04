import { AnimatePresence, motion } from 'motion/react'
import { useEffect, useMemo, useState } from 'react'
import type { ReactElement } from 'react'
import type { Transition } from 'motion/react'
import { Botao, useMovimentoReduzido } from '../../design/moderno'
import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel'
import { INCLUSAO_POPULAR, INCLUSAO_RARA, comandanteDaConsulta, compararComEdhrec } from './comparacaoEdhrec'
import { buscarCartasPorNome } from './deckApi'
import { dobrarNome, frenteDoNome } from './deckText'
import type { RespostaDoComandante } from './edhrecDados'
import { avisoDoCache } from './edhrecDados'
import { buscarComandanteNoEdhrec } from './edhrecApi'
import { IconeMais } from './icones'
import './oponentes.css'

const FORMATO_INTEIRO = new Intl.NumberFormat('pt-BR')

/** `--mod-ease-out` da base. */
const EASE_OUT = [0.23, 1, 0.32, 1] as const
/** A carta que entrou no baralho sai da lista encolhendo um pouco: o olho vê para onde ela foi. */
const SAIDA_DA_CARTA: Transition = { duration: 0.18, ease: EASE_OUT }
const SAIDA_REDUZIDA: Transition = { duration: 0.12, ease: 'easeOut' }

type EstadoDaConsulta =
  | { fase: 'carregando'; nome: string }
  | { fase: 'falhou'; nome: string; erro: string }
  | { fase: 'pronta'; nome: string; resposta: RespostaDoComandante }

export interface PainelEdhrecProps {
  baralho: Baralho
  /**
   * Põe a carta no deck principal; resolve quando ela já entrou. `carta` é a
   * do catálogo, quando a miniatura já a trouxe — poupa a segunda consulta.
   */
  onAdicionar: (nome: string, carta?: CartaCatalogo) => Promise<void>
  /** Carta sob o ponteiro, para a aba Carta e a espiada. */
  onPreview?: (carta: CartaCatalogo | null, entrada?: EntradaDeck) => void
}

const pct = (x: number): string => `${Math.round(x * 100)}%`

function dataCurta(iso: string): string {
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '' : `${String(d.getDate()).padStart(2, '0')}/${String(d.getMonth() + 1).padStart(2, '0')}`
}

/** EDHREC e catálogo nem sempre escrevem igual a carta de duas faces. */
function chaveDoNome(nome: string): string {
  return dobrarNome(frenteDoNome(nome))
}

/**
 * Cartas do catálogo já vistas pelo painel, por nome. Mora fora do componente
 * porque o painel desmonta a cada troca de aba, e voltar ao EDHREC não deve
 * pedir as mesmas 40 miniaturas de novo. `null` é "o catálogo não conhece".
 */
const CATALOGO_POR_NOME = new Map<string, CartaCatalogo | null>()

/**
 * As cartas do catálogo para os nomes dados, numa consulta só (`/api/cards/lookup`
 * aceita 300 por vez). Sem servidor, as miniaturas ficam no nome — o painel
 * continua inteiro.
 */
function useCartasDoCatalogo(nomes: readonly string[]): ReadonlyMap<string, CartaCatalogo | null> {
  const [, setVersao] = useState(0)
  const assinatura = nomes.join('\u0000')

  // A lista volta da `assinatura`: o array novo a cada render não refaz a consulta.
  useEffect(() => {
    const lista = assinatura === '' ? [] : assinatura.split('\u0000')
    const faltam = lista.filter((nome) => !CATALOGO_POR_NOME.has(chaveDoNome(nome)))
    if (faltam.length === 0) return
    const controlador = new AbortController()
    buscarCartasPorNome(faltam, controlador.signal)
      .then(({ cartas }) => {
        for (const carta of cartas) CATALOGO_POR_NOME.set(chaveDoNome(carta.nome), carta)
        for (const nome of faltam) {
          if (!CATALOGO_POR_NOME.has(chaveDoNome(nome))) CATALOGO_POR_NOME.set(chaveDoNome(nome), null)
        }
        setVersao((v) => v + 1)
      })
      .catch(() => {
        // Sem catálogo a carta aparece pelo nome; o "+" continua funcionando.
      })
    return () => controlador.abort()
  }, [assinatura])

  return CATALOGO_POR_NOME
}

/**
 * O baralho contra o EDHREC (`comparacaoEdhrec.ts`): as cartas populares do
 * comandante que faltam aqui, por categoria, cada uma com a miniatura da carta
 * (pedido de 04/12/2026), a porcentagem e o "+"; e as cartas daqui que quase
 * ninguém usa com ele.
 *
 * Consulta uma vez por comandante: editar o deck refaz só a comparação, que é
 * local. Adicionar tira a carta de "faltam" na hora — ela sai encolhendo, e o
 * editor mostra o aviso com Desfazer.
 */
export function PainelEdhrec({ baralho, onAdicionar, onPreview }: PainelEdhrecProps): ReactElement {
  const consulta = comandanteDaConsulta(baralho)
  // Com parceiro achado, a dupla (`A + B`); senão o comandante só.
  const nome = consulta?.consulta ?? null
  const [estado, setEstado] = useState<EstadoDaConsulta | null>(null)
  const [tentativa, setTentativa] = useState(0)
  const [adicionando, setAdicionando] = useState<ReadonlySet<string>>(() => new Set())
  const reduzido = useMovimentoReduzido()

  useEffect(() => {
    if (nome === null) return
    const controlador = new AbortController()
    setEstado({ fase: 'carregando', nome })
    buscarComandanteNoEdhrec(nome, controlador.signal)
      .then((resposta) => setEstado({ fase: 'pronta', nome, resposta }))
      .catch((causa: unknown) => {
        if (controlador.signal.aborted) return
        setEstado({ fase: 'falhou', nome, erro: causa instanceof Error ? causa.message : 'falha desconhecida' })
      })
    return () => controlador.abort()
  }, [nome, tentativa])

  // O estado de outro comandante (troca no meio da consulta) não vale para este.
  const atual = estado !== null && estado.nome === nome ? estado : null
  const resposta = atual?.fase === 'pronta' ? atual.resposta : null
  const comparacao = useMemo(() => (resposta === null ? null : compararComEdhrec(baralho, resposta)), [baralho, resposta])
  const aviso = resposta === null ? null : avisoDoCache(resposta.daCache, resposta.atualizadoEm)
  const nomesQueFaltam = useMemo(
    () => (comparacao === null ? [] : comparacao.faltam.flatMap((g) => g.cartas.map((c) => c.nome))),
    [comparacao],
  )
  const catalogo = useCartasDoCatalogo(nomesQueFaltam)
  // As pouco usadas já estão no baralho: a miniatura vem de lá.
  const doBaralho = useMemo(() => {
    const mapa = new Map<string, EntradaDeck>()
    for (const e of [...baralho.principal, ...baralho.reserva]) mapa.set(chaveDoNome(e.carta.nome), e)
    return mapa
  }, [baralho])

  const adicionar = (carta: string): void => {
    if (adicionando.has(carta)) return
    setAdicionando((s) => new Set(s).add(carta))
    void onAdicionar(carta, catalogo.get(chaveDoNome(carta)) ?? undefined).finally(() =>
      setAdicionando((s) => {
        const proximo = new Set(s)
        proximo.delete(carta)
        return proximo
      }),
    )
  }

  if (consulta === null) {
    return (
      <div className="editor-rolagem editor-analise__corpo">
        <p className="editor-analise__nota">
          O EDHREC compara baralhos de Commander com comandante. Escolha um comandante para ver.
        </p>
      </div>
    )
  }

  let corpo: ReactElement | null = null
  if (atual === null || atual.fase === 'carregando') {
    corpo = (
      <div aria-busy="true">
        <p className="editor-analise__nota" role="status">
          Consultando o EDHREC sobre {consulta.consulta}…
        </p>
        <ul className="editor-edhrec__cartas" aria-hidden="true">
          {Array.from({ length: 6 }, (_, i) => (
            <li key={i} className="editor-edhrec__carta">
              <span className="editor-edhrec__vaga editor-esqueleto" />
            </li>
          ))}
        </ul>
      </div>
    )
  } else if (atual.fase === 'falhou') {
    corpo = (
      <div className="editor-caixa-erro op-edhrec__falha" role="alert">
        <p className="editor-analise__frase">Não deu para consultar o EDHREC: {atual.erro}.</p>
        <Botao tamanho="compacto" onClick={() => setTentativa((t) => t + 1)}>
          Tentar de novo
        </Botao>
      </div>
    )
  } else if (comparacao !== null) {
    const amostra = comparacao.decks === null ? 'dos decks' : `dos ${FORMATO_INTEIRO.format(comparacao.decks)} decks`
    corpo = (
      <>
        <h3 className="editor-secao-titulo op-edhrec__primeiro">Faltam no deck</h3>
        <p className="editor-analise__nota">
          Em {pct(INCLUSAO_POPULAR)} ou mais {amostra} de {consulta.consulta} no EDHREC. O + põe a carta no baralho.
        </p>
        {comparacao.totalQueFalta === 0 ? (
          <p className="editor-faixa editor-faixa--ok">
            <span className="editor-faixa__icone" aria-hidden="true">
              ✓
            </span>
            Todas as populares já estão aqui.
          </p>
        ) : (
          comparacao.faltam.map((grupo) => (
            <section key={grupo.categoria} className="editor-edhrec__grupo" aria-label={grupo.categoria}>
              <h4 className="op-edhrec__categoria">{grupo.categoria}</h4>
              <ul className="editor-edhrec__cartas">
                <AnimatePresence initial={false}>
                  {grupo.cartas.map((carta) => {
                    const doCatalogo = catalogo.get(chaveDoNome(carta.nome)) ?? null
                    const imagem = doCatalogo?.imageNormal ?? null
                    const ocupado = adicionando.has(carta.nome)
                    return (
                      <motion.li
                        key={carta.nome}
                        className="editor-edhrec__carta"
                        data-espiar={imagem ?? undefined}
                        exit={
                          reduzido
                            ? { opacity: 0, transition: SAIDA_REDUZIDA }
                            : { opacity: 0, transform: 'scale(0.96)', transition: SAIDA_DA_CARTA }
                        }
                        onMouseEnter={() => (doCatalogo === null ? undefined : onPreview?.(doCatalogo))}
                        onMouseLeave={() => onPreview?.(null)}
                      >
                        <span className="editor-edhrec__vaga">
                          {imagem === null ? (
                            <span className="editor-pilha-sem-arte">{carta.nome}</span>
                          ) : (
                            <img src={imagem} alt="" loading="lazy" decoding="async" draggable={false} />
                          )}
                        </span>
                        <button
                          type="button"
                          className="editor-edhrec__mais mod-pressionavel"
                          aria-label={`Adicionar ${carta.nome} ao baralho (em ${pct(carta.inclusao)} dos decks)`}
                          title="Adicionar ao baralho"
                          disabled={ocupado}
                          onClick={() => adicionar(carta.nome)}
                          onFocus={() => (doCatalogo === null ? undefined : onPreview?.(doCatalogo))}
                          onBlur={() => onPreview?.(null)}
                        >
                          {ocupado ? '…' : <IconeMais />}
                        </button>
                        <span className="editor-edhrec__pct" aria-hidden="true">
                          <span className="editor-edhrec__trilho">
                            <i style={{ transform: `scaleX(${Math.min(1, carta.inclusao)})` }} />
                          </span>
                          <b className="mod-numero">{pct(carta.inclusao)}</b>
                        </span>
                        <span className="editor-edhrec__nome" title={carta.nome}>
                          {carta.nome}
                        </span>
                      </motion.li>
                    )
                  })}
                </AnimatePresence>
              </ul>
            </section>
          ))
        )}

        <h3 className="editor-secao-titulo">Pouco usadas pelo EDHREC</h3>
        <p className="editor-analise__nota">
          Abaixo de {pct(INCLUSAO_RARA)} {amostra}, ou fora da lista; sem contar terrenos básicos.
        </p>
        {comparacao.poucoUsadas.length === 0 ? (
          <p className="editor-analise__frase editor-tom-sucesso">Nenhuma: tudo aqui aparece em outros decks dele.</p>
        ) : (
          <ul className="op-edhrec__lista">
            {comparacao.poucoUsadas.map((carta) => {
              const entrada = doBaralho.get(chaveDoNome(carta.nome))
              const arte = entrada === undefined ? null : (entrada.imagemEscolhida ?? entrada.carta.imageNormal)
              const mini = entrada?.carta.imageArtCrop ?? null
              return (
                <li
                  key={carta.nome}
                  className="op-edhrec__linha op-edhrec__linha--rara editor-edhrec__rara"
                  data-espiar={arte ?? undefined}
                  onMouseEnter={() => (entrada === undefined ? undefined : onPreview?.(entrada.carta, entrada))}
                  onMouseLeave={() => onPreview?.(null)}
                >
                  {mini === null ? (
                    <span className="editor-arte-mini editor-arte-mini--vazia" aria-hidden />
                  ) : (
                    <img src={mini} alt="" loading="lazy" className="editor-arte-mini" />
                  )}
                  <span className="op-edhrec__nome">
                    {carta.quantidade > 1 ? `${carta.quantidade}× ` : ''}
                    {carta.nome}
                  </span>
                  <span className="op-edhrec__pct mod-numero">
                    {carta.inclusao === null ? 'fora da lista' : pct(carta.inclusao)}
                  </span>
                </li>
              )
            })}
          </ul>
        )}
        <p className="editor-analise__rodape">
          {comparacao.decks === null
            ? 'O EDHREC não informou o tamanho da amostra.'
            : `Amostra de ${FORMATO_INTEIRO.format(comparacao.decks)} decks no EDHREC.`}
          {resposta !== null && dataCurta(resposta.atualizadoEm) !== '' ? ` Dados de ${dataCurta(resposta.atualizadoEm)}.` : ''}
        </p>
      </>
    )
  }

  return (
    <div className="editor-rolagem editor-analise__corpo">
      {consulta.temParceiro ? (
        <p className="editor-analise__nota op-edhrec__parceiro">
          {consulta.parceiro === null
            ? `${consulta.nome} tem parceiro, mas o segundo comandante não está no deck: a comparação usa só ${consulta.nome}, o primeiro.`
            : `Comandantes parceiros: a comparação é com a dupla ${consulta.nome} + ${consulta.parceiro}.`}
        </p>
      ) : null}
      {aviso !== null ? <p className="editor-analise__frase editor-tom-aviso op-edhrec__aviso">{aviso}</p> : null}
      {corpo}
    </div>
  )
}

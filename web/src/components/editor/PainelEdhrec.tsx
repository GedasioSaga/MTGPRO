import { clsx } from 'clsx'
import { useEffect, useMemo, useState } from 'react'
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { Botao, Pilula } from '../../design/moderno'
import type { Baralho } from './deckModel'
import { INCLUSAO_POPULAR, INCLUSAO_RARA, comandanteDaConsulta, compararComEdhrec } from './comparacaoEdhrec'
import type { RespostaDoComandante } from './edhrecDados'
import { avisoDoCache } from './edhrecDados'
import { buscarComandanteNoEdhrec } from './edhrecApi'
import './oponentes.css'

const FORMATO_INTEIRO = new Intl.NumberFormat('pt-BR')

type EstadoDaConsulta =
  | { fase: 'carregando'; nome: string }
  | { fase: 'falhou'; nome: string; erro: string }
  | { fase: 'pronta'; nome: string; resposta: RespostaDoComandante }

export interface PainelEdhrecProps {
  baralho: Baralho
  /** O seletor Análise / EDHREC, no lugar do título. */
  abas: ReactNode
  /** Põe a carta no deck principal; resolve quando ela já entrou. */
  onAdicionar: (nome: string) => Promise<void>
  className?: string
  style?: CSSProperties
}

const pct = (x: number): string => `${Math.round(x * 100)}%`

function dataCurta(iso: string): string {
  const d = new Date(iso)
  return Number.isNaN(d.getTime()) ? '' : `${String(d.getDate()).padStart(2, '0')}/${String(d.getMonth() + 1).padStart(2, '0')}`
}

/**
 * O baralho contra o EDHREC (`comparacaoEdhrec.ts`): as cartas populares do
 * comandante que faltam aqui, por categoria, cada uma com "adicionar"; e as
 * cartas daqui que quase ninguém usa com ele. Mora no lugar da Análise, na
 * mesma coluna, trocado pelo seletor do topo.
 *
 * Consulta uma vez por comandante: editar o deck refaz só a comparação, que é
 * local. Adicionar uma carta a tira da lista de "faltam" na hora — é o
 * retorno do clique.
 */
export function PainelEdhrec({ baralho, abas, onAdicionar, className, style }: PainelEdhrecProps): ReactElement {
  const consulta = comandanteDaConsulta(baralho)
  // Com parceiro achado, a dupla (`A + B`); senão o comandante só.
  const nome = consulta?.consulta ?? null
  const [estado, setEstado] = useState<EstadoDaConsulta | null>(null)
  const [tentativa, setTentativa] = useState(0)
  const [adicionando, setAdicionando] = useState<ReadonlySet<string>>(() => new Set())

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

  const adicionar = (carta: string): void => {
    if (adicionando.has(carta)) return
    setAdicionando((s) => new Set(s).add(carta))
    void onAdicionar(carta).finally(() =>
      setAdicionando((s) => {
        const proximo = new Set(s)
        proximo.delete(carta)
        return proximo
      }),
    )
  }

  let corpo: ReactNode
  if (consulta === null) {
    corpo = <p className="editor-analise__nota">O EDHREC compara baralhos de Commander com comandante. Escolha um comandante para ver.</p>
  } else if (atual === null || atual.fase === 'carregando') {
    corpo = (
      <p className="editor-analise__nota" role="status">
        Consultando o EDHREC sobre {consulta.consulta}…
      </p>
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
          Em {pct(INCLUSAO_POPULAR)} ou mais {amostra} de {consulta.consulta} no EDHREC.
        </p>
        {comparacao.totalQueFalta === 0 ? (
          <p className="editor-analise__frase editor-tom-sucesso">Todas as populares já estão aqui.</p>
        ) : (
          comparacao.faltam.map((grupo) => (
            <div key={grupo.categoria} className="op-edhrec__grupo">
              <p className="op-edhrec__categoria">{grupo.categoria}</p>
              <ul className="op-edhrec__lista">
                {grupo.cartas.map((carta) => (
                  <li key={carta.nome} className="op-edhrec__linha">
                    <span className="op-edhrec__nome">{carta.nome}</span>
                    <span className="op-edhrec__pct mod-numero">{pct(carta.inclusao)}</span>
                    <Botao
                      tamanho="compacto"
                      variante="fantasma"
                      className="op-edhrec__mais"
                      aria-label={`Adicionar ${carta.nome} ao deck`}
                      disabled={adicionando.has(carta.nome)}
                      onClick={() => adicionar(carta.nome)}
                    >
                      {adicionando.has(carta.nome) ? '…' : '+'}
                    </Botao>
                  </li>
                ))}
              </ul>
            </div>
          ))
        )}

        <h3 className="editor-secao-titulo">Pouco usadas pelo EDHREC</h3>
        <p className="editor-analise__nota">Abaixo de {pct(INCLUSAO_RARA)} {amostra}, ou fora da lista; sem contar terrenos básicos.</p>
        {comparacao.poucoUsadas.length === 0 ? (
          <p className="editor-analise__frase editor-tom-sucesso">Nenhuma: tudo aqui aparece em outros decks dele.</p>
        ) : (
          <ul className="op-edhrec__lista">
            {comparacao.poucoUsadas.map((carta) => (
              <li key={carta.nome} className="op-edhrec__linha op-edhrec__linha--rara">
                <span className="op-edhrec__nome">
                  {carta.quantidade > 1 ? `${carta.quantidade}× ` : ''}
                  {carta.nome}
                </span>
                <span className="op-edhrec__pct mod-numero">{carta.inclusao === null ? 'fora da lista' : pct(carta.inclusao)}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="editor-analise__rodape">
          {comparacao.decks === null ? 'O EDHREC não informou o tamanho da amostra.' : `Amostra de ${FORMATO_INTEIRO.format(comparacao.decks)} decks no EDHREC.`}
          {resposta !== null && dataCurta(resposta.atualizadoEm) !== '' ? ` Dados de ${dataCurta(resposta.atualizadoEm)}.` : ''}
        </p>
      </>
    )
  }

  return (
    <section className={clsx('mod-vidro editor-painel editor-analise', className)} style={style} aria-label="Comparação com o EDHREC">
      <header className="editor-painel__topo">
        {abas}
        {comparacao !== null && comparacao.decks !== null ? (
          <Pilula className="editor-painel__direita">{FORMATO_INTEIRO.format(comparacao.decks)} decks</Pilula>
        ) : null}
      </header>
      <div className="editor-rolagem editor-analise__corpo">
        {consulta !== null && consulta.temParceiro ? (
          <p className="editor-analise__nota op-edhrec__parceiro">
            {consulta.parceiro === null
              ? `${consulta.nome} tem parceiro, mas o segundo comandante não está no deck: a comparação usa só ${consulta.nome}, o primeiro.`
              : `Comandantes parceiros: a comparação é com a dupla ${consulta.nome} + ${consulta.parceiro}.`}
          </p>
        ) : null}
        {aviso !== null ? <p className="editor-analise__frase editor-tom-aviso op-edhrec__aviso">{aviso}</p> : null}
        {corpo}
      </div>
    </section>
  )
}

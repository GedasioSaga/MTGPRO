import { clsx } from 'clsx'
import type { ReactElement } from 'react'
import { COLOR_CHIPS } from '../hud/CardBrowser'
import type { Baralho } from './deckModel'
import {
  TIPOS_CONTADOS,
  TOPO_DA_CURVA,
  contagemJogavel,
  contagemPorTipo,
  curvaDeMana,
  custoMedio,
  identidadeDoBaralho,
  tamanhoDoDeck,
} from './deckModel'
import type { RegrasDoFormato, Violacao } from './deckValidation'
import { cartasSemRegras } from './deckValidation'

export interface PainelDeAnaliseProps {
  baralho: Baralho
  regras: RegrasDoFormato
  violacoes: readonly Violacao[]
}

/**
 * Os três números pelos quais o jogador decide — curva, tipos e identidade —
 * mais o veredito do formato.
 *
 * Ficam juntos numa coluna só porque são lidos juntos: "tenho 24 terrenos e
 * curva média 3,1" é uma frase, não três consultas.
 *
 * Tamanho é a exceção e abre a coluna: é o único problema que aparece antes da
 * primeira carta e o único que some sozinho conforme se monta — ou seja, é
 * progresso, não erro de escolha. Como medidor no topo ele guia; como item de
 * lista lá embaixo ele era ruído permanente. Os erros de escolha (banida,
 * cópias demais, fora da identidade) continuam por último de propósito: um erro
 * óbvio no topo treinaria o olho a ignorar a coluna inteira.
 */
export function PainelDeAnalise({
  baralho,
  regras,
  violacoes,
}: PainelDeAnaliseProps): ReactElement {
  const curva = curvaDeMana(baralho.principal)
  const maior = Math.max(1, ...curva.map((c) => c.total))
  const tipos = contagemPorTipo(baralho.principal)
  const identidade = identidadeDoBaralho(baralho)
  const { jogaveis, total } = contagemJogavel(baralho)
  const semRegras = cartasSemRegras(baralho)
  const media = custoMedio(baralho.principal)

  const tamanho = tamanhoDoDeck(baralho)
  const alvo = Math.max(1, regras.exato ?? regras.minimo)
  const problemaDeTamanho = violacoes.find((v) => v.codigo === 'tamanho') ?? null
  const outrasViolacoes = violacoes.filter((v) => v.codigo !== 'tamanho')
  const excedido = tamanho > alvo
  const preenchimento = Math.min(100, Math.round((tamanho / alvo) * 100))

  return (
    <section className="editor-coluna" aria-label="Análise do baralho">
      <header className="editor-coluna-topo">
        <h2 className="caps text-hud text-ink-muted">Análise</h2>
        <span
          className={violacoes.length === 0 ? 'editor-selo-ok' : 'editor-selo-erro'}
          data-testid="editor-veredito"
        >
          {violacoes.length === 0 ? 'legal' : `${violacoes.length} problema(s)`}
        </span>
      </header>

      <div className="editor-rolagem px-4 py-3">
        <div
          className={clsx(
            'editor-medidor',
            problemaDeTamanho === null && 'editor-medidor-completo',
            excedido && 'editor-medidor-excedido',
          )}
        >
          <div className="editor-medidor-linha">
            <span className="editor-medidor-numero">
              <span className="editor-medidor-atual">{tamanho}</span> / {alvo}
            </span>
            <span className="editor-medidor-formato">{regras.nome}</span>
          </div>
          <div
            className="editor-medidor-trilho"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={alvo}
            aria-valuenow={tamanho}
            aria-label={`Tamanho do baralho: ${tamanho} de ${alvo} cartas`}
          >
            <div className="editor-medidor-preenchido" style={{ width: `${preenchimento}%` }} />
          </div>
          {problemaDeTamanho === null ? (
            <p className="editor-faixa-ok">
              <span className="editor-faixa-icone" aria-hidden="true">
                ✓
              </span>
              tamanho válido em {regras.nome}
            </p>
          ) : (
            <p className="editor-faixa-erro" data-testid="editor-alerta-tamanho">
              <span className="editor-faixa-icone" aria-hidden="true">
                ⚠
              </span>
              {problemaDeTamanho.mensagem}
            </p>
          )}
        </div>

        <h3 className="editor-secao-titulo">Curva de mana</h3>
        <div className="editor-curva" role="img" aria-label={descreverCurva(curva)}>
          {curva.map((coluna) => (
            <div key={coluna.manaValue} className="editor-curva-coluna">
              <span className="editor-curva-valor">{coluna.total > 0 ? coluna.total : ''}</span>
              <div
                className="editor-curva-barra"
                style={{ height: `${Math.round((coluna.total / maior) * 100)}%` }}
              />
              <span className="editor-curva-rotulo">
                {coluna.manaValue === TOPO_DA_CURVA ? `${TOPO_DA_CURVA}+` : coluna.manaValue}
              </span>
            </div>
          ))}
        </div>
        <p className="mt-1 text-[11px] text-ink-faint">
          custo médio {media.toFixed(2)} · terrenos fora da curva
        </p>

        <h3 className="editor-secao-titulo">Contagem por tipo</h3>
        <dl className="editor-tipos">
          {TIPOS_CONTADOS.filter((tipo) => tipos[tipo] > 0).map((tipo) => (
            <div key={tipo} className="editor-tipo-linha">
              <dt>{tipo}</dt>
              <dd>{tipos[tipo]}</dd>
            </div>
          ))}
          {Object.values(tipos).every((n) => n === 0) ? (
            <p className="text-[11.5px] text-ink-faint">nada no deck ainda</p>
          ) : null}
        </dl>

        <h3 className="editor-secao-titulo">Identidade de cor</h3>
        <div className="flex items-center gap-1.5">
          {identidade.length === 0 ? (
            <span className="text-[11.5px] text-ink-faint">incolor</span>
          ) : (
            identidade.map((letra) => {
              const chip = COLOR_CHIPS.find((c) => c.letter === letra)
              return (
                <span
                  key={letra}
                  title={chip?.label ?? letra}
                  className="grid size-6 place-items-center rounded-full text-[11px] font-semibold"
                  style={{ background: chip?.ink ?? '#888', color: '#16161b' }}
                >
                  {letra}
                </span>
              )
            })
          )}
          {regras.identidadeDeCor && baralho.comandante !== null ? (
            <span className="ml-2 text-[11px] text-ink-faint">
              limite do comandante:{' '}
              {baralho.comandante.carta.colorIdentity.join('') || 'C'}
            </span>
          ) : null}
        </div>

        <h3 className="editor-secao-titulo">O motor sabe jogar</h3>
        <p className="text-[12px] text-ink">
          <strong className={jogaveis === total ? 'text-success' : 'text-warning'}>
            {jogaveis}
          </strong>{' '}
          de {total} cartas
        </p>
        {semRegras.length > 0 ? (
          <ul className="editor-lista-aviso">
            {semRegras.slice(0, 8).map((entrada) => (
              <li key={entrada.carta.chave} title={entrada.carta.unsupportedReason ?? ''}>
                {entrada.carta.nome} — {entrada.carta.unsupportedReason ?? 'texto não compilado'}
              </li>
            ))}
            {semRegras.length > 8 ? <li>… e mais {semRegras.length - 8}</li> : null}
          </ul>
        ) : null}

        <h3 className="editor-secao-titulo">{regras.nome}</h3>
        {outrasViolacoes.length > 0 ? (
          <ul className="editor-lista-erro" data-testid="editor-violacoes">
            {outrasViolacoes.map((violacao, indice) => (
              <li key={`${violacao.chave ?? 'deck'}-${indice}`}>{violacao.mensagem}</li>
            ))}
          </ul>
        ) : violacoes.length === 0 ? (
          <p className="text-[12px] text-success">Nada impede este baralho neste formato.</p>
        ) : (
          <p className="text-[12px] text-ink-muted">
            Nenhuma carta é problema — falta só o tamanho, no medidor acima.
          </p>
        )}
        <p className="mt-2 text-[10.5px] text-ink-faint">
          Conferência do cliente, espelhando <code>mtg-format</code>. O veredito que libera a
          partida é o do servidor, em <code>GET /api/decks</code>.
        </p>
      </div>
    </section>
  )
}

/** A curva também precisa existir para quem lê por leitor de tela. */
function descreverCurva(curva: readonly { manaValue: number; total: number }[]): string {
  const partes = curva
    .filter((c) => c.total > 0)
    .map((c) => `${c.manaValue === TOPO_DA_CURVA ? '7 ou mais' : c.manaValue}: ${c.total}`)
  return partes.length === 0 ? 'curva vazia' : `curva de mana — ${partes.join(', ')}`
}

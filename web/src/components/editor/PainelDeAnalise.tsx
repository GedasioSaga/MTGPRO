import { clsx } from 'clsx'
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { Pilula, PontosDeMana } from '../../design/moderno'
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
import { cartasForaDoCatalogo, cartasSemRegras } from './deckValidation'
import { fracaoDaBarra, fracaoDoMedidor } from './editorVisual'

/** Quantos nomes fora do catálogo o aviso cita antes do "e mais N". */
const NOMES_FORA_CITADOS = 6

export interface PainelDeAnaliseProps {
  baralho: Baralho
  regras: RegrasDoFormato
  violacoes: readonly Violacao[]
  /** Seletor Análise / EDHREC no lugar do título, quando o baralho tem comandante. */
  abas?: ReactNode
  className?: string
  style?: CSSProperties
}

/** `--f` lido pelo CSS: a fração vira recorte (`clip-path`), não largura. */
function estiloFracao(f: number): CSSProperties {
  return { '--f': String(Math.round(f * 1000) / 1000) } as CSSProperties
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
 *
 * Medidor e barras crescem por `clip-path`, que roda no compositor e mantém a
 * quina arredondada — `scaleY` amassaria a quina, e animar `height` custaria
 * layout a cada quadro.
 */
export function PainelDeAnalise({
  baralho,
  regras,
  violacoes,
  abas,
  className,
  style,
}: PainelDeAnaliseProps): ReactElement {
  const curva = curvaDeMana(baralho.principal)
  const maior = Math.max(1, ...curva.map((c) => c.total))
  const tipos = contagemPorTipo(baralho.principal)
  const identidade = identidadeDoBaralho(baralho)
  const { jogaveis, total } = contagemJogavel(baralho)
  const semRegras = cartasSemRegras(baralho)
  const foraDoCatalogo = cartasForaDoCatalogo(baralho)
  const media = custoMedio(baralho.principal)

  const tamanho = tamanhoDoDeck(baralho)
  const alvo = Math.max(1, regras.exato ?? regras.minimo)
  const problemaDeTamanho = violacoes.find((v) => v.codigo === 'tamanho') ?? null
  const outrasViolacoes = violacoes.filter((v) => v.codigo !== 'tamanho')
  const excedido = tamanho > alvo
  const tiposPresentes = TIPOS_CONTADOS.filter((tipo) => tipos[tipo] > 0)

  return (
    <section
      className={clsx('mod-vidro editor-painel editor-analise', className)}
      style={style}
      aria-label="Análise do baralho"
    >
      <header className="editor-painel__topo">
        {abas ?? <h2 className="editor-painel__titulo">Análise</h2>}
        <Pilula
          tom={violacoes.length === 0 ? 'sucesso' : 'derrota'}
          ponto
          className="editor-painel__direita"
          data-testid="editor-veredito"
        >
          {violacoes.length === 0 ? 'legal' : `${violacoes.length} problema(s)`}
        </Pilula>
      </header>

      <div className="editor-rolagem editor-analise__corpo">
        <div
          className={clsx(
            'editor-medidor',
            problemaDeTamanho === null && 'editor-medidor--completo',
            excedido && 'editor-medidor--excedido',
          )}
        >
          <p className="editor-medidor__linha">
            <span className="editor-medidor__atual">{tamanho}</span>
            <span className="editor-medidor__alvo">
              / {alvo} · {regras.nome}
            </span>
          </p>
          <div
            className="editor-medidor__trilho"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={alvo}
            aria-valuenow={tamanho}
            aria-label={`Tamanho do baralho: ${tamanho} de ${alvo} cartas`}
          >
            <div
              className="editor-medidor__preenchido"
              style={estiloFracao(fracaoDoMedidor(tamanho, alvo))}
            />
          </div>
          {problemaDeTamanho === null ? (
            <p className="editor-faixa editor-faixa--ok">
              <span className="editor-faixa__icone" aria-hidden="true">
                ✓
              </span>
              tamanho válido em {regras.nome}
            </p>
          ) : (
            <p className="editor-faixa editor-faixa--erro" data-testid="editor-alerta-tamanho">
              <span className="editor-faixa__icone" aria-hidden="true">
                ⚠
              </span>
              {problemaDeTamanho.mensagem}
            </p>
          )}
        </div>

        <h3 className="editor-secao-titulo">Curva de mana</h3>
        <div className="editor-curva" role="img" aria-label={descreverCurva(curva)}>
          {curva.map((coluna) => (
            <div key={coluna.manaValue} className="editor-curva__coluna">
              <span className="editor-curva__valor">{coluna.total > 0 ? coluna.total : ''}</span>
              {/* A barra existe mesmo em zero: assim a primeira carta de um
                  custo a faz CRESCER do chão, em vez de surgir pronta. */}
              <div className="editor-curva__poco">
                <div
                  className="editor-curva__barra"
                  style={estiloFracao(fracaoDaBarra(coluna.total, maior))}
                />
                {coluna.total === 0 ? <div className="editor-curva__zero" /> : null}
              </div>
              <span className="editor-curva__rotulo">
                {coluna.manaValue === TOPO_DA_CURVA ? `${TOPO_DA_CURVA}+` : coluna.manaValue}
              </span>
            </div>
          ))}
        </div>
        <p className="editor-analise__nota">
          custo médio <span className="mod-numero">{media.toFixed(2)}</span> · terrenos fora da
          curva
        </p>

        <h3 className="editor-secao-titulo">Contagem por tipo</h3>
        {tiposPresentes.length === 0 ? (
          <p className="editor-analise__nota">nada no deck ainda</p>
        ) : (
          <dl className="editor-tipos">
            {tiposPresentes.map((tipo) => (
              <div key={tipo} className="editor-tipos__linha">
                <dt>{tipo}</dt>
                <dd className="mod-numero">{tipos[tipo]}</dd>
              </div>
            ))}
          </dl>
        )}

        <h3 className="editor-secao-titulo">Identidade de cor</h3>
        <div className="editor-identidade">
          {identidade.length === 0 ? (
            <span className="editor-analise__nota">incolor</span>
          ) : (
            <PontosDeMana cores={identidade} tamanho={18} />
          )}
          {regras.identidadeDeCor && baralho.comandante !== null ? (
            <span className="editor-analise__nota">
              limite do comandante: {baralho.comandante.carta.colorIdentity.join('') || 'C'}
            </span>
          ) : null}
        </div>

        <h3 className="editor-secao-titulo">O motor sabe jogar</h3>
        <p className="editor-analise__frase">
          <strong
            className={clsx(
              'mod-numero',
              jogaveis === total ? 'editor-tom-sucesso' : 'editor-tom-aviso',
            )}
          >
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
          <div className="editor-caixa-erro">
            <ul className="editor-lista-erro" data-testid="editor-violacoes">
              {outrasViolacoes.map((violacao, indice) => (
                <li key={`${violacao.chave ?? 'deck'}-${indice}`}>{violacao.mensagem}</li>
              ))}
            </ul>
          </div>
        ) : violacoes.length === 0 ? (
          <p className="editor-analise__frase editor-tom-sucesso">
            Nada impede este baralho neste formato.
          </p>
        ) : (
          <p className="editor-analise__frase">
            Nenhuma carta é problema — falta só o tamanho, no medidor acima.
          </p>
        )}
        {foraDoCatalogo.length > 0 ? (
          <p className="editor-analise__frase editor-tom-aviso" data-testid="editor-fora-do-catalogo">
            Legalidade desconhecida de {foraDoCatalogo.length} carta(s) fora do catálogo:{' '}
            {foraDoCatalogo
              .slice(0, NOMES_FORA_CITADOS)
              .map((e) => e.carta.nome)
              .join(', ')}
            {foraDoCatalogo.length > NOMES_FORA_CITADOS ? ` e mais ${foraDoCatalogo.length - NOMES_FORA_CITADOS}` : ''}.
            Não reprova o baralho; confira você.
          </p>
        ) : null}
        <p className="editor-analise__rodape">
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

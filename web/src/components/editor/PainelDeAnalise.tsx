import { clsx } from 'clsx'
import { useState } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { PontosDeMana } from '../../design/moderno'
import type { Baralho } from './deckModel'
import {
  TIPOS_CONTADOS,
  TOPO_DA_CURVA,
  contagemPorTipo,
  curvaDeMana,
  custoMedio,
  tamanhoDoDeck,
} from './deckModel'
import type { RegrasDoFormato, Violacao } from './deckValidation'
import { cartasForaDoCatalogo } from './deckValidation'
import type { Cor, MetricaDeCores, PorCor } from './analiseDoBaralho'
import { cartasDaCurva, metricaDeCores, regrasNoPainel, rotuloDaDiferenca } from './analiseDoBaralho'
import { fracaoDaBarra, fracaoDoMedidor, rotuloDoGrupo } from './editorVisual'

/** Quantos nomes fora do catálogo o aviso cita antes do "e mais N". */
const NOMES_FORA_CITADOS = 6
/** Quantos nomes a legenda da curva lista antes do "e mais N". */
const NOMES_DA_COLUNA = 8

const NOME_DA_COR: Readonly<Record<Cor, string>> = {
  W: 'branco',
  U: 'azul',
  B: 'preto',
  R: 'vermelho',
  G: 'verde',
}

/** `['U','B','R']` vira "azul, preto e vermelho". */
function listaDeCores(cores: readonly Cor[]): string {
  const nomes = cores.map((cor) => NOME_DA_COR[cor])
  if (nomes.length < 2) return nomes[0] ?? 'incolor'
  return `${nomes.slice(0, -1).join(', ')} e ${nomes[nomes.length - 1]}`
}

export interface PainelDeAnaliseProps {
  baralho: Baralho
  regras: RegrasDoFormato
  violacoes: readonly Violacao[]
}

/** `--f` lido pelo CSS: a fração vira recorte (`clip-path`), não largura. */
function estiloFracao(f: number): CSSProperties {
  return { '--f': String(Math.round(f * 1000) / 1000) } as CSSProperties
}

/**
 * A Análise em três blocos: tamanho e curva; cores e tipos; regras do formato.
 *
 * Na coluna estreita os blocos empilham; com o painel expandido (pedido de
 * 04/12/2026: "a Análise fica pequena e mal dá para ver") eles se põem lado a
 * lado — dois ou três, pela largura do contêiner, não da janela. A curva cresce
 * junto, porque é o gráfico que mais se lê.
 *
 * Tamanho abre a coluna: é o único problema que aparece antes da primeira
 * carta e o único que some sozinho conforme se monta — progresso, não erro.
 * Os erros de escolha (banida, cópia demais, fora da identidade) ficam no
 * bloco de regras, cada regra do formato numa linha, conferida ou não.
 *
 * Medidor e barras crescem por `clip-path`, que roda no compositor e mantém a
 * quina arredondada.
 */
export function PainelDeAnalise({ baralho, regras, violacoes }: PainelDeAnaliseProps): ReactElement {
  const tamanho = tamanhoDoDeck(baralho)
  const alvo = Math.max(1, regras.exato ?? regras.minimo)
  const problemaDeTamanho = violacoes.find((v) => v.codigo === 'tamanho') ?? null
  const excedido = tamanho > alvo
  const cores = metricaDeCores(baralho)
  const listaDeRegras = regrasNoPainel(violacoes, regras, tamanho)
  const foraDoCatalogo = cartasForaDoCatalogo(baralho)

  return (
    <div className="editor-rolagem editor-analise__corpo">
      <div className="editor-analise__grade">
        <div className="editor-analise__bloco editor-analise__bloco--curva">
          <h3 className="editor-secao-titulo">Tamanho</h3>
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
              <div className="editor-medidor__preenchido" style={estiloFracao(fracaoDoMedidor(tamanho, alvo))} />
            </div>
            {problemaDeTamanho === null ? (
              <p className="editor-faixa editor-faixa--ok">
                <span className="editor-faixa__icone" aria-hidden="true">
                  ✓
                </span>
                tamanho válido em {regras.nome}
              </p>
            ) : (
              <p
                className={clsx('editor-faixa', excedido ? 'editor-faixa--erro' : 'editor-faixa--aviso')}
                data-testid="editor-alerta-tamanho"
              >
                <span className="editor-faixa__icone" aria-hidden="true">
                  ⚠
                </span>
                {rotuloDaDiferenca(tamanho, alvo)}
              </p>
            )}
          </div>

          <CurvaDeMana baralho={baralho} />
        </div>

        <div className="editor-analise__bloco">
          <BlocoDeCores metrica={cores} />
          <BlocoDeTipos baralho={baralho} />
        </div>

        <div className="editor-analise__bloco">
          <h3 className="editor-secao-titulo">Regras de {regras.nome}</h3>
          <ul className="editor-regras" data-testid="editor-violacoes">
            {listaDeRegras.map((regra) => (
              <li key={regra.id} className={`editor-regra editor-regra--${regra.tom}`}>
                <span className="editor-regra__icone" aria-hidden="true">
                  {regra.tom === 'ok' ? '✓' : regra.tom === 'aviso' ? '!' : '✕'}
                </span>
                <span className="editor-regra__texto">
                  <span className="sr-only">{regra.tom === 'ok' ? 'Conferida: ' : 'Problema: '}</span>
                  <b>{regra.titulo}</b>
                  {regra.detalhes.map((detalhe) => (
                    <span key={detalhe} className="editor-regra__detalhe">
                      {detalhe}
                    </span>
                  ))}
                </span>
              </li>
            ))}
          </ul>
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
            Conferência do cliente, espelhando <code>mtg-format</code>. O veredito que libera a partida é o do
            servidor, em <code>GET /api/decks</code>.
          </p>
        </div>
      </div>
    </div>
  )
}

/**
 * A curva com a legenda das cartas da coluna sob o ponteiro (ou o foco). A
 * legenda mora num lugar fixo embaixo, e não num balão: o balão tapava as
 * barras vizinhas que o olho está comparando.
 */
function CurvaDeMana({ baralho }: { baralho: Baralho }): ReactElement {
  const curva = curvaDeMana(baralho.principal)
  const nomes = cartasDaCurva(baralho.principal)
  const maior = Math.max(1, ...curva.map((c) => c.total))
  const media = custoMedio(baralho.principal)
  const [coluna, setColuna] = useState<number | null>(null)
  const emFoco = coluna === null ? null : (curva[coluna] ?? null)
  const nomesEmFoco = coluna === null ? [] : (nomes[coluna] ?? [])

  return (
    <>
      <h3 className="editor-secao-titulo">Curva de mana</h3>
      <div className="editor-curva" role="group" aria-label={descreverCurva(curva)} onMouseLeave={() => setColuna(null)}>
        {curva.map((c, i) => (
          <div
            key={c.manaValue}
            className="editor-curva__coluna"
            // Focável para o teclado chegar à legenda da coluna.
            tabIndex={0}
            aria-label={`Custo ${c.manaValue === TOPO_DA_CURVA ? '7 ou mais' : c.manaValue}: ${c.total} carta(s)`}
            onMouseEnter={() => setColuna(i)}
            onFocus={() => setColuna(i)}
            onBlur={() => setColuna(null)}
          >
            <span className="editor-curva__valor">{c.total > 0 ? c.total : ''}</span>
            {/* A barra existe mesmo em zero: a primeira carta de um custo a
                faz CRESCER do chão, em vez de surgir pronta. */}
            <div className="editor-curva__poco">
              <div className="editor-curva__barra" style={estiloFracao(fracaoDaBarra(c.total, maior))} />
              {c.total === 0 ? <div className="editor-curva__zero" /> : null}
            </div>
            <span className="editor-curva__rotulo">{c.manaValue === TOPO_DA_CURVA ? `${TOPO_DA_CURVA}+` : c.manaValue}</span>
          </div>
        ))}
      </div>
      <p className="editor-analise__nota editor-curva__legenda" aria-live="polite">
        {emFoco === null ? (
          <>
            custo médio <span className="mod-numero">{media.toFixed(2).replace('.', ',')}</span>, sem terrenos. Passe o
            mouse numa barra para ver as cartas.
          </>
        ) : (
          <>
            <b>
              Custo {emFoco.manaValue === TOPO_DA_CURVA ? '7 ou mais' : emFoco.manaValue}: {emFoco.total} carta(s)
            </b>
            {nomesEmFoco.length > 0 ? ` — ${nomesEmFoco.slice(0, NOMES_DA_COLUNA).join(', ')}` : ''}
            {nomesEmFoco.length > NOMES_DA_COLUNA ? ` e mais ${nomesEmFoco.length - NOMES_DA_COLUNA}` : ''}
          </>
        )}
      </p>
    </>
  )
}

/**
 * Identidade, e as duas barras que se comparam: quanto do custo é de cada cor
 * e quantos terrenos geram cada cor. Barra de baixo bem menor que a de cima é
 * terreno faltando daquela cor.
 */
function BlocoDeCores({ metrica }: { metrica: MetricaDeCores }): ReactElement {
  const { cores } = metrica
  const semDadosDeTerreno = metrica.terrenos > 0 && metrica.terrenosSemDados === metrica.terrenos
  const pct = (valor: number): string =>
    metrica.totalDeSimbolos === 0 ? '0%' : `${Math.round((100 * valor) / metrica.totalDeSimbolos)}%`

  return (
    <>
      <h3 className="editor-secao-titulo">Cores</h3>
      {cores.length === 0 ? (
        <p className="editor-analise__nota">Incolor: nada a comparar.</p>
      ) : (
        <div className="editor-analise-cores">
          <p className="editor-identidade">
            <PontosDeMana cores={cores} tamanho={18} />
            <span className="editor-analise__nota">
              {metrica.daIdentidadeDoComandante ? 'identidade do comandante' : 'cores do baralho'}: {listaDeCores(cores)}
            </span>
          </p>
          <BarraDeCores
            titulo="Símbolos nos custos"
            cores={cores}
            valores={metrica.simbolos}
            formatar={pct}
            sufixo=""
          />
          {semDadosDeTerreno ? (
            <p className="editor-analise__nota">
              Os terrenos deste baralho não trazem o texto de regras: sem ele não dá para dizer que cor cada um gera.
            </p>
          ) : (
            <BarraDeCores
              titulo="Terrenos que geram a cor"
              cores={cores}
              valores={metrica.fontes}
              formatar={String}
              sufixo={` de ${metrica.terrenos}`}
            />
          )}
          <p className="editor-analise__nota">
            Se a barra de baixo de uma cor for bem menor que a de cima, faltam terrenos dessa cor.
            {metrica.semUso.length > 0 ? ` O baralho não usa o ${listaDeCores(metrica.semUso)} que a identidade permite.` : ''}
            {metrica.terrenosSemDados > 0 && !semDadosDeTerreno
              ? ` ${metrica.terrenosSemDados} terreno(s) sem texto ficaram fora da conta.`
              : ''}
          </p>
        </div>
      )}
    </>
  )
}

interface BarraDeCoresProps {
  titulo: string
  cores: readonly Cor[]
  valores: PorCor
  formatar: (valor: number) => string
  sufixo: string
}

function BarraDeCores({ titulo, cores, valores, formatar, sufixo }: BarraDeCoresProps): ReactElement {
  const descricao = cores.map((cor) => `${NOME_DA_COR[cor]} ${formatar(valores[cor])}`).join(', ')
  const soma = cores.reduce((total, cor) => total + valores[cor], 0)
  return (
    <div className="editor-barra-cor">
      <p className="editor-barra-cor__topo">
        <span>{titulo}</span>
        <span className="editor-barra-cor__valores">
          {cores.map((cor) => (
            <span key={cor}>
              <i className="editor-barra-cor__ponto" style={{ '--cor': `var(--mod-mana-${cor.toLowerCase()})` } as CSSProperties} />
              {formatar(valores[cor])}
            </span>
          ))}
          {sufixo}
        </span>
      </p>
      <div className="editor-barra-cor__trilho" role="img" aria-label={`${titulo}: ${descricao}${sufixo}`}>
        {soma === 0
          ? null
          : cores
              .filter((cor) => valores[cor] > 0)
              .map((cor) => (
                <span
                  key={cor}
                  className="editor-barra-cor__parte"
                  style={{ '--cor': `var(--mod-mana-${cor.toLowerCase()})`, flexGrow: valores[cor] } as CSSProperties}
                />
              ))}
      </div>
    </div>
  )
}

function BlocoDeTipos({ baralho }: { baralho: Baralho }): ReactElement {
  const tipos = contagemPorTipo(baralho.principal)
  const presentes = TIPOS_CONTADOS.filter((tipo) => tipos[tipo] > 0)
  const maior = Math.max(1, ...presentes.map((tipo) => tipos[tipo]))
  return (
    <>
      <h3 className="editor-secao-titulo">Tipos</h3>
      {presentes.length === 0 ? (
        <p className="editor-analise__nota">nada no deck ainda</p>
      ) : (
        <dl className="editor-tipos">
          {presentes.map((tipo) => (
            <div key={tipo} className="editor-tipos__linha">
              <dt>{rotuloDoGrupo(tipo)}</dt>
              <dd className="editor-tipos__trilho" aria-hidden="true">
                <div className="editor-tipos__barra" style={estiloFracao(tipos[tipo] / maior)} />
              </dd>
              <dd className="editor-tipos__valor mod-numero">{tipos[tipo]}</dd>
            </div>
          ))}
        </dl>
      )}
    </>
  )
}

/** A curva também precisa existir para quem lê por leitor de tela. */
function descreverCurva(curva: readonly { manaValue: number; total: number }[]): string {
  const partes = curva
    .filter((c) => c.total > 0)
    .map((c) => `${c.manaValue === TOPO_DA_CURVA ? '7 ou mais' : c.manaValue}: ${c.total}`)
  return partes.length === 0 ? 'curva vazia' : `curva de mana — ${partes.join(', ')}`
}

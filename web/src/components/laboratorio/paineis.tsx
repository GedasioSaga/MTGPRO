/**
 * Os painéis do miolo do Laboratório: a rodada, a taxa de vitória e as seções
 * de estatística, na ordem e com os textos do protótipo aprovado (02/12/2026).
 */
import { clsx } from 'clsx'
import { createContext, useContext, useMemo, useState } from 'react'
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { Botao, PainelVidro, Pilula, Seletor, estiloCascata } from '../../design/moderno'
import { useCardArtUrl } from '../card/artLookup'
import type { EfeitoCedo, EstatisticaDeCarta, Estatisticas, OponenteDaMesa, Veredito } from './estatisticas'
import { MINIMO_POR_LADO, TURNO_CEDO, VEREDITOS, gruposDeCartas, meiaFaixaCom, melhorEPiorMao, piorOponente, wilson } from './estatisticas'
import type { RodadaGuardada, VersaoGuardada } from './historicoLab'
import { totaisDaVersao } from './historicoLab'
import type { Vaga } from './rodadaNaTela'
import {
  ROTULO_DO_MOTIVO,
  dataCurta,
  dec1,
  duracaoTexto,
  minutosQueFaltam,
  motivoNaFrase,
  pct,
  plural,
  quandoTexto,
  rotuloDaVaga,
} from './rodadaNaTela'
import type { GrupoDeOponentes } from './sorteio'
import { PARTIDAS_POR_RODADA } from './sorteio'
import { linhasDaMudanca } from './versaoDoBaralho'
import {
  BarrasDeMao,
  CurvaDeMana,
  EixoDoHistorico,
  FaixaDoHistorico,
  IconeAlerta,
  IconeCuidado,
  IconeOrdem,
  PontosDeTurno,
  ReguaDaTaxa,
} from './graficos'

// ---------------------------------------------------------------------------
// Retratos
// ---------------------------------------------------------------------------

export interface ContextoDoLab {
  /** A arte da capa do baralho do oponente, quando ele ainda existe no Editor. */
  arteDe: (o: OponenteDaMesa) => string | null
  /** A arte de uma carta do baralho em teste, pelo nome da tabela (`artesDoBaralho.ts`). */
  arteDaCarta: (nome: string) => string | null
  arteDoTeste: string | null
  nomeDoTeste: string
  /** O nome curto do comandante em teste ("Krenko"). */
  comandanteCurto: string
}

const ContextoDoLabReact = createContext<ContextoDoLab>({
  arteDe: () => null,
  arteDaCarta: () => null,
  arteDoTeste: null,
  nomeDoTeste: '',
  comandanteCurto: '',
})

export function ProvedorDoLab({ valor, children }: { valor: ContextoDoLab; children: ReactNode }): ReactElement {
  return <ContextoDoLabReact.Provider value={valor}>{children}</ContextoDoLabReact.Provider>
}

function useLab(): ContextoDoLab {
  return useContext(ContextoDoLabReact)
}

function inicial(nome: string): string {
  return (nome.trim().charAt(0) || '?').toUpperCase()
}

export function Retrato({ arte, nome, grande = false, voce = false }: { arte: string | null; nome: string; grande?: boolean; voce?: boolean }): ReactElement {
  // JSON.stringify escapa aspas: a URL vem do armazenamento local e não entra crua no CSS.
  const estilo: CSSProperties | undefined = arte === null ? undefined : { backgroundImage: `url(${JSON.stringify(arte)})` }
  return (
    <span className={clsx('lab-retrato', grande && 'lab-retrato--grande', voce && 'lab-retrato--voce')} style={estilo} aria-hidden="true">
      {arte === null ? inicial(nome) : null}
    </span>
  )
}

function Mesa({ oponentes }: { oponentes: readonly OponenteDaMesa[] }): ReactElement {
  const { arteDe } = useLab()
  return (
    <span className="lab-mesa">
      {oponentes.map((o, i) => (
        <span key={`${o.id ?? o.nome}-${i}`} className="lab-mesa__item">
          <Retrato arte={arteDe(o)} nome={o.nome} />
          {o.nome}
        </span>
      ))}
    </span>
  )
}

// ---------------------------------------------------------------------------
// Rodada
// ---------------------------------------------------------------------------

function detalheDaVaga(v: Vaga | null, rodando: boolean): ReactNode {
  if (v === null) {
    return rodando
      ? 'Escolha uma partida para ver quem estava na mesa e como ela acabou.'
      : 'Escolha uma partida para ver quem estava na mesa e como ela acabou. A tecla Tab passa por elas em ordem.'
  }
  const titulo = <strong>Partida {v.numero}</strong>
  const refaz = v.substitutaDe !== null ? ` Refaz a partida ${v.substitutaDe + 1}.` : ''
  const mesa = v.oponentes.length > 0 ? (
    <>
      {' '}Mesa: <Mesa oponentes={v.oponentes} />
    </>
  ) : null
  const em = v.duracaoMs === null ? '' : `, em ${duracaoTexto(v.duracaoMs)}`
  const p = v.partida
  switch (v.estado) {
    case 'v':
      return <>{titulo} Venceu no turno {v.turno}{em}.{refaz}{mesa}</>
    case 'd': {
      const quem = p !== null && p.vencedor !== null ? p.oponentes[p.vencedor]?.nome ?? null : null
      const como = p?.motivo ? motivoNaFrase(p.motivo, quem) : 'saiu da mesa'
      return (
        <>
          {titulo} Perdeu no turno {v.turno} ({como}).{quem !== null ? ` Venceu ${quem}.` : ''}{refaz}{mesa}
        </>
      )
    }
    case 'e':
      return <>{titulo} Empatou no turno {v.turno}: ninguém venceu.{refaz}{mesa}</>
    case 'f':
      return <>{titulo} Falhou{v.turno !== null ? ` no turno ${v.turno}` : ''}: {v.erro ?? 'o servidor não disse o motivo'}.{mesa}</>
    case 'j':
      return <>{titulo} Jogando agora{v.turno !== null ? `, turno ${v.turno}` : ''}.{refaz}{mesa}</>
    case 'q':
      return <>{titulo} Na fila.{refaz}{mesa}</>
    case 'x':
      return <>{titulo} Não foi jogada: a rodada parou antes.{mesa}</>
  }
}

/** Erro curto cabe na frase; longo ou com várias linhas abre em "Ver registro". */
const ERRO_CURTO = 160

function AlertaDeFalha({ vaga, substituta, rodando }: { vaga: Vaga; substituta: Vaga | null; rodando: boolean }): ReactElement {
  const [aberto, setAberto] = useState(false)
  const erro = vaga.erro ?? 'o servidor não disse o motivo'
  const longo = erro.length > ERRO_CURTO || erro.includes('\n')
  const frase = longo ? `${erro.split('\n')[0].slice(0, ERRO_CURTO).trim()}…` : erro
  const registroId = `lab-registro-${vaga.indice}`
  let seguimento: string
  if (substituta !== null) seguimento = `A partida ${substituta.numero} refaz a mesma mesa para fechar ${PARTIDAS_POR_RODADA}.`
  else if (rodando) seguimento = `A rodada segue com as outras e, no fim, o servidor joga a mesma mesa de novo para fechar ${PARTIDAS_POR_RODADA}.`
  else seguimento = ''
  return (
    <div className="lab-alerta" role="alert">
      <IconeAlerta />
      <p className="lab-alerta__texto">
        <strong>A partida {vaga.numero} falhou{vaga.turno !== null ? ` no turno ${vaga.turno}` : ''}:</strong> {frase}. {seguimento} Essa partida fica
        fora das estatísticas.
      </p>
      {longo ? (
        <Botao variante="fantasma" tamanho="compacto" className="lab-alerta__acao" aria-expanded={aberto} aria-controls={registroId} onClick={() => setAberto((a) => !a)}>
          {aberto ? 'Esconder registro' : 'Ver registro'}
        </Botao>
      ) : (
        <span />
      )}
      {longo && aberto ? (
        <pre className="lab-registro" id={registroId}>
          {erro}
        </pre>
      ) : null}
    </div>
  )
}

function AoVivo({ vaga }: { vaga: Vaga }): ReactElement {
  const { arteDe, arteDoTeste, nomeDoTeste } = useLab()
  const posicao = vaga.partida?.posicao ?? null
  const assentos: { chave: string; nome: string; arte: string | null; voce: boolean }[] = vaga.oponentes.map((o, i) => ({
    chave: `${o.id ?? o.nome}-${i}`,
    nome: o.nome,
    arte: arteDe(o),
    voce: false,
  }))
  assentos.splice(Math.min(posicao ?? 0, assentos.length), 0, { chave: 'voce', nome: 'Você', arte: arteDoTeste, voce: true })
  return (
    <article className="lab-vivo" aria-label={`Partida ${vaga.numero}, jogando`}>
      <div className="lab-vivo__topo">
        <strong>Partida {vaga.numero}</strong>
        {vaga.duracaoMs !== null ? <span>começou há {duracaoTexto(vaga.duracaoMs)}</span> : null}
        {vaga.turno !== null ? <span className="lab-vivo__turno">Turno {vaga.turno}</span> : null}
      </div>
      <ul className="lab-assentos">
        {assentos.map((a) => (
          <li key={a.chave} className="lab-assento">
            <Retrato arte={a.arte} nome={a.voce ? nomeDoTeste : a.nome} grande voce={a.voce} />
            <span className="lab-assento__nome">{a.nome}</span>
          </li>
        ))}
      </ul>
    </article>
  )
}

export interface PainelDaRodadaProps {
  rodada: RodadaGuardada
  vagas: readonly Vaga[]
  rodando: boolean
  semContato: boolean
  agora: Date
  /** Duração média guardada no histórico, para o "faltam" antes da primeira partida terminar. */
  mediaGuardadaMs: number | null
  cascata: number
}

export function PainelDaRodada({ rodada, vagas, rodando, semContato, agora, mediaGuardadaMs, cascata }: PainelDaRodadaProps): ReactElement {
  const [escolhida, setEscolhida] = useState<number | null>(null)
  const [sob, setSob] = useState<number | null>(null)
  const validas = vagas.filter((v) => v.partida !== null).length
  const falhas = vagas.filter((v) => v.estado === 'f')
  const total = rodada.total
  const duracao = rodada.terminadaEm === null ? null : new Date(rodada.terminadaEm).getTime() - new Date(rodada.iniciadaEm).getTime()
  const emQuanto = duracao !== null && duracao > 0 ? `, em ${duracaoTexto(duracao)}` : ''

  let pilula: ReactElement
  let meta: string
  if (rodando) {
    const falta = minutosQueFaltam(vagas, { agoraMs: agora.getTime(), iniciadaEm: rodada.iniciadaEm, mediaGuardadaMs })
    pilula = <Pilula tom="ciano" ponto>Rodando</Pilula>
    meta = `${validas} de ${total} partidas terminadas. ${falta > 0 ? `Faltam uns ${falta} min.` : 'Fechando a rodada.'}`
  } else if (rodada.estado === 'cancelada') {
    pilula = <Pilula>Cancelada</Pilula>
    meta = `${validas} de ${total} partidas${emQuanto}.`
  } else if (rodada.estado === 'perdida' || rodada.estado === 'erro') {
    pilula = <Pilula tom="derrota">Interrompida</Pilula>
    meta = `${validas} de ${total} partidas guardadas.`
  } else {
    pilula = <Pilula tom="sucesso">Concluída</Pilula>
    const quando = rodada.terminadaEm === null ? '' : ` ${quandoTexto(rodada.terminadaEm, agora)}.`
    meta = falhas.length > 0
      ? `${validas} partidas válidas e ${falhas.length} que ${plural(falhas.length, 'falhou', 'falharam')}${emQuanto}.${quando}`
      : `${validas} partidas${emQuanto}.${quando}`
  }

  const mostrada = sob ?? escolhida
  const vagaMostrada = mostrada === null ? null : vagas.find((v) => v.indice === mostrada) ?? null
  const jogando = vagas.filter((v) => v.estado === 'j')
  const tem = (e: Vaga['estado']): boolean => vagas.some((v) => v.estado === e)

  return (
    <PainelVidro elemento="section" item className="lab-painel mod-entrada" style={estiloCascata(cascata)} aria-labelledby="lab-h-rodada">
      <div className="lab-cabeca">
        <h2 className="lab-cabeca__titulo" id="lab-h-rodada">Rodada</h2>
        {pilula}
        <span className="lab-cabeca__meta">{meta}</span>
      </div>
      <ul className="lab-fileira" aria-label={`As ${vagas.length} partidas da rodada`}>
        {vagas.map((v) => (
          <li key={v.indice}>
            <button
              type="button"
              className="lab-slot"
              data-r={v.estado}
              aria-pressed={escolhida === v.indice}
              aria-label={rotuloDaVaga(v)}
              onClick={() => setEscolhida((e) => (e === v.indice ? null : v.indice))}
              onPointerEnter={() => setSob(v.indice)}
              onPointerLeave={() => setSob(null)}
              onFocus={() => setSob(v.indice)}
              onBlur={() => setSob(null)}
            >
              {v.estado === 'f' ? '!' : v.estado === 'j' ? '' : v.numero}
            </button>
          </li>
        ))}
      </ul>
      <div className="lab-chaves" aria-hidden="true">
        <span className="lab-chave"><span className="lab-chave__marca" data-r="v" />Venceu</span>
        <span className="lab-chave"><span className="lab-chave__marca" data-r="d" />Perdeu</span>
        {tem('e') ? <span className="lab-chave"><span className="lab-chave__marca" data-r="e" />Empatou</span> : null}
        {rodando ? (
          <>
            <span className="lab-chave"><span className="lab-chave__marca" data-r="j" />Jogando agora</span>
            <span className="lab-chave"><span className="lab-chave__marca" />Na fila</span>
          </>
        ) : null}
        {falhas.length > 0 ? <span className="lab-chave"><span className="lab-chave__marca" data-r="f" />Falhou</span> : null}
        {tem('x') ? <span className="lab-chave"><span className="lab-chave__marca" data-r="x" />Não jogada</span> : null}
      </div>
      <div className="lab-detalhe" aria-live="polite">{detalheDaVaga(vagaMostrada, rodando)}</div>
      {jogando.length > 0 ? (
        <div className="lab-vivos">
          {jogando.map((v) => (
            <AoVivo key={v.indice} vaga={v} />
          ))}
        </div>
      ) : null}
      {falhas.map((v) => (
        <AlertaDeFalha key={v.indice} vaga={v} substituta={vagas.find((o) => o.substitutaDe === v.indice) ?? null} rodando={rodando} />
      ))}
      {semContato ? (
        <p className="lab-contato" role="status">
          <IconeCuidado />
          Sem resposta do servidor há alguns segundos. A rodada continua lá; a tela tenta de novo a cada 2 s.
        </p>
      ) : null}
    </PainelVidro>
  )
}

// ---------------------------------------------------------------------------
// Taxa de vitória
// ---------------------------------------------------------------------------

export function PainelDaTaxa({ s, parcial, cascata }: { s: Estatisticas; parcial: boolean; cascata: number }): ReactElement {
  const [lo, hi] = s.faixa
  let leitura: ReactNode
  if (s.leitura === 'acima') leitura = <><strong>Vence mais que o acaso.</strong> Mesmo a ponta de baixo da faixa ({pct(lo)}) passa dos 25% de uma mesa de quatro.</>
  else if (s.leitura === 'abaixo') leitura = <><strong>Vence menos que o acaso.</strong> Mesmo a ponta de cima da faixa ({pct(hi)}) fica abaixo dos 25% de uma mesa de quatro.</>
  else leitura = <><strong>Ainda não dá para dizer se vence mais que o acaso.</strong> A faixa vai de {pct(lo)} a {pct(hi)} e inclui os 25% que cada jogador tem numa mesa de quatro.</>
  const alvo = Math.max(80, s.n + 40)
  return (
    <PainelVidro elemento="section" item className="lab-painel mod-entrada" style={estiloCascata(cascata)} aria-labelledby="lab-h-taxa">
      <div className="lab-cabeca">
        <h2 className="lab-cabeca__titulo" id="lab-h-taxa">Taxa de vitória</h2>
        {parcial ? <Pilula tom="ciano">Parcial</Pilula> : null}
      </div>
      <div className="lab-taxa">
        <div>
          <div className="lab-taxa__numero">{pct(s.taxa)}</div>
          <p className="lab-taxa__de">
            {s.vitorias} {plural(s.vitorias, 'vitória', 'vitórias')} em {s.n} {plural(s.n, 'partida', 'partidas')}
            {s.empates > 0 ? `, ${s.empates} ${plural(s.empates, 'empate', 'empates')}` : ''}
          </p>
        </div>
        <ReguaDaTaxa vitorias={s.vitorias} n={s.n} />
        <div className="lab-taxa__explica">
          <p className="lab-leitura">{leitura}</p>
          <p className="lab-nota">
            A faixa é o intervalo de Wilson de 95%: a taxa verdadeira do baralho deve estar dentro dela. Com poucas partidas a sorte pesa e a
            faixa é larga; com {alvo} partidas ela cairia para uns {Math.round(meiaFaixaCom(alvo, s.taxa) * 100)} pontos para cada lado.
          </p>
        </div>
      </div>
    </PainelVidro>
  )
}

export function AvisoParcial({ s, desta, cascata }: { s: Estatisticas; desta: number; cascata: number }): ReactElement {
  const anteriores = s.n - desta
  return (
    <p className="lab-aviso-parcial mod-entrada" style={estiloCascata(cascata)}>
      <Pilula tom="ciano">Parcial</Pilula>
      {anteriores > 0
        ? `Números com ${s.n} partidas: ${anteriores} de rodadas anteriores desta versão e ${desta} de ${PARTIDAS_POR_RODADA} desta. Eles ainda mudam até o fim.`
        : `Números com ${desta} de ${PARTIDAS_POR_RODADA} partidas. Eles ainda mudam bastante até o fim.`}
    </p>
  )
}

// ---------------------------------------------------------------------------
// Seções
// ---------------------------------------------------------------------------

function Secao({ id, titulo, cheia = false, cascata, children }: { id: string; titulo?: string; cheia?: boolean; cascata: number; children: ReactNode }): ReactElement {
  return (
    <PainelVidro elemento="section" item className={clsx('lab-painel mod-entrada', cheia && 'lab-cheia')} style={estiloCascata(cascata)} aria-labelledby={id}>
      {titulo !== undefined ? <h2 className="lab-cabeca__titulo" id={id}>{titulo}</h2> : null}
      {children}
    </PainelVidro>
  )
}

export function PainelDosTurnos({ s, cascata }: { s: Estatisticas; cascata: number }): ReactElement {
  const derrota = s.turnoMedioDerrota === null ? null : `Quando perde, sai da mesa por volta do turno ${dec1(s.turnoMedioDerrota)}.`
  return (
    <Secao id="lab-h-turnos" titulo="Em que turno acaba" cascata={cascata}>
      <p className="lab-leitura">
        {s.turnoMedioVitoria !== null ? (
          <>Vence no turno <strong>{dec1(s.turnoMedioVitoria)}</strong> em média. {derrota}</>
        ) : (
          <>Ainda sem vitória. {derrota}</>
        )}
      </p>
      <PontosDeTurno pontos={s.pontosDeTurno} mediaVitoria={s.turnoMedioVitoria} />
    </Secao>
  )
}

export function PainelDaMao({ s, cascata }: { s: Estatisticas; cascata: number }): ReactElement {
  const comparacao = melhorEPiorMao(s.maos)
  const [sem, um, dois, tres] = s.mulligans
  return (
    <Secao id="lab-h-mao" titulo="Mão inicial e mulligan" cascata={cascata}>
      <p className="lab-leitura">
        {comparacao === null ? (
          'Ainda há poucas mãos por número de terrenos para comparar.'
        ) : (
          <>
            Mãos com{' '}
            <strong>
              {comparacao.melhor.terrenos} {plural(comparacao.melhor.terrenos, 'terreno', 'terrenos')} venceram {comparacao.melhor.vitorias} de{' '}
              {comparacao.melhor.n}
            </strong>
            ; com {comparacao.pior.terrenos}, {comparacao.pior.vitorias} de {comparacao.pior.n}.
          </>
        )}
      </p>
      <div className="lab-numeros">
        <span>
          <span className="lab-numero">{dec1(s.mulliganMedio)}</span>
          <span className="lab-numero-rotulo">mulligan por partida</span>
        </span>
        <span className="lab-quebra">
          Sem mulligan em {sem}, um em {um}, dois em {dois}
          {tres > 0 ? `, três ou mais em ${tres}` : ''}
        </span>
      </div>
      <BarrasDeMao maos={s.maos} />
    </Secao>
  )
}

export function PainelDasDerrotas({ s, cascata }: { s: Estatisticas; cascata: number }): ReactElement {
  const { arteDe } = useLab()
  if (s.derrotas === 0) {
    return (
      <Secao id="lab-h-derrotas" titulo="Como e para quem perde" cheia cascata={cascata}>
        <p className="lab-leitura">Nenhuma derrota até agora.</p>
      </Secao>
    )
  }
  const principal = s.motivos[0]
  const pior = piorOponente(s.oponentes)
  return (
    <Secao id="lab-h-derrotas" titulo="Como e para quem perde" cheia cascata={cascata}>
      <p className="lab-leitura">
        {ROTULO_DO_MOTIVO[principal.motivo]} em{' '}
        <strong>
          {principal.n} {plural(s.derrotas, 'da', 'das')} {s.derrotas}
        </strong>{' '}
        {plural(s.derrotas, 'derrota', 'derrotas')}.
        {pior !== null && pior.venceu > 0
          ? ` ${pior.nome} venceu ${pior.venceu} ${plural(pior.mesas, 'da', 'das')} ${pior.mesas} ${plural(pior.mesas, 'mesa', 'mesas')} em que estava com você.`
          : ''}
      </p>
      <div className="lab-duas">
        <div>
          <h3 className="lab-sub">Como saiu da mesa</h3>
          <ul className="lab-medidores">
            {s.motivos.map((m) => (
              <li key={m.motivo} data-zero={m.n === 0 ? '' : undefined}>
                <span className="lab-medidor__nome"><span>{ROTULO_DO_MOTIVO[m.motivo]}</span></span>
                <span className="lab-medidor__trilho">
                  <span className="lab-medidor__cheio lab-medidor__cheio--forte" style={{ width: `${(m.n / s.derrotas) * 100}%` }} />
                </span>
                <span className="lab-medidor__fig">{m.n === 0 ? 'nenhuma' : `${m.n} de ${s.derrotas}`}</span>
              </li>
            ))}
          </ul>
        </div>
        <div>
          <h3 className="lab-sub">Quem venceu</h3>
          <p className="lab-nota">Por mesa em que o oponente estava, porque o sorteio põe uns mais vezes que outros.</p>
          <ul className="lab-medidores">
            {s.oponentes.map((o) => (
              <li key={o.chave} data-zero={o.venceu === 0 ? '' : undefined}>
                <span className="lab-medidor__nome">
                  <Retrato arte={arteDe(o)} nome={o.nome} />
                  <span>{o.nome}</span>
                </span>
                <span className="lab-medidor__trilho">
                  <span className="lab-medidor__cheio" style={{ width: `${(o.venceu / o.mesas) * 100}%` }} />
                </span>
                <span className="lab-medidor__fig">{o.venceu} de {o.mesas} {plural(o.mesas, 'mesa', 'mesas')}</span>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </Secao>
  )
}

// ---------------------------------------------------------------------------
// Cartas
// ---------------------------------------------------------------------------

type Coluna = 'nome' | 'naMao' | 'uso' | 'efeito' | 'veredito'
type Filtro = 'todas' | 'marcadas'

const COLUNAS: readonly { col: Coluna; rotulo: string }[] = [
  { col: 'nome', rotulo: 'Carta' },
  { col: 'naMao', rotulo: 'Na mão' },
  { col: 'uso', rotulo: 'Uso' },
  { col: 'efeito', rotulo: 'Efeito cedo' },
  { col: 'veredito', rotulo: 'Veredito' },
]

/** Linhas que a tabela mostra antes de "Mostrar as N cartas". */
const LINHAS_INICIAIS = 12
/**
 * A régua do efeito vai de −100 a +100 pontos, a escala inteira de uma
 * diferença de taxas: com poucas partidas a faixa passa fácil de ±60, e
 * cortar ali colaria o ponto na borda.
 */
const EFEITO_MAXIMO = 100

/** O valor de cada coluna para ordenar; `null` vai para o fim nos dois sentidos. */
function valorDaColuna(c: EstatisticaDeCarta, col: Coluna): string | number | null {
  switch (col) {
    case 'nome':
      return c.nome
    case 'naMao':
      return c.naMao
    case 'uso':
      return c.taxaDeUso
    case 'efeito':
      return c.efeito?.pp ?? null
    case 'veredito':
      return VEREDITOS.indexOf(c.veredito)
  }
}

function ordenar(cartas: readonly EstatisticaDeCarta[], col: Coluna, dir: 'asc' | 'desc'): EstatisticaDeCarta[] {
  return cartas.slice().sort((a, b) => {
    const va = valorDaColuna(a, col)
    const vb = valorDaColuna(b, col)
    if (va === null && vb === null) return a.nome.localeCompare(b.nome, 'pt')
    if (va === null) return 1
    if (vb === null) return -1
    const base = typeof va === 'string' && typeof vb === 'string' ? va.localeCompare(vb, 'pt') : (va as number) - (vb as number)
    return (dir === 'asc' ? base : -base) || b.naMao - a.naMao || a.nome.localeCompare(b.nome, 'pt')
  })
}

/** Pontos com sinal, como a tabela os escreve: "+12", "−20", "0". */
function pontos(v: number): string {
  const sinal = v > 0.5 ? '+' : v < -0.5 ? '−' : ''
  return `${sinal}${Math.abs(Math.round(v))}`
}

function faixaTexto(e: EfeitoCedo): string {
  return `${pontos(e.de)} a ${pontos(e.ate)}`
}

/** A cor do efeito: só quando a faixa inteira fica de um lado do zero. */
function ladoDoEfeito(e: EfeitoCedo): 'pos' | 'neg' | 'nenhum' {
  if (e.de > 0) return 'pos'
  if (e.ate < 0) return 'neg'
  return 'nenhum'
}

/**
 * A faixa provável do efeito contra o zero: um traço do começo ao fim da
 * faixa e o ponto no efeito medido. A linha do zero cai no mesmo lugar em
 * toda linha, então a coluna inteira se lê como uma régua só.
 */
function FaixaDoEfeito({ efeito }: { efeito: EfeitoCedo }): ReactElement {
  const largura = 88
  const meio = largura / 2
  const raio = 4
  const escala = (meio - raio - 1) / EFEITO_MAXIMO
  const x = (v: number): number => meio + Math.max(-EFEITO_MAXIMO, Math.min(EFEITO_MAXIMO, v)) * escala
  const lado = ladoDoEfeito(efeito)
  return (
    <svg className="lab-efeito__faixa" data-lado={lado} width={largura} height={14} aria-hidden="true">
      <line className="g-ref" x1={meio} x2={meio} y1={0} y2={14} />
      <line className="lab-efeito__traco" x1={x(efeito.de)} x2={x(efeito.ate)} y1={7} y2={7} />
      <circle className="lab-efeito__ponto" cx={x(efeito.pp)} cy={7} r={raio} />
    </svg>
  )
}

function CelulaDoEfeito({ efeito }: { efeito: EfeitoCedo | null }): ReactElement {
  if (efeito === null) return <span className="lab-vazio-cel">—</span>
  return (
    <span className="lab-efeito">
      <span className="lab-efeito__num">
        {pontos(efeito.pp)} pp<small>{faixaTexto(efeito)}</small>
      </span>
      <FaixaDoEfeito efeito={efeito} />
    </span>
  )
}

const ROTULO_DO_VEREDITO: Record<Exclude<Veredito, 'sem-sinal'>, string> = {
  'ia-nao-joga': 'IA não joga',
  presa: 'presa na mão',
  pesa: 'pesa contra',
  ajuda: 'ajuda',
}

function SeloDoVeredito({ veredito }: { veredito: Veredito }): ReactElement {
  if (veredito === 'sem-sinal') return <span className="lab-sem-sinal">sem sinal</span>
  const negativo = veredito === 'presa' || veredito === 'pesa'
  return (
    <Pilula tom={veredito === 'ajuda' ? 'ciano' : 'neutro'} className={clsx('lab-selo', negativo && 'lab-pilula-corte')}>
      {ROTULO_DO_VEREDITO[veredito]}
    </Pilula>
  )
}

/**
 * A miniatura da arte na tabela de cartas, no molde da lista do Editor
 * (`.editor-mini`): quem montou o baralho acha a carta pela arte antes de ler
 * o nome. A caixa tem tamanho fixo, então a imagem chegando não mexe na linha.
 *
 * A arte vem do baralho em teste. Só a carta que chegou sem ela (baralho
 * antigo, carta fora do catálogo) vai pelo nome ao lote de `/api/cards/lookup`
 * (`useCardArtUrl`), que junta as linhas numa requisição só. Sem arte nenhuma,
 * ou imagem que não carregou, a caixa fica vazia.
 */
function MiniaturaDaCarta({ nome }: { nome: string }): ReactElement {
  const { arteDaCarta } = useLab()
  const doBaralho = arteDaCarta(nome)
  const porNome = useCardArtUrl({ artKey: doBaralho === null ? nome : null, name: null })
  const arte = doBaralho ?? porNome
  // Guarda a URL que falhou, não um booleano: arte nova tenta de novo sozinha.
  const [falhou, setFalhou] = useState<string | null>(null)
  if (arte === null || arte === falhou) return <span className="lab-mini lab-mini--vazia" aria-hidden="true" />
  return <img src={arte} alt="" loading="lazy" decoding="async" className="lab-mini" onError={() => setFalhou(arte)} />
}

/** Uma carta citada na recomendação: a arte, o nome e o número que a pôs ali. */
function CartaCitada({ c, children }: { c: EstatisticaDeCarta; children: ReactNode }): ReactElement {
  return (
    <li className="lab-citada">
      <MiniaturaDaCarta nome={c.nome} />
      <span className="lab-citada__texto">
        <span className="lab-carta__nome">{c.nome}</span>
        <span className="lab-citada__fig">{children}</span>
      </span>
    </li>
  )
}

interface GrupoDaRecomendacaoProps {
  tipo: Exclude<Veredito, 'sem-sinal'>
  titulo: string
  explica: string
  cartas: readonly EstatisticaDeCarta[]
  figura: (c: EstatisticaDeCarta) => string
}

/** Um grupo do painel de recomendação; sem carta, nem aparece. */
function GrupoDaRecomendacao({ tipo, titulo, explica, cartas, figura }: GrupoDaRecomendacaoProps): ReactElement | null {
  if (cartas.length === 0) return null
  return (
    <div className="lab-rec__grupo" data-tipo={tipo}>
      <h3 className="lab-sub">{titulo}</h3>
      <p className="lab-nota">{explica}</p>
      <ul className="lab-rec__cartas">
        {cartas.map((c) => (
          <CartaCitada key={c.nome} c={c}>{figura(c)}</CartaCitada>
        ))}
      </ul>
    </div>
  )
}

function efeitoEmPontos(c: EstatisticaDeCarta): string {
  return c.efeito === null ? '' : `${pontos(c.efeito.pp)} pontos, faixa de ${faixaTexto(c.efeito)}`
}

/**
 * A última linha da recomendação, honesta sobre o que ainda não dá para
 * dizer: quantas cartas estão sem sinal e de que tamanho um efeito precisa
 * ser para aparecer com as partidas de agora.
 */
function rodapeDaRecomendacao(s: Estatisticas, semSinal: number): string {
  if (s.partidasComTurno === 0) {
    const quais = s.partidasComIa === 0 ? ' e quais cartas a IA do Forge não joga' : ''
    const partidas = s.n === 1 ? 'A partida desta versão é' : `As ${s.n} partidas desta versão são`
    return `${partidas} de antes de o MTGPRO anotar em que turno cada carta chega à mão${quais}. Sem isso não dá para medir se uma carta pesa contra ou ajuda; a próxima rodada desta versão já conta.`
  }
  const frases: string[] = []
  if (semSinal > 0) frases.push(`${semSinal} ${plural(semSinal, 'carta está', 'cartas estão')} sem sinal.`)
  const comTurno = `${s.partidasComTurno} ${plural(s.partidasComTurno, 'partida', 'partidas')}`
  frases.push(
    s.meiaFaixaTipica === null
      ? `Com ${comTurno} ainda não há partidas dos dois lados para comparar.`
      : `Com ${comTurno}, uma carta precisa mudar a vitória em uns ${Math.round(s.meiaFaixaTipica)} pontos, para mais ou para menos, para aparecer aqui. Mais partidas desta versão estreitam a faixa.`,
  )
  const antigas = s.n - s.partidasComTurno
  if (antigas > 0) {
    frases.push(
      `${antigas} ${plural(antigas, 'partida mais antiga não anota', 'partidas mais antigas não anotam')} o turno de cada carta e ${plural(antigas, 'fica', 'ficam')} fora dessa conta.`,
    )
  }
  return frases.join(' ')
}

/** O que fazer com as cartas, do mais certo para o menos certo. */
function Recomendacao({ s }: { s: Estatisticas }): ReactElement {
  const grupos = useMemo(() => gruposDeCartas(s.cartas), [s.cartas])
  const algum = grupos['ia-nao-joga'].length + grupos.presa.length + grupos.pesa.length + grupos.ajuda.length > 0
  return (
    <div className="lab-rec">
      {algum ? null : <p className="lab-leitura">Nenhuma carta se destaca ainda.</p>}
      <GrupoDaRecomendacao
        tipo="ia-nao-joga"
        titulo="A IA do Forge não joga estas cartas"
        explica="Nas simulações elas são cartas mortas, então o Laboratório subestima o baralho com elas. Com você jogando, funcionam."
        cartas={grupos['ia-nao-joga']}
        figura={(c) => (c.naMao > 0 ? `na mão em ${c.naMao} ${plural(c.naMao, 'partida', 'partidas')}` : 'não passou pela mão')}
      />
      <GrupoDaRecomendacao
        tipo="presa"
        titulo="Presas na mão"
        explica="Passaram pela mão e quase nunca foram conjuradas: candidatas a sair, ou dependem de algo que o baralho não faz."
        cartas={grupos.presa}
        figura={(c) => `conjurada ${c.usada} de ${c.naMao} vezes que esteve na mão`}
      />
      <GrupoDaRecomendacao
        tipo="pesa"
        titulo="Pesam contra"
        explica={`Com a carta na mão até o turno ${TURNO_CEDO}, o baralho vence menos, e a faixa provável inteira fica abaixo de zero.`}
        cartas={grupos.pesa}
        figura={efeitoEmPontos}
      />
      <GrupoDaRecomendacao
        tipo="ajuda"
        titulo="Ajudam"
        explica={`Com a carta na mão até o turno ${TURNO_CEDO}, o baralho vence mais, e a faixa provável inteira fica acima de zero.`}
        cartas={grupos.ajuda}
        figura={efeitoEmPontos}
      />
      <p className="lab-rec__rodape">
        <IconeCuidado />
        <span>{rodapeDaRecomendacao(s, grupos['sem-sinal'].length)}</span>
      </p>
    </div>
  )
}

export function PainelDasCartas({ s, cascata }: { s: Estatisticas; cascata: number }): ReactElement {
  const [filtro, setFiltro] = useState<Filtro>('todas')
  // Começa pelo veredito: as cartas marcadas no alto, na ordem de certeza.
  const [ordem, setOrdem] = useState<{ col: Coluna; dir: 'asc' | 'desc' }>({ col: 'veredito', dir: 'asc' })
  const [todas, setTodas] = useState(false)
  const marcadas = useMemo(() => s.cartas.filter((c) => c.veredito !== 'sem-sinal'), [s.cartas])
  const linhas = useMemo(() => ordenar(filtro === 'marcadas' ? marcadas : s.cartas, ordem.col, ordem.dir), [filtro, marcadas, s.cartas, ordem])
  const visiveis = filtro === 'todas' && !todas ? linhas.slice(0, LINHAS_INICIAIS) : linhas
  const comTurno = s.partidasComTurno

  const clicarColuna = (col: Coluna): void =>
    setOrdem((o) =>
      o.col === col ? { col, dir: o.dir === 'asc' ? 'desc' : 'asc' } : { col, dir: col === 'nome' || col === 'veredito' ? 'asc' : 'desc' },
    )

  return (
    <Secao id="lab-h-cartas" titulo="Desempenho por carta" cheia cascata={cascata}>
      <Recomendacao s={s} />
      <div className="lab-cartas__topo">
        <Seletor<Filtro>
          rotulo="Quais cartas mostrar"
          valor={filtro}
          onEscolher={setFiltro}
          compacto
          opcoes={[
            { valor: 'todas', rotulo: `Todas ${s.cartas.length}` },
            { valor: 'marcadas', rotulo: `Marcadas ${marcadas.length}` },
          ]}
        />
        <p className="lab-cuidado">
          <IconeCuidado />
          <span>
            {comTurno > 0
              ? `Linhas apagadas estão sem sinal: a faixa provável do efeito passa pelo zero, ou a carta tem menos de ${MINIMO_POR_LADO} partidas de um dos lados. O efeito conta ${comTurno} ${plural(comTurno, 'partida', 'partidas')}.`
              : 'Linhas apagadas estão sem sinal. O efeito cedo só aparece com partidas novas desta versão.'}
          </span>
        </p>
      </div>
      <div className="lab-tabela-rolagem">
        <table className="lab-tabela">
          <caption className="sr-only">Desempenho de cada carta em {s.n} partidas. Clique no cabeçalho para ordenar.</caption>
          <thead>
            <tr>
              {COLUNAS.map((c) => (
                <th key={c.col} scope="col" aria-sort={ordem.col === c.col ? (ordem.dir === 'asc' ? 'ascending' : 'descending') : undefined}>
                  <button type="button" className="lab-ordenar" onClick={() => clicarColuna(c.col)}>
                    {c.rotulo}
                    <IconeOrdem />
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {visiveis.length > 0 ? (
              visiveis.map((c) => (
                <tr key={c.nome} data-fraca={c.veredito === 'sem-sinal' ? '' : undefined}>
                  <td>
                    <span className="lab-carta">
                      <MiniaturaDaCarta nome={c.nome} />
                      <span className="lab-carta__texto">
                        <span className="lab-carta__nome">{c.nome}</span>
                      </span>
                    </span>
                  </td>
                  <td>{c.naMao}</td>
                  <td>{c.naMao === 0 ? <span className="lab-vazio-cel">—</span> : `${c.usada} de ${c.naMao}`}</td>
                  <td><CelulaDoEfeito efeito={c.efeito} /></td>
                  <td><SeloDoVeredito veredito={c.veredito} /></td>
                </tr>
              ))
            ) : (
              <tr>
                <td colSpan={COLUNAS.length} className="lab-tabela-vazia">
                  {filtro === 'marcadas'
                    ? 'Nenhuma carta marcada ainda: todas estão sem sinal. Mais partidas desta versão estreitam a faixa.'
                    : 'Nenhuma mágica na lista deste baralho.'}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
      {filtro === 'todas' && linhas.length > LINHAS_INICIAIS ? (
        <Botao variante="fantasma" tamanho="compacto" className="lab-mais" aria-expanded={todas} onClick={() => setTodas((t) => !t)}>
          {todas ? `Mostrar só as ${LINHAS_INICIAIS} primeiras` : `Mostrar as ${linhas.length} cartas`}
        </Botao>
      ) : null}
      <p className="lab-nota" style={{ marginTop: 10 }}>
        Na mão: partidas em que a carta passou pela mão. Uso: em quantas dessas ela foi conjurada (a buscada por tutor não entra). Efeito
        cedo: vitória nas partidas em que a carta estava na mão até o turno {TURNO_CEDO}, menos vitória nas outras, em pontos; o número menor é a
        faixa provável. Terrenos e o comandante ficam de fora: terreno é jogado, não conjurado, e o comandante tem o painel de mana.
      </p>
    </Secao>
  )
}

// ---------------------------------------------------------------------------
// Mana
// ---------------------------------------------------------------------------

export function PainelDaMana({ s, cascata }: { s: Estatisticas; cascata: number }): ReactElement {
  const { nomeDoTeste, comandanteCurto } = useLab()
  const queda = s.curva.find((p) => p.turno >= 3 && p.media < p.turno - 0.5)
  const ritmo = queda === undefined ? '' : ` Do turno ${queda.turno} em diante fica abaixo de um terreno por turno.`
  const ult = s.curva[Math.min(s.curva.length - 1, 5)]
  return (
    <Secao id="lab-h-mana" cheia cascata={cascata}>
      <div className="lab-lado">
        <div>
          <h2 className="lab-cabeca__titulo" id="lab-h-mana">Mana: terrenos no campo</h2>
          <p className="lab-leitura">
            {s.comandanteVezes > 0 ? (
              <>
                {comandanteCurto || nomeDoTeste} entrou em{' '}
                <strong>
                  {s.comandanteVezes} de {s.n}
                </strong>{' '}
                partidas.{ult !== undefined ? ` No turno ${ult.turno}, ${dec1(ult.media)} terrenos no campo em média.` : ''}
                {ritmo}
              </>
            ) : (
              <>{comandanteCurto || nomeDoTeste} ainda não entrou em nenhuma partida.{ritmo}</>
            )}
          </p>
          <div className="lab-numeros">
            <span>
              <span className="lab-numero">{s.comandanteTurnoMedio === null ? '—' : dec1(s.comandanteTurnoMedio)}</span>
              <span className="lab-numero-rotulo">turno em que {comandanteCurto} entra</span>
            </span>
          </div>
          <p className="lab-nota" style={{ marginTop: 12 }}>
            A linha é a média; a faixa é onde ficou a metade do meio das partidas. A curva para quando restam menos de {s.minimoDaCurva} partidas
            naquele turno. Setas do teclado andam pelos turnos.
          </p>
        </div>
        <CurvaDeMana curva={s.curva} comandanteTurno={s.comandanteTurnoMedio} comandanteNome={comandanteCurto} />
      </div>
    </Secao>
  )
}

// ---------------------------------------------------------------------------
// Histórico de versões
// ---------------------------------------------------------------------------

interface LinhaDoHistorico {
  numero: number
  data: string
  jogos: number
  vitorias: number
  turno: number | null
  mudou: string[]
  atual: boolean
}

export function PainelDoHistorico({
  versoes,
  hashAtual,
  parcial,
  versaoNova,
  grupo,
  rotuloDoGrupo,
  cascata,
}: {
  versoes: readonly VersaoGuardada[]
  hashAtual: string
  parcial: boolean
  /** Número da versão atual quando ela ainda não rodou (estado vazio). */
  versaoNova: number | null
  /** A série comparada: rodadas contra outro grupo de oponentes não somam aqui. */
  grupo: GrupoDeOponentes
  /** "contra os seus baralhos", "contra decks prontos"… */
  rotuloDoGrupo: string
  cascata: number
}): ReactElement | null {
  const linhas: LinhaDoHistorico[] = versoes
    .map((v) => {
      const t = totaisDaVersao(v, grupo)
      return {
        numero: v.numero,
        data: dataCurta(v.criadaEm),
        jogos: t.jogos,
        vitorias: t.vitorias,
        turno: t.vitorias > 0 ? t.somaTurnoVitoria / t.vitorias : null,
        mudou: v.mudou === null ? ['Primeira versão testada'] : linhasDaMudanca(v.mudou),
        atual: v.hash === hashAtual,
      }
    })
    .filter((l) => l.jogos > 0)
  if (linhas.length === 0) return null

  let leitura: ReactNode
  if (linhas.length === 1 && versaoNova === null) {
    leitura = 'Esta é a primeira versão com partidas. Quando você mudar a lista no Editor e rodar de novo, as versões aparecem aqui lado a lado.'
  } else if (versaoNova !== null) {
    leitura = `A versão ${versaoNova} ainda não rodou. As anteriores, para comparar quando ela rodar:`
  } else {
    const primeira = linhas[0]
    const ultima = linhas[linhas.length - 1]
    const [loP, hiP] = wilson(primeira.vitorias, primeira.jogos)
    const [loU, hiU] = wilson(ultima.vitorias, ultima.jogos)
    const sobrepoe = loU <= hiP && loP <= hiU
    const subiu = ultima.vitorias / ultima.jogos >= primeira.vitorias / primeira.jogos
    leitura = (
      <>
        Da versão {primeira.numero} para a {ultima.numero}, a taxa foi de {pct(primeira.vitorias / primeira.jogos)} para{' '}
        <strong>{pct(ultima.vitorias / ultima.jogos)}</strong>.{' '}
        {sobrepoe
          ? `As faixas ainda se sobrepõem: a ${subiu ? 'melhora' : 'piora'} pode ser sorte.`
          : `As faixas já não se sobrepõem: a ${subiu ? 'melhora' : 'piora'} dificilmente é sorte.`}
      </>
    )
  }

  return (
    <Secao id="lab-h-historico" titulo={`Versões deste baralho, ${rotuloDoGrupo}`} cheia cascata={cascata}>
      <p className="lab-leitura">{leitura}</p>
      {linhas.length > 1 || versaoNova !== null ? (
        <div className="lab-historico" role="table" aria-label="Rodadas por versão do baralho">
          <div className="lab-historico__cab" role="row">
            <span role="columnheader">Versão</span>
            <span role="columnheader">O que mudou</span>
            <EixoDoHistorico />
            <span role="columnheader" className="lab-historico__num">Vitórias</span>
            <span role="columnheader" className="lab-historico__num">Turno da vitória</span>
          </div>
          {linhas.map((l) => (
            <div key={l.numero} className="lab-historico__linha" role="row" data-atual={l.atual ? '' : undefined}>
              <span className="lab-historico__versao" role="cell">
                <span>
                  Versão {l.numero}
                  <small>{l.atual && parcial ? 'agora, parcial' : l.data}</small>
                </span>
              </span>
              <span className="lab-historico__mudou" role="cell">
                {l.mudou.map((m) => (
                  <span key={m}>{m}</span>
                ))}
              </span>
              <FaixaDoHistorico vitorias={l.vitorias} jogos={l.jogos} atual={l.atual} />
              <span className="lab-historico__num" role="cell">
                <span>
                  {pct(l.vitorias / l.jogos)}
                  <small>
                    {l.vitorias} de {l.jogos}
                  </small>
                </span>
              </span>
              <span className="lab-historico__num lab-historico__turno" role="cell">{l.turno === null ? '—' : dec1(l.turno)}</span>
            </div>
          ))}
        </div>
      ) : null}
    </Secao>
  )
}

// ---------------------------------------------------------------------------
// Estado vazio
// ---------------------------------------------------------------------------

function IconeDoVazio({ children }: { children: ReactNode }): ReactElement {
  return (
    <svg viewBox="0 0 34 34" fill="none" aria-hidden="true">
      {children}
    </svg>
  )
}

const ITENS_DO_VAZIO: readonly [ReactElement, string, string][] = [
  [
    <IconeDoVazio key="t">
      <rect className="g-intervalo" x="3" y="15" width="28" height="6" rx="3" />
      <circle className="g-ponto" cx="14" cy="18" r="3.5" style={{ strokeWidth: 0 }} />
      <path className="g-acaso" d="M10 9v18" style={{ strokeWidth: 1 }} />
    </IconeDoVazio>,
    'Taxa de vitória com margem',
    'Contra os 25% de uma mesa de quatro, com a faixa honesta de 20 partidas.',
  ],
  [
    <IconeDoVazio key="c">
      <path className="g-ref" d="M5 26h24" />
      <rect className="g-coluna" x="7" y="14" width="5" height="12" rx="1.5" />
      <rect className="g-coluna" x="15" y="8" width="5" height="18" rx="1.5" />
      <rect className="g-coluna" x="23" y="19" width="5" height="7" rx="1.5" />
    </IconeDoVazio>,
    'Cartas que pesam',
    'Quais você conjura, quais nunca saem da mão e como a vitória muda com elas.',
  ],
  [
    <IconeDoVazio key="m">
      <path className="g-ref" d="M5 27h24" />
      <path className="g-linha" d="M6 24l6-5 6-3 6-4 5-3" />
    </IconeDoVazio>,
    'Mão inicial e mana',
    'Mulligans, terrenos na mão e no campo turno a turno, e quando o comandante entra.',
  ],
  [
    <IconeDoVazio key="p">
      <circle className="g-vitoria" cx="9" cy="17" r="4" style={{ strokeWidth: 0 }} />
      <circle className="g-derrota" cx="20" cy="17" r="3.5" />
      <circle className="g-derrota" cx="28" cy="17" r="3.5" />
    </IconeDoVazio>,
    'Cada partida',
    'Quem estava na mesa, em que turno acabou e, quando perde, para quem e como.',
  ],
]

export function EstadoVazio({
  titulo,
  texto,
  acoes,
  cascata,
  comItens = true,
}: {
  titulo: string
  texto: string
  acoes?: ReactNode
  cascata: number
  comItens?: boolean
}): ReactElement {
  return (
    <PainelVidro elemento="section" item className="lab-vazio mod-entrada" style={estiloCascata(cascata)} aria-labelledby="lab-h-vazio">
      <h2 className="lab-vazio__titulo" id="lab-h-vazio">{titulo}</h2>
      <p className="lab-vazio__texto">{texto}</p>
      {comItens ? (
        <ul className="lab-vazio__lista">
          {ITENS_DO_VAZIO.map(([icone, t, x]) => (
            <li key={t} className="lab-vazio__item">
              {icone}
              <span>
                <strong>{t}</strong>
                {x}
              </span>
            </li>
          ))}
        </ul>
      ) : null}
      {acoes !== undefined ? <div className="lab-vazio__acoes">{acoes}</div> : null}
    </PainelVidro>
  )
}


/**
 * Laboratório: testa um baralho em 20 mesas de Commander de quatro contra os
 * outros baralhos do usuário, jogadas pela IA do Forge, e mostra o que saiu.
 *
 * Segue o protótipo aprovado em 02/12/2026: trilho à esquerda com o baralho em
 * teste e a ação da rodada; à direita a rodada, a taxa de vitória e as seções.
 * Quatro estados: vazio (versão sem rodada), rodando (com números parciais),
 * pronto, e erro (uma partida que falhou, ou a rodada que parou).
 *
 * A lógica mora fora daqui: `useLaboratorio` (servidor e armazenamento),
 * `estatisticas` (as contas, puras) e `rodadaNaTela` (a fileira).
 */
import { AnimatePresence } from 'motion/react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement, RefObject } from 'react'
import { Botao, FundoAurora, TopoDeTela } from '../../design/moderno'
import { API_BASE } from '../../net/api'
import { CaixaDeDeck } from '../ui/CaixaDeDeck'
import { ModalDeOponentes } from '../editor/AdicionarOponentes'
import type { AbaDeOponentes } from '../editor/AdicionarOponentes'
import { arteDaCapa, entradaDeCapa } from '../editor/capaDoBaralho'
import type { Baralho } from '../editor/deckModel'
import { ehTerreno, identidadeDoBaralho, tamanhoDoDeck } from '../editor/deckModel'
import { listarBaralhos } from '../editor/deckStorage'
import { arteDaCarta, artesDoBaralho } from './artesDoBaralho'
import type { CartaDoDeck, OponenteDaMesa } from './estatisticas'
import { estatisticas } from './estatisticas'
import type { RodadaGuardada, VersaoGuardada } from './historicoLab'
import {
  armazenamentoDoNavegador,
  mediaDeDuracaoMs,
  partidasDoGrupo,
  rodadasDoGrupo,
  versaoDaLista,
  versoesDe,
} from './historicoLab'
import { clienteHttp } from './labApi'
import type { ContextoDoLab } from './paineis'
import {
  AvisoParcial,
  ProvedorDoLab,
  EstadoVazio,
  PainelDaMana,
  PainelDaMao,
  PainelDaRodada,
  PainelDaTaxa,
  PainelDasCartas,
  PainelDasDerrotas,
  PainelDoHistorico,
  PainelDosTurnos,
} from './paineis'
import { IconeAlerta, IconeCuidado, ProvedorDeDica } from './graficos'
import { dataCurta, textoDoTempoDaRodada, vagasDaRodada } from './rodadaNaTela'
import type { GrupoDeOponentes } from './sorteio'
import { GRUPOS_DE_OPONENTES, OPONENTES_POR_MESA, PARTIDAS_POR_RODADA } from './sorteio'
import { TrocaDeBaralho } from './TrocaDeBaralho'
import type { FonteDoLab, Laboratorio } from './useLaboratorio'
import { useLaboratorio } from './useLaboratorio'
import { fraseDaMudanca } from './versaoDoBaralho'
import './laboratorio.css'

/** O segundo clique em "Cancelar rodada" vale por este tempo. */
const ARMADO_MS = 4000

/** O nome de cada grupo na escolha de oponentes. */
const NOME_DO_GRUPO: Readonly<Record<GrupoDeOponentes, string>> = {
  seus: 'Seus baralhos',
  precon: 'Decks prontos',
  medio: 'Decks médios do EDHREC',
  misturado: 'Misturado',
}

/** O grupo no meio da frase: "Versões deste baralho, contra decks prontos". */
const CONTRA_O_GRUPO: Readonly<Record<GrupoDeOponentes, string>> = {
  seus: 'contra os seus baralhos',
  precon: 'contra decks prontos',
  medio: 'contra decks médios do EDHREC',
  misturado: 'contra os três grupos misturados',
}

export interface LaboratorioScreenProps {
  onBack: () => void
  /** Sem baralho que sirva, o caminho é montar um no Editor. */
  onAbrirEditor: () => void
  /** Servidor e armazenamento; o padrão é o servidor do MTGPRO e o `localStorage`. */
  fonte?: FonteDoLab
}

function fontePadrao(): FonteDoLab {
  const armazenamento = armazenamentoDoNavegador()
  return {
    cliente: clienteHttp(API_BASE),
    armazenamento,
    lerBaralhos: () => listarBaralhos(armazenamento),
  }
}

/** "Krenko, Mob Boss" vira "Krenko"; "A // B" vira "A". */
function nomeCurto(nome: string): string {
  return nome.split(' // ')[0].split(',')[0].trim()
}

/** As mágicas da lista: o que a tabela de cartas mostra. */
function cartasDoBaralho(b: Baralho | null): CartaDoDeck[] {
  if (b === null) return []
  return b.principal
    .filter((e) => !ehTerreno(e.carta))
    .map((e) => ({ nome: e.carta.nome, manaValue: e.carta.manaValue }))
}

export function LaboratorioScreen({ onBack, onAbrirEditor, fonte }: LaboratorioScreenProps): ReactElement {
  // A fonte é fixada na montagem: trocar de cliente no meio da rodada não existe.
  const [fonteFixa] = useState<FonteDoLab>(() => fonte ?? fontePadrao())
  const lab = useLaboratorio(fonteFixa)
  const { baralho, dados, ativa, resposta, elegiveis, escolherBaralho, grupo } = lab
  const [trocando, setTrocando] = useState(false)
  const [adicionando, setAdicionando] = useState<AbaDeOponentes | null>(null)
  const fecharAdicionar = useCallback(() => setAdicionando(null), [])
  // A média de duração só muda quando entra partida nova (aí `dados` troca).
  const mediaGuardadaMs = useMemo(() => mediaDeDuracaoMs(dados), [dados])
  const botaoTrocar = useRef<HTMLButtonElement>(null)

  const versoes = useMemo(() => (baralho === null ? [] : versoesDe(dados, baralho.id)), [dados, baralho])
  // Rodando, a versão é a da rodada (a lista pode ter mudado no Editor desde
  // então); parado, é a lista de agora — nova se ainda não rodou.
  const hashMostrado = ativa?.hash ?? lab.hashAtual
  const proposta = useMemo(
    () => (baralho === null ? null : versaoDaLista(dados, baralho.id, hashMostrado, lab.linhas)),
    [dados, baralho, hashMostrado, lab.linhas],
  )
  const versao: VersaoGuardada | null = proposta?.guardada ?? null
  // Rodadas contra outro grupo de oponentes são outra série: a tela mostra só
  // as do grupo escolhido (o da rodada em andamento, quando há uma).
  const rodada: RodadaGuardada | null = useMemo(() => {
    if (versao === null) return null
    if (ativa !== null) return versao.rodadas.find((r) => r.id === ativa.id) ?? null
    const doGrupo = rodadasDoGrupo(versao, grupo)
    return doGrupo[doGrupo.length - 1] ?? null
  }, [versao, ativa, grupo])
  const rodando = ativa !== null && rodada !== null && rodada.id === ativa.id

  const cartasDoDeck = useMemo(() => cartasDoBaralho(baralho), [baralho])
  const partidas = useMemo(() => (versao === null ? undefined : partidasDoGrupo(versao, grupo)), [versao, grupo])
  const tabela = versao?.cartas
  // A conta pesada da tela: só refaz quando chega partida nova (a lista de
  // partidas da versão troca de identidade só aí).
  const s = useMemo(
    () => (partidas === undefined || tabela === undefined || partidas.length === 0 ? null : estatisticas(partidas, tabela, cartasDoDeck)),
    [partidas, tabela, cartasDoDeck],
  )
  const vagas = useMemo(
    () => (rodada === null ? [] : vagasDaRodada({ rodada, partidas: partidas ?? [], resposta: rodando ? resposta : null, ativa })),
    [rodada, partidas, resposta, rodando, ativa],
  )
  const desta = rodada === null || partidas === undefined ? 0 : partidas.filter((p) => p.rodada === rodada.id).length

  const artes = useMemo(() => new Map(elegiveis.map((b) => [b.id, arteDaCapa(entradaDeCapa(b))])), [elegiveis])
  // A tabela de cartas sai da lista de `baralho`; a arte das miniaturas também.
  const artesDasCartas = useMemo(() => artesDoBaralho(baralho), [baralho])
  const contexto = useMemo<ContextoDoLab>(
    () => ({
      arteDe: (o: OponenteDaMesa) => (o.id === null ? null : artes.get(o.id) ?? null),
      arteDaCarta: (nome: string) => arteDaCarta(artesDasCartas, nome),
      arteDoTeste: baralho === null ? null : artes.get(baralho.id) ?? null,
      nomeDoTeste: baralho?.nome ?? '',
      comandanteCurto: baralho?.comandante === null || baralho === null ? '' : nomeCurto(baralho.comandante.carta.nome),
    }),
    [artes, artesDasCartas, baralho],
  )

  const rodadasDe = useCallback((id: string) => versoesDe(dados, id).reduce((t, v) => t + v.rodadas.length, 0), [dados])
  const fecharTroca = useCallback(() => {
    setTrocando(false)
    botaoTrocar.current?.focus()
  }, [])
  const escolher = useCallback(
    (id: string) => {
      fecharTroca()
      escolherBaralho(id)
    },
    [fecharTroca, escolherBaralho],
  )

  const avisoVisivel = useAvisoComSaida(lab.aviso)

  // A consulta chega a cada 2 s e re-renderiza a tela; sem partida nova, as
  // seções de estatística são o MESMO elemento e o React nem desce nelas.
  const secoes = useMemo(
    () =>
      s === null ? null : (
        <>
          <PainelDaTaxa s={s} parcial={rodando} cascata={2} />
          {rodando ? <AvisoParcial s={s} desta={desta} cascata={3} /> : null}
          <div className="lab-grade">
            <PainelDosTurnos s={s} cascata={3} />
            <PainelDaMao s={s} cascata={4} />
            <PainelDasDerrotas s={s} cascata={5} />
            <PainelDasCartas s={s} cascata={6} />
            <PainelDaMana s={s} cascata={7} />
            <PainelDoHistorico versoes={versoes} hashAtual={hashMostrado} parcial={rodando} versaoNova={null} grupo={grupo} rotuloDoGrupo={CONTRA_O_GRUPO[grupo]} cascata={8} />
          </div>
        </>
      ),
    [s, rodando, desta, versoes, hashMostrado, grupo],
  )

  return (
    <section className="lab mod-tela" aria-labelledby="lab-titulo">
      <FundoAurora intensidade={0.5} />
      <ProvedorDeDica>
        <ProvedorDoLab valor={contexto}>
          <div className="lab__casca">
            <TopoDeTela
              titulo="Laboratório"
              tituloId="lab-titulo"
              subtitulo="Teste um baralho em 20 mesas de quatro contra os seus outros baralhos, jogadas pela IA do Forge."
              onVoltar={onBack}
              focoVoltar
              atalhoEsc={!trocando && adicionando === null}
              className="mod-entrada"
            />
            <div className="lab__corpo">
              {baralho !== null ? (
                <Trilho lab={lab} versao={proposta} rodando={rodando} temRodada={(partidas?.length ?? 0) > 0} jogos={partidas?.length ?? 0} mediaGuardadaMs={mediaGuardadaMs} botaoTrocar={botaoTrocar} onTrocar={() => setTrocando(true)} onAbrirEditor={onAbrirEditor} onAdicionar={setAdicionando} />
              ) : (
                <span />
              )}
              <div className="lab__centro lab__rolagem" role="region" aria-label="Resultados">
                {lab.erro !== null ? (
                  <div className="lab-alerta lab-alerta--solto" role="alert">
                    <IconeAlerta />
                    <p className="lab-alerta__texto">
                      <strong>{lab.erro.titulo}.</strong> {lab.erro.texto}
                    </p>
                    <Botao variante="fantasma" tamanho="compacto" className="lab-alerta__acao" onClick={lab.dispensarErro}>
                      Fechar
                    </Botao>
                  </div>
                ) : null}
                {baralho === null ? (
                  <EstadoVazio
                    titulo="Nenhum baralho de Commander pronto para testar"
                    texto={
                      lab.totalDeBaralhos === 0
                        ? 'O Laboratório testa os baralhos que você monta no Editor. Monte um de Commander, com comandante, e mais três para servir de oponentes.'
                        : 'O Laboratório testa baralhos de Commander com comandante e lista completa. Nenhum dos seus está assim ainda: abra um no Editor e complete.'
                    }
                    acoes={
                      <Botao variante="primario" onClick={onAbrirEditor}>
                        Abrir o Editor
                      </Botao>
                    }
                    comItens={false}
                    cascata={1}
                  />
                ) : rodada === null ? (
                  <>
                    <EstadoVazio
                      titulo={
                        proposta !== null && proposta.numero > 1
                          ? `Nenhuma rodada com a versão ${proposta.numero}${grupo === 'seus' ? '' : ` ${CONTRA_O_GRUPO[grupo]}`} ainda`
                          : grupo === 'seus'
                            ? 'Nenhuma rodada com este baralho ainda'
                            : `Nenhuma rodada ${CONTRA_O_GRUPO[grupo]} ainda`
                      }
                      texto={
                        proposta !== null && proposta.numero > 1
                          ? `Você mudou a lista depois da última rodada. Rode ${PARTIDAS_POR_RODADA} partidas para ver se a versão ${proposta.numero} vence mais que a ${proposta.numero - 1}: o histórico abaixo compara as duas.`
                          : `Rode ${PARTIDAS_POR_RODADA} partidas para ver quanto ele vence, em que turno, quais cartas pesam e se a mana chega a tempo. O resultado fica guardado nesta versão do baralho.`
                      }
                      cascata={1}
                    />
                    <PainelDoHistorico versoes={versoes} hashAtual={hashMostrado} parcial={false} versaoNova={proposta?.numero ?? null} grupo={grupo} rotuloDoGrupo={CONTRA_O_GRUPO[grupo]} cascata={2} />
                  </>
                ) : (
                  <>
                    <PainelDaRodada rodada={rodada} vagas={vagas} rodando={rodando} semContato={lab.semContato} agora={new Date()} mediaGuardadaMs={mediaGuardadaMs} cascata={1} />
                    {s === null ? (
                      <p className="lab-aviso-parcial mod-entrada">
                        <IconeCuidado />
                        {rodando ? 'As estatísticas aparecem quando a primeira partida terminar.' : 'Nenhuma partida terminou antes de a rodada parar: ainda não há estatísticas desta versão.'}
                      </p>
                    ) : (
                      secoes
                    )}
                  </>
                )}
              </div>
            </div>
          </div>
          <TrocaDeBaralho aberto={trocando} baralhos={elegiveis} emTeste={baralho?.id ?? null} rodadasDe={rodadasDe} onEscolher={escolher} onFechar={fecharTroca} />
          <AnimatePresence>
            {adicionando !== null ? (
              <ModalDeOponentes key="oponentes" abaInicial={adicionando} onImportados={lab.relerBaralhos} onFechar={fecharAdicionar} />
            ) : null}
          </AnimatePresence>
        </ProvedorDoLab>
      </ProvedorDeDica>
      <div
        className="lab-aviso"
        role="status"
        data-escondido={lab.aviso === null ? '' : undefined}
        onPointerEnter={lab.segurarAviso}
        onPointerLeave={lab.soltarAviso}
      >
        {avisoVisivel}
      </div>
      <div className="sr-only" aria-live="polite">
        {lab.anuncio}
      </div>
    </section>
  )
}

/** O último texto do aviso fica na tela enquanto ele sai (a saída é animada). */
function useAvisoComSaida(aviso: string | null): string {
  const [texto, setTexto] = useState(aviso ?? '')
  useEffect(() => {
    if (aviso !== null) setTexto(aviso)
  }, [aviso])
  return aviso ?? texto
}

// ---------------------------------------------------------------------------
// Trilho
// ---------------------------------------------------------------------------

interface TrilhoProps {
  lab: Laboratorio
  versao: ReturnType<typeof versaoDaLista> | null
  rodando: boolean
  temRodada: boolean
  jogos: number
  /** Duração média guardada; `null` sem medição (a estimativa cai nos 40 min). */
  mediaGuardadaMs: number | null
  botaoTrocar: RefObject<HTMLButtonElement | null>
  onTrocar: () => void
  onAbrirEditor: () => void
  /** Abre "Adicionar oponentes" na aba pedida. */
  onAdicionar: (aba: AbaDeOponentes) => void
}

/** Quem é sorteado, na frase do botão de rodar. */
function fraseDosSorteados(grupo: GrupoDeOponentes, n: number): string {
  if (grupo === 'seus') return `${OPONENTES_POR_MESA} dos seus outros ${n} baralhos são sorteados`
  if (grupo === 'precon') return `${OPONENTES_POR_MESA} dos ${n} decks prontos são sorteados`
  if (grupo === 'medio') return `${OPONENTES_POR_MESA} dos ${n} decks médios do EDHREC são sorteados`
  return `${OPONENTES_POR_MESA} entre ${n} baralhos (seus, prontos e médios) são sorteados`
}

/** Por que não dá para rodar com este grupo. */
function motivoSemOponentes(grupo: GrupoDeOponentes, n: number): string {
  const tem = n === 0 ? 'Você ainda não tem nenhum.' : `Você tem ${n}.`
  if (grupo === 'seus') return `Cada mesa precisa de ${OPONENTES_POR_MESA} outros baralhos de Commander com comandante para sortear os oponentes. ${tem}`
  if (grupo === 'precon') return `Este grupo precisa de ${OPONENTES_POR_MESA} decks prontos de Commander. ${tem}`
  if (grupo === 'medio') return `Este grupo precisa de ${OPONENTES_POR_MESA} decks médios do EDHREC. ${tem}`
  return `O grupo misturado precisa de ${OPONENTES_POR_MESA} baralhos entre os seus, os prontos e os médios. ${tem}`
}

/**
 * Contra quem a rodada joga. Rádio nativo em coluna, e não o seletor
 * segmentado: quatro nomes não cabem lado a lado nos 236 px do trilho, e a
 * contagem de cada grupo já diz se ele serve antes do clique.
 */
function EscolhaDoGrupo({ lab, rodando }: { lab: Laboratorio; rodando: boolean }): ReactElement {
  return (
    <fieldset className="lab-grupos" disabled={rodando}>
      <legend className="mod-rotulo lab-grupos__titulo">Oponentes</legend>
      {GRUPOS_DE_OPONENTES.map((g) => {
        const n = lab.oponentesPorGrupo[g].length
        return (
          <label key={g} className="lab-grupo" data-marcado={lab.grupo === g ? '' : undefined}>
            <input type="radio" name="lab-grupo" className="lab-grupo__radio" checked={lab.grupo === g} onChange={() => lab.escolherGrupo(g)} />
            <span className="lab-grupo__nome">{NOME_DO_GRUPO[g]}</span>
            <span className="lab-grupo__n" data-pouco={n < OPONENTES_POR_MESA ? '' : undefined} aria-label={`${n} disponíveis`}>
              {n}
            </span>
          </label>
        )
      })}
    </fieldset>
  )
}

function Trilho({ lab, versao, rodando, temRodada, jogos, mediaGuardadaMs, botaoTrocar, onTrocar, onAbrirEditor, onAdicionar }: TrilhoProps): ReactElement | null {
  const { baralho } = lab
  const [armado, setArmado] = useState(false)
  const timer = useRef(0)
  useEffect(() => () => window.clearTimeout(timer.current), [])
  useEffect(() => {
    if (!rodando) setArmado(false)
  }, [rodando])
  if (baralho === null) return null

  const capa = entradaDeCapa(baralho)
  const numero = versao?.numero ?? 1
  const tamanho = tamanhoDoDeck(baralho)
  const mudou = versao?.mudou ?? null
  const frase = mudou === null ? '' : fraseDaMudanca(mudou)
  const outros = lab.oponentesPossiveis.length
  const semOponentes = outros < OPONENTES_POR_MESA
  const trocaImpossivel = lab.elegiveis.length < 2

  const clicarCancelar = (): void => {
    if (!armado) {
      setArmado(true)
      window.clearTimeout(timer.current)
      timer.current = window.setTimeout(() => setArmado(false), ARMADO_MS)
      return
    }
    window.clearTimeout(timer.current)
    setArmado(false)
    void lab.cancelar()
  }

  let acao: ReactElement
  if (rodando) {
    acao = (
      <>
        <Botao
          tamanho="grande"
          className="lab__rodar"
          data-armado={armado ? '' : undefined}
          disabled={lab.cancelando}
          aria-describedby="lab-dica-rodar"
          onClick={clicarCancelar}
          onBlur={() => setArmado(false)}
          onKeyDown={(e) => {
            if (e.key === 'Escape' && armado) {
              e.stopPropagation()
              setArmado(false)
            }
          }}
        >
          {lab.cancelando ? 'Cancelando…' : armado ? 'Confirmar cancelamento' : 'Cancelar rodada'}
        </Botao>
        <p className="lab__dica-rodar" id="lab-dica-rodar">
          {armado ? 'Clique de novo para parar. ' : ''}
          {jogos > 0
            ? `As partidas que já terminaram ficam salvas como rodada incompleta.`
            : 'Nenhuma partida terminou ainda: cancelar agora não guarda nada.'}
        </p>
      </>
    )
  } else {
    const desabilitado = semOponentes || lab.enviando
    acao = (
      <>
        <Botao
          variante="primario"
          tamanho="grande"
          className="lab__rodar"
          disabled={desabilitado}
          aria-describedby="lab-dica-rodar"
          onClick={() => void lab.iniciar()}
        >
          {lab.enviando ? 'Começando…' : temRodada ? `Rodar mais ${PARTIDAS_POR_RODADA} partidas` : `Rodar ${PARTIDAS_POR_RODADA} partidas`}
        </Botao>
        {semOponentes ? (
          <>
            <p className="lab__motivo" id="lab-dica-rodar">
              {motivoSemOponentes(lab.grupo, outros)}
            </p>
            {lab.grupo === 'seus' ? (
              <Botao variante="fantasma" tamanho="compacto" onClick={onAbrirEditor}>
                Abrir o Editor
              </Botao>
            ) : (
              <Botao variante="fantasma" tamanho="compacto" onClick={() => onAdicionar(lab.grupo === 'medio' ? 'medio' : 'precon')}>
                {lab.grupo === 'medio' ? 'Adicionar decks médios' : lab.grupo === 'precon' ? 'Adicionar decks prontos' : 'Adicionar oponentes'}
              </Botao>
            )}
          </>
        ) : temRodada ? (
          <p className="lab__dica-rodar" id="lab-dica-rodar">
            Soma às {jogos} desta versão {CONTRA_O_GRUPO[lab.grupo]} e <strong>estreita a faixa</strong> da taxa de vitória. Leva{' '}
            {textoDoTempoDaRodada(mediaGuardadaMs)}.
          </p>
        ) : (
          <p className="lab__dica-rodar" id="lab-dica-rodar">
            <strong>Leva {textoDoTempoDaRodada(mediaGuardadaMs)}.</strong> Em cada uma, {fraseDosSorteados(lab.grupo, outros)} como
            oponentes, e o seu lugar na mesa também.
          </p>
        )}
      </>
    )
  }

  return (
    <aside className="lab__trilho lab__rolagem mod-entrada" aria-label="Baralho em teste">
      <span className="mod-rotulo" aria-hidden="true">
        Em teste
      </span>
      <div className="lab__caixa">
        <CaixaDeDeck
          elemento="div"
          nomeComoTitulo={false}
          nome={baralho.nome}
          arte={arteDaCapa(capa)}
          dicaDaArte={capa === null ? undefined : `Capa: ${capa.carta.nome}`}
          cores={identidadeDoBaralho(baralho)}
          realce
          selo={rodando ? 'jogando' : undefined}
          meta={
            <>
              <span className="caixa__linha caixa__linha--forte">{baralho.comandante?.carta.nome ?? ''}</span>
              <span className="caixa__linha">
                {tamanho} cartas, versão {numero}
              </span>
            </>
          }
          acao={null}
        />
      </div>
      {numero > 1 ? (
        <p className="lab__versao">
          <strong>
            Versão {numero}, editada em {dataCurta(versao?.guardada?.editadaEm ?? baralho.atualizadoEm)}.
          </strong>{' '}
          {frase}
        </p>
      ) : (
        <p className="lab__versao">
          <strong>Versão 1.</strong> Uma nova versão começa cada vez que você salva a lista no Editor.
        </p>
      )}
      <Botao
        ref={botaoTrocar}
        tamanho="compacto"
        className="lab__trocar"
        disabled={rodando || trocaImpossivel}
        aria-describedby={rodando || trocaImpossivel ? 'lab-motivo-trocar' : undefined}
        onClick={onTrocar}
      >
        Trocar baralho
      </Botao>
      {rodando ? (
        <p className="lab__motivo" id="lab-motivo-trocar">
          Para trocar, espere a rodada acabar ou cancele.
        </p>
      ) : trocaImpossivel ? (
        <p className="lab__motivo" id="lab-motivo-trocar">
          Este é o único baralho de Commander pronto para testar.
        </p>
      ) : null}
      <hr className="lab__divisa" />
      <EscolhaDoGrupo lab={lab} rodando={rodando} />
      {acao}
    </aside>
  )
}

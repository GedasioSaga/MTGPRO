import { clsx } from 'clsx'
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react'
import type { KeyboardEvent, ReactElement } from 'react'
import { Botao, Pilula, Seletor } from '../../design/moderno'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
import { listarBaralhos, salvarBaralho } from './deckStorage'
import { dobrarNome } from './deckText'
import { listaAbertaNoAlvo } from './listaAberta'
import type { PreconListado } from './edhrecDados'
import { avisoDoCache } from './edhrecDados'
import {
  buscarDeckMedio,
  buscarListaDePrecons,
  buscarPrecon,
  dependenciasDaImportacao,
  sugerirComandantes,
} from './edhrecApi'
import type { ListaDeOponente } from './planoDeOponentes'
import { idDoMedio, idDoPrecon, listaDoMedio, listaDoPrecon, planejarOponentes } from './planoDeOponentes'
import type { PlanoDoForge, ResultadoDoPlano } from './planoDoForge'
import { fraseDoResumo, resumirPlano } from './planoDoForge'
import './editor.css'
import './oponentes.css'

export type AbaDeOponentes = 'precon' | 'medio'

/** Decks buscados ao mesmo tempo: o servidor pode ir à internet por cada um. */
const BUSCAS_SIMULTANEAS = 3
/** Espera depois da última tecla antes de pedir sugestões. */
const ESPERA_DA_SUGESTAO_MS = 200
const MIN_LETRAS_PARA_SUGERIR = 2
/** Quantos nomes fora do catálogo o resumo cita por deck. */
const NOMES_CITADOS = 4

type Ignorado = PlanoDoForge['ignorados'][number]

type EstadoDaImportacao =
  | { fase: 'parado' }
  | { fase: 'importando'; feitos: number; total: number }
  | { fase: 'feito'; plano: PlanoDoForge; gravacao: ResultadoDoPlano }
  | { fase: 'falhou'; erro: string }

interface PedidoDeLista {
  /** O que o resumo diz quando a busca falha: o nome do deck ou do comandante. */
  rotulo: string
  buscar: () => Promise<ListaDeOponente>
}

function mensagemDe(causa: unknown): string {
  return causa instanceof Error ? causa.message : 'falha desconhecida'
}

/** Cada `tarefa` com no máximo `teto` ao mesmo tempo. */
async function emParalelo<T>(itens: readonly T[], teto: number, tarefa: (item: T, indice: number) => Promise<void>): Promise<void> {
  let proximo = 0
  async function trabalhador(): Promise<void> {
    while (proximo < itens.length) {
      const i = proximo
      proximo += 1
      await tarefa(itens[i], i)
    }
  }
  await Promise.all(Array.from({ length: Math.min(teto, itens.length) }, () => trabalhador()))
}

/**
 * Grava deck a deck, devolvendo a vez ao navegador entre um e outro: cada
 * gravação relê e reescreve o `localStorage` inteiro, e dez decks seguidos
 * virariam uma tarefa longa com a tela parada.
 */
async function gravarAosPoucos(plano: PlanoDoForge): Promise<ResultadoDoPlano> {
  let gravados = 0
  for (const deck of plano.decks) {
    if (deck.gravar === null) continue
    const resultado = salvarBaralho(deck.gravar)
    if (!resultado.ok) return { gravados, falha: resultado.erro ?? 'não deu para gravar' }
    gravados += 1
    await new Promise<void>((resolver) => window.setTimeout(resolver, 0))
  }
  return { gravados, falha: null }
}

/** Busca as listas, monta o plano (`planoDeOponentes.ts`) e grava. Um pedido por vez. */
function useImportacao(onImportados: () => void): { estado: EstadoDaImportacao; importar: (pedidos: readonly PedidoDeLista[]) => void } {
  const [estado, setEstado] = useState<EstadoDaImportacao>({ fase: 'parado' })
  const emCurso = useRef(false)
  const importar = useCallback(
    (pedidos: readonly PedidoDeLista[]) => {
      if (emCurso.current || pedidos.length === 0) return
      emCurso.current = true
      setEstado({ fase: 'importando', feitos: 0, total: pedidos.length })
      void (async () => {
        try {
          const listas: (ListaDeOponente | null)[] = pedidos.map(() => null)
          const falhas: Ignorado[] = []
          let feitos = 0
          await emParalelo(pedidos, BUSCAS_SIMULTANEAS, async (pedido, i) => {
            try {
              listas[i] = await pedido.buscar()
            } catch (causa: unknown) {
              falhas.push({ arquivo: pedido.rotulo, motivo: mensagemDe(causa) })
            }
            feitos += 1
            setEstado({ fase: 'importando', feitos, total: pedidos.length })
          })
          const prontas = listas.filter((l): l is ListaDeOponente => l !== null)
          const plano = await planejarOponentes(prontas, listarBaralhos(), dependenciasDaImportacao(), new Date().toISOString())
          const completo: PlanoDoForge = { ...plano, ignorados: [...plano.ignorados, ...falhas] }
          const gravacao = await gravarAosPoucos(completo)
          setEstado({ fase: 'feito', plano: completo, gravacao })
          if (gravacao.gravados > 0) onImportados()
        } catch (causa: unknown) {
          setEstado({ fase: 'falhou', erro: mensagemDe(causa) })
        } finally {
          emCurso.current = false
        }
      })()
    },
    [onImportados],
  )
  return { estado, importar }
}

export interface AdicionarOponentesProps {
  abaInicial?: AbaDeOponentes
  /** Gravou algum baralho: quem tem a lista a relê. */
  onImportados: () => void
}

/**
 * "Adicionar oponentes": decks prontos de Commander e decks médios do EDHREC
 * viram baralhos deste navegador (`precon-…` e `medio-…`), num grupo à parte
 * na lista do Editor e no lobby, e servem de oponentes no Laboratório.
 *
 * É só o conteúdo: em "Meus baralhos" ele troca a grade dentro do mesmo
 * modal; no Laboratório, `ModalDeOponentes` o põe num modal próprio.
 */
export function AdicionarOponentes({ abaInicial = 'precon', onImportados }: AdicionarOponentesProps): ReactElement {
  const [aba, setAba] = useState<AbaDeOponentes>(abaInicial)
  const [ids, setIds] = useState<ReadonlySet<string>>(() => new Set(listarBaralhos().map((b) => b.id)))
  const aoImportar = useCallback(() => {
    setIds(new Set(listarBaralhos().map((b) => b.id)))
    onImportados()
  }, [onImportados])
  const { estado, importar } = useImportacao(aoImportar)
  const importando = estado.fase === 'importando'

  return (
    <div className="op">
      <div className="op__topo">
        <Seletor<AbaDeOponentes>
          rotulo="Que oponentes adicionar"
          compacto
          opcoes={[
            { valor: 'precon', rotulo: 'Decks prontos' },
            { valor: 'medio', rotulo: 'Deck médio do EDHREC' },
          ]}
          valor={aba}
          onEscolher={setAba}
          desabilitado={importando}
        />
        <p className="op__apoio">
          {aba === 'precon'
            ? 'Os decks pré-construídos de Commander, das coleções mais novas às mais antigas.'
            : 'A lista média do EDHREC para um comandante: o que a maioria dos jogadores põe no deck dele.'}
        </p>
      </div>
      {/* As duas abas ficam montadas: voltar a uma não busca a lista de novo. */}
      <AbaDosPrecons oculta={aba !== 'precon'} ids={ids} importando={importando} onImportar={importar} />
      <AbaDosMedios oculta={aba !== 'medio'} ids={ids} importando={importando} onImportar={importar} />
      <ResumoDaImportacao estado={estado} />
    </div>
  )
}

interface PropsDaAba {
  oculta: boolean
  /** Ids já gravados, para marcar "já importado". */
  ids: ReadonlySet<string>
  importando: boolean
  onImportar: (pedidos: readonly PedidoDeLista[]) => void
}

type EstadoDaLista =
  | { fase: 'carregando' }
  | { fase: 'falhou'; erro: string }
  | { fase: 'pronta'; decks: PreconListado[]; aviso: string | null }

function AbaDosPrecons({ oculta, ids, importando, onImportar }: PropsDaAba): ReactElement {
  const [lista, setLista] = useState<EstadoDaLista>({ fase: 'carregando' })
  const [tentativa, setTentativa] = useState(0)
  const [busca, setBusca] = useState('')
  const [escolhidos, setEscolhidos] = useState<ReadonlySet<string>>(() => new Set())
  const buscaId = useId()

  useEffect(() => {
    const controlador = new AbortController()
    buscarListaDePrecons(controlador.signal)
      .then((r) => setLista({ fase: 'pronta', decks: r.decks, aviso: avisoDoCache(r.daCache, r.atualizadoEm) }))
      .catch((causa: unknown) => {
        if (controlador.signal.aborted) return
        setLista({ fase: 'falhou', erro: mensagemDe(causa) })
      })
    return () => controlador.abort()
  }, [tentativa])

  const visiveis = useMemo(() => {
    if (lista.fase !== 'pronta') return []
    const termo = dobrarNome(busca.trim())
    if (termo.length === 0) return lista.decks
    return lista.decks.filter((d) => dobrarNome(`${d.nome} ${d.colecao}`).includes(termo))
  }, [lista, busca])

  const alternar = (arquivo: string): void =>
    setEscolhidos((atual) => {
      const proximo = new Set(atual)
      if (proximo.has(arquivo)) proximo.delete(arquivo)
      else proximo.add(arquivo)
      return proximo
    })

  const importar = (): void => {
    if (lista.fase !== 'pronta') return
    const pedidos = lista.decks
      .filter((d) => escolhidos.has(d.arquivo))
      .map((d): PedidoDeLista => ({ rotulo: d.nome, buscar: async () => listaDoPrecon(d.arquivo, await buscarPrecon(d.arquivo)) }))
    onImportar(pedidos)
    setEscolhidos(new Set())
  }

  return (
    <section className="op__aba" hidden={oculta} aria-label="Decks prontos">
      <div className="editor-campo-busca op__busca">
        <label htmlFor={buscaId} className="sr-only">
          Buscar deck pronto por nome ou coleção
        </label>
        <input
          id={buscaId}
          type="search"
          value={busca}
          onChange={(e) => setBusca(e.target.value)}
          placeholder="nome ou coleção: Duskmourn, Goblin…"
          autoComplete="off"
          className="mod-campo op__campo"
          disabled={lista.fase !== 'pronta'}
        />
      </div>

      <div className="op__lista">
        {lista.fase === 'carregando' ? (
          <p className="op__estado" role="status">
            Buscando os decks prontos…
          </p>
        ) : lista.fase === 'falhou' ? (
          <div className="op__estado op__estado--erro" role="alert">
            <p>Não deu para listar os decks prontos: {lista.erro}.</p>
            <Botao tamanho="compacto" onClick={() => setTentativa((t) => t + 1)}>
              Tentar de novo
            </Botao>
          </div>
        ) : visiveis.length === 0 ? (
          <p className="op__estado">
            {lista.decks.length === 0 ? 'O servidor não conhece nenhum deck pronto de Commander.' : `Nenhum deck pronto com “${busca.trim()}”.`}
          </p>
        ) : (
          <ul className="op__itens">
            {visiveis.map((d) => {
              const ja = ids.has(idDoPrecon(d.arquivo))
              return (
                <li key={d.arquivo}>
                  <label className={clsx('op__item mod-pressionavel', escolhidos.has(d.arquivo) && 'op__item--marcado')}>
                    <input type="checkbox" className="op__marca" checked={escolhidos.has(d.arquivo)} onChange={() => alternar(d.arquivo)} disabled={importando} />
                    <span className="op__nome">{d.nome}</span>
                    <span className="op__meta">
                      {[d.colecao, d.data.slice(0, 4)].filter((t) => t.length > 0).join(' · ')}
                    </span>
                    {ja ? <Pilula className="op__ja">já importado</Pilula> : null}
                  </label>
                </li>
              )
            })}
          </ul>
        )}
      </div>

      {lista.fase === 'pronta' && lista.aviso !== null ? <p className="op__aviso">{lista.aviso}</p> : null}

      <div className="op__rodape">
        <span className="op__conta">
          {escolhidos.size === 0 ? 'Marque os decks que quer como oponentes.' : `${escolhidos.size} ${escolhidos.size === 1 ? 'escolhido' : 'escolhidos'}`}
        </span>
        <Botao variante="primario" tamanho="compacto" disabled={escolhidos.size === 0 || importando} onClick={importar}>
          {escolhidos.size <= 1 ? 'Importar deck pronto' : `Importar ${escolhidos.size} decks prontos`}
        </Botao>
      </div>
    </section>
  )
}

function AbaDosMedios({ oculta, ids, importando, onImportar }: PropsDaAba): ReactElement {
  const [texto, setTexto] = useState('')
  const [sugestoes, setSugestoes] = useState<readonly string[]>([])
  const [realce, setRealce] = useState(-1)
  const [aberta, setAberta] = useState(false)
  const [escolhidos, setEscolhidos] = useState<readonly string[]>([])
  const campoId = useId()
  const listaId = useId()

  useEffect(() => {
    const termo = texto.trim()
    if (termo.length < MIN_LETRAS_PARA_SUGERIR) {
      setSugestoes([])
      return
    }
    const controlador = new AbortController()
    const timer = window.setTimeout(() => {
      sugerirComandantes(termo, controlador.signal)
        .then((nomes) => {
          setSugestoes(nomes)
          setRealce(-1)
        })
        // Sem sugestão o campo continua valendo: o nome digitado vai como está.
        .catch(() => undefined)
    }, ESPERA_DA_SUGESTAO_MS)
    return () => {
      window.clearTimeout(timer)
      controlador.abort()
    }
  }, [texto])

  const escolher = (nome: string): void => {
    const limpo = nome.trim()
    if (limpo.length === 0) return
    setEscolhidos((atual) => (atual.some((n) => dobrarNome(n) === dobrarNome(limpo)) ? atual : [...atual, limpo]))
    setTexto('')
    setSugestoes([])
    setAberta(false)
  }

  const teclar = (evento: KeyboardEvent<HTMLInputElement>): void => {
    const mostrando = aberta && sugestoes.length > 0
    if (evento.key === 'ArrowDown' && sugestoes.length > 0) {
      evento.preventDefault()
      setAberta(true)
      setRealce((r) => (r + 1) % sugestoes.length)
    } else if (evento.key === 'ArrowUp' && mostrando) {
      evento.preventDefault()
      setRealce((r) => (r <= 0 ? sugestoes.length - 1 : r - 1))
    } else if (evento.key === 'Enter') {
      evento.preventDefault()
      escolher(mostrando && realce >= 0 ? sugestoes[realce] : texto)
    } else if (evento.key === 'Escape' && mostrando) {
      // Fecha só a lista: quem fecha o modal pelo Esc ignora combobox aberto
      // (`listaAbertaNoAlvo`).
      setAberta(false)
    }
  }

  const importar = (): void => {
    onImportar(escolhidos.map((nome): PedidoDeLista => ({ rotulo: nome, buscar: async () => listaDoMedio(nome, await buscarDeckMedio(nome)) })))
    setEscolhidos([])
  }

  const mostrando = aberta && sugestoes.length > 0
  return (
    <section className="op__aba" hidden={oculta} aria-label="Deck médio do EDHREC">
      <div className="op__combo">
        <label htmlFor={campoId} className="op__rotulo">
          Comandante
        </label>
        <input
          id={campoId}
          type="text"
          role="combobox"
          aria-expanded={mostrando}
          aria-controls={listaId}
          aria-autocomplete="list"
          aria-activedescendant={mostrando && realce >= 0 ? `${listaId}-${realce}` : undefined}
          value={texto}
          onChange={(e) => {
            setTexto(e.target.value)
            setAberta(true)
          }}
          onKeyDown={teclar}
          onBlur={() => setAberta(false)}
          onFocus={() => setAberta(true)}
          placeholder="Krenko, Atraxa, The Ur-Dragon…"
          autoComplete="off"
          className="mod-campo op__campo"
          disabled={importando}
        />
        <ul id={listaId} role="listbox" aria-label="Comandantes do catálogo" className="op__sugestoes" hidden={!mostrando}>
          {sugestoes.map((nome, i) => (
            <li
              key={nome}
              id={`${listaId}-${i}`}
              role="option"
              aria-selected={i === realce}
              className={clsx('op__sugestao', i === realce && 'op__sugestao--realce')}
              // `mousedown`, não `click`: o `blur` do campo fecharia a lista antes do clique.
              onMouseDown={(e) => {
                e.preventDefault()
                escolher(nome)
              }}
            >
              {nome}
            </li>
          ))}
        </ul>
      </div>

      <div className="op__lista">
        {escolhidos.length === 0 ? (
          <p className="op__estado">Escolha um ou mais comandantes. Enter adiciona o nome digitado mesmo sem sugestão.</p>
        ) : (
          <ul className="op__itens">
            {escolhidos.map((nome) => (
              <li key={nome} className="op__item op__item--fixo">
                <span className="op__nome">{nome}</span>
                {ids.has(idDoMedio(nome)) ? <Pilula className="op__ja">já importado</Pilula> : null}
                <Botao
                  variante="fantasma"
                  tamanho="compacto"
                  className="op__tirar"
                  aria-label={`Tirar ${nome}`}
                  onClick={() => setEscolhidos((atual) => atual.filter((n) => n !== nome))}
                  disabled={importando}
                >
                  Tirar
                </Botao>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="op__rodape">
        <span className="op__conta">
          {escolhidos.length === 0 ? 'Cada comandante vira um baralho de 100 cartas.' : `${escolhidos.length} ${escolhidos.length === 1 ? 'comandante' : 'comandantes'}`}
        </span>
        <Botao variante="primario" tamanho="compacto" disabled={escolhidos.length === 0 || importando} onClick={importar}>
          {escolhidos.length <= 1 ? 'Importar deck médio' : `Importar ${escolhidos.length} decks médios`}
        </Botao>
      </div>
    </section>
  )
}

function ResumoDaImportacao({ estado }: { estado: EstadoDaImportacao }): ReactElement | null {
  if (estado.fase === 'parado') return null
  if (estado.fase === 'importando') {
    return (
      <p className="op__resumo op__resumo--andando" role="status">
        Importando… {estado.feitos} de {estado.total}
      </p>
    )
  }
  if (estado.fase === 'falhou') {
    return (
      <p className="op__resumo op__resumo--erro" role="alert">
        Nada foi importado: {estado.erro}.
      </p>
    )
  }
  const { plano, gravacao } = estado
  const resumo = resumirPlano(plano)
  const avisos = plano.decks.flatMap((d) => d.avisos.map((a) => `${d.nome}: ${a}`))
  return (
    <div className="op__resumo" role="status">
      <p className="op__frase">{plano.decks.length === 0 ? 'Nenhum deck importado.' : fraseDoResumo(resumo)}</p>
      {gravacao.falha !== null ? <p className="op__erro">Parou depois de gravar {gravacao.gravados}: {gravacao.falha}.</p> : null}
      {resumo.editados.length > 0 ? (
        <p className="op__aviso">
          Mantive {resumo.editados.map((d) => d.nome).join(', ')} como você deixou: foi editado depois da importação. Para trazer a lista nova, apague e importe de novo.
        </p>
      ) : null}
      {avisos.map((a) => (
        <p key={a} className="op__aviso">
          {a}
        </p>
      ))}
      {resumo.comCartasFora.map((d) => (
        <p key={d.id} className="op__fora">
          <strong>{d.nome}</strong>: {d.foraDoCatalogo.length} fora do catálogo, entraram pelo nome ({d.foraDoCatalogo.slice(0, NOMES_CITADOS).join(', ')}
          {d.foraDoCatalogo.length > NOMES_CITADOS ? ` e mais ${d.foraDoCatalogo.length - NOMES_CITADOS}` : ''}).
        </p>
      ))}
      {plano.ignorados.map((i) => (
        <p key={`${i.arquivo}|${i.motivo}`} className="op__erro">
          {i.arquivo}: {i.motivo}.
        </p>
      ))}
    </div>
  )
}

export interface ModalDeOponentesProps extends AdicionarOponentesProps {
  onFechar: () => void
}

/** O mesmo conteúdo num modal próprio, para quem não está em "Meus baralhos" (o Laboratório). */
export function ModalDeOponentes({ onFechar, ...props }: ModalDeOponentesProps): ReactElement {
  useEffect(() => {
    function aoTeclar(evento: globalThis.KeyboardEvent): void {
      if (evento.key !== 'Escape' || listaAbertaNoAlvo(evento)) return
      evento.preventDefault()
      evento.stopPropagation()
      onFechar()
    }
    window.addEventListener('keydown', aoTeclar, true)
    return () => window.removeEventListener('keydown', aoTeclar, true)
  }, [onFechar])

  return (
    <ModalVidro rotulo="Adicionar oponentes" className="op-modal">
      <CabecalhoDoModal titulo="Adicionar oponentes" onFechar={onFechar} />
      <div className="editor-modal__corpo">
        <AdicionarOponentes {...props} />
      </div>
    </ModalVidro>
  )
}

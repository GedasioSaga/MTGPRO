import { useCallback, useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { Botao, estiloCascata } from '../../design/moderno'
import { AdicionarOponentes } from './AdicionarOponentes'
import { CaixaDeBaralho } from './CaixaDeBaralho'
import { ImportarDoForge } from './ImportarDoForge'
import { useImportacaoDoForge } from './useImportacaoDoForge'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
import type { Baralho } from './deckModel'
import { baralhoVazio } from './deckModel'
import { apagarBaralho, listarBaralhos, marcarFavorito } from './deckStorage'
import { listaAbertaNoAlvo } from './listaAberta'
import { ORIGENS_DO_BARALHO, TITULO_DO_GRUPO, separarPorOrigem } from './origemDoBaralho'

export interface BaralhosSalvosProps {
  /** Para marcar qual está aberto — abrir o mesmo de novo perderia edições. */
  idAtual: string
  /** Nome do baralho aberto, para a pergunta de alterações não salvas. */
  nomeAtual: string
  /** O baralho aberto tem alterações que ainda não foram salvas. */
  naoSalvo: boolean
  /** Começa trazendo os decks do Forge — a oferta do baralho vazio. */
  importarDoForgeAoAbrir?: boolean
  onAbrir: (baralho: Baralho) => void
  /** Sai do editor para o duelo, com este baralho no Jogador 1. */
  onJogar: (baralho: Baralho) => void
  /** Salva o baralho aberto; devolve se a gravação deu certo. */
  onSalvarAtual: () => boolean
  /** Um baralho saiu do armazenamento (o editor marca o aberto como não salvo). */
  onApagado: (id: string) => void
  onFechar: () => void
}

/**
 * Formato do baralho novo criado a partir do tile "+". `EditorScreen` guarda o
 * próprio padrão (`modern`) para o botão dele; aqui não há acesso a esse
 * estado, e um baralho recém-criado troca de formato no próprio editor em um
 * clique — não vale duplicar prop só para isso.
 */
const FORMATO_DO_BARALHO_NOVO = 'modern'

type Acao = 'abrir' | 'jogar' | 'novo'

/** O que o jogador pediu e que trocaria o baralho aberto sem salvá-lo. */
interface Pedido {
  acao: Acao
  baralho: Baralho | null
}

const VERBO: Readonly<Record<Acao, string>> = { abrir: 'abrir', jogar: 'jogar', novo: 'criar outro' }

/**
 * Os baralhos guardados neste navegador, em grade de caixas de deck
 * (`CaixaDeBaralho`). Clicar na caixa abre no editor; "Jogar" leva ao duelo com
 * o baralho no Jogador 1; a estrela favorita (e favorito vem primeiro na
 * próxima vez que a grade abrir — reordenar agora tiraria a caixa de baixo do
 * cursor).
 *
 * Apagar pede confirmação no próprio botão (dois cliques), como `VoltarAoMenu`
 * faz para sair da partida. Trocar o baralho aberto com alterações não salvas
 * pergunta numa faixa no topo, com "salvar e seguir" como saída padrão.
 */
export function BaralhosSalvos({
  idAtual,
  nomeAtual,
  naoSalvo,
  importarDoForgeAoAbrir = false,
  onAbrir,
  onJogar,
  onSalvarAtual,
  onApagado,
  onFechar,
}: BaralhosSalvosProps): ReactElement {
  const [baralhos, setBaralhos] = useState<readonly Baralho[]>(() => listarBaralhos())
  const [armado, setArmado] = useState<string | null>(null)
  const [pedido, setPedido] = useState<Pedido | null>(null)
  const [falha, setFalha] = useState<string | null>(null)
  /** "Adicionar oponentes" troca a grade dentro do mesmo modal; Esc ou "Voltar" desfazem. */
  const [vista, setVista] = useState<'grade' | 'oponentes'>('grade')
  const reler = useCallback(() => setBaralhos(listarBaralhos()), [])
  const forge = useImportacaoDoForge(reler)
  const { importar: importarDoForge } = forge

  // O hook ignora o segundo pedido em curso, então o efeito dobrado do modo
  // estrito não importa duas vezes.
  useEffect(() => {
    if (importarDoForgeAoAbrir) importarDoForge()
  }, [importarDoForgeAoAbrir, importarDoForge])

  useEffect(() => {
    function aoTeclar(evento: KeyboardEvent): void {
      if (evento.key !== 'Escape' || listaAbertaNoAlvo(evento)) return
      evento.preventDefault()
      evento.stopPropagation()
      if (vista === 'oponentes') {
        setVista('grade')
        return
      }
      if (pedido !== null) {
        setPedido(null)
        return
      }
      if (armado !== null) {
        setArmado(null)
        return
      }
      onFechar()
    }
    window.addEventListener('keydown', aoTeclar, true)
    return () => window.removeEventListener('keydown', aoTeclar, true)
  }, [onFechar, armado, pedido, vista])

  function executar(acao: Acao, baralho: Baralho | null): void {
    if (acao === 'novo') onAbrir(baralhoVazio(FORMATO_DO_BARALHO_NOVO))
    else if (baralho !== null && acao === 'abrir') onAbrir(baralho)
    else if (baralho !== null) onJogar(baralho)
  }

  function pedir(acao: Acao, baralho: Baralho | null): void {
    // O aberto já está aberto: "abrir de novo" só fecharia a grade — e
    // relê-lo do armazenamento jogaria fora o que não foi salvo.
    if (acao === 'abrir' && baralho?.id === idAtual) {
      onFechar()
      return
    }
    if (!naoSalvo) {
      executar(acao, baralho)
      return
    }
    setPedido({ acao, baralho })
  }

  function confirmar(salvarAntes: boolean): void {
    if (pedido === null) return
    if (salvarAntes && !onSalvarAtual()) {
      setFalha('Não deu para salvar neste navegador; nada foi trocado.')
      return
    }
    setPedido(null)
    executar(pedido.acao, pedido.baralho)
  }

  function apagar(id: string): void {
    if (armado !== id) {
      setArmado(id)
      return
    }
    apagarBaralho(id)
    setArmado(null)
    setBaralhos(listarBaralhos())
    onApagado(id)
  }

  function favoritar(baralho: Baralho): void {
    const proximo = baralho.favorito !== true
    const resultado = marcarFavorito(baralho.id, proximo)
    if (!resultado.ok) {
      setFalha(resultado.erro)
      return
    }
    // Troca no lugar, sem reordenar: ver o comentário do componente.
    setBaralhos((atual) => atual.map((b) => (b.id === baralho.id ? { ...b, favorito: proximo } : b)))
  }

  if (vista === 'oponentes') {
    return (
      <ModalVidro rotulo="Adicionar oponentes" largura="larga">
        <CabecalhoDoModal
          titulo={
            <div className="editor-modal__titulos">
              <h2 className="editor-modal__titulo">Adicionar oponentes</h2>
              <p className="editor-modal__apoio">
                Entram como baralhos seus, num grupo à parte, e servem de oponentes no Laboratório.
              </p>
            </div>
          }
          meio={
            <Botao tamanho="compacto" variante="fantasma" onClick={() => setVista('grade')}>
              Voltar aos baralhos
            </Botao>
          }
          onFechar={onFechar}
        />
        <div className="editor-modal__corpo">
          <AdicionarOponentes onImportados={reler} />
        </div>
      </ModalVidro>
    )
  }

  const grupos = separarPorOrigem(baralhos, (b) => b.id)
  // Só com decks prontos ou médios a grade ganha títulos de grupo; sem eles
  // fica como sempre foi.
  const comGrupos = grupos.precon.length + grupos.medio.length > 0
  let passo = 1

  return (
    <ModalVidro rotulo="Meus baralhos" largura="larga">
      <CabecalhoDoModal
        titulo={
          <div className="editor-modal__titulos">
            <h2 className="editor-modal__titulo">Meus baralhos</h2>
            <p className="editor-modal__apoio">
              {baralhos.length === 0
                ? 'Nenhum baralho salvo ainda. Traga os seus decks do Forge ou comece um novo abaixo.'
                : `${baralhos.length} salvo(s) neste navegador, em ${window.location.host}`}
            </p>
          </div>
        }
        onFechar={onFechar}
      />

      {pedido !== null ? (
        <div className="editor-pergunta" role="alertdialog" aria-labelledby="editor-pergunta-texto">
          <p id="editor-pergunta-texto" className="editor-pergunta__texto">
            <strong>{nomeAtual}</strong> tem alterações não salvas. Salvar antes de {VERBO[pedido.acao]}?
          </p>
          <div className="editor-pergunta__acoes">
            <Botao variante="primario" tamanho="compacto" onClick={() => confirmar(true)} autoFocus>
              Salvar e {VERBO[pedido.acao]}
            </Botao>
            <Botao tamanho="compacto" onClick={() => confirmar(false)}>
              Descartar e {VERBO[pedido.acao]}
            </Botao>
            <Botao tamanho="compacto" variante="fantasma" onClick={() => setPedido(null)}>
              Cancelar
            </Botao>
          </div>
        </div>
      ) : null}

      {falha !== null ? (
        <p className="editor-texto-falha editor-pergunta__falha" role="alert">
          {falha}
        </p>
      ) : null}

      {/* Sem baralho nenhum, trazer os do Forge é a ação principal da grade. */}
      <div className="op-acoes">
        <ImportarDoForge
          estado={forge.estado}
          onImportar={importarDoForge}
          primario={baralhos.length === 0}
          className="editor-forge--modal"
        />
        <Botao tamanho="compacto" onClick={() => setVista('oponentes')}>
          Adicionar oponentes
        </Botao>
      </div>

      <div className="editor-modal__rolagem">
        {ORIGENS_DO_BARALHO.map((origem) => {
          const doGrupo = grupos[origem]
          if (origem !== 'seu' && doGrupo.length === 0) return null
          return (
            <section key={origem} className="op-grupo" aria-label={TITULO_DO_GRUPO[origem]}>
              {comGrupos ? (
                <h3 className="op-grupo__titulo">
                  {TITULO_DO_GRUPO[origem]}
                  <span className="op-grupo__conta">{doGrupo.length}</span>
                </h3>
              ) : null}
              {/* A cascata mora numa casca por item: o `fill-mode` da entrada
                  seguraria `transform: none` e mataria o `scale` da pressão se os
                  dois estivessem no mesmo elemento. */}
              <div className="editor-grade-baralhos">
                {origem === 'seu' ? <TileDoNovo onNovo={() => pedir('novo', null)} /> : null}
                {doGrupo.map((baralho) => (
                  <div key={baralho.id} className="mod-entrada" style={estiloCascata(passo++)}>
                    <CaixaDeBaralho
                      baralho={baralho}
                      aberto={baralho.id === idAtual}
                      armadoParaApagar={armado === baralho.id}
                      onAbrir={() => pedir('abrir', baralho)}
                      onJogar={() => pedir('jogar', baralho)}
                      onFavoritar={() => favoritar(baralho)}
                      onApagar={() => apagar(baralho.id)}
                      onDesarmar={() => setArmado(null)}
                    />
                  </div>
                ))}
              </div>
            </section>
          )
        })}
      </div>
    </ModalVidro>
  )
}

/** O tile "+" que abre um baralho novo; primeiro da grade dos seus baralhos. */
function TileDoNovo({ onNovo }: { onNovo: () => void }): ReactElement {
  return (
    <div className="mod-entrada" style={estiloCascata(0)}>
      <button type="button" onClick={onNovo} className="editor-baralho--novo mod-pressionavel">
        <span className="editor-baralho__sinal" aria-hidden="true">
          <svg viewBox="0 0 20 20" focusable="false">
            <path d="M10 4v12M4 10h12" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
          </svg>
        </span>
        <span className="editor-baralho__novo-rotulo">Baralho novo</span>
      </button>
    </div>
  )
}

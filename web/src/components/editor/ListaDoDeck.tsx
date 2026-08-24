import { clsx } from 'clsx'
import { useState } from 'react'
import type { ReactElement } from 'react'
import { ManaCost } from '../card/ManaCost'
import type { Baralho, CartaCatalogo, EntradaDeck, Zona } from './deckModel'
import { agruparPorTipo, totalDaZona } from './deckModel'
import type { CardSummary } from '../../net/api'
import { TIPO_CATALOGO, aceitaTipo, cargaAtual, encerrarArraste, iniciarArraste } from './arrastarCarta'

export interface ListaDoDeckProps {
  baralho: Baralho
  /** Chaves com alguma violação — o ponto vermelho na linha. */
  chavesComProblema: ReadonlySet<string>
  exigeComandante: boolean
  onAdicionar: (zona: Zona, chave: string) => void
  onRemover: (zona: Zona, chave: string) => void
  onMover: (de: Zona, para: Zona, chave: string) => void
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  /** Carta sob o cursor, para a coluna da direita desenhar a previa. */
  onPreview?: (carta: CartaCatalogo | null) => void
  /** Carta do catalogo SOLTA aqui: soltar no baralho adiciona. */
  onSoltarCarta?: (carta: CardSummary, zona: Zona) => void
}

/**
 * Como o baralho e desenhado.
 *
 * `lista` e denso e responde "o que tenho e quanto"; `grade` empilha as artes
 * por tipo e responde "como este baralho e", que e a leitura que Arena e MTGO
 * dao ao deck pronto. Os dois existem porque as duas perguntas sao reais em
 * momentos diferentes da montagem.
 */
export type ModoDeVista = 'lista' | 'grade'

const VISTAS: readonly { valor: ModoDeVista; rotulo: string; dica: string }[] = [
  { valor: 'lista', rotulo: 'Lista', dica: 'Denso: nome, custo e quantidade' },
  { valor: 'grade', rotulo: 'Grade', dica: 'Artes empilhadas por tipo, como o Arena' },
]

/**
 * O baralho em construção, agrupado por tipo.
 *
 * Agrupar por tipo e não por cor ou custo é o que MTGO, Arena e Moxfield fazem,
 * e pelo mesmo motivo: a pergunta que se faz olhando a lista é "tenho criatura
 * de menos?", não "tenho verde de menos?" — essa outra o painel de análise
 * responde melhor com a curva e a identidade.
 */
export function ListaDoDeck({
  baralho,
  chavesComProblema,
  exigeComandante,
  onAdicionar,
  onRemover,
  onMover,
  onEscolherArte,
  onPreview,
  onSoltarCarta,
}: ListaDoDeckProps): ReactElement {
  const [modo, setModo] = useState<ModoDeVista>('lista')
  /** Cursor sobre a coluna, arrastando algo do catalogo. */
  const [alvoDeSolta, setAlvoDeSolta] = useState(false)
  const totalPrincipal = totalDaZona(baralho.principal) + (baralho.comandante === null ? 0 : 1)

  return (
    <section
      className={clsx('editor-coluna', alvoDeSolta && 'editor-solta-ativa')}
      aria-label="Cartas do baralho"
      onDragOver={(e) => {
        if (onSoltarCarta === undefined || !aceitaTipo(e, TIPO_CATALOGO)) return
        e.preventDefault()
        e.dataTransfer.dropEffect = 'copy'
        setAlvoDeSolta(true)
      }}
      onDragLeave={(e) => {
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return
        setAlvoDeSolta(false)
      }}
      onDrop={(e) => {
        setAlvoDeSolta(false)
        const carga = cargaAtual()
        if (carga === null || carga.origem !== 'catalogo' || onSoltarCarta === undefined) return
        e.preventDefault()
        // Solta na coluna sempre vai para o deck principal. A reserva tem alvo
        // proprio (o botao SB) porque adivinhar zona pelo pixel do ponteiro
        // erraria calado, e o custo do erro e uma carta no lugar errado.
        onSoltarCarta(carga.carta, 'principal')
        encerrarArraste()
      }}
    >
      <header className="editor-coluna-topo">
        <h2 className="caps text-hud text-ink-muted">Baralho</h2>
        <span className="text-[11.5px] text-ink-faint" data-testid="editor-total">
          {totalPrincipal} carta(s)
          {baralho.reserva.length > 0 ? ` · reserva ${totalDaZona(baralho.reserva)}` : ''}
        </span>
        <div className="metal-well ml-auto flex gap-0.5 rounded-md p-0.5" role="radiogroup" aria-label="Como ver o baralho">
          {VISTAS.map((v) => (
            <button
              key={v.valor}
              type="button"
              role="radio"
              aria-checked={modo === v.valor}
              title={v.dica}
              onClick={() => setModo(v.valor)}
              className={clsx(
                'cursor-pointer rounded-sm px-2 py-0.5 text-[10.5px] font-semibold',
                'transition-[background-color,color] duration-[var(--duration-micro)]',
                modo === v.valor
                  ? 'bg-accent text-ink-inverse'
                  : 'text-ink-muted hover:bg-white/8 hover:text-ink-strong',
              )}
            >
              {v.rotulo}
            </button>
          ))}
        </div>
      </header>

      <div className="editor-rolagem">
        {modo === 'grade' ? (
          <GradeDoDeck
            baralho={baralho}
            chavesComProblema={chavesComProblema}
            onEscolherArte={onEscolherArte}
            onPreview={onPreview}
          />
        ) : (
        <>
        {exigeComandante ? (
          <div className="editor-grupo">
            <h3 className="editor-grupo-titulo">
              Comandante
              <span className="editor-grupo-total">{baralho.comandante === null ? 0 : 1}</span>
            </h3>
            {baralho.comandante === null ? (
              <p className="px-4 pb-2 text-[11.5px] text-ink-faint">
                Nenhum declarado. Use ★ numa criatura lendária da busca.
              </p>
            ) : (
              <Linha
                entrada={baralho.comandante}
                zona="comandante"
                comProblema={chavesComProblema.has(baralho.comandante.carta.chave)}
                onAdicionar={onAdicionar}
                onRemover={onRemover}
                onMover={onMover}
                onEscolherArte={onEscolherArte}
                onPreview={onPreview}
              />
            )}
          </div>
        ) : null}

        {baralho.principal.length === 0 ? (
          <p className="px-4 py-4 text-[12.5px] text-ink-muted">
            Baralho vazio. Busque uma carta à esquerda e clique em <strong>+</strong>.
          </p>
        ) : (
          agruparPorTipo(baralho.principal).map((grupo) => (
            <div key={grupo.tipo} className="editor-grupo">
              <h3 className="editor-grupo-titulo">
                {grupo.tipo}
                <span className="editor-grupo-total">{totalDaZona(grupo.entradas)}</span>
              </h3>
              {grupo.entradas.map((entrada) => (
                <Linha
                  key={entrada.carta.chave}
                  entrada={entrada}
                  zona="principal"
                  comProblema={chavesComProblema.has(entrada.carta.chave)}
                  onAdicionar={onAdicionar}
                  onRemover={onRemover}
                  onMover={onMover}
                  onEscolherArte={onEscolherArte}
                onPreview={onPreview}
                />
              ))}
            </div>
          ))
        )}

        {baralho.reserva.length > 0 ? (
          <div className="editor-grupo">
            <h3 className="editor-grupo-titulo">
              Reserva
              <span className="editor-grupo-total">{totalDaZona(baralho.reserva)}</span>
            </h3>
            {baralho.reserva.map((entrada) => (
              <Linha
                key={entrada.carta.chave}
                entrada={entrada}
                zona="reserva"
                comProblema={chavesComProblema.has(entrada.carta.chave)}
                onAdicionar={onAdicionar}
                onRemover={onRemover}
                onMover={onMover}
                onEscolherArte={onEscolherArte}
                onPreview={onPreview}
              />
            ))}
          </div>
        ) : null}
        </>
        )}
      </div>
    </section>
  )
}

interface LinhaProps {
  entrada: EntradaDeck
  zona: Zona
  comProblema: boolean
  onAdicionar: (zona: Zona, chave: string) => void
  onRemover: (zona: Zona, chave: string) => void
  onMover: (de: Zona, para: Zona, chave: string) => void
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  onPreview?: (carta: CartaCatalogo | null) => void
}

function Linha({
  entrada,
  zona,
  comProblema,
  onAdicionar,
  onRemover,
  onMover,
  onEscolherArte,
  onPreview,
}: LinhaProps): ReactElement {
  const { carta } = entrada
  const destino: Zona = zona === 'reserva' ? 'principal' : 'reserva'
  // A impressao escolhida vence a padrao: quem trocou a arte quer VER a arte
  // que escolheu, tanto na miniatura quanto na previa.
  const miniatura = entrada.imagemEscolhida ?? carta.imageArtCrop

  return (
    <div
      className={clsx('editor-linha-deck', comProblema && 'editor-linha-ilegal')}
      draggable
      onDragStart={(e) =>
        iniciarArraste(e, { origem: 'deck', zona, chave: carta.chave, nome: carta.nome })
      }
      onDragEnd={encerrarArraste}
      onMouseEnter={() => onPreview?.(carta)}
      onFocus={() => onPreview?.(carta)}
      onMouseLeave={() => onPreview?.(null)}
      onBlur={() => onPreview?.(null)}
    >
      <span className="editor-quantidade" aria-label={`${entrada.quantidade} cópias`}>
        {entrada.quantidade}
      </span>

      {miniatura === null ? (
        <span className="editor-mini-vazia" aria-hidden />
      ) : (
        <img src={miniatura} alt="" loading="lazy" className="editor-mini" />
      )}

      <button
        type="button"
        title="Escolher a arte"
        aria-label={`Escolher a arte de ${carta.nome}`}
        onClick={() => onEscolherArte(zona, entrada)}
        className="editor-nome"
      >
        <span className="truncate">{carta.nome}</span>
        {carta.playable ? null : (
          <span className="shrink-0 text-[#c9a227]" title={carta.unsupportedReason ?? 'sem regras'}>
            ⚠
          </span>
        )}
        {/*
          O nome SEMPRE foi o botão que abre a galeria de impressões, e nada
          na tela dizia isso — um critic de contexto fresco comparou o editor
          com a coleção do Magic Online e apontou "não dá para ver as outras
          versões" como o maior vão, sem saber que o recurso já existia.
          Recurso invisível é recurso que não existe.

          Fica `aria-hidden` porque o botão que o contém já se anuncia por
          `aria-label` ("Escolher a arte de X"): quem usa leitor de tela nunca
          teve esse problema, e ler o glifo de novo só repetiria a informação.
        */}
        <span className="editor-tem-artes" aria-hidden>
          ⧉
        </span>
      </button>

      <ManaCost cost={carta.manaCost} size="12px" className="shrink-0" />

      <div className="editor-acoes">
        <button
          type="button"
          aria-label={`Remover uma cópia de ${carta.nome}`}
          title="Remover uma cópia"
          onClick={() => onRemover(zona, carta.chave)}
          className="editor-botao-mini"
        >
          −
        </button>
        {zona === 'comandante' ? null : (
          <>
            <button
              type="button"
              aria-label={`Adicionar uma cópia de ${carta.nome}`}
              title="Adicionar uma cópia"
              onClick={() => onAdicionar(zona, carta.chave)}
              className="editor-botao-mini"
            >
              +
            </button>
            <button
              type="button"
              aria-label={
                zona === 'reserva'
                  ? `Mover ${carta.nome} para o deck principal`
                  : `Mover ${carta.nome} para a reserva`
              }
              title={zona === 'reserva' ? 'Mover para o principal' : 'Mover para a reserva'}
              onClick={() => onMover(zona, destino, carta.chave)}
              className="editor-botao-mini"
            >
              {zona === 'reserva' ? '↑' : '↓'}
            </button>
          </>
        )}
      </div>
    </div>
  )
}

interface GradeDoDeckProps {
  baralho: Baralho
  chavesComProblema: ReadonlySet<string>
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  onPreview?: (carta: CartaCatalogo | null) => void
}

/**
 * O baralho em pilhas de arte, uma coluna por tipo.
 *
 * É a leitura que Arena e MTGO dão ao deck pronto, e ela responde outra
 * pergunta que a lista: "como este baralho é" em vez de "o que tenho e quanto".
 * A sobreposição vertical é o ponto — mostrar a faixa de cima de cada carta
 * basta para reconhecê-la, e cabe três vezes mais carta na mesma altura.
 *
 * A quantidade vira selo `×N` em vez de N cartas repetidas: o baralho de
 * Commander é singleton e ficaria idêntico, e no resto o selo é mais rápido de
 * ler que contar sobreposições.
 */
function GradeDoDeck({
  baralho,
  chavesComProblema,
  onEscolherArte,
  onPreview,
}: GradeDoDeckProps): ReactElement {
  const grupos = agruparPorTipo(baralho.principal)
  const comandante = baralho.comandante

  if (grupos.length === 0 && comandante === null) {
    return (
      <p className="px-4 py-4 text-[12.5px] text-ink-muted">
        Baralho vazio. Busque uma carta à esquerda e clique em <strong>+</strong>.
      </p>
    )
  }

  return (
    <div className="editor-grade">
      {comandante === null ? null : (
        <PilhaDeArte
          titulo="Comandante"
          entradas={[comandante]}
          zona="comandante"
          chavesComProblema={chavesComProblema}
          onEscolherArte={onEscolherArte}
          onPreview={onPreview}
        />
      )}
      {grupos.map((grupo) => (
        <PilhaDeArte
          key={grupo.tipo}
          titulo={grupo.tipo}
          entradas={grupo.entradas}
          zona="principal"
          chavesComProblema={chavesComProblema}
          onEscolherArte={onEscolherArte}
          onPreview={onPreview}
        />
      ))}
      {baralho.reserva.length === 0 ? null : (
        <PilhaDeArte
          titulo="Reserva"
          entradas={baralho.reserva}
          zona="reserva"
          chavesComProblema={chavesComProblema}
          onEscolherArte={onEscolherArte}
          onPreview={onPreview}
        />
      )}
    </div>
  )
}

interface PilhaDeArteProps {
  titulo: string
  entradas: readonly EntradaDeck[]
  zona: Zona
  chavesComProblema: ReadonlySet<string>
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  onPreview?: (carta: CartaCatalogo | null) => void
}

function PilhaDeArte({
  titulo,
  entradas,
  zona,
  chavesComProblema,
  onEscolherArte,
  onPreview,
}: PilhaDeArteProps): ReactElement {
  return (
    <section className="editor-pilha" aria-label={`${titulo}, ${totalDaZona(entradas)} carta(s)`}>
      <h3 className="editor-grupo-titulo">
        {titulo}
        <span className="editor-grupo-total">{totalDaZona(entradas)}</span>
      </h3>
      <div className="editor-pilha-cartas">
        {entradas.map((entrada) => {
          const { carta } = entrada
          const arte = entrada.imagemEscolhida ?? carta.imageNormal ?? carta.imageArtCrop
          return (
            <button
              key={carta.chave}
              type="button"
              aria-label={`${carta.nome}, ${entrada.quantidade} cópia(s). Escolher a arte.`}
              onClick={() => onEscolherArte(zona, entrada)}
              draggable
              onDragStart={(e) =>
                iniciarArraste(e, { origem: 'deck', zona, chave: carta.chave, nome: carta.nome })
              }
              onDragEnd={encerrarArraste}
              onMouseEnter={() => onPreview?.(carta)}
              onFocus={() => onPreview?.(carta)}
              onMouseLeave={() => onPreview?.(null)}
              onBlur={() => onPreview?.(null)}
              className={clsx(
                'editor-pilha-carta',
                chavesComProblema.has(carta.chave) && 'editor-pilha-ilegal',
              )}
            >
              {arte === null ? (
                // Carta curada em Lua não tem impressão no Scryfall. Sem arte,
                // o nome é a única coisa que a identifica na pilha.
                <span className="editor-pilha-sem-arte">{carta.nome}</span>
              ) : (
                <img src={arte} alt="" loading="lazy" />
              )}
              {entrada.quantidade > 1 ? (
                <span className="editor-pilha-qtd">×{entrada.quantidade}</span>
              ) : null}
            </button>
          )
        })}
      </div>
    </section>
  )
}

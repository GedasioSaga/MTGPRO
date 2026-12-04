/**
 * O modal de zona (defeito 10): clicar no ícone de cemitério/exílio/comando/
 * mão no `PlayerDetailsPanel` abre o conteúdo real dela.
 *
 * Avaliei reusar `card/CardGallery.tsx` e `card/CardModal.tsx` antes de
 * escrever este arquivo (pedido explícito da tarefa) — nenhum dos dois serve:
 * `CardGallery` é uma vitrine estática de design, com cartas sintéticas
 * cravadas no arquivo, sem prop de entrada nenhuma. `CardModal` existe para o
 * CATÁLOGO (`CardBrowser`) e exige `CardSummary`/`oracleId` para buscar
 * legalidade e outras impressões no servidor — uma carta de PARTIDA
 * (`CardView`) não tem `oracleId`, e mostrar "consultando legalidade…" para
 * uma carta que já está em jogo seria informação que não faz sentido aqui.
 * O que sobra em comum é só a moldura (`metal-plate`, portal pro `body`) —
 * pouco o bastante para justificar um componente PRÓPRIO, pequeno, em vez de
 * forçar util alheio a fazer um papel que não é o dele.
 *
 * **A carta aqui é `CardFace`, não `Card`, desde 27/08/2026.** Esta era a
 * última superfície da MESA que desenhava a carta montada em HTML mesmo
 * quando a imagem impressa existia — todas as outras (campo, mão, pilha, log,
 * painel de imagem) já passam por `CardFace`, que tenta a imagem primeiro e
 * só cai na moldura enquanto ela não chega. O usuário pediu "eu quero só
 * imagem"; era aqui que a exceção morava.
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { createPortal } from 'react-dom'
import { Botao, Pilula } from '../../../design/moderno'
import { CardFace } from '../play/CardFace'
import { MenuDeDesempate } from '../play/MenuDeDesempate'
import type { CardView, ChoiceOption, ObjectId } from '../../../types/protocol'
import type { GrupoDaJanela } from '../input/escolhaMultipla'
import { ATRIBUTO_DA_JANELA, useEscDaMesa } from '../input/useEscDaMesa'
import { gatilhoDaZona, menuDaZona } from './gatilhoDaZona'
import type { GatilhoDaZona } from './gatilhoDaZona'
import './field.css'

/** Rótulo do rodapé que segue em frente: "Concluir (2 selecionados)", "OK". */
const BOTAO_QUE_CONCLUI = /^(concluir|ok|confirmar|done)\b/i

export interface ZoneModalProps {
  title: string
  cards: readonly CardView[]
  /**
   * Mensagem no lugar da grade — usada quando a zona é OCULTA por regra
   * (biblioteca de qualquer um, mão alheia) ou quando o motor simplesmente
   * não modela aquela zona ainda (flashback/extra/sideboard, sempre 0 em
   * `PlayerDetailsPanel.tsx:177-179`). Um clique que abre e explica por que
   * não há nada para ver é melhor que um clique que não faz nada — é
   * exatamente o padrão de bug que este defeito (10) já era: clique morto e
   * sem explicação.
   */
  aviso?: string | null
  /**
   * As opções da pergunta em aberto, por carta. A carta que tem opção ganha a
   * aura de jogável e vira o gatilho: uma opção responde no clique, várias
   * abrem o menu de desempate (`gatilhoDaZona.ts`). Sem isto o modal era só
   * leitura e o comandante não tinha gesto na zona onde o jogador o procura
   * (relato de 12/10/2026); o botão "Conjurar Urabrask" embaixo da carta saiu
   * em 04/12/2026, a pedido.
   */
  acoes?: ReadonlyMap<ObjectId, readonly ChoiceOption[]>
  /** Responde a pergunta com o `ChoiceOption.index`; quem chama fecha o modal. */
  onAcao?: (index: number) => void
  onClose: () => void
  /**
   * Janela aberta sozinha por uma pergunta de escolher carta fora da mesa
   * (`escolhaMultipla.ts::gruposDaPergunta`): uma seção por dono e zona, a
   * escolhível acesa e clicável, as outras apagadas. No lugar de `cards`.
   */
  grupos?: readonly GrupoDaJanela[]
  /** Já escolhidas: 0 = check, n = ordem. */
  marcas?: ReadonlyMap<ObjectId, number>
  /** "Concluir (2 selecionados)", "Cancelar": as opções sem carta, no rodapé. */
  rodape?: readonly ChoiceOption[]
}

export function ZoneModal({
  title,
  cards,
  aviso = null,
  acoes,
  onAcao,
  onClose,
  grupos,
  marcas,
  rodape = [],
}: ZoneModalProps): ReactElement {
  const painelRef = useRef<HTMLDivElement | null>(null)
  /** A carta com o menu de desempate aberto: no máximo uma, como na mão. */
  const [menuDe, setMenuDe] = useState<ObjectId | null>(null)
  const alternarMenu = useCallback((id: ObjectId) => setMenuDe((atual) => (atual === id ? null : id)), [])
  const fecharMenu = useCallback(() => setMenuDe(null), [])
  // Só a grade de `cards` tem carta com gatilho: a janela da pergunta
  // (`grupos`) e o aviso não abrem menu.
  const menuNaTela = menuDaZona(
    menuDe,
    grupos === undefined && aviso === null ? cards : [],
    onAcao === undefined ? undefined : acoes,
  )

  useEffect(() => {
    painelRef.current?.focus()
  }, [])

  // A pergunta mudou com o menu aberto e ele sumiu sem `onFechar`: o id sai
  // também, senão o menu reabriria sozinho (e roubaria o foco) na próxima
  // pergunta que desse duas ações à mesma carta.
  useEffect(() => {
    if (menuNaTela === null) setMenuDe(null)
  }, [menuNaTela])

  // Esc fecha SÓ a janela, mesmo com o modo de alvo aberto embaixo dela (o
  // Reanimate abre os dois): o segundo Esc é que cancela (`pilhaDoEsc.ts`).
  // Com o menu da carta aberto, a janela sai da pilha: o Esc é do menu, que
  // fecha sozinho e devolve o foco à carta, e a janela fica.
  useEscDaMesa('janela', onClose, menuNaTela === null)

  // Véu sem `backdrop-filter`: o desfoque de tela inteira seria refeito por
  // cima da mesa a cada quadro em que algo nela se mexesse (regra da mesa).
  return createPortal(
    <div className="forge-zona" onClick={onClose}>
      <div
        ref={painelRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        {...{ [ATRIBUTO_DA_JANELA]: '' }}
        aria-label={title}
        onClick={(event) => event.stopPropagation()}
        className="forge-zona__painel"
      >
        <header className="forge-zona__topo">
          <h2 className="forge-zona__titulo">{title}</h2>
          {grupos !== undefined ? null : aviso === null ? (
            <Pilula>{cards.length === 1 ? '1 carta' : `${cards.length} cartas`}</Pilula>
          ) : null}
          <Botao tamanho="compacto" className="forge-zona__fechar" onClick={onClose}>
            Fechar
          </Botao>
        </header>

        <div className="forge-zona__corpo">
          {grupos !== undefined ? (
            grupos.map((grupo) => (
              <section key={grupo.chave} className="forge-zona__grupo" aria-label={grupo.titulo}>
                <h3 className="forge-zona__subtitulo">
                  {grupo.titulo}
                  <span className="forge-zona__conta">
                    {grupo.escolhiveis.size} de {grupo.cartas.length} escolhíveis
                  </span>
                </h3>
                <div className="forge-zona__grade">
                  {grupo.cartas.map((card) => {
                    const opcoes = acoes?.get(card.id) ?? []
                    const escolhivel = grupo.escolhiveis.has(card.id) && opcoes.length > 0
                    // Uma opção: a carta É o botão. Várias (raro): um botão por opção.
                    const unica = opcoes.length === 1 ? opcoes[0] : null
                    return (
                      <div
                        key={card.id}
                        className={escolhivel ? 'forge-zona__item' : 'forge-zona__item forge-zona__item--apagada'}
                      >
                        <CardFace
                          card={card}
                          size="medium"
                          detailOnHover={false}
                          className={escolhivel && marcas?.get(card.id) === undefined ? 'forgePlayable' : undefined}
                          interactive={unica !== null}
                          onSelect={unica !== null ? () => onAcao?.(unica.index) : undefined}
                          marca={marcas?.get(card.id)}
                        />
                        {escolhivel && unica === null ? (
                          <div className="forge-zona__acoes">
                            {opcoes.map((opcao) => (
                              <Botao key={opcao.index} variante="primario" tamanho="compacto" onClick={() => onAcao?.(opcao.index)}>
                                {opcao.label}
                              </Botao>
                            ))}
                          </div>
                        ) : null}
                      </div>
                    )
                  })}
                </div>
              </section>
            ))
          ) : aviso !== null ? (
            <p className="forge-zona__aviso">{aviso}</p>
          ) : cards.length === 0 ? (
            <p className="forge-zona__aviso">Vazia.</p>
          ) : (
            <div className="forge-zona__grade">
              {cards.map((card) => {
                const gatilho = gatilhoDaZona(onAcao === undefined ? [] : (acoes?.get(card.id) ?? []))
                if (onAcao === undefined || gatilho.tipo === 'nada') {
                  return <CardFace key={card.id} card={card} size="medium" detailOnHover={false} />
                }
                return (
                  <CartaComAcao
                    key={card.id}
                    card={card}
                    gatilho={gatilho}
                    menuAberto={menuNaTela === card.id}
                    onAlternarMenu={alternarMenu}
                    onFecharMenu={fecharMenu}
                    onAcao={onAcao}
                  />
                )
              })}
            </div>
          )}
        </div>

        {rodape.length > 0 ? (
          <footer className="forge-zona__rodape">
            {rodape.map((opcao) => (
              <Botao
                key={opcao.index}
                // Primário só o que conclui. Com "Cancelar" sozinho (alvo do
                // Reanimate), ele era o botão ciano da janela: desistir da
                // mágica com cara de seguir em frente.
                variante={BOTAO_QUE_CONCLUI.test(opcao.label.trim()) ? 'primario' : 'secundario'}
                tamanho="compacto"
                onClick={() => onAcao?.(opcao.index)}
              >
                {opcao.label}
              </Botao>
            ))}
          </footer>
        ) : null}
      </div>
    </div>,
    document.body,
  )
}

interface CartaComAcaoProps {
  card: CardView
  /** Nunca `nada`: carta sem opção é desenhada só para leitura, sem isto. */
  gatilho: Exclude<GatilhoDaZona, { tipo: 'nada' }>
  menuAberto: boolean
  onAlternarMenu: (id: ObjectId) => void
  onFecharMenu: () => void
  onAcao: (index: number) => void
}

/**
 * A carta da zona que responde a pergunta (o comandante conjurável): ela é o
 * gatilho, sem botão embaixo. Componente próprio pela âncora do menu, uma por
 * carta, como `CartaDaMao` em `Hand.tsx`.
 */
function CartaComAcao({
  card,
  gatilho,
  menuAberto,
  onAlternarMenu,
  onFecharMenu,
  onAcao,
}: CartaComAcaoProps): ReactElement {
  const cartaRef = useRef<HTMLDivElement | null>(null)

  function selecionar(): void {
    if (gatilho.tipo === 'responde') onAcao(gatilho.index)
    else onAlternarMenu(card.id)
  }

  return (
    <div ref={cartaRef} className="forge-zona__item" title={gatilho.rotulo}>
      <CardFace
        card={card}
        size="medium"
        detailOnHover={false}
        className="forgePlayable"
        interactive
        onSelect={selecionar}
        rotuloAcessivel={gatilho.rotulo}
      />
      {menuAberto && gatilho.tipo === 'menu' ? (
        <MenuDeDesempate
          ancora={cartaRef}
          nome={card.name ?? 'carta'}
          opcoes={gatilho.opcoes}
          onEscolher={(opcao) => {
            onFecharMenu()
            onAcao(opcao.index)
          }}
          onFechar={onFecharMenu}
          naJanela
        />
      ) : null}
    </div>
  )
}

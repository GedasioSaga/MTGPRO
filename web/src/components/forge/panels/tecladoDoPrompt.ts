/**
 * O teclado global da mesa: 1..9, Enter e Esc.
 *
 * Decisão pura, separada do `PromptPanel` para dar para testar: entra o que
 * importa de um `keydown` e o estado da pergunta, sai o que fazer — ou nada.
 * Mesmo desenho de `hud/lobby.ts::deveIniciarComEnter`.
 *
 * As regras, cada uma de um achado da revisão R2 (12/10/2026):
 *
 * - **O número é o que a tela mostra.** `1` é a primeira opção da LISTA do
 *   prompt, não `choice.options[0]`. Antes o `3` respondia a terceira opção
 *   da pergunta inteira — que podia ser "Conceder", opção que nem aparece na
 *   lista e tem confirmação dupla no botão do dock.
 * - **Combate, alvo e camada aberta desligam os números.** Em combate e no
 *   modo de alvo a resposta é o clique na mesa; com um modal, um menu ou o
 *   cemitério aberto, a tecla é de quem está por cima.
 * - **Enter num controle com foco de teclado é do controle.** O botão (ou a
 *   carta, `role="button"`) já faz algo com o Enter; tratar aqui também
 *   disparava duas ações com uma tecla. Foco que veio do MOUSE não conta: quem
 *   clicou num chip de fase e aperta Enter quer o OK, não alternar o chip de
 *   novo (ver `PromptPanel`, que impede o botão de também agir).
 * - **Esc com camada aberta fecha a camada.** Antes ele respondia "Novo sete"
 *   no mulligan enquanto fechava o cemitério.
 */

/**
 * O que conta como camada por cima da mesa: modal (`aria-modal`) ou um menu
 * aberto que se marca com `data-camada-aberta` (o "+N" e o menu do dock, o
 * menuzinho de desempate da carta). Com uma delas aberta, Esc e Enter são dela.
 */
export const SELETOR_CAMADA = '[aria-modal="true"], [data-camada-aberta]'

/** Controles que já fazem algo com Enter — mesma lista do lobby (`MatchSetup`). */
export const SELETOR_CONTROLE =
  'button, a[href], input, select, textarea, summary, [role="button"], [role="menuitem"], [role="option"], [role="radio"], [role="tab"], [contenteditable=""], [contenteditable="true"]'

/** O que importa de um `keydown`, já lido do DOM por quem chama. */
export interface TeclaDaMesa {
  tecla: string
  /** Tecla segurada: um Enter apertado não pode atravessar várias perguntas. */
  repetida: boolean
  /** IME no meio de uma composição: o Enter confirma o texto, não a mesa. */
  compondo: boolean
  /** Ctrl, Alt ou Meta junto: Ctrl+1 troca de aba no navegador. */
  modificador: boolean
  /** Já tratado por outro ouvinte. */
  tratado: boolean
  /** O foco está num campo de texto. */
  digitando: boolean
  /** O foco está num controle que faz algo com Enter, e chegou lá pelo teclado. */
  controleComFocoDeTeclado: boolean
  /** Diálogo, menu ou modal aberto por cima da mesa. */
  camadaAberta: boolean
}

/** O que importa da pergunta em aberto. */
export interface EstadoDoPrompt {
  emCombate: boolean
  escolhendoAlvo: boolean
  /** Passou o prazo: a reserva já decidiu no servidor, nada aqui vale mais. */
  prazoEsgotado: boolean
  /** O botão OK está habilitado. */
  okDisponivel: boolean
  /** Índice (do servidor) da opção que o Esc responde — só numa decisão binária. */
  indiceDoEsc: number | null
  /** Índices (do servidor) das opções da lista, na ordem em que aparecem: o `1` é o primeiro. */
  atalhos: readonly number[]
}

export type AcaoDaTecla = { readonly tipo: 'ok' } | { readonly tipo: 'responde'; readonly index: number }

/** Os números só vão até 9: uma tecla, um dígito. */
const ULTIMO_ATALHO = 9

/** Os índices que ganham número, na ordem da lista. Só as nove primeiras. */
export function atalhosDaLista(lista: readonly { index: number }[]): number[] {
  return lista.slice(0, ULTIMO_ATALHO).map((o) => o.index)
}

/**
 * De onde veio o foco atual: teclado (Tab) ou ponteiro (clique).
 *
 * Existe porque `:focus-visible` não responde isso na hora em que importa —
 * medido no Chromium em 12/10/2026: clique num botão, Enter, e o botão já
 * casa `:focus-visible` dentro do próprio `keydown`. Quem chama liga os três
 * avisos a `pointerdown`, `keydown` e `focusin` da janela, em captura.
 */
export interface OrigemDoFoco {
  apontou: () => void
  teclou: () => void
  focou: () => void
  focoPorTeclado: () => boolean
}

export function criarOrigemDoFoco(): OrigemDoFoco {
  let ultimaInteracao: 'teclado' | 'ponteiro' = 'ponteiro'
  let doFocoAtual: 'teclado' | 'ponteiro' = 'ponteiro'
  return {
    apontou: () => {
      ultimaInteracao = 'ponteiro'
    },
    teclou: () => {
      ultimaInteracao = 'teclado'
    },
    focou: () => {
      doFocoAtual = ultimaInteracao
    },
    focoPorTeclado: () => doFocoAtual === 'teclado',
  }
}

/** O que a tecla faz na mesa agora, ou `null` quando ela não é da mesa. */
export function acaoDaTecla(t: TeclaDaMesa, p: EstadoDoPrompt): AcaoDaTecla | null {
  if (t.repetida || t.compondo || t.modificador || t.tratado || t.digitando) return null
  if (t.camadaAberta || p.prazoEsgotado) return null

  if (t.tecla === 'Escape') {
    // Combate não tem para onde voltar; o modo de alvo tem dono próprio
    // (`ForgeMatch`), e End Turn por Esc seria acidente sem desfazer.
    if (p.emCombate || p.escolhendoAlvo || p.indiceDoEsc === null) return null
    return { tipo: 'responde', index: p.indiceDoEsc }
  }

  if (t.tecla === 'Enter') {
    if (t.controleComFocoDeTeclado || p.escolhendoAlvo || !p.okDisponivel) return null
    return { tipo: 'ok' }
  }

  if (p.emCombate || p.escolhendoAlvo) return null
  if (!/^[1-9]$/.test(t.tecla)) return null
  const index = p.atalhos[Number(t.tecla) - 1]
  return index === undefined ? null : { tipo: 'responde', index }
}

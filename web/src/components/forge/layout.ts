/**
 * O modelo do dock: quais painéis existem e onde eles começam.
 *
 * A geometria não foi desenhada aqui — ela é `forge-gui/res/defaults/match.xml`
 * transcrito. Aquele arquivo declara oito células em frações de 0 a 1, e é o
 * layout que todo mundo que abre o Forge desktop vê antes de mexer em nada.
 *
 * As frações são da área de conteúdo inteira e as células são CONTÍGUAS: o
 * `x+w` de uma é o `x` da vizinha (`SLayoutIO.java:466-486` lê a fração crua e
 * `SResizingUtil.java:145-191` converte para pixel com `Math.round`, justamente
 * para não sobrar meio pixel entre duas células). Não existe margem entre
 * células; a faixa de 5px que parece margem é a alça de redimensionamento
 * desenhada DENTRO de cada uma (ver `DOCK.BORDER_T` em `skin.ts`).
 */

import type { PlayerId } from '../../types/protocol.ts'

/**
 * `EDocID` (`forge/gui/framework/EDocID.java:93-120`).
 *
 * Campos e mãos são indexados por assento — o Forge reserva oito de cada
 * (`FIELD_0..7`, `HAND_0..7`, `EDocID.java:103-120`). Nós paramos em quatro
 * porque quatro é o limite de mesa que este projeto vai ter, mas o índice é o
 * mesmo: `FIELD_<n>` é o campo do assento `n`.
 */
export type DocId =
  | 'REPORT_STACK'
  | 'REPORT_COMBAT'
  | 'REPORT_LOG'
  | 'REPORT_DEPENDENCIES'
  | 'REPORT_STATS'
  | 'BUTTON_DOCK'
  | 'REPORT_MESSAGE'
  | 'DEV_MODE'
  | 'CARD_DETAIL'
  | 'CARD_PICTURE'
  | `FIELD_${0 | 1 | 2 | 3}`
  | `HAND_${0 | 1 | 2 | 3}`

/** Limite de assentos desta mesa. O Forge vai a oito; nós, a quatro. */
export const MAX_SEATS = 4

export function fieldDoc(seat: PlayerId): DocId {
  return `FIELD_${seat as 0 | 1 | 2 | 3}`
}

export function handDoc(seat: PlayerId): DocId {
  return `HAND_${seat as 0 | 1 | 2 | 3}`
}

/** O assento embutido num `FIELD_n`/`HAND_n`, ou `null` se o doc não é de assento. */
export function seatOfDoc(id: DocId): PlayerId | null {
  const m = /^(?:FIELD|HAND)_(\d)$/.exec(id)
  return m === null ? null : Number(m[1])
}

/** Retângulo em frações de 0 a 1 da área de conteúdo. */
export interface CellRect {
  x: number
  y: number
  w: number
  h: number
}

export interface DockCell {
  /** Estável enquanto a célula existir; muda quando o usuário divide ou funde. */
  id: string
  rect: CellRect
  /** Ordem das abas, da esquerda para a direita. */
  docs: DocId[]
  /** Qual aba está à frente. Sempre um membro de `docs`. */
  active: DocId
}

export type DockLayout = DockCell[]

/**
 * `forge-gui/res/defaults/match.xml`, transcrito célula a célula.
 *
 * A ordem das abas dentro de cada célula é a ordem do XML, e ela importa: a
 * primeira listada é a que abre ativa.
 */
export const DEFAULT_MATCH_LAYOUT: DockLayout = [
  {
    id: 'c-reports',
    rect: { x: 0.0, y: 0.0, w: 0.2, h: 0.617 },
    // `REPORT_STATS` não é do `match.xml`: é nosso. A leitura de partida vivia
    // num trilho flutuante na borda direita da tela, fora do dock — um painel
    // que o dock não conhecia, não podia mover e não podia empilhar com os
    // outros. Como ela É um relatório, o lugar dela é junto dos relatórios.
    docs: ['REPORT_STACK', 'REPORT_COMBAT', 'REPORT_LOG', 'REPORT_DEPENDENCIES', 'REPORT_STATS'],
    active: 'REPORT_STACK',
  },
  {
    id: 'c-dock',
    rect: { x: 0.0, y: 0.617, w: 0.2, h: 0.115 },
    docs: ['BUTTON_DOCK'],
    active: 'BUTTON_DOCK',
  },
  {
    id: 'c-message',
    rect: { x: 0.0, y: 0.732, w: 0.2, h: 0.268 },
    docs: ['REPORT_MESSAGE', 'DEV_MODE'],
    active: 'REPORT_MESSAGE',
  },
  {
    id: 'c-field-top',
    rect: { x: 0.2, y: 0.0, w: 0.6, h: 0.364 },
    docs: ['FIELD_1'],
    active: 'FIELD_1',
  },
  {
    id: 'c-hand',
    rect: { x: 0.2, y: 0.732, w: 0.6, h: 0.268 },
    docs: ['HAND_0'],
    active: 'HAND_0',
  },
  {
    id: 'c-detail',
    rect: { x: 0.8, y: 0.0, w: 0.2, h: 0.466 },
    docs: ['CARD_DETAIL'],
    active: 'CARD_DETAIL',
  },
  {
    id: 'c-field-bottom',
    rect: { x: 0.2, y: 0.364, w: 0.6, h: 0.368 },
    docs: ['FIELD_0'],
    active: 'FIELD_0',
  },
  {
    id: 'c-picture',
    rect: { x: 0.8, y: 0.466, w: 0.2, h: 0.534 },
    docs: ['CARD_PICTURE'],
    active: 'CARD_PICTURE',
  },
]

/**
 * Títulos das abas que não dependem de quem está sentado.
 *
 * Os que dependem — campo e mão — saem de `docTitle` abaixo, porque o Forge
 * escreve o NOME DO JOGADOR na aba, não um rótulo genérico.
 *
 * Em português desde o redesign de 11/10/2026 (o desenho aprovado escreve
 * "Pilha 0", "Combate 0", "Carta em foco", "Sua mão"). "Log", "Dock",
 * "Prompt" e "Dev Mode" ficam como no Forge: são os nomes que o jogador de
 * Forge procura, e o desenho aprovado também os mantém.
 */
const STATIC_TITLES: Partial<Record<DocId, string>> = {
  REPORT_STACK: 'Pilha',
  REPORT_COMBAT: 'Combate',
  REPORT_LOG: 'Log',
  REPORT_DEPENDENCIES: 'Dependências',
  REPORT_STATS: 'Leitura',
  BUTTON_DOCK: 'Dock',
  REPORT_MESSAGE: 'Prompt',
  DEV_MODE: 'Dev Mode',
  CARD_DETAIL: 'Detalhe da carta',
  CARD_PICTURE: 'Carta em foco',
}

/**
 * O rótulo que aparece na aba.
 *
 * Três detalhes que vêm do Forge e não são decoração:
 *
 * - Aba de painel com conteúdo contável mostra a contagem (`VStack.java:129`,
 *   `VCombat.java:116`): `"Pilha 0"`, `"Combate 3"`.
 * - Aba de campo é o NOME do assento (o Forge escreve `"Gosford Field"`; o
 *   desenho aprovado em 11/10/2026 tirou o "Field", que só repetia o óbvio).
 * - Campo de oponente que mudou desde a última vez que foi olhado ganha
 *   `"(N novas)"` — é como o jogador sabe que algo aconteceu numa mesa que
 *   ele não está vendo. Sem isso, jogar de 3 ou 4 com os oponentes em aba
 *   seria jogar às cegas.
 *
 * A mão do assento local é "Sua mão"; `localSeat` ausente cai no nome.
 */
export function docTitle(
  id: DocId,
  ctx: {
    playerName: (seat: PlayerId) => string
    /** O assento deste cliente — a mão dele vira "Sua mão". */
    localSeat?: PlayerId
    /** Itens na pilha, para `REPORT_STACK`. */
    stackCount?: number
    /** Atacantes declarados, para `REPORT_COMBAT`. */
    combatCount?: number
    /** Novidades não vistas no campo do assento, para `FIELD_n`. */
    unseen?: (seat: PlayerId) => number
  },
): string {
  const seat = seatOfDoc(id)
  if (seat !== null) {
    if (id.startsWith('HAND_')) {
      return seat === ctx.localSeat ? 'Sua mão' : `Mão de ${ctx.playerName(seat)}`
    }
    const n = ctx.unseen?.(seat) ?? 0
    return n > 0 ? `${ctx.playerName(seat)} (${n} ${n === 1 ? 'nova' : 'novas'})` : ctx.playerName(seat)
  }
  if (id === 'REPORT_STACK' && ctx.stackCount !== undefined) {
    return `Pilha ${ctx.stackCount}`
  }
  if (id === 'REPORT_COMBAT' && ctx.combatCount !== undefined) {
    return `Combate ${ctx.combatCount}`
  }
  return STATIC_TITLES[id] ?? id
}

/**
 * Encaixa `seats` assentos no layout, criando as abas que faltam.
 *
 * O `match.xml` só declara `FIELD_0`, `FIELD_1` e `HAND_0` porque o Forge cria
 * os demais em tempo de execução (`CMatchUI.java:382-422` instancia um campo
 * por jogador; `VMatchUI.assignExtraFieldsToCells`, `VMatchUI.java:276-349`,
 * decide onde eles pousam).
 *
 * De todos os modos que o Forge oferece, este reproduz o PADRÃO — o do
 * screenshot de referência, onde a terceira mesa aparece como a aba
 * `"Ivan Field (3 new)"` ao lado de `"Gosford Field"`: os oponentes extras
 * entram como ABA na mesma célula do primeiro oponente, e o jogador troca de
 * oponente clicando na aba. É o que cabe na tela sem encolher carta, que é
 * exatamente o motivo de o Forge ter escolhido assim.
 *
 * O assento 0 é sempre o jogador local e fica na célula de baixo, sozinho.
 *
 * Idempotente: chamar duas vezes com o mesmo `seats` devolve o mesmo layout,
 * porque o Forge também refaz essa conta a cada `populate()` e limpa o que
 * sobrou antes (`cleanupDynamicCells`, `VMatchUI.java:98-135`).
 */
export function seatLayout(base: DockLayout, ordem: readonly PlayerId[]): DockLayout {
  // `ordem[0]` é o assento local; o resto são os oponentes em ordem de turno a
  // partir dele. Quem produz essa lista é `seatsInDisplayOrder`
  // (`matchState.ts`), e ela reproduz o `Collections.rotate(turnOrder,
  // -localIndex)` de `CMatchUI.sortPlayersForMultiplayer` — rotaciona até o
  // local cair no índice 0, PRESERVANDO a ordem de turno.
  //
  // Antes esta função recebia só a CONTAGEM e montava as abas por id crescente.
  // Dava o mesmo resultado enquanto o assento local fosse o 0, que é o caso
  // hoje — e quebraria calado no dia em que um humano sentasse no assento 2:
  // as abas sairiam fora da ordem de turno, e a aba vizinha à sua deixaria de
  // ser a de quem joga em seguida, que é a razão de a ordem existir.
  const assentos = ordem.slice(0, MAX_SEATS)
  const opponents: DocId[] = assentos.slice(1).map((seat) => fieldDoc(seat))

  return base.map((cell) => {
    // A célula do oponente hospeda TODOS os oponentes, um por aba.
    if (cell.docs.includes('FIELD_1')) {
      const others = cell.docs.filter((d) => seatOfDoc(d) === null)
      const docs = [...opponents, ...others]
      return { ...cell, docs, active: docs.includes(cell.active) ? cell.active : docs[0] }
    }
    // Campo e mão do jogador local não mudam com a contagem de assentos.
    return cell
  })
}

/** Soma das áreas — deve dar 1 num layout íntegro. Usado pelo portão de validade. */
export function layoutCoverage(layout: DockLayout): number {
  return layout.reduce((sum, c) => sum + c.rect.w * c.rect.h, 0)
}

/**
 * Um layout é íntegro quando cobre a área toda sem sobrepor.
 *
 * Isto não é zelo: o dock deixa o usuário arrastar e redimensionar célula, e as
 * duas operações podem deixar buraco (`fillGap`, `SRearrangingUtil.java:313-459`,
 * existe justamente para tapar). Um buraco não aparece como erro — aparece como
 * um retângulo preto no meio da tela. Melhor detectar na conta.
 */
export function layoutIsSound(layout: DockLayout, epsilon = 0.002): boolean {
  if (Math.abs(layoutCoverage(layout) - 1) > epsilon) return false
  for (let i = 0; i < layout.length; i++) {
    for (let j = i + 1; j < layout.length; j++) {
      const a = layout[i].rect
      const b = layout[j].rect
      const overlapX = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)
      const overlapY = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
      if (overlapX > epsilon && overlapY > epsilon) return false
    }
  }
  return true
}

/**
 * Onde o layout do dock é guardado, e como um layout guardado volta à mesa.
 *
 * # Um layout por tamanho de mesa
 *
 * Até 12/10/2026 havia UMA chave (`mtgpro.dock.v1`) para toda partida. O
 * layout salvo num duelo tinha só `FIELD_1`, e ao abrir uma mesa de quatro o
 * dock restaurava esse layout e ignorava os assentos novos: o usuário jogou
 * com três bots e a mesa mostrou um adversário só. Duelo e mesa de quatro têm
 * formas diferentes (faixas de oponente, `layout.ts::seatLayout`), então cada
 * tamanho de mesa guarda o seu: `mtgpro.dock.v2.mesa2`, `...mesa3`, `...mesa4`.
 *
 * # Migração
 *
 * O `v1` vira o layout de DUELO — é o arranjo que o usuário conhece. Os
 * campos de oponente a mais (de quando o `v1` foi salvo numa mesa de quatro)
 * saem na reconciliação. O `v1` não é apagado: uma versão anterior do app
 * aberta depois continua achando o layout dela, e a migração só roda enquanto
 * o `mesa2` não existe.
 *
 * Mesa de três ou quatro sem layout próprio nasce do duelo do usuário
 * (`seatLayout`), não do padrão: quem alargou a coluna da esquerda no duelo
 * encontra a coluna alargada também com quatro.
 *
 * Tudo aqui recebe o armazenamento por parâmetro — `localStorage` no app, um
 * mapa em memória nos testes — e engole exceção: armazenamento bloqueado (aba
 * anônima, cota) nunca pode deixar a mesa sem layout.
 */

import type { PlayerId } from '../../types/protocol.ts'
import type { CellRect, DockCell, DockLayout } from './layout.ts'
import { DEFAULT_MATCH_LAYOUT, layoutIsSound, reconciliarAssentos, seatLayout } from './layout.ts'

/** O pedaço de `Storage` que este arquivo usa. */
export interface Armazem {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
  removeItem(key: string): void
}

/** Armazém que não guarda nada — para quando o navegador recusa o `localStorage`. */
const ARMAZEM_VAZIO: Armazem = {
  getItem: () => null,
  setItem: () => {},
  removeItem: () => {},
}

/**
 * O `localStorage` do navegador, ou um armazém vazio quando ele nem pode ser
 * tocado (o simples acesso lança `SecurityError` com cookies bloqueados).
 */
export function armazemDoNavegador(): Armazem {
  try {
    return window.localStorage
  } catch {
    return ARMAZEM_VAZIO
  }
}

/** A chave de antes de 12/10/2026: um layout só, para toda mesa. */
export const CHAVE_V1 = 'mtgpro.dock.v1'

/** A chave do layout de uma mesa com `jogadores` assentos. */
export function chaveDaMesa(jogadores: number): string {
  return `mtgpro.dock.v2.mesa${jogadores}`
}

function ehRetangulo(value: unknown): value is CellRect {
  if (typeof value !== 'object' || value === null) return false
  const r = value as Record<string, unknown>
  return (
    typeof r.x === 'number' &&
    typeof r.y === 'number' &&
    typeof r.w === 'number' &&
    typeof r.h === 'number' &&
    [r.x, r.y, r.w, r.h].every((n) => Number.isFinite(n))
  )
}

function ehCelula(value: unknown): value is DockCell {
  if (typeof value !== 'object' || value === null) return false
  const c = value as Record<string, unknown>
  if (typeof c.id !== 'string' || !ehRetangulo(c.rect) || !Array.isArray(c.docs)) return false
  // Capturado numa variável: o estreitamento de `.every` só vale sobre ela.
  const docs: unknown[] = c.docs
  if (docs.length === 0 || !docs.every((d) => typeof d === 'string' && d.length > 0)) return false
  return typeof c.active === 'string' && docs.includes(c.active)
}

/**
 * JSON guardado -> layout com a forma certa e a geometria íntegra, ou `null`.
 *
 * Só a FORMA: se os nomes de aba existem e se os assentos batem com a mesa é
 * com `reconciliarAssentos`.
 */
export function lerLayout(raw: string | null): DockLayout | null {
  if (raw === null) return null
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed) || !parsed.every(ehCelula)) return null
    const layout = parsed as DockLayout
    return layoutIsSound(layout) ? layout : null
  } catch {
    return null
  }
}

function ler(armazem: Armazem, chave: string): string | null {
  try {
    return armazem.getItem(chave)
  } catch {
    return null
  }
}

/** O assento do único oponente num duelo, para reconciliar o layout de duelo. */
function ordemDeDuelo(local: PlayerId): PlayerId[] {
  return [local, local === 0 ? 1 : 0]
}

/**
 * O layout de duelo que o usuário arrumou — `mesa2`, ou o `v1` migrado — ou
 * `null` se não há nada aproveitável.
 */
function duelo(armazem: Armazem, local: PlayerId): DockLayout | null {
  const proprio = lerLayout(ler(armazem, chaveDaMesa(2)))
  if (proprio !== null) {
    const ok = reconciliarAssentos(proprio, ordemDeDuelo(local))
    if (ok !== null) return ok
  }
  const antigo = lerLayout(ler(armazem, CHAVE_V1))
  if (antigo === null) return null
  const migrado = reconciliarAssentos(antigo, ordemDeDuelo(local))
  if (migrado !== null && proprio === null) {
    try {
      armazem.setItem(chaveDaMesa(2), JSON.stringify(migrado))
    } catch {
      // Sem onde gravar: a migração roda de novo na próxima abertura.
    }
  }
  return migrado
}

/** O layout padrão de uma mesa — o que "Restaurar layout padrão" devolve. */
export function layoutPadraoDaMesa(ordem: readonly PlayerId[]): DockLayout {
  return seatLayout(DEFAULT_MATCH_LAYOUT, ordem)
}

/**
 * O layout com que a mesa abre: o salvo para este tamanho de mesa, acertado com
 * os assentos; senão, o duelo do usuário (ou o padrão) com as faixas de
 * oponente encaixadas.
 */
export function layoutInicialDaMesa(armazem: Armazem, ordem: readonly PlayerId[]): DockLayout {
  const local = ordem[0] ?? 0
  const salvo = lerLayout(ler(armazem, chaveDaMesa(ordem.length)))
  if (salvo !== null) {
    const ok = reconciliarAssentos(salvo, ordem)
    if (ok !== null) return ok
  }
  const meuDuelo = duelo(armazem, local)
  // Duelo: o layout de duelo do usuário já é o desta mesa, tal como ele deixou.
  if (meuDuelo !== null && ordem.length <= 2) return meuDuelo
  const montado = seatLayout(meuDuelo ?? DEFAULT_MATCH_LAYOUT, ordem)
  return reconciliarAssentos(montado, ordem) ?? layoutPadraoDaMesa(ordem)
}

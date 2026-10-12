/**
 * Os textos e números do painel de prompt (`PromptPanel.tsx`), puros para
 * terem teste. Redesign de 11/10/2026: o prazo virou barra + relógio `m:ss`,
 * e o estado do turno fala "você" em vez do nome do próprio baralho.
 */

/**
 * O prazo em `m:ss` — "9:51", "0:07".
 *
 * Arredonda PARA CIMA, como o relógio anterior (`Math.ceil` dos segundos):
 * com 0,2 s restando ainda se lê "0:01". "0:00" só quando acabou mesmo — um
 * zero na tela com a pergunta ainda aberta pareceria travado.
 */
export function rotuloDoPrazo(restanteMs: number): string {
  const segundos = Math.max(0, Math.ceil(restanteMs / 1000))
  const minutos = Math.floor(segundos / 60)
  return `${minutos}:${String(segundos % 60).padStart(2, '0')}`
}

/** Fração do prazo que ainda resta, de 0 a 1 — a largura da barra. */
export function fracaoDoPrazo(restanteMs: number, totalMs: number): number {
  if (!(totalMs > 0)) return 0
  return Math.min(1, Math.max(0, restanteMs / totalMs))
}

/** "você" para o assento deste cliente; o nome do assento para os demais. */
export function rotuloDoAssento(assento: number, assentoLocal: number, nome: string): string {
  return assento === assentoLocal ? 'você' : nome
}

/** A pilha no estado do turno: "vazia" ou a contagem. */
export function rotuloDaPilha(itens: number): string {
  return itens === 0 ? 'vazia' : String(itens)
}

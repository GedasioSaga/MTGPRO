/**
 * O Esc saiu de um campo com lista de sugestões aberta (`aria-expanded`)? Aí
 * ele fecha a lista, e quem escuta o Esc na janela para fechar o modal deixa
 * passar — o ouvinte da janela em captura roda antes do campo.
 *
 * Lê `role` e `ariaExpanded` (o reflexo dos atributos ARIA no elemento), sem
 * `instanceof HTMLElement`, para a regra do painel ter teste no Node.
 */
export function listaAbertaNoAlvo(evento: Pick<KeyboardEvent, 'target'>): boolean {
  const alvo = evento.target
  if (alvo === null || !('role' in alvo) || !('ariaExpanded' in alvo)) return false
  return alvo.role === 'combobox' && alvo.ariaExpanded === 'true'
}

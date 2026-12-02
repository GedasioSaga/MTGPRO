/**
 * O Esc saiu de um campo com lista de sugestões aberta (`aria-expanded`)? Aí
 * ele fecha a lista, e quem escuta o Esc na janela para fechar o modal deixa
 * passar — o ouvinte da janela em captura roda antes do campo.
 */
export function listaAbertaNoAlvo(evento: KeyboardEvent): boolean {
  const alvo = evento.target
  return alvo instanceof HTMLElement && alvo.getAttribute('role') === 'combobox' && alvo.getAttribute('aria-expanded') === 'true'
}

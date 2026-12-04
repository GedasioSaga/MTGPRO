/**
 * Campo onde o Esc tem significado próprio: limpar a busca, sair da edição do
 * nome. Quem escuta o Esc na janela para sair da tela ou recolher um painel
 * deixa a tecla para o campo — senão o `preventDefault` cancela a limpeza
 * nativa do `type="search"` e a tela faz o que o jogador não pediu.
 *
 * Botão, rádio e caixa não contam. O alvo é lido pela forma (`tagName`,
 * `type`), sem `instanceof HTMLElement`, para a regra ter teste no Node.
 */
const TIPOS_SEM_TEXTO: readonly string[] = ['button', 'checkbox', 'radio', 'range', 'submit', 'reset', 'color', 'file']

export function ehCampoDeTexto(alvo: EventTarget | null): boolean {
  if (alvo === null || !('tagName' in alvo)) return false
  if ('isContentEditable' in alvo && alvo.isContentEditable === true) return true
  if (alvo.tagName === 'TEXTAREA' || alvo.tagName === 'SELECT') return true
  if (alvo.tagName !== 'INPUT') return false
  // `<input>` sem `type` é texto, como no navegador.
  return !('type' in alvo && typeof alvo.type === 'string' && TIPOS_SEM_TEXTO.includes(alvo.type))
}

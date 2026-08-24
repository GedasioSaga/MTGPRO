/**
 * Fechar o MTGPRO tem duas realidades e nenhuma dependência nova.
 *
 * No aplicativo de mesa existe uma janela para fechar. No navegador não existe:
 * `window.close()` só obedece em aba que o próprio script abriu, e falha em
 * silêncio no resto. A função devolve se conseguiu, e quem chama decide o que
 * mostrar — prender o usuário numa aba morta seria pior que uma saída suave.
 */

/**
 * Marca que o runtime do Tauri injeta na janela.
 *
 * `window.__TAURI__` NÃO serve: aquele só existe com `withGlobalTauri` ligado,
 * que não é o padrão. Este é o objeto interno que o runtime sempre publica.
 */
const TAURI_MARK = '__TAURI_INTERNALS__'

export async function exitApp(): Promise<boolean> {
  if (TAURI_MARK in window) {
    try {
      // Import dinâmico: o pacote do Tauri fica num chunk à parte e o build
      // web nunca paga por ele.
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      await getCurrentWindow().close()
      return true
    } catch {
      // Janela sem permissão de fechar: cai na mesma despedida do navegador.
      return false
    }
  }

  window.close()
  return false
}

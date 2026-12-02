import type { PortaDoAtualizador, ProgressoDoDownload, RespostaDaProcura } from './logica'

/**
 * A ÚNICA peça do web que fala com o Rust sobre atualização.
 *
 * A página é remota para o Tauri (`http://127.0.0.1:<porta>`), então ela não
 * recebe a API do plugin `updater`: só os três comandos de
 * `web/src-tauri/src/atualizacao.rs`, liberados para esta porta e esta
 * janela. Endpoint, chave pública e regra de versão ficam no Rust.
 */

/**
 * Marca que o runtime do Tauri injeta na janela — a mesma de `exitApp.ts`.
 * `window.__TAURI__` só existe com `withGlobalTauri`, que não é o padrão.
 */
const MARCA_DO_TAURI = '__TAURI_INTERNALS__'

/** Import dinâmico: o pacote do Tauri fica num chunk à parte e o build web nunca paga por ele. */
const nucleo = () => import('@tauri-apps/api/core')

export const portaDoTauri: PortaDoAtualizador = {
  disponivel: () => typeof window !== 'undefined' && MARCA_DO_TAURI in window,

  async procurar() {
    const { invoke } = await nucleo()
    return invoke<RespostaDaProcura>('atualizacao_procurar')
  },

  async baixar(aoProgredir) {
    const { invoke, Channel } = await nucleo()
    const progresso = new Channel<ProgressoDoDownload>()
    progresso.onmessage = aoProgredir
    return invoke<string>('atualizacao_baixar', { progresso })
  },

  async instalar() {
    const { invoke } = await nucleo()
    await invoke('atualizacao_instalar')
  },
}

/**
 * Fecha o menu de informação quando a carta que o abriu sai da tela.
 *
 * Não dá para esperar um render do menu: a carta do campo sai do DOM no fim
 * da animação de saída do `AnimatePresence` (`PlayArea.tsx`), quando o quadro
 * novo já chegou e o menu já re-renderizou com ela ainda lá. Nem resize, nem
 * scroll, nem render: só o próprio documento mudando avisa (achado na revisão
 * de 04/12/2026, o menu seguia aberto numa criatura que tinha morrido).
 */

/** O que a vigia lê da carta na tela. */
export interface Ancora {
  readonly isConnected: boolean
}

/** Assina as mudanças do documento; devolve quem desfaz a assinatura. */
export type ObservarDocumento = (aoMudar: () => void) => () => void

/** As entradas e saídas de elemento em qualquer ponto do `body`: a carta pode sair junto com um embrulho acima dela. */
export function observarMudancasDoDocumento(aoMudar: () => void): () => void {
  const observador = new MutationObserver(aoMudar)
  observador.observe(document.body, { childList: true, subtree: true })
  return () => observador.disconnect()
}

/** Chama `aoSair` uma vez, quando `ancora` deixar o documento; devolve quem desliga a vigia. */
export function vigiarSaidaDaAncora(
  ancora: Ancora,
  aoSair: () => void,
  observar: ObservarDocumento = observarMudancasDoDocumento,
): () => void {
  if (!ancora.isConnected) {
    aoSair()
    return () => {}
  }
  let desligar = (): void => {}
  desligar = observar(() => {
    if (ancora.isConnected) return
    desligar()
    aoSair()
  })
  return () => desligar()
}

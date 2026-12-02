/**
 * A régua da caixa de deck (`ui/CaixaDeDeck.tsx`): grava em `--caixa-u` 1% da
 * largura da caixa, em px. Toda a geometria 3D da caixa (`ui/caixaDeDeck.css`)
 * se mede nessa unidade, e assim a caixa escala inteira com a coluna fluida
 * das grades do lobby e do Editor.
 *
 * Não é `container-type` + `cqw` de propósito. Medido no Chrome com 56 caixas
 * na grade do lobby: com uma consulta de contêiner por caixa, cada layout da
 * página custava 274 ms (mediana); com a unidade gravada assim, 5 ms — e o
 * lobby força layout ao abrir, então a conta virava tarefa longa de 600 ms.
 *
 * Um único `ResizeObserver` serve todas as caixas: as medidas chegam num lote
 * só, depois do layout e antes da pintura, então a caixa nunca pinta com a
 * régua errada (até lá vale o valor de reserva do CSS).
 */
let observador: ResizeObserver | null = null

function gravarRegua(elemento: Element, largura: number): void {
  if (!(elemento instanceof HTMLElement) || largura <= 0) return
  const valor = `${(largura / 100).toFixed(3)}px`
  // Só escreve quando muda: a mesma variável escrita de novo invalidaria o
  // estilo da caixa inteira à toa.
  if (elemento.style.getPropertyValue('--caixa-u') !== valor) elemento.style.setProperty('--caixa-u', valor)
}

function observadorDasCaixas(): ResizeObserver | null {
  if (observador === null && typeof ResizeObserver !== 'undefined') {
    observador = new ResizeObserver((entradas) => {
      for (const entrada of entradas) {
        const tamanho = entrada.contentBoxSize?.[0]
        gravarRegua(entrada.target, tamanho !== undefined ? tamanho.inlineSize : entrada.contentRect.width)
      }
    })
  }
  return observador
}

/**
 * `ref` da raiz da caixa. Função de módulo, com identidade fixa: o React só a
 * chama na montagem e na desmontagem (a limpeza devolvida para de observar).
 */
export function reguaDaCaixa(elemento: HTMLElement | null): (() => void) | undefined {
  const ro = observadorDasCaixas()
  if (elemento === null || ro === null) return undefined
  ro.observe(elemento)
  return () => ro.unobserve(elemento)
}

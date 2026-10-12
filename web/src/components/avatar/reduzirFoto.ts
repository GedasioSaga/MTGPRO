import { LADO_DA_FOTO, recorteEmPixels } from './retratos'
import type { Enquadramento } from './retratos'

/**
 * Recorta o quadrado enquadrado da foto e reduz para `LADO_DA_FOTO` (256 px),
 * em WebP — JPEG se o navegador não souber codificar WebP.
 *
 * O original não é guardado: só os ~15 KB do quadrado reduzido vão para o
 * IndexedDB. Redução em degraus de metade: uma foto de celular de 4000 px
 * desenhada direto em 256 px serrilha, porque o navegador amostra poucos
 * pixels da origem por pixel de destino.
 */

/** Fundo por trás de PNG transparente — o JPEG não tem transparência. */
const FUNDO = '#16151c'

function paraBlob(canvas: HTMLCanvasElement, tipo: string, qualidade: number): Promise<Blob | null> {
  return new Promise((resolver) => canvas.toBlob(resolver, tipo, qualidade))
}

function novaTela(lado: number): { canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D } {
  const canvas = document.createElement('canvas')
  canvas.width = lado
  canvas.height = lado
  const ctx = canvas.getContext('2d')
  if (ctx === null) throw new Error('Este navegador não deixou desenhar a foto.')
  ctx.imageSmoothingEnabled = true
  ctx.imageSmoothingQuality = 'high'
  return { canvas, ctx }
}

export async function reduzirFoto(src: string, enquadramento: Enquadramento): Promise<Blob> {
  const img = new Image()
  img.decoding = 'async'
  img.src = src
  try {
    await img.decode()
  } catch {
    throw new Error('Não deu para abrir este arquivo como imagem.')
  }
  const { sx, sy, lado } = recorteEmPixels(img.naturalWidth, img.naturalHeight, enquadramento)

  // Primeiro degrau: 256 vezes a maior potência de 2 que ainda cabe no
  // recorte. Recorte menor que 512 px vai direto para 256.
  let primeiro = LADO_DA_FOTO
  while (primeiro * 2 <= lado) primeiro *= 2
  const inicio = novaTela(primeiro)
  inicio.ctx.fillStyle = FUNDO
  inicio.ctx.fillRect(0, 0, primeiro, primeiro)
  inicio.ctx.drawImage(img, sx, sy, lado, lado, 0, 0, primeiro, primeiro)

  let canvas = inicio.canvas
  while (canvas.width > LADO_DA_FOTO) {
    const metade = novaTela(canvas.width / 2)
    metade.ctx.drawImage(canvas, 0, 0, canvas.width / 2, canvas.width / 2)
    canvas = metade.canvas
  }

  const webp = await paraBlob(canvas, 'image/webp', 0.86)
  if (webp !== null && webp.type === 'image/webp') return webp
  const jpeg = await paraBlob(canvas, 'image/jpeg', 0.88)
  if (jpeg === null) throw new Error('Não deu para converter a foto.')
  return jpeg
}

/**
 * Quando o selo de P/T da carta em jogo (`CardFace.tsx`) pode mostrar o P/T
 * impresso ao lado do atual ("0/0 6/6"), e quando mostra só o atual.
 *
 * Relato jogando (01/12/2026): a ficha Orc Army, base 0/0 com seis marcadores
 * +1/+1, aparecia com o selo cortado ("6/" e o resto sumia) numa carta de
 * ~60px. O selo completo não cabe em carta pequena; o impresso continua no
 * painel de detalhe e no rótulo acessível, e a cor do número atual (verde
 * subiu, vermelho desceu) já diz que houve mudança.
 */

/** Abaixo desta largura de carta (px) o selo é sempre compacto. */
export const LARGURA_MINIMA_DO_IMPRESSO = 100

/** Medidas do selo em `play.css` (`.forgeCardFace__pt`), em `em` da fonte dele. */
const DIGITO_EM = 0.62
const PADDING_EM = 0.9
const ESPACO_DO_IMPRESSO_EM = 0.35
const ESCALA_DO_IMPRESSO = 0.8
/** Fração da largura da carta que o selo pode ocupar: sobra o canto dos marcadores. */
const FRACAO_UTIL = 0.72

/** A mesma conta de `font-size: max(10px, calc(var(--cw) * 0.09))`. */
export function fonteDoSelo(larguraCarta: number): number {
  return Math.max(10, larguraCarta * 0.09)
}

/**
 * `true` quando o impresso cabe no selo desta carta. Sem impresso, `false`.
 * `larguraCarta` indefinida (mão, painéis, onde a carta é grande): cabe.
 */
export function impressoCabeNoSelo(atual: string, impresso: string | null, larguraCarta?: number): boolean {
  if (impresso === null) return false
  if (larguraCarta === undefined) return true
  if (larguraCarta < LARGURA_MINIMA_DO_IMPRESSO) return false
  const larguraEm =
    atual.length * DIGITO_EM +
    impresso.length * DIGITO_EM * ESCALA_DO_IMPRESSO +
    ESPACO_DO_IMPRESSO_EM +
    PADDING_EM
  return larguraEm * fonteDoSelo(larguraCarta) <= larguraCarta * FRACAO_UTIL
}

import type { DeckInfo } from '../../net/api'

/**
 * As contas da camada visual do Perfil: cor da barra, pontos de mana por
 * baralho e o número que conta até o valor na entrada. Tudo puro — nada aqui
 * toca DOM, relógio ou rede —, para que cada regra se confira num teste.
 */

/** Acima disto (inclusive) o baralho ganha mais do que perde: barra ciano. */
export const LIMIAR_APROVEITAMENTO = 0.5

export type TomDaBarra = 'alto' | 'baixo' | 'vazio'

/**
 * `vazio` quando nada foi decidido: aproveitamento sem jogo decidido não é 0%,
 * e uma barra vermelha vazia diria o contrário.
 */
export function tomDoAproveitamento(fracao: number | null): TomDaBarra {
  if (fracao === null || !Number.isFinite(fracao)) return 'vazio'
  return fracao >= LIMIAR_APROVEITAMENTO ? 'alto' : 'baixo'
}

/** Largura do preenchimento, em % inteiro de 0 a 100. */
export function larguraDaBarra(fracao: number | null): number {
  if (fracao === null || !Number.isFinite(fracao)) return 0
  return Math.round(Math.min(1, Math.max(0, fracao)) * 100)
}

/**
 * Identidade de cor por id de baralho, a partir de `GET /api/decks`.
 *
 * O histórico guarda só o slug do deck — cor é propriedade da lista, não da
 * partida, e muda se a lista mudar. Baralho que o servidor não conhece (lista
 * do Editor, deck removido, motor fora do ar) fica sem pontos: ausência de
 * dado, não "incolor".
 */
export function mapaDeCores(decks: readonly DeckInfo[]): ReadonlyMap<string, readonly string[]> {
  const mapa = new Map<string, readonly string[]>()
  for (const deck of decks) {
    const cores = deck.colorIdentity
    if (cores !== undefined && cores.length > 0) mapa.set(deck.id, cores)
  }
  return mapa
}

/**
 * O texto de um número durante a contagem. `casas` segue o formatador estático
 * da tela (inteiro, ou uma casa com vírgula), então o último quadro da contagem
 * é IGUAL ao texto que a tela mostra sem animação — não há salto no fim.
 */
export function formatarNumeroContado(valor: number, casas: 0 | 1, sufixo = ''): string {
  const seguro = Number.isFinite(valor) && valor > 0 ? valor : 0
  const texto = casas === 0 ? String(Math.round(seguro)) : seguro.toFixed(1).replace('.', ',')
  return `${texto}${sufixo}`
}

/**
 * Lê uma duração de variável CSS (`560ms`, `0.56s`) em ms. É por aqui que a
 * contagem em JS segue a preferência "Ritmo da interface", que reescreve as
 * `--duration-*` na raiz. Valor que não se entende cai no padrão.
 */
export function lerDuracaoMs(css: string, padraoMs: number): number {
  const limpo = css.trim()
  const casado = /^(\d+(?:\.\d+)?)(ms|s)$/.exec(limpo)
  if (casado === null) return padraoMs
  const numero = Number(casado[1])
  return casado[2] === 's' ? numero * 1000 : numero
}

/**
 * A curva `--mod-ease-out` de `moderno.css`, em forma que o `motion` aceita.
 * Espelho: mudou lá, mude aqui.
 */
export const CURVA_SAIDA: [number, number, number, number] = [0.23, 1, 0.32, 1]

/** Duração padrão da contagem e das barras: `--duration-slower` no ritmo padrão. */
export const DURACAO_CONTAGEM_PADRAO_MS = 560

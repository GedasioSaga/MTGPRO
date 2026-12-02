/**
 * Contas puras da lombada da caixa de deck (`ui/CaixaDeDeck.tsx`), fora do
 * componente para o `node --test` alcançar sem bundler.
 */

/**
 * Quantas letras cabem na lombada no tamanho normal da letra. A lombada só
 * comporta três colunas de texto em pé, e "Mr. House, President and CEO" (28)
 * é o mais longo que ainda cabe nelas; daí para cima a letra diminui em vez de
 * o nome ser cortado.
 */
export const LETRAS_NA_LOMBADA = 28

/**
 * O nome passa do que cabe na lombada e pede a letra menor (`data-longo`).
 * Conta por ponto de código, não por unidade UTF-16: um caractere fora do
 * plano básico (um emoji, por exemplo) é uma letra só na tela, não duas. Os
 * espaços das pontas não entram: não ocupam a lombada.
 */
export function nomeLongoNaLombada(nome: string): boolean {
  return Array.from(nome.trim()).length > LETRAS_NA_LOMBADA
}

/**
 * Os textos e o nível dos selos de dano de comandante (`DanoDeComandante.tsx`),
 * puros para terem teste.
 */

/** CR 903.10a: 21 de dano de combate do MESMO comandante e o jogador perde. */
export const DANO_LETAL_DE_COMANDANTE = 21
/** Daqui para cima o selo avisa: faltam 6 ou menos, um golpe de comandante médio. */
export const DANO_DE_COMANDANTE_EM_PERIGO = 15

/** "Glissa, the Traitor" -> "Glissa"; o nome inteiro vai no `title`. */
export function nomeCurtoDoComandante(nome: string | null): string {
  if (nome === null || nome.trim() === '') return 'Comandante'
  const antesDaVirgula = nome.split(',')[0]?.trim() ?? ''
  return antesDaVirgula.length > 0 ? antesDaVirgula : nome.trim()
}

export function nivelDoDano(dano: number): 'normal' | 'perigo' | 'letal' {
  if (dano >= DANO_LETAL_DE_COMANDANTE) return 'letal'
  if (dano >= DANO_DE_COMANDANTE_EM_PERIGO) return 'perigo'
  return 'normal'
}

/** A frase do `title`/leitor de tela: "Glissa, the Traitor (de Forge 2): 12 de 21 de dano de comandante". */
export function descricaoDoDano(nome: string | null, dono: string | null, dano: number): string {
  const quem = nome ?? 'Comandante'
  return `${quem}${dono === null ? '' : ` (de ${dono})`}: ${dano} de ${DANO_LETAL_DE_COMANDANTE} de dano de comandante`
}

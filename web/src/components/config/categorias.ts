/**
 * As contas da tela de configurações, sem DOM e sem React.
 *
 * A tela mostra uma categoria por vez, e o número de opções que aparece na
 * lista de categorias ("Imagem · 4 opções") sai da MESMA lista que desenha as
 * linhas — `opcoesDaCategoria`. Contar à parte seria prometer quatro opções
 * num navegador que só mostra três (sem tela cheia).
 */

export type CategoriaId = 'imagem' | 'movimento' | 'simulacao'

export type OpcaoId =
  | 'particulas'
  | 'texturas'
  | 'vinheta'
  | 'telaCheia'
  | 'movimento'
  | 'ritmo'
  | 'velocidade'

export interface Categoria {
  id: CategoriaId
  titulo: string
  /** Uma frase sob o título do painel: o que a categoria inteira custa ou toca. */
  nota: string
}

export const CATEGORIAS: readonly Categoria[] = [
  { id: 'imagem', titulo: 'Imagem', nota: 'Custo de placa de vídeo e leitura da mesa.' },
  { id: 'movimento', titulo: 'Movimento', nota: 'Vale para a tela inteira, inclusive fora daqui.' },
  { id: 'simulacao', titulo: 'Simulação', nota: 'Com que ritmo o motor entrega a partida.' },
]

const OPCOES: Readonly<Record<CategoriaId, readonly OpcaoId[]>> = {
  imagem: ['particulas', 'texturas', 'vinheta', 'telaCheia'],
  movimento: ['movimento', 'ritmo'],
  simulacao: ['velocidade'],
}

/**
 * As opções que a categoria mostra NESTE navegador, na ordem da tela.
 *
 * Tela cheia só entra onde o navegador permite: linha que aparece e falha no
 * clique é pior que linha nenhuma.
 */
export function opcoesDaCategoria(id: CategoriaId, telaCheiaSuportada: boolean): OpcaoId[] {
  return OPCOES[id].filter((opcao) => opcao !== 'telaCheia' || telaCheiaSuportada)
}

/** "1 opção", "4 opções". Zero não acontece hoje, mas não vira "0 opção". */
export function rotuloQuantidade(n: number): string {
  if (n === 1) return '1 opção'
  return `${Math.max(0, Math.floor(n))} opções`
}

/**
 * Para onde a tecla leva na lista de categorias, ou `null` se a tecla não é
 * de navegação. As setas dão a volta; Home e End vão às pontas.
 *
 * A lista é vertical, mas as quatro setas valem: em janela estreita ela vira
 * fileira, e quem aperta "direita" numa fileira espera andar.
 */
export function indiceAoTeclar(atual: number, tecla: string, total: number): number | null {
  if (total <= 0) return null
  const base = Number.isInteger(atual) && atual >= 0 && atual < total ? atual : 0
  switch (tecla) {
    case 'ArrowDown':
    case 'ArrowRight':
      return (base + 1) % total
    case 'ArrowUp':
    case 'ArrowLeft':
      return (base - 1 + total) % total
    case 'Home':
      return 0
    case 'End':
      return total - 1
    default:
      return null
  }
}

/**
 * De que lado o conteúdo novo entra ao trocar de categoria: descendo a lista
 * ele sobe de baixo (+1); subindo, desce de cima (-1). Mesma categoria, nada.
 */
export function direcaoDaTroca(de: number, para: number): -1 | 0 | 1 {
  if (para === de) return 0
  return para > de ? 1 : -1
}

/**
 * Qual animação de demonstração as cartas da prévia tocam (`null` = nenhuma).
 *
 * Trocar o ritmo abre e fecha o leque uma vez, para o ritmo escolhido virar
 * algo que se vê. Uma animação CSS só recomeça quando o NOME muda, então a
 * demonstração alterna entre duas cópias idênticas, `a` e `b`. Com movimento
 * reduzido ela não toca.
 */
export type Leque = 'a' | 'b' | null

export function proximoLeque(atual: Leque, reduzido: boolean): Leque {
  if (reduzido) return null
  return atual === 'a' ? 'b' : 'a'
}

/** O rótulo de velocidade que a tela de abertura também usa: `2×`, `0.5×`. */
export function rotuloVelocidade(valor: number): string {
  return `${valor}×`
}

/**
 * A legenda sob a prévia muda com a categoria aberta: cada uma diz o que olhar
 * na mini-mesa, e Simulação — que a mesa parada não tem como mostrar — diz o
 * valor escolhido em palavras.
 */
export function legendaDaPrevia(categoria: CategoriaId, velocidade: number): string {
  switch (categoria) {
    case 'imagem':
      return 'Cada ajuste aparece aqui na hora: brasas, relevo e vinheta da mesa.'
    case 'movimento':
      return 'Passe o ponteiro na mesa: as cartas abrem no ritmo escolhido. Reduzido, nada se desloca.'
    case 'simulacao':
      return `A mesa abre em ${rotuloVelocidade(velocidade)}. Na partida, Espaço pausa e 1 a 4 trocam a velocidade.`
  }
}

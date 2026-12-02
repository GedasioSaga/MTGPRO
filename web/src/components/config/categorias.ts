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
  | 'motor'
  | 'velocidade'
  | 'decksDeExemplo'

export interface Categoria {
  id: CategoriaId
  titulo: string
  /** Uma frase sob o título do painel: o que a categoria inteira custa ou toca. */
  nota: string
}

export const CATEGORIAS: readonly Categoria[] = [
  { id: 'imagem', titulo: 'Imagem', nota: 'Custo de placa de vídeo e leitura da mesa.' },
  { id: 'movimento', titulo: 'Movimento', nota: 'Vale para a tela inteira, inclusive fora daqui.' },
  {
    id: 'simulacao',
    titulo: 'Simulação',
    nota: 'Qual motor joga a partida, com que ritmo ela chega à mesa e que baralhos o Duelo oferece.',
  },
]

const OPCOES: Readonly<Record<CategoriaId, readonly OpcaoId[]>> = {
  imagem: ['particulas', 'texturas', 'vinheta', 'telaCheia'],
  movimento: ['movimento', 'ritmo'],
  // Motor primeiro: decide o que a partida é; a velocidade só como ela passa;
  // os decks de exemplo, por último, só o que o lobby põe na grade.
  simulacao: ['motor', 'velocidade', 'decksDeExemplo'],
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

/** Duração no formato do CSS (`260ms`, `0.4s`) em ms; `null` se não for uma. */
export function duracaoCssEmMs(valor: string): number | null {
  const casou = /^(\d*\.?\d+)(ms|s)$/.exec(valor.trim())
  if (casou === null) return null
  const numero = Number(casou[1])
  if (!Number.isFinite(numero)) return null
  return casou[2] === 's' ? numero * 1000 : numero
}

/** `--duration-base` do tema no ritmo padrão (`index.css`). */
const DURACAO_BASE_PADRAO_MS = 260

/** Quanto do tempo de abrir o leque ainda fica parado aberto antes de fechar. */
const FATOR_LEQUE_ABERTO = 1.6

/**
 * Por quanto tempo a demonstração segura o leque aberto, em ms.
 *
 * Trocar o ritmo abre as cartas da prévia e fecha logo depois, para o ritmo
 * escolhido virar algo que se vê. A abertura dura `--duration-base` (que a
 * preferência reescreve na raiz); o fechamento começa depois dela e de mais
 * uma pausa curta. Valor ilegível cai no ritmo padrão.
 */
export function tempoDoLequeAberto(duracaoBaseCss: string): number {
  const base = duracaoCssEmMs(duracaoBaseCss) ?? DURACAO_BASE_PADRAO_MS
  return Math.round(base * FATOR_LEQUE_ABERTO)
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
      return `A mesa abre em ${rotuloVelocidade(velocidade)}. Na partida, o botão de velocidade do dock troca na hora.`
  }
}

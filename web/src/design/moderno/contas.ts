import type { CSSProperties } from 'react'

/**
 * As contas da base visual moderna, sem DOM e sem React.
 *
 * Tudo o que os componentes de `design/moderno` calculam — parallax,
 * inclinação da carta, teto de tamanho da arte, cascata de entrada, recorte do
 * seletor, cores de mana e a semeadura das brasas — mora aqui, para ser testado
 * com `node:test` sem navegador. Os componentes só ligam estas contas a eventos.
 */

// ---------------------------------------------------------------------------
// Limites
// ---------------------------------------------------------------------------

/** Prende `valor` em `[min, max]`. `NaN` e infinito caem no mínimo. */
export function limitar(valor: number, min: number, max: number): number {
  if (!Number.isFinite(valor)) return min
  return Math.min(max, Math.max(min, valor))
}

// ---------------------------------------------------------------------------
// Parallax pelo ponteiro
// ---------------------------------------------------------------------------

export interface Ponto {
  x: number
  y: number
}

/**
 * Ponteiro na janela → `[-1, 1]` nos dois eixos, com o centro em zero.
 *
 * Janela sem tamanho (aba em segundo plano, pré-renderização) devolve o centro
 * em vez de dividir por zero.
 */
export function normalizarPonteiro(
  clientX: number,
  clientY: number,
  largura: number,
  altura: number,
): Ponto {
  if (!(largura > 0) || !(altura > 0)) return { x: 0, y: 0 }
  return {
    x: limitar((clientX / largura) * 2 - 1, -1, 1),
    y: limitar((clientY / altura) * 2 - 1, -1, 1),
  }
}

/**
 * Quanto um plano anda, em px, para um valor de parallax em `[-1, 1]`.
 * `profundidade` é o deslocamento no extremo; negativa, o plano anda ao
 * contrário do ponteiro (o que fica "atrás" da tela).
 */
export function deslocamentoParallax(valor: number, profundidade: number): number {
  return limitar(valor, -1, 1) * profundidade
}

// ---------------------------------------------------------------------------
// Carta: inclinação 3D e teto de tamanho
// ---------------------------------------------------------------------------

/** Scryfall `normal`: o teto da arte que a vitrine recebe. */
export const LARGURA_NATIVA_CARTA = 488
export const ALTURA_NATIVA_CARTA = 680

export interface Inclinacao {
  /** Graus em `rotateX`. Positivo: a borda de cima recua. */
  rotX: number
  /** Graus em `rotateY`. Positivo: a borda direita recua. */
  rotY: number
  /** Posição do reflexo em `[-1, 1]`, seguindo o ponteiro. */
  brilhoX: number
  brilhoY: number
}

/**
 * Ponteiro dentro da carta → rotação.
 *
 * O lado sob o ponteiro RECUA, como uma carta de verdade apertada pelo dedo
 * naquele canto. O reflexo acompanha o ponteiro. Fora da carta o valor é preso
 * à borda, então um evento atrasado nunca passa de `grausMax`.
 */
export function calcularInclinacao(
  px: number,
  py: number,
  largura: number,
  altura: number,
  grausMax: number,
): Inclinacao {
  if (!(largura > 0) || !(altura > 0)) return { rotX: 0, rotY: 0, brilhoX: 0, brilhoY: 0 }
  const nx = limitar((px / largura) * 2 - 1, -1, 1)
  const ny = limitar((py / altura) * 2 - 1, -1, 1)
  const teto = Math.max(0, grausMax)
  return {
    rotX: -ny * teto,
    rotY: nx * teto,
    brilhoX: nx,
    brilhoY: ny,
  }
}

/** Largura exibida: a pedida, mas nunca acima da nativa da imagem. */
export function larguraSegura(pedida: number, nativa: number): number {
  const teto = Number.isFinite(nativa) && nativa > 0 ? nativa : 0
  return Math.floor(limitar(pedida, 0, teto))
}

/** Altura que mantém a proporção da imagem nativa. */
export function alturaProporcional(
  largura: number,
  larguraNativa: number,
  alturaNativa: number,
): number {
  if (!(larguraNativa > 0) || !(alturaNativa > 0)) return 0
  return Math.round((largura * alturaNativa) / larguraNativa)
}

/**
 * Escala que impede a perspectiva de AMPLIAR a carta.
 *
 * Inclinada, a quina que vem para a frente fica mais perto do olho e cresce
 * `perspectiva / (perspectiva - z)` vezes. Uma carta já exibida no tamanho
 * nativo passaria do teto da arte nesse instante — e arte ampliada é borrada.
 * `margem` é `nativa / exibida`: o quanto ainda cabe crescer sem ampliar.
 * Carta bem menor que o nativo tem margem de sobra e a escala fica em 1.
 */
export function escalaSemAmpliar(
  largura: number,
  altura: number,
  rotXGraus: number,
  rotYGraus: number,
  perspectiva: number,
  margem: number,
): number {
  if (!(perspectiva > 0)) return 1
  const rad = Math.PI / 180
  const z =
    (largura / 2) * Math.abs(Math.sin(rotYGraus * rad)) +
    (altura / 2) * Math.abs(Math.sin(rotXGraus * rad))
  // Quina atravessando o olho: perspectiva sem sentido, a carta não cresce.
  if (z >= perspectiva) return 1
  const ampliacao = perspectiva / (perspectiva - z)
  return limitar(margem / ampliacao, 0, 1)
}

// ---------------------------------------------------------------------------
// Cascata de entrada
// ---------------------------------------------------------------------------

/** Espelho de `--mod-cascata` no ritmo padrão. */
export const CASCATA_PASSO_MS = 50
/**
 * A partir daqui os itens entram juntos. Lista longa não pode deixar o último
 * esperando: com 12 itens o atraso para em 600 ms.
 */
export const CASCATA_TETO = 12

/** Atraso de entrada do item `indice`, em ms, para quem anima com `motion`. */
export function atrasoCascataMs(indice: number, passo = CASCATA_PASSO_MS): number {
  return Math.floor(limitar(indice, 0, CASCATA_TETO)) * Math.max(0, passo)
}

/**
 * `style` de um item com `.mod-entrada`: o CSS lê `--i` e multiplica pelo
 * passo. Como texto porque o React só repassa propriedade customizada sem
 * inventar unidade quando o valor já é string.
 */
export function estiloCascata(indice: number): CSSProperties {
  return { '--i': String(Math.floor(limitar(indice, 0, CASCATA_TETO))) } as CSSProperties
}

// ---------------------------------------------------------------------------
// Seletor segmentado
// ---------------------------------------------------------------------------

/**
 * Próximo índice habilitado andando `direcao` a partir de `atual`, dando a
 * volta no fim. Nenhum habilitado: `-1`.
 */
export function proximoHabilitado(
  atual: number,
  direcao: 1 | -1,
  desabilitados: readonly boolean[],
): number {
  const n = desabilitados.length
  if (n === 0) return -1
  const inicio = Number.isInteger(atual) && atual >= 0 && atual < n ? atual : direcao === 1 ? -1 : n
  for (let passo = 1; passo <= n; passo += 1) {
    const i = (((inicio + direcao * passo) % n) + n) % n
    if (!desabilitados[i]) return i
  }
  return -1
}

export function primeiroHabilitado(desabilitados: readonly boolean[]): number {
  return desabilitados.findIndex((d) => !d)
}

export function ultimoHabilitado(desabilitados: readonly boolean[]): number {
  for (let i = desabilitados.length - 1; i >= 0; i -= 1) if (!desabilitados[i]) return i
  return -1
}

export interface Retangulo {
  esquerda: number
  topo: number
  largura: number
  altura: number
}

/**
 * `clip-path` que deixa ver só a opção ativa da cópia pintada do seletor.
 *
 * É a receita da aba com transição de cor: a cópia inteira já está pintada no
 * estado ativo (fundo ciano, texto escuro), e o recorte anda até a opção nova.
 * Texto e fundo trocam juntos porque são UM elemento sendo revelado.
 */
export function recorteDoSeletor(
  caixaLargura: number,
  caixaAltura: number,
  alvo: Retangulo,
  raio: number,
): string {
  const topo = limitar(alvo.topo, 0, caixaAltura)
  const esquerda = limitar(alvo.esquerda, 0, caixaLargura)
  const direita = limitar(caixaLargura - (alvo.esquerda + alvo.largura), 0, caixaLargura)
  const base = limitar(caixaAltura - (alvo.topo + alvo.altura), 0, caixaAltura)
  const r = limitar(raio, 0, Number.MAX_SAFE_INTEGER)
  const px = (v: number): string => `${Math.round(v * 100) / 100}px`
  return `inset(${px(topo)} ${px(direita)} ${px(base)} ${px(esquerda)} round ${px(r)})`
}

// ---------------------------------------------------------------------------
// Cores de mana
// ---------------------------------------------------------------------------

export type CorDeMana = 'W' | 'U' | 'B' | 'R' | 'G' | 'C'

/** Ordem WUBRG, a do próprio jogo; incolor por último. */
const ORDEM: readonly CorDeMana[] = ['W', 'U', 'B', 'R', 'G', 'C']

export const NOME_DA_COR: Readonly<Record<CorDeMana, string>> = {
  W: 'branco',
  U: 'azul',
  B: 'preto',
  R: 'vermelho',
  G: 'verde',
  C: 'incolor',
}

/**
 * Aceita `"RG"`, `["G", "r"]` ou a lista de `colorsFromMask` e devolve as cores
 * únicas em ordem WUBRG. Incolor só sobra quando não há cor nenhuma — baralho
 * azul com artefato incolor continua sendo azul.
 */
export function normalizarCores(entrada: string | Iterable<string>): CorDeMana[] {
  const vistas = new Set<string>()
  const letras = typeof entrada === 'string' ? entrada.split('') : entrada
  for (const bruto of letras) {
    for (const letra of String(bruto).toUpperCase()) vistas.add(letra)
  }
  const cores = ORDEM.filter((c) => vistas.has(c))
  return cores.some((c) => c !== 'C') ? cores.filter((c) => c !== 'C') : cores
}

/** Texto para leitor de tela: "Cores: azul e vermelho". */
export function descreverCores(cores: readonly CorDeMana[]): string {
  if (cores.length === 0) return 'Sem cor'
  if (cores.length === 1 && cores[0] === 'C') return 'Incolor'
  const nomes = cores.map((c) => NOME_DA_COR[c])
  const lista =
    nomes.length === 1 ? nomes[0] : `${nomes.slice(0, -1).join(', ')} e ${nomes[nomes.length - 1]}`
  return `${nomes.length === 1 ? 'Cor' : 'Cores'}: ${lista}`
}

// ---------------------------------------------------------------------------
// Brasas
// ---------------------------------------------------------------------------

export interface Brasa {
  /** Posição horizontal de nascimento, em % da largura. */
  esquerda: number
  /** Diâmetro, em px. */
  tamanho: number
  /** Duração de uma subida, em s. */
  duracao: number
  /** Atraso NEGATIVO, em s: a brasa já nasce no meio do voo, sem tela vazia. */
  atraso: number
  /** Fração da altura que ela sobe antes de apagar. */
  alcance: number
  /** Balanço lateral máximo, em px. */
  deriva: number
  /** Período do balanço, em s. */
  balanco: number
  /** Opacidade no pico. */
  brilho: number
  /** Cor como `var(--…)`: o token mora no CSS. */
  cor: string
}

export const BRASAS_MAX = 80

/** Gerador determinístico (mulberry32): mesma semente, mesmo céu. */
export function criarAleatorio(semente: number): () => number {
  let a = Math.floor(semente) >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

/** Ouro na maioria, âmbar e brasa vermelha de vez em quando. */
const CORES_BRASA: readonly (readonly [string, number])[] = [
  ['var(--mod-brasa-ouro)', 0.6],
  ['var(--mod-brasa-ambar)', 0.28],
  ['var(--mod-brasa-rubra)', 0.12],
]

function escolherCor(sorteio: number): string {
  let acumulado = 0
  for (const [cor, peso] of CORES_BRASA) {
    acumulado += peso
    if (sorteio < acumulado) return cor
  }
  return CORES_BRASA[0][0]
}

/**
 * As brasas de uma camada. Estáveis para a mesma semente, então re-renderizar
 * não embaralha o céu; arredondadas para o `style` sair curto.
 */
export function gerarBrasas(quantidade: number, semente = 7): Brasa[] {
  const n = Math.floor(limitar(quantidade, 0, BRASAS_MAX))
  const sorte = criarAleatorio(semente)
  const entre = (min: number, max: number, casas = 2): number => {
    const f = 10 ** casas
    return Math.round((min + sorte() * (max - min)) * f) / f
  }
  const brasas: Brasa[] = []
  for (let i = 0; i < n; i += 1) {
    const duracao = entre(9, 18)
    brasas.push({
      esquerda: entre(2, 98),
      tamanho: entre(1.5, 3.4),
      duracao,
      atraso: -entre(0, duracao),
      alcance: entre(0.35, 0.92),
      deriva: entre(-18, 18, 1),
      balanco: entre(3, 6.5),
      brilho: entre(0.45, 0.95),
      cor: escolherCor(sorte()),
    })
  }
  return brasas
}

/** As variáveis que `.mod-brasas__coluna` e o ponto dentro dela leem. */
export function estiloDaBrasa(b: Brasa): CSSProperties {
  return {
    '--esq': `${b.esquerda}%`,
    '--tam': `${b.tamanho}px`,
    '--dur': `${b.duracao}s`,
    '--atraso': `${b.atraso}s`,
    '--alcance': String(b.alcance),
    '--deriva': `${b.deriva}px`,
    '--balanco': `${b.balanco}s`,
    '--brilho': String(b.brilho),
    '--cor': b.cor,
  } as CSSProperties
}

/**
 * ATUALIZAÇÃO DO APP DE MESA, PERGUNTANDO ANTES.
 *
 * O app procura em segundo plano ao abrir; achando versão nova, o menu
 * pergunta ("Atualizar agora" / "Depois"). O botão "Procurar atualização" do
 * rodapé faz a mesma procura a pedido. Fora do exe (navegador, `npm run dev`)
 * nada disso aparece.
 *
 * Este arquivo é só a LÓGICA PURA (o que mostrar depois de uma procura, o
 * "Depois" desta abertura, a porcentagem do download), testada com
 * `node --test` sem Tauri. Quem fala com o Rust é `portaDoTauri.ts`.
 *
 * Instalar fecha o app. Por isso baixar e instalar são dois passos: o
 * download pode correr enquanto a pessoa mexe no menu, mas a instalação só
 * acontece com o menu na tela — nunca no meio de uma partida.
 */

/** Procura disparada sozinha ao abrir o app, ou pelo botão do rodapé. */
export type OrigemDaProcura = 'abertura' | 'botao'

export type FaseDaAtualizacao =
  | { tipo: 'parado' }
  | { tipo: 'procurando' }
  | { tipo: 'disponivel'; versao: string; notas: string }
  | { tipo: 'baixando'; versao: string; notas: string; percentual: number | null }
  /** Baixada e conferida, esperando o menu voltar para instalar. */
  | { tipo: 'baixada'; versao: string; notas: string }
  | { tipo: 'instalando'; versao: string }
  | { tipo: 'em-dia'; versaoAtual: string | null }
  | { tipo: 'aviso'; mensagem: string }

export const MENSAGEM_EM_PARTIDA = 'Termine a partida antes de atualizar: instalar fecha o app.'
export const MENSAGEM_SEM_CONEXAO = 'Não deu para procurar agora. Confira a internet e tente de novo.'
export const MENSAGEM_FALHA_NO_DOWNLOAD = 'Não deu para baixar a atualização. Tente de novo mais tarde.'
export const MENSAGEM_FALHA_NA_INSTALACAO = 'Não deu para instalar a atualização. Tente de novo mais tarde.'

/**
 * O que esta abertura do app já fez. Vive pelo processo inteiro (módulo), não
 * pela tela: voltar de uma partida remonta o menu, e isso não é "abrir o
 * app" — nem procura de novo nem esquece o "Depois". `baixada` guarda a
 * versão que terminou de baixar com o menu fora da tela, para o aviso
 * reaparecer quando ele voltar (os bytes ficam no Rust).
 */
export interface MemoriaDaAbertura {
  jaProcurou: boolean
  adiada: boolean
  baixada: { versao: string; notas: string } | null
}

export function novaMemoriaDaAbertura(): MemoriaDaAbertura {
  return { jaProcurou: false, adiada: false, baixada: null }
}

export interface ResultadoDaProcura {
  origem: OrigemDaProcura
  emPartida: boolean
  adiadaNestaAbertura: boolean
  /** `null` = o servidor respondeu e não há versão mais nova. */
  achada: { versao: string; notas: string } | null
  versaoAtual: string | null
  /** A procura falhou (sem internet, release sem `latest.json`, prazo). */
  falhou: boolean
}

/**
 * Decide o que a tela mostra depois de uma procura. Procura automática NUNCA
 * fala de erro nem de "já está em dia": quem não pediu não quer saber.
 */
export function decidirDepoisDaProcura(r: ResultadoDaProcura): FaseDaAtualizacao {
  const pediu = r.origem === 'botao'
  if (r.emPartida) return pediu ? { tipo: 'aviso', mensagem: MENSAGEM_EM_PARTIDA } : { tipo: 'parado' }
  if (r.falhou) return pediu ? { tipo: 'aviso', mensagem: MENSAGEM_SEM_CONEXAO } : { tipo: 'parado' }
  if (r.achada === null) return pediu ? { tipo: 'em-dia', versaoAtual: r.versaoAtual } : { tipo: 'parado' }
  // "Depois" vale para a procura sozinha; o botão é a pessoa pedindo de novo.
  if (!pediu && r.adiadaNestaAbertura) return { tipo: 'parado' }
  return { tipo: 'disponivel', versao: r.achada.versao, notas: r.achada.notas.trim() }
}

/**
 * Fim do download: instala na hora se o menu está na tela e não há partida
 * começando; senão a versão espera, baixada, o menu voltar.
 */
export function decidirDepoisDoDownload(
  baixada: { versao: string; notas: string },
  menuNaTela: boolean,
): FaseDaAtualizacao {
  if (!menuNaTela) return { tipo: 'baixada', ...baixada }
  return { tipo: 'instalando', versao: baixada.versao }
}

/** A fase com que o menu abre: o aviso volta se uma versão ficou baixada. */
export function faseInicial(memoria: MemoriaDaAbertura): FaseDaAtualizacao {
  if (memoria.baixada === null || memoria.adiada) return { tipo: 'parado' }
  return { tipo: 'baixada', ...memoria.baixada }
}

/** Porcentagem inteira de 0 a 100; `null` quando o servidor não disse o tamanho. */
export function percentualBaixado(baixado: number, total: number | null): number | null {
  if (total === null || !Number.isFinite(total) || total <= 0) return null
  const bruto = Math.floor((baixado / total) * 100)
  return Math.min(100, Math.max(0, bruto))
}

export function textoEmDia(versaoAtual: string | null): string {
  return versaoAtual ? `Você está na versão mais nova (${versaoAtual}).` : 'Você está na versão mais nova.'
}

/** O botão do rodapé não aceita clique enquanto algo já está em curso. */
export function botaoOcupado(fase: FaseDaAtualizacao): boolean {
  return fase.tipo === 'procurando' || fase.tipo === 'baixando' || fase.tipo === 'instalando'
}

/** Progresso que o Rust manda pelo canal do download. */
export interface ProgressoDoDownload {
  baixado: number
  total: number | null
}

/** Resposta de `atualizacao_procurar` (o Rust serializa em camelCase). */
export interface RespostaDaProcura {
  versaoAtual: string
  achada: { versao: string; notas: string } | null
}

/** Tudo o que a tela precisa do mundo de fora. Os testes trocam por uma falsa. */
export interface PortaDoAtualizador {
  /** Há updater aqui? Só dentro do exe. */
  disponivel(): boolean
  procurar(): Promise<RespostaDaProcura>
  /** Baixa e confere a assinatura; devolve a versão baixada. */
  baixar(aoProgredir: (p: ProgressoDoDownload) => void): Promise<string>
  /** Roda o instalador; no Windows o app fecha e o instalador o reabre. */
  instalar(): Promise<void>
}

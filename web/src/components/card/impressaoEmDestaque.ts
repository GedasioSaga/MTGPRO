/**
 * Qual impressão a galeria destaca (`GaleriaDeImpressoes.tsx`). Puro para ter
 * teste: o erro que isto conserta não aparecia em tipo nenhum, só na tela.
 */

/** O mínimo de uma impressão que a escolha precisa ler. */
export interface ImpressaoComparavel {
  printingId: string
  imageNormal: string | null
}

export interface ConsultaDoDestaque<T extends ImpressaoComparavel> {
  /** As impressões do recorte carregado agora. */
  impressoes: readonly T[]
  /** A escolhida por quem monta a galeria; `null` = nenhuma escolhida. */
  selecionadaId: string | null
  /** A última clicada aqui dentro, que pode ter saído do recorte. */
  lembrada: T | null
  /** A imagem que a carta está mostrando; `null` quando não há imagem. */
  imagemExibida: string | null
  /** Existe o ladrilho "arte padrão", que já representa a falta de escolha. */
  temOpcaoPadrao: boolean
}

/**
 * Mesma imagem do Scryfall: compara o caminho, sem a query (`?1783916244`),
 * que é o carimbo de cache e pode variar entre a tabela de cartas e a de
 * impressões sem a imagem mudar.
 */
export function mesmaImagem(a: string | null, b: string | null): boolean {
  if (a === null || b === null) return false
  return a.split('?')[0] === b.split('?')[0]
}

/**
 * A impressão em destaque.
 *
 * Com uma escolha, é ela (no recorte, ou a lembrada se a troca de coleção a
 * tirou dele). Sem escolha e sem ladrilho de padrão, é a impressão cuja imagem
 * a carta está mostrando. Antes era sempre a primeira do recorte: Sauron's
 * Ransom mostra a LTR nº 225 e a galeria destacava a LTR nº 676. Se a imagem
 * exibida não está no recorte, nada fica destacado: destacar outra seria
 * descrever uma arte que não está na tela.
 */
export function impressaoEmDestaque<T extends ImpressaoComparavel>({
  impressoes,
  selecionadaId,
  lembrada,
  imagemExibida,
  temOpcaoPadrao,
}: ConsultaDoDestaque<T>): T | null {
  if (selecionadaId !== null) {
    const noRecorte = impressoes.find((p) => p.printingId === selecionadaId)
    if (noRecorte !== undefined) return noRecorte
    return lembrada !== null && lembrada.printingId === selecionadaId ? lembrada : null
  }
  if (temOpcaoPadrao) return null
  return impressoes.find((p) => mesmaImagem(p.imageNormal, imagemExibida)) ?? null
}

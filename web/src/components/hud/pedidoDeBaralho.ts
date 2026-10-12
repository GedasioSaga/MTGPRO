/**
 * "Jogar" na caixa de um baralho do Editor: o recado que atravessa a troca de
 * tela até o lobby (`MatchSetup`), que monta DEPOIS de o editor desmontar.
 *
 * Variável de módulo, e não estado do `App` passado por prop, de propósito: o
 * `MatchSetup` está sendo mexido em paralelo (seletor de motor), e um recado
 * lido na montagem mexe em três linhas dele em vez de abrir uma prop nova por
 * `MatchScreen`. O baralho em si continua vindo do armazenamento — o recado só
 * diz QUAL escolher para o Jogador 1, e em que formato.
 */

export interface PedidoDeBaralho {
  /** Id na lista do lobby (`editor:<id>`, ver `deckEmbutido.idDeLobby`). */
  idDeLobby: string
  /** Formato em que o baralho foi montado; o lobby abre nele. */
  formato: string
}

let pendente: PedidoDeBaralho | null = null

export function pedirBaralhoNoLobby(pedido: PedidoDeBaralho): void {
  pendente = pedido
}

/**
 * Lê sem consumir: o modo estrito do React chama o inicializador de estado
 * duas vezes, e consumir aqui deixaria a segunda chamada sem recado.
 */
export function lerPedidoDeBaralho(): PedidoDeBaralho | null {
  return pendente
}

/** Chamado depois que o lobby montou: voltar ao lobby depois não repete a escolha. */
export function esquecerPedidoDeBaralho(): void {
  pendente = null
}

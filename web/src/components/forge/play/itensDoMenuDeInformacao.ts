/**
 * O que entra no menu de informação da carta, o do clique direito na mesa
 * (`MenuDeInformacao.tsx`). Antes o botão direito abria o menu do navegador
 * (Voltar, Atualizar, Salvar como, Imprimir), que não diz nada da carta
 * (pedido de 04/12/2026).
 *
 * Os quatro itens aparecem sempre, na mesma ordem: o que não se aplica à
 * carta (terreno sem texto, carta oculta) fica apagado no lugar, para o
 * jogador aprender onde cada coisa mora.
 *
 * FUNÇÃO PURA, sem React e sem DOM: o teste roda em `node --test`.
 */
import type { CardView, PlayerId } from '../../../types/protocol'
import type { AssentoComNome } from '../../card/donoDaCarta'
import { donoAlheio, nomeNaMesa } from '../../card/donoDaCarta.ts'
import { palavrasChaveExplicadas, simbolosDaCarta } from '../../card/glossarioDeSimbolos.ts'
import type { PalavraChaveExplicada, SimboloExplicado } from '../../card/glossarioDeSimbolos'

export type SecaoDeInformacao = 'carta' | 'regras' | 'simbolos' | 'dono'

export interface ItemDeInformacao {
  secao: SecaoDeInformacao
  rotulo: string
  disponivel: boolean
  /** Segunda linha do item, quando a resposta cabe nele ("De Bruno"). */
  detalhe: string | null
}

type CartaDoMenu = Pick<CardView, 'name' | 'manaCost' | 'oracleText' | 'keywords' | 'owner' | 'controller'>

/** O conteúdo de "Símbolos e palavras-chave". */
export function simbolosEPalavras(carta: Pick<CardView, 'manaCost' | 'oracleText' | 'keywords'>): {
  simbolos: SimboloExplicado[]
  palavras: PalavraChaveExplicada[]
} {
  return { simbolos: simbolosDaCarta(carta), palavras: palavrasChaveExplicadas(carta.keywords) }
}

export interface DeQuemE {
  /** Cabe no item do menu: "Sua", "De Bruno", "Controlada por você · dono: Bruno". */
  resumo: string
  /** O painel: cada papel com o que ele quer dizer no jogo. */
  linhas: string[]
}

const O_QUE_E_DONO = 'quem trouxe a carta no baralho. Se ela sair do jogo, vai para o cemitério ou o exílio do dono.'
const O_QUE_E_CONTROLE = 'quem decide o que ela faz agora: atacar, bloquear, usar as habilidades.'

/** Dono e controlador, nos nomes da mesa ("você" para o jogador local). */
export function deQuemE(carta: Pick<CardView, 'owner' | 'controller'>, assentos: readonly AssentoComNome[]): DeQuemE {
  const nome = (id: PlayerId): string => nomeNaMesa(assentos, id)
  const dono = donoAlheio(carta)
  if (dono === null) {
    const local = assentos.some((a) => a.id === carta.controller && a.isLocal)
    return {
      resumo: local ? 'Sua' : `De ${nome(carta.controller)}`,
      linhas: [`Dono e controle: ${nome(carta.controller)}. O dono é ${O_QUE_E_DONO} O controle é ${O_QUE_E_CONTROLE}`],
    }
  }
  return {
    resumo: `Controlada por ${nome(carta.controller)} · dono: ${nome(dono)}`,
    linhas: [`Controle: ${nome(carta.controller)}, ${O_QUE_E_CONTROLE}`, `Dono: ${nome(dono)}, ${O_QUE_E_DONO}`],
  }
}

/**
 * Os itens do menu de uma carta. `assentos` vazio: quem abriu não conhece a
 * mesa, e "De quem é" apaga em vez de responder "Jogador 1".
 */
export function itensDoMenuDeInformacao(carta: CartaDoMenu, assentos: readonly AssentoComNome[]): ItemDeInformacao[] {
  // Oculta para quem olha (mão do oponente, grimório): o nome não vem, e
  // custo, texto e palavras-chave também não.
  const visivel = carta.name !== null
  const temRegras = visivel && (carta.oracleText ?? '').trim() !== ''
  const { simbolos, palavras } = simbolosEPalavras(carta)
  const temSimbolos = visivel && simbolos.length + palavras.length > 0
  const sabeDeQuemE = assentos.length > 0
  return [
    { secao: 'carta', rotulo: 'Ver carta grande', disponivel: visivel, detalhe: null },
    { secao: 'regras', rotulo: 'Regras da carta', disponivel: temRegras, detalhe: null },
    { secao: 'simbolos', rotulo: 'Símbolos e palavras-chave', disponivel: temSimbolos, detalhe: null },
    {
      secao: 'dono',
      rotulo: 'De quem é',
      disponivel: sabeDeQuemE,
      detalhe: sabeDeQuemE ? deQuemE(carta, assentos).resumo : null,
    },
  ]
}

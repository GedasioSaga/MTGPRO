/**
 * Os seis itens do menu como DADO, e o texto da despedida.
 *
 * Contrato único entre a navegação, a tela de destino e o `App`: nenhum dos
 * três repete rótulo, texto de apoio ou inicial de atalho. Mudou aqui, mudou na
 * tela inteira.
 */

export type MenuId = 'duelo' | 'editor' | 'laboratorio' | 'profile' | 'config' | 'sair'

/**
 * `live` tem tela própria, `exit` fecha o programa. Nenhum deles é `disabled` —
 * item desabilitado sai do tab order e o usuário de teclado nem descobre que o
 * recurso existe.
 */
export type MenuKind = 'live' | 'exit'

/**
 * Peso visual, e ele segue a CONSEQUÊNCIA — nunca a posição.
 *
 * Cinco itens desenhados iguais são cinco itens sem resposta para "e agora?".
 * Mas a hierarquia mora aqui e não no CSS de propósito: `:first-child` diria
 * que o primeiro é o principal, e no dia em que a ordem mudar o CSS mente sem
 * ninguém perceber. Aqui a mentira não compila.
 *
 * `quiet` não é "menos importante", é "menos consequente ENQUANTO nada foi
 * decidido": `Sair` armado sobe a `normal`, porque aí virou pergunta. É a mesma
 * regra que `VoltarAoMenu` aplica ao botão de voltar.
 */
export type MenuRank = 'primary' | 'normal' | 'quiet'

export interface MenuItem {
  readonly id: MenuId
  readonly label: string
  /** A segunda linha, permanente. É onde a tela diz a verdade sobre o item. */
  readonly subline: string
  /** Inicial do typeahead de uma letra. As seis são únicas de propósito. */
  readonly initial: string
  readonly kind: MenuKind
  readonly rank: MenuRank
}

export const MENU_ITEMS: readonly MenuItem[] = [
  {
    id: 'duelo',
    label: 'Duelo',
    // Descrevia o produto anterior, o simulador que só se assistia. Desde que
    // existe `HumanAgent` o jogador senta na mesa, e a linha escondia
    // justamente a razão de o programa existir hoje.
    subline: 'Sente na mesa contra a IA, ou assista dois bots.',
    initial: 'D',
    kind: 'live',
    // O único `primary`: é a razão de o programa existir. Dois seriam nenhum.
    rank: 'primary',
  },
  {
    id: 'editor',
    label: 'Editor de Deck',
    // A coleção mora aqui dentro, e a sublinha é o único lugar honesto de dizer.
    subline: 'Monte baralhos e navegue a coleção.',
    initial: 'E',
    kind: 'live',
    rank: 'normal',
  },
  {
    id: 'laboratorio',
    label: 'Laboratório',
    subline: 'Teste um baralho em 20 mesas contra os seus outros baralhos.',
    initial: 'L',
    kind: 'live',
    rank: 'normal',
  },
  {
    id: 'profile',
    // "Perfil" desde o redesign moderno aprovado: a tela inteira fala
    // português, e o rótulo em inglês era o único que destoava.
    label: 'Perfil',
    subline: 'Seu histórico de partidas e estatísticas.',
    initial: 'P',
    kind: 'live',
    rank: 'normal',
  },
  {
    id: 'config',
    label: 'Configurações',
    // Som não entra na lista porque o MTGPRO não toca uma nota — anunciar aqui
    // o que a tela de configurações desmente é prometer o que não existe.
    subline: 'Vídeo, movimento e velocidade de simulação.',
    initial: 'C',
    kind: 'live',
    rank: 'normal',
  },
  {
    id: 'sair',
    label: 'Sair',
    subline: 'Fecha o MTGPRO.',
    initial: 'S',
    kind: 'exit',
    // Recua enquanto nada foi decidido; armado, para de recuar (`normal`).
    rank: 'quiet',
  },
]

/** O que a sublinha de `Sair` passa a dizer enquanto a saída está armada. */
export const EXIT_PROMPT = 'Encerrar a sessão? · Enter confirma · Esc cancela'

export interface Sala {
  readonly title: string
  readonly blurb: string
  readonly back: string
}

/**
 * A última sala sem tela.
 *
 * Editor, profile e configurações ganharam tela própria; sobrou a despedida do
 * navegador, que não é um destino e sim um aviso — por isso continua sendo um
 * texto, e não um componente.
 */
export const SALA_ENCERRADA: Sala = {
  title: 'Sessão encerrada',
  blurb:
    'O navegador não deixa uma aba que ele mesmo abriu se fechar. No aplicativo de mesa a janela fecha de verdade.',
  back: 'Voltar ao menu',
}

/**
 * Qual motor de regras roda a mesa do lobby (`MatchSetup.tsx`), e o que ele
 * permite: se "Iniciar" está liberado, o que trava, e a nota sob o seletor.
 *
 * Fora do componente para o `node --test` alcançar sem bundler — mesmo padrão
 * de `lobby.ts`: só `import type`, que some na remoção de tipos.
 *
 * O que a Fase 2 da ponte com o Forge faz (plano `plano-motor-forge.md`, §9;
 * servidor no merge 75ff2bc): duelo construído com os baralhos escolhidos,
 * bot contra bot ou você contra a IA do Forge. Commander e mesa de 3 ou 4 o
 * servidor recusa (`forge/mesa.rs::do_start`); esta tela não deixa chegar lá,
 * e diz por quê.
 */
import type { EngineStatus } from '../../net/api'
import type { Engine } from '../../types/protocol'

/** O que o lobby sabe do motor do Forge neste instante. */
export type SituacaoDoForge =
  /** `GET /api/engines` ainda não respondeu. Não trava: quem julga é o servidor. */
  | { tipo: 'consultando' }
  | { tipo: 'pronto' }
  | { tipo: 'indisponivel'; motivo: string }

/** O servidor disse `ok: false` sem dizer por quê. */
export const MOTIVO_SEM_DETALHE = 'o servidor não disse por quê.'

/** `GET /api/engines` falhou (servidor fora do ar, ou anterior a esta rota). */
export const MOTIVO_SEM_RESPOSTA = 'não deu para consultar o servidor.'

/**
 * A resposta de `GET /api/engines` para o motor do Forge, ou `null` quando a
 * consulta falhou. Falha conta como indisponível: oferecer um motor que nem
 * deu para consultar é prometer uma partida que o servidor vai recusar.
 */
export function situacaoDoForge(status: EngineStatus | null): SituacaoDoForge {
  if (status === null) return { tipo: 'indisponivel', motivo: MOTIVO_SEM_RESPOSTA }
  if (status.ok) return { tipo: 'pronto' }
  const motivo = status.motivo !== null && status.motivo.trim().length > 0 ? status.motivo.trim() : MOTIVO_SEM_DETALHE
  return { tipo: 'indisponivel', motivo }
}

/** Assentos que o motor do Forge aceita nesta fase. */
export const ASSENTOS_DO_FORGE = 2

export const TEXTO_ASSENTOS_NO_FORGE = 'O motor do Forge só joga duelo por enquanto: 2 jogadores.'

/** Slug do formato que o Forge ainda recusa. */
export const FORMATO_FORA_DO_FORGE = 'commander'

export const TEXTO_COMMANDER_NO_FORGE =
  'O motor do Forge ainda não joga Commander: escolha outro formato ou o motor MTGPRO.'

/**
 * A nota sob o seletor com o Forge escolhido. Diz o que o modo NÃO faz,
 * porque é o que surpreende: a lista não passa pela legalidade do formato
 * (`legalidadeTrava`), e algumas decisões raras ainda não chegam até você.
 */
export const NOTA_DO_FORGE =
  'No Forge a legalidade do formato não é conferida, e algumas decisões raras ' +
  '(dividir dano de combate, por exemplo) ainda saem no padrão automático.'

/** O que trava "Iniciar" por causa do motor, já em texto de tela. */
export interface BloqueioDoMotor {
  tipo: 'formato' | 'assentos'
  texto: string
}

export interface EntradaDoMotor {
  /** O que o jogador marcou no seletor (nasce de `motorPadrao`). */
  escolhido: Engine
  forge: SituacaoDoForge
  /** Assentos da mesa agora (`seatCount`). */
  assentos: number
  /** Slug do formato da mesa (`formatSlug`). */
  formato: string
}

export interface DecisaoDoMotor {
  /**
   * O motor que vai no `start` e que o seletor mostra marcado. Difere de
   * `escolhido` num caso só: Forge escolhido e indisponível cai para o
   * MTGPRO, com o motivo na nota — marcar uma opção desabilitada deixaria a
   * mesa sem motor que funcione.
   */
  motor: Engine
  /** A opção "Forge" do seletor fica apagada, com este motivo. `null` = clicável. */
  forgeDesabilitado: string | null
  /** Tudo que impede a mesa de começar por causa do motor; vazio = nada. */
  bloqueios: readonly BloqueioDoMotor[]
  /**
   * A legalidade dos baralhos trava "Iniciar"? No Forge, não: o servidor não
   * valida a lista contra o formato no modo Forge (`do_start`), e o aviso de
   * "cartas sem regras" é do MTGPRO — o Forge joga todas. A nota
   * (`NOTA_DO_FORGE`) diz isso a quem escolheu o Forge.
   */
  legalidadeTrava: boolean
  /** Uma linha discreta sob o seletor. `null` = nada a dizer. */
  nota: string | null
}

export function decidirMotor(entrada: EntradaDoMotor): DecisaoDoMotor {
  const forgeDesabilitado =
    entrada.forge.tipo === 'indisponivel' ? `Motor do Forge indisponível: ${entrada.forge.motivo}` : null
  const motor: Engine = entrada.escolhido === 'forge' && forgeDesabilitado === null ? 'forge' : 'mtgpro'

  if (motor === 'mtgpro') {
    // A nota do Forge apagado só aparece para quem o tinha escolhido: no
    // MTGPRO por vontade própria, a dica da opção já basta.
    const nota = entrada.escolhido === 'forge' ? forgeDesabilitado : null
    return { motor, forgeDesabilitado, bloqueios: [], legalidadeTrava: true, nota }
  }

  // Formato antes de assentos: Commander é a causa, e trocar o formato
  // costuma resolver os dois (o duelo construído é de 2).
  const bloqueios: BloqueioDoMotor[] = []
  if (entrada.formato === FORMATO_FORA_DO_FORGE) bloqueios.push({ tipo: 'formato', texto: TEXTO_COMMANDER_NO_FORGE })
  if (entrada.assentos !== ASSENTOS_DO_FORGE) bloqueios.push({ tipo: 'assentos', texto: TEXTO_ASSENTOS_NO_FORGE })
  return { motor, forgeDesabilitado, bloqueios, legalidadeTrava: false, nota: NOTA_DO_FORGE }
}

/** "Iniciar" liberado: nada do motor trava, e a legalidade só conta se ele a usa. */
export function podeIniciar(decisao: DecisaoDoMotor, problemasDeLegalidade: number): boolean {
  if (decisao.bloqueios.length > 0) return false
  return !decisao.legalidadeTrava || problemasDeLegalidade === 0
}

export const DICA_JOGADORES_NO_FORGE = 'O motor do Forge só joga duelo por enquanto.'

/**
 * Por que a opção `jogadores` do seletor "Jogadores" fica apagada com este
 * motor, além do que o formato já limita. `null` = o motor não restringe.
 */
export function motivoDoMotorParaJogadores(motor: Engine, jogadores: number): string | null {
  if (motor === 'forge' && jogadores !== ASSENTOS_DO_FORGE) return DICA_JOGADORES_NO_FORGE
  return null
}

/**
 * A linha sob o seletor "Jogadores": o motivo do formato, quando há um, vence
 * (é a regra do jogo); senão o do motor. `null` = todas as opções servem.
 */
export function notaDosJogadores(motivoDoFormato: string | null, motor: Engine): string | null {
  if (motivoDoFormato !== null) return motivoDoFormato
  return motor === 'forge' ? DICA_JOGADORES_NO_FORGE : null
}

/** Rótulo do motor na tela: o nome que o seletor mostra. */
export function rotuloDoMotor(motor: Engine): string {
  return motor === 'forge' ? 'Forge' : 'MTGPRO'
}

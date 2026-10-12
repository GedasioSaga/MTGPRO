/**
 * Qual motor de regras roda a mesa do lobby (`MatchSetup.tsx`), e o que ele
 * permite: se "Iniciar" está liberado e a nota sob o seletor.
 *
 * Fora do componente para o `node --test` alcançar sem bundler — mesmo padrão
 * de `lobby.ts`: só `import type`, que some na remoção de tipos.
 *
 * O que o motor do Forge joga desde a Fase 4 da ponte (plano
 * `plano-motor-forge.md`, §9): as mesmas mesas do MTGPRO — duelo construído e
 * Commander de 2 a 4, bot contra bot ou você contra a IA do Forge. Quem limita
 * o número de jogadores é o formato (`motivoDosJogadores`), nos dois motores;
 * o servidor confere de novo (`forge/mesa.rs::validar_mesa`).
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

/**
 * A nota sob o seletor com o Forge escolhido. Diz o que o modo NÃO faz,
 * porque é o que surpreende: a lista não passa pela legalidade do formato
 * (`legalidadeTrava`; em Commander o próprio Forge confere e só avisa), e
 * algumas decisões raras ainda não chegam até você.
 */
export const NOTA_DO_FORGE =
  'No Forge a legalidade do formato não é conferida, e algumas decisões raras ' +
  '(dividir dano de combate, por exemplo) ainda saem no padrão automático.'

export interface EntradaDoMotor {
  /** O que o jogador marcou no seletor (nasce de `motorPadrao`). */
  escolhido: Engine
  forge: SituacaoDoForge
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
  /**
   * A legalidade dos baralhos trava "Iniciar"? No Forge, não: o servidor não
   * valida a lista contra o formato no modo Forge (`montar_partida_forge`),
   * e o aviso de "cartas sem regras" é do MTGPRO — o Forge joga todas. A
   * nota (`NOTA_DO_FORGE`) diz isso a quem escolheu o Forge.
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
    return { motor, forgeDesabilitado, legalidadeTrava: true, nota }
  }
  return { motor, forgeDesabilitado, legalidadeTrava: false, nota: NOTA_DO_FORGE }
}

/** "Iniciar" liberado pelo motor: a legalidade só conta se ele a usa. */
export function podeIniciar(decisao: DecisaoDoMotor, problemasDeLegalidade: number): boolean {
  return !decisao.legalidadeTrava || problemasDeLegalidade === 0
}

/** Rótulo do motor na tela: o nome que o seletor mostra. */
export function rotuloDoMotor(motor: Engine): string {
  return motor === 'forge' ? 'Forge' : 'MTGPRO'
}

/**
 * Qual motor de regras roda a mesa do lobby (`MatchSetup.tsx`), e o que ele
 * permite: se "Iniciar" está liberado, o que trava, e a nota sob o seletor.
 *
 * Fora do componente para o `node --test` alcançar sem bundler — mesmo padrão
 * de `lobby.ts`: só `import type`, que some na remoção de tipos.
 *
 * O que a Fase 1 da ponte com o Forge faz (plano `plano-motor-forge.md`, §9):
 * o motor do Forge joga só bot contra bot, só duelo, e com baralhos de teste
 * da própria ponte. O servidor recusa o resto (`forge/mesa.rs::do_start`);
 * esta tela não deixa chegar lá, e diz por quê.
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

export const TEXTO_HUMANO_NO_FORGE = 'Forge com você jogando: em breve — por enquanto só bot x bot.'

export const TEXTO_ASSENTOS_NO_FORGE = 'O motor do Forge só joga duelo por enquanto: 2 jogadores.'

export const NOTA_BARALHOS_DO_FORGE =
  'Nesta fase o Forge joga com baralhos de teste dele; os baralhos escolhidos aqui ficam de fora.'

/** O que trava "Iniciar" por causa do motor, já em texto de tela. */
export interface BloqueioDoMotor {
  tipo: 'humano' | 'assentos'
  texto: string
}

export interface EntradaDoMotor {
  /** O que o jogador marcou no seletor (nasce de `motorPadrao`). */
  escolhido: Engine
  forge: SituacaoDoForge
  /** Assentos da mesa agora (`seatCount`). */
  assentos: number
  algumHumano: boolean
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
   * A legalidade dos baralhos trava "Iniciar"? No Forge, não: ele ignora os
   * baralhos escolhidos nesta fase, e travar por uma lista que não vai ser
   * usada seria travar à toa (o servidor também não valida, `do_start`).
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

  const bloqueios: BloqueioDoMotor[] = []
  if (entrada.algumHumano) bloqueios.push({ tipo: 'humano', texto: TEXTO_HUMANO_NO_FORGE })
  if (entrada.assentos !== ASSENTOS_DO_FORGE) bloqueios.push({ tipo: 'assentos', texto: TEXTO_ASSENTOS_NO_FORGE })
  return { motor, forgeDesabilitado, bloqueios, legalidadeTrava: false, nota: NOTA_BARALHOS_DO_FORGE }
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

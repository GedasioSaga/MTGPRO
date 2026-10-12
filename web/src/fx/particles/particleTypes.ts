import type { FxPoint, FxRect } from '../fxTypes'

/**
 * Vocabulario das rajadas de particula que o `fxBus` transporta. Um `FxBurst`
 * e um PEDIDO — quem emite so descreve o que aconteceu na partida.
 *
 * O motor de particulas em canvas que ouvia estes pedidos era do menu antigo e
 * saiu no redesign moderno (11/10/2026): as brasas do menu agora sao CSS puro
 * (`design/moderno/Brasas.tsx`) e a mesa so tem animacao simples. Sobrou o
 * contrato, porque `fx/fxBus.ts` o declara; sem ouvinte, `emitBursts` apenas
 * descarta a rajada.
 */
export type FxBurst =
  /** Faisca radial no ponto de encontro; `power` e o dano. */
  | { kind: 'impact'; at: FxPoint; power: number; color: string }
  /** Dissolucao em brasa: a carta se desfaz para cima. */
  | { kind: 'ember'; rect: FxRect; color: string }
  /** Rastro luminoso varrendo o caminho da magia. */
  | { kind: 'trail'; from: FxPoint; to: FxPoint; color: string }
  /** Onda de choque no retrato do jogador. */
  | { kind: 'shock'; at: FxPoint; power: number; color: string }
  /** Materializacao: particulas convergindo para a carta. */
  | { kind: 'converge'; rect: FxRect; color: string }
  /** Explosao contida da tela final; `radius` e o vao livre no miolo,
   *  onde o painel de resultado fica — a luz estoura em volta dele. */
  | { kind: 'victory'; at: FxPoint; radius: number; color: string }

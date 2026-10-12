import { create } from 'zustand'
import { MotionGlobalConfig } from 'motion/react'
import { ENGINES } from '../types/protocol'
import type { Engine } from '../types/protocol'

/**
 * Preferências de vídeo, movimento e ritmo da simulação.
 *
 * Cada preferência daqui MEXE em alguma coisa — não há chave decorativa. O
 * mecanismo é o mesmo que o resto do projeto já usa para tematizar: custom
 * properties escritas na raiz do documento. Como o tema inteiro lê `var(...)`,
 * escrever na raiz muda a tela inteira sem um `Provider` e sem um re-render.
 *
 * O que não cabe em CSS tem duas saídas explícitas: `MotionGlobalConfig`, que é
 * a chave global do `motion` para animação instantânea, e a própria store, de
 * onde as brasas (`design/moderno/Brasas.tsx`), `useMovimentoReduzido`, a
 * prévia das configurações e `MatchSetup` leem. `velocidade` e `motorPadrao`
 * só têm este segundo destino: não pintam nada, decidem com que o lobby nasce.
 *
 * O módulo aplica o estado guardado JÁ NA IMPORTAÇÃO. A tela de configurações é
 * importada estaticamente pelo `App`, então este arquivo entra no grafo de
 * módulos na abertura — e as preferências valem desde o primeiro quadro, não a
 * partir da primeira visita à tela.
 */

/** Chave versionada: forma nova, chave nova, conteúdo velho ignorado. */
const CHAVE = 'mtgpro.preferencias.v1'

/** Movimento: só SOMA redução; nunca promete devolver movimento ao sistema. */
export type Movimento = 'automatico' | 'reduzido'
export type Vinheta = 'forte' | 'suave' | 'nenhuma'
export type Ritmo = 'calmo' | 'padrao' | 'agil'

export interface Preferencias {
  /** As brasas da base (`design/moderno/Brasas.tsx`), em toda tela que as monta. */
  particulas: boolean
  /** Ladrilhos de relevo do feltro, do metal e da pedra. */
  texturas: boolean
  vinheta: Vinheta
  movimento: Movimento
  /** Multiplicador de todas as durações da interface. */
  ritmo: Ritmo
  /** Velocidade com que a mesa abre. A barra de reprodução ainda manda nela. */
  velocidade: number
  /**
   * O motor com que o lobby nasce marcado. O lobby ainda deixa trocar na hora,
   * partida a partida — isto é só o ponto de partida.
   */
  motorPadrao: Engine
}

/** As mesmas quatro que a tela de abertura oferece — nem uma a mais. */
export const VELOCIDADES: readonly number[] = [0.5, 1, 2, 4]

export const PADRAO: Preferencias = {
  particulas: true,
  texturas: true,
  vinheta: 'forte',
  movimento: 'automatico',
  ritmo: 'padrao',
  velocidade: 1,
  // O motor deste repositório: é o que joga com você e com os baralhos que
  // você escolhe. O do Forge, nesta fase, só assiste bot contra bot.
  motorPadrao: 'mtgpro',
}

/** Espelho de `--duration-*` em `index.css`. Mudou um, mude o outro. */
const DURACAO_MS: Readonly<Record<string, number>> = {
  '--duration-micro': 110,
  '--duration-fast': 170,
  '--duration-base': 260,
  '--duration-slow': 400,
  '--duration-slower': 560,
  '--duration-dramatic': 700,
}

const FATOR_RITMO: Readonly<Record<Ritmo, number>> = {
  calmo: 1.45,
  padrao: 1,
  agil: 0.6,
}

/** `forte` é o valor que a vinheta do `body` sempre teve. */
const ALFA_VINHETA: Readonly<Record<Vinheta, number>> = {
  forte: 0.55,
  suave: 0.3,
  nenhuma: 0,
}

/**
 * Ladrilhos de material. `none` é um `<image>` válido, então a camada some da
 * pilha de `background-image` sem desalinhar `background-size` nem
 * `background-blend-mode`.
 */
const MATERIAIS: readonly string[] = [
  '--mat-felt',
  '--mat-leather',
  '--mat-brushed',
  '--mat-stone',
  '--tex-grain',
]

// ---------------------------------------------------------------------------
// Persistência
// ---------------------------------------------------------------------------

function umDe<T extends string>(valor: unknown, opcoes: readonly T[], padrao: T): T {
  if (typeof valor !== 'string') return padrao
  return (opcoes as readonly string[]).includes(valor) ? (valor as T) : padrao
}

/**
 * O `localStorage` é entrada hostil como qualquer outra — outro script da mesma
 * origem pode ter escrito ali —, então cada campo é revalidado contra a lista
 * de valores aceitos e o que não casa cai no padrão.
 */
function ler(): Preferencias {
  try {
    const bruto = window.localStorage.getItem(CHAVE)
    if (bruto === null) return PADRAO
    const analisado: unknown = JSON.parse(bruto)
    if (typeof analisado !== 'object' || analisado === null) return PADRAO
    const r = analisado as Record<string, unknown>
    return {
      particulas: r.particulas !== false,
      texturas: r.texturas !== false,
      vinheta: umDe<Vinheta>(r.vinheta, ['forte', 'suave', 'nenhuma'], PADRAO.vinheta),
      movimento: umDe<Movimento>(r.movimento, ['automatico', 'reduzido'], PADRAO.movimento),
      ritmo: umDe<Ritmo>(r.ritmo, ['calmo', 'padrao', 'agil'], PADRAO.ritmo),
      velocidade: VELOCIDADES.includes(r.velocidade as number)
        ? (r.velocidade as number)
        : PADRAO.velocidade,
      motorPadrao: umDe<Engine>(r.motorPadrao, ENGINES, PADRAO.motorPadrao),
    }
  } catch {
    return PADRAO
  }
}

function gravar(prefs: Preferencias): void {
  try {
    window.localStorage.setItem(CHAVE, JSON.stringify(prefs))
  } catch {
    // Storage cheio, bloqueado ou aba privada: a escolha vale nesta sessão e
    // apenas não sobrevive ao recarregar.
  }
}

// ---------------------------------------------------------------------------
// Aplicação
// ---------------------------------------------------------------------------

function aplicar(prefs: Preferencias): void {
  const raiz = document.documentElement
  const estilo = raiz.style

  const fator = FATOR_RITMO[prefs.ritmo]
  for (const [nome, base] of Object.entries(DURACAO_MS)) {
    // No ritmo padrão a variável sai de cena e o valor do tema volta a valer.
    if (fator === 1) estilo.removeProperty(nome)
    else estilo.setProperty(nome, `${Math.round(base * fator)}ms`)
  }

  estilo.setProperty('--vinheta-alfa', String(ALFA_VINHETA[prefs.vinheta]))

  for (const nome of MATERIAIS) {
    if (prefs.texturas) estilo.removeProperty(nome)
    else estilo.setProperty(nome, 'none')
  }

  const reduzido = prefs.movimento === 'reduzido'
  if (reduzido) raiz.setAttribute('data-movimento', 'reduzido')
  else raiz.removeAttribute('data-movimento')
  // A camada CSS zera transição e animação; esta é a chave equivalente do
  // `motion`, que anima em JS e não enxerga a folha de estilo.
  MotionGlobalConfig.skipAnimations = reduzido
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

export interface PreferenciasStore extends Preferencias {
  definir: <C extends keyof Preferencias>(chave: C, valor: Preferencias[C]) => void
  restaurar: () => void
}

const INICIAL = ler()
aplicar(INICIAL)

export const usePreferenciasStore = create<PreferenciasStore>((set, get) => ({
  ...INICIAL,

  definir: (chave, valor) => {
    if (get()[chave] === valor) return
    const prefs: Preferencias = { ...extrair(get()), [chave]: valor }
    set(prefs)
    gravar(prefs)
    aplicar(prefs)
  },

  restaurar: () => {
    set({ ...PADRAO })
    gravar(PADRAO)
    aplicar(PADRAO)
  },
}))

/** Só os dados: as duas ações não devem vazar para o `localStorage`. */
function extrair(estado: PreferenciasStore): Preferencias {
  return {
    particulas: estado.particulas,
    texturas: estado.texturas,
    vinheta: estado.vinheta,
    movimento: estado.movimento,
    ritmo: estado.ritmo,
    velocidade: estado.velocidade,
    motorPadrao: estado.motorPadrao,
  }
}

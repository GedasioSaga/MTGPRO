/**
 * Quem o Esc fecha, quando há mais de uma coisa aberta na mesa.
 *
 * O conflito que isto resolve (01/12/2026): a pergunta de alvo do Reanimate
 * abre o modo de alvo E a janela do cemitério ao mesmo tempo. Os dois ouviam
 * o Esc na janela do navegador, e um Esc só fechava a janela e desistia da
 * mágica de uma vez. Agora cada um se inscreve aqui com um nível, e um Esc
 * fecha SÓ o de cima: a janela primeiro; o segundo Esc cancela a pergunta.
 *
 * O nível, e não a ordem de inscrição, decide quem é "o de cima": o modo de
 * alvo se reinscreve a cada alvo marcado, e pela ordem ele passaria para cima
 * da janela que já estava aberta.
 *
 * Pura e sem DOM: quem liga isto ao `keydown` é `useEscDaMesa.ts`.
 */

/** `janela` fica por cima de `pergunta`. */
export type NivelDoEsc = 'pergunta' | 'janela'

const PESO: Record<NivelDoEsc, number> = { pergunta: 1, janela: 2 }

export interface PilhaDoEsc {
  /** Inscreve quem fecha com Esc. Devolve a função que desinscreve. */
  empilhar: (nivel: NivelDoEsc, fechar: () => void) => () => void
  /**
   * Um Esc: chama só o de cima e diz se alguém tratou. `camadaDeFora`: há
   * outra camada aberta que não é nossa (menu de desempate, configurações);
   * ela fecha com o próprio Esc, e a pergunta embaixo dela não pode sair
   * junto. A janela é camada também, então só a pergunta cede.
   */
  tratar: (camadaDeFora?: boolean) => boolean
  tamanho: () => number
}

export function criarPilhaDoEsc(): PilhaDoEsc {
  let proximo = 0
  const inscritos: { id: number; nivel: NivelDoEsc; fechar: () => void }[] = []
  return {
    empilhar(nivel, fechar) {
      const id = proximo++
      inscritos.push({ id, nivel, fechar })
      return () => {
        const i = inscritos.findIndex((x) => x.id === id)
        if (i >= 0) inscritos.splice(i, 1)
      }
    },
    tratar(camadaDeFora = false) {
      let topo: (typeof inscritos)[number] | undefined
      // Maior nível vence; no empate, o mais recente.
      for (const x of inscritos) if (topo === undefined || PESO[x.nivel] >= PESO[topo.nivel]) topo = x
      if (topo === undefined) return false
      if (topo.nivel === 'pergunta' && camadaDeFora) return false
      topo.fechar()
      return true
    },
    tamanho: () => inscritos.length,
  }
}

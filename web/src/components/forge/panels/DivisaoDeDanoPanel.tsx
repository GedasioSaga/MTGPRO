/**
 * O painel de dividir o dano de combate (motor do Forge, `kind`
 * `divideCombatDamage`): toma o lugar do `PromptPanel` enquanto a pergunta
 * está aberta, na mesma célula do dock — nada cobre a mesa.
 *
 * Abre já com a divisão padrão da ponte (letal em ordem, a sobra no defensor
 * com atropelar), então Enter sozinho confirma o que o Forge faria; "+"/"−"
 * por bloqueador ajustam, o rodapé diz quanto falta para fechar o total e
 * "Padrão" volta à proposta. A regra mora em `input/divisaoDeDano.ts` (o
 * mesmo texto da ponte); a ponte confere de novo e, se recusar, o motivo
 * aparece aqui e a pergunta continua aberta.
 *
 * Movimento: só a pressão dos botões (a da base). O número muda seco — é um
 * contador clicado dezenas de vezes por divisão.
 */
import { clsx } from 'clsx'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { Botao } from '../../../design/moderno'
import type { ChoiceFrame, DivisaoDeDanoDeCombate, ObjectId } from '../../../types/protocol'
import type { CardView } from '../../../types/protocol'
import {
  ajustar,
  divisaoPadrao,
  motivoParaNaoSomar,
  paraResposta,
  problemaDaDivisao,
  restante,
} from '../input/divisaoDeDano'
import type { ValoresDaDivisao } from '../input/divisaoDeDano'
import type { MatchState } from '../types'
import { SELETOR_CAMADA } from './tecladoDoPrompt'
import { restanteDoPrazo, rotuloDoAssento, rotuloDoPrazo } from './textoDoPrompt'
import './panels.css'
import './divisaoDeDano.css'

export interface DivisaoDeDanoPanelProps {
  match: MatchState
  onFocus: (card: CardView | null) => void
  /** A pergunta aberta; `combatDamage` presente (quem chama confere). */
  choice: ChoiceFrame & { combatDamage: DivisaoDeDanoDeCombate }
  recebidaEm: number | null
  /** Turno e passo, o rótulo do prompt; aqui vai no `title` da linha de cima. */
  title: string
  /** Motivo do último `rejected` desta pergunta, ou `null`. */
  rejeitado: string | null
  /** Manda a divisão (`assignCombatDamage`). */
  onConfirmar: (assignments: [ObjectId, number][], toDefender: number) => void
}

export function DivisaoDeDanoPanel({
  match,
  onFocus,
  choice,
  recebidaEm,
  title,
  rejeitado,
  onConfirmar,
}: DivisaoDeDanoPanelProps): ReactElement {
  const d = choice.combatDamage
  const [valores, setValores] = useState<ValoresDaDivisao>(() => divisaoPadrao(d))
  // Pergunta nova (outra criatura, ou a mesma depois de uma recusa com seq
  // novo): volta à proposta dela.
  useEffect(() => setValores(divisaoPadrao(d)), [d])

  const falta = restante(d, valores)
  const problema = problemaDaDivisao(d, valores)

  const confirmar = useCallback(() => {
    if (problemaDaDivisao(d, valores) !== null) return
    onConfirmar(paraResposta(d, valores), valores.aoDefensor)
  }, [d, valores, onConfirmar])

  // Enter confirma. O PromptPanel (e o atalho dele) não está montado enquanto
  // este painel está na tela, então a tecla é só daqui.
  const confirmarRef = useRef(confirmar)
  useEffect(() => {
    confirmarRef.current = confirmar
  })
  useEffect(() => {
    const aoTeclar = (event: KeyboardEvent): void => {
      if (event.key !== 'Enter' || event.repeat || event.isComposing || event.defaultPrevented) return
      if (event.ctrlKey || event.altKey || event.metaKey) return
      if (document.querySelector(SELETOR_CAMADA) !== null) return
      const alvo = event.target
      if (alvo instanceof HTMLElement && (alvo.tagName === 'INPUT' || alvo.tagName === 'TEXTAREA')) return
      // Com o foco num botão do próprio painel, o Enter é o clique dele.
      if (alvo instanceof HTMLButtonElement && alvo.closest('.divisaoDano') !== null) return
      event.preventDefault()
      confirmarRef.current()
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [])

  const prazo = usePrazo(choice, recebidaEm)
  const nomeDoAtacante = match.byId[d.attacker]?.name ?? d.attackerName ?? 'a criatura'
  const defensor = useMemo(() => rotuloDoDefensor(d, match), [d, match])

  // As regras que mudam a conta, em etiquetas curtas na linha de cima (a célula
  // do prompt tem ~150 px de altura útil na mesa de 4 a 1280x720: frase
  // inteira empurrava os bloqueadores para fora da vista). A frase completa
  // fica no `title`.
  const regras = [
    d.trample ? { curta: 'atropelar', longa: 'Atropelar: a sobra vai ao jogador depois do letal em cada bloqueador.' } : null,
    d.deathtouch ? { curta: 'toque mortal', longa: 'Toque mortal: 1 de dano já é letal.' } : null,
    d.anyOrder ? null : { curta: 'letal em ordem', longa: 'Letal em ordem: o próximo só recebe depois do letal no anterior.' },
  ].filter((r): r is { curta: string; longa: string } => r !== null)
  const situacao =
    falta > 0
      ? `faltam ${falta}`
      : falta < 0
        ? `${-falta} a mais`
        : problema === null
          ? `${d.damage}/${d.damage} ✓`
          : 'não vale'

  return (
    <div className="forgePanel forgePrompt divisaoDano" title={regras.map((r) => r.longa).join(' ')}>
      <p className="forgePrompt__passo divisaoDano__passo" title={title}>
        <span className="divisaoDano__regras">
          {regras.length > 0 ? regras.map((r) => r.curta).join(' · ') : 'Dividir dano de combate'}
        </span>
        {prazo !== null ? <span className="divisaoDano__prazo">{prazo}</span> : null}
      </p>

      <p className="divisaoDano__cabeca">
        <span className="divisaoDano__quem">
          <strong>{d.damage}</strong> de <strong>{nomeDoAtacante}</strong>
        </span>
        <span
          className={clsx('divisaoDano__situacao', falta === 0 && problema === null && 'divisaoDano__situacao--fechada')}
          aria-live="polite"
          title={problema ?? undefined}
        >
          {situacao}
        </span>
      </p>

      {rejeitado !== null ? (
        <p className="forgePrompt__recusa divisaoDano__recusa" role="alert">
          Recusado: {rejeitado}
        </p>
      ) : null}

      <div className="divisaoDano__corpo">
        <ul className="divisaoDano__linhas" aria-label="Divisão do dano">
          {d.blockers.map((b) => {
            const carta = match.byId[b.id]
            const dado = valores.porBloqueador.get(b.id) ?? 0
            return (
              <LinhaDaDivisao
                key={b.id}
                nome={carta?.name ?? b.name ?? `Carta ${b.id}`}
                letal={b.lethal}
                valor={dado}
                motivoMais={motivoParaNaoSomar(d, valores, b.id)}
                onMais={() => setValores((v) => ajustar(d, v, b.id, 1))}
                onMenos={() => setValores((v) => ajustar(d, v, b.id, -1))}
                onApontar={() => onFocus(carta ?? null)}
                onSair={() => onFocus(null)}
              />
            )
          })}
          {d.defender !== null ? (
            <LinhaDaDivisao
              nome={defensor}
              letal={null}
              valor={valores.aoDefensor}
              motivoMais={motivoParaNaoSomar(d, valores, 'defensor')}
              onMais={() => setValores((v) => ajustar(d, v, 'defensor', 1))}
              onMenos={() => setValores((v) => ajustar(d, v, 'defensor', -1))}
              defensor
            />
          ) : null}
        </ul>
      </div>

      <div className="forgePrompt__actions divisaoDano__acoes">
        <Botao
          variante="primario"
          tamanho="compacto"
          className="forgePrompt__btn"
          onClick={confirmar}
          disabled={problema !== null}
          title={problema ?? 'Enter confirma'}
        >
          Confirmar
        </Botao>
        <Botao
          tamanho="compacto"
          className="forgePrompt__btn"
          onClick={() => setValores(divisaoPadrao(d))}
          title="Volta à divisão automática: letal em cada bloqueador, a sobra no último (ou no jogador, com atropelar)"
        >
          Padrão
        </Botao>
      </div>
    </div>
  )
}

interface LinhaDaDivisaoProps {
  nome: string
  /** `null` na linha do defensor, que não tem letal. */
  letal: number | null
  valor: number
  motivoMais: string | null
  onMais: () => void
  onMenos: () => void
  onApontar?: () => void
  onSair?: () => void
  defensor?: boolean
}

function LinhaDaDivisao({
  nome,
  letal,
  valor,
  motivoMais,
  onMais,
  onMenos,
  onApontar,
  onSair,
  defensor = false,
}: LinhaDaDivisaoProps): ReactElement {
  const temLetal = letal !== null && valor >= letal
  return (
    <li
      className={clsx('divisaoDano__linha', defensor && 'divisaoDano__linha--defensor')}
      onPointerEnter={onApontar}
      onPointerLeave={onSair}
    >
      <span className="divisaoDano__nome" title={nome}>
        {nome}
      </span>
      {letal !== null ? (
        <span className={clsx('divisaoDano__letal', temLetal && 'divisaoDano__letal--ok')} title={`Dano letal: ${letal}`}>
          {temLetal ? 'letal ✓' : `letal ${letal}`}
        </span>
      ) : (
        <span className="divisaoDano__letal">jogador</span>
      )}
      <span className="divisaoDano__controle">
        <button
          type="button"
          className="divisaoDano__passoBtn"
          onClick={onMenos}
          disabled={valor <= 0}
          aria-label={`Tirar 1 de ${nome}`}
        >
          −
        </button>
        <span className="divisaoDano__valor mod-numero" aria-label={`${valor} de dano em ${nome}`}>
          {valor}
        </span>
        <button
          type="button"
          className="divisaoDano__passoBtn"
          onClick={onMais}
          disabled={motivoMais !== null}
          title={motivoMais ?? undefined}
          aria-label={`Dar 1 a ${nome}`}
        >
          +
        </button>
      </span>
    </li>
  )
}

/** "Jogador defensor: você/Forge 2", ou o planeswalker/batalha pelo nome. */
function rotuloDoDefensor(d: DivisaoDeDanoDeCombate, match: MatchState): string {
  const alvo = d.defender
  if (alvo === null) return ''
  if ('Player' in alvo) {
    const nome = match.seats.find((s) => s.id === alvo.Player)?.name ?? `Jogador ${alvo.Player + 1}`
    return rotuloDoAssento(alvo.Player, match.localSeat, nome)
  }
  const id = 'Planeswalker' in alvo ? alvo.Planeswalker : alvo.Battle
  return match.byId[id]?.name ?? `Carta ${id}`
}

/** O prazo da pergunta em texto curto, atualizado a cada segundo; `null` sem a hora de chegada. */
function usePrazo(choice: ChoiceFrame, recebidaEm: number | null): string | null {
  const [agora, setAgora] = useState(() => Date.now())
  useEffect(() => {
    const id = window.setInterval(() => setAgora(Date.now()), 1000)
    return () => window.clearInterval(id)
  }, [])
  if (recebidaEm === null) return null
  return rotuloDoPrazo(restanteDoPrazo(recebidaEm, choice.timeoutMs, agora))
}

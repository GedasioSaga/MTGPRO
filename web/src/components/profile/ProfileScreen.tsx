import { useMemo, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import { VoltarAoMenu } from '../nav/VoltarAoMenu'
import { lerHistorico, limparHistorico } from './historico'
import type { PartidaRegistrada } from './historico'
import { resumirHistorico } from './resumo'
import { PainelDeResumo } from './PainelDeResumo'
import { TabelaDeBaralhos } from './TabelaDeBaralhos'
import { TabelaDeFormatos } from './TabelaDeFormatos'
import { ListaDePartidas } from './ListaDePartidas'
import { PerfilVazio } from './PerfilVazio'
import './profile.css'

/**
 * Profile: histórico de partidas, desempenho por baralho e estatísticas.
 *
 * Quem grava é a store da mesa, no instante em que o `done` do motor fecha a
 * fila (ver `registrarFimDePartida`). Esta tela só LÊ — nada aqui vai ao
 * servidor, e por isso ela abre instantânea e funciona com o motor fora do ar.
 *
 * A leitura acontece uma vez, na montagem, e é isso que se quer: a tela é
 * alcançada a partir do menu, então nenhuma partida pode terminar enquanto ela
 * estiver em cena. Assinar o depósito seria maquinário para um evento que não
 * pode acontecer.
 *
 * Nenhuma sobreposição é aberta aqui, então o `Escape` continua sendo do botão
 * de voltar — daí a chamada nua `<VoltarAoMenu onBack={onBack} foco />`.
 */

export interface ProfileScreenProps {
  onBack: () => void
}

export function ProfileScreen({ onBack }: ProfileScreenProps): ReactElement {
  const [partidas, setPartidas] = useState<PartidaRegistrada[]>(() => lerHistorico())
  const resumo = useMemo(() => resumirHistorico(partidas), [partidas])
  // O depósito guarda em ordem cronológica; a tela lê ao contrário.
  const recentes = useMemo(() => [...partidas].reverse(), [partidas])

  function apagar(): void {
    limparHistorico()
    setPartidas([])
  }

  return (
    <section
      className="fixed inset-0 z-[100] overflow-y-auto bg-surface-void px-8 py-6"
      aria-label="Profile"
    >
      <header className="flex flex-wrap items-center gap-6">
        <VoltarAoMenu onBack={onBack} foco />
        <h1 className="caps text-[20px] tracking-wide-caps text-ink-strong">Profile</h1>
        <p className="perfil-legenda">
          {partidas.length === 0
            ? 'histórico local desta máquina'
            : `${partidas.length} ${partidas.length === 1 ? 'partida registrada' : 'partidas registradas'} nesta máquina`}
        </p>
      </header>

      {partidas.length === 0 ? (
        <PerfilVazio />
      ) : (
        <div className="perfil-corpo">
          <PainelDeResumo resumo={resumo} />

          <Secao titulo="Por baralho">
            <TabelaDeBaralhos baralhos={resumo.baralhos} />
          </Secao>

          <Secao titulo="Por formato">
            <TabelaDeFormatos formatos={resumo.formatos} />
          </Secao>

          <Secao titulo="Últimas partidas" acao={<ApagarHistorico onApagar={apagar} />}>
            <ListaDePartidas partidas={recentes} />
          </Secao>
        </div>
      )}
    </section>
  )
}

interface SecaoProps {
  titulo: string
  acao?: ReactNode
  children: ReactNode
}

function Secao({ titulo, acao, children }: SecaoProps) {
  return (
    <section className="perfil-secao" aria-label={titulo}>
      <div className="perfil-secao__cabeca">
        <h2 className="caps text-hud text-ink-muted">{titulo}</h2>
        <span className="perfil-secao__regua rule-soft" aria-hidden="true" />
        {acao}
      </div>
      {children}
    </section>
  )
}

/**
 * Apagar é irreversível e o histórico não tem cópia em lugar nenhum, então
 * pede confirmação — na mesma gramática de dois toques do `VoltarAoMenu` e do
 * `Sair` do menu. Perder o foco desarma: pergunta armada fora da atenção do
 * usuário vira armadilha no próximo clique.
 */
function ApagarHistorico({ onApagar }: { onApagar: () => void }) {
  const [armado, setArmado] = useState(false)

  return (
    <button
      type="button"
      className="perfil-apagar"
      data-armado={armado}
      onBlur={() => setArmado(false)}
      onClick={() => {
        if (!armado) {
          setArmado(true)
          return
        }
        setArmado(false)
        onApagar()
      }}
    >
      {armado ? 'Confirmar: apagar tudo' : 'Apagar histórico'}
    </button>
  )
}

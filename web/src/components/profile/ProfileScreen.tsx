import { useEffect, useMemo, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import { fetchDecks } from '../../net/api'
import { useRetrato } from '../../state/retratosStore'
import { IconePessoa, ImagemDoRetrato, JanelaDeRetrato } from '../avatar/Retrato'
import {
  Botao,
  Brasas,
  FundoAurora,
  PainelVidro,
  TopoDeTela,
  estiloCascata,
} from '../../design/moderno'
import { lerHistorico, limparHistorico } from './historico'
import type { PartidaRegistrada } from './historico'
import { resumirHistorico } from './resumo'
import { mapaDeCores } from './perfilVisual'
import { PainelDeResumo } from './PainelDeResumo'
import { TabelaDeBaralhos } from './TabelaDeBaralhos'
import { CartoesDeFormato } from './CartoesDeFormato'
import { ListaDePartidas } from './ListaDePartidas'
import { PerfilVazio } from './PerfilVazio'
import './profile.css'

/**
 * Perfil: histórico de partidas, desempenho por baralho e estatísticas.
 *
 * Quem grava é a store da mesa, no instante em que o `done` do motor fecha a
 * fila (ver `registrarFimDePartida`). Esta tela só LÊ o histórico, que mora no
 * navegador — por isso ela abre instantânea e funciona com o motor fora do ar.
 *
 * A única ida ao servidor é enfeite opcional: `GET /api/decks` dá a identidade
 * de cor de cada baralho, desenhada em pontos de mana. Sem resposta, os pontos
 * simplesmente não aparecem; número nenhum depende dela.
 *
 * A leitura acontece uma vez, na montagem, e é isso que se quer: a tela é
 * alcançada a partir do menu, então nenhuma partida pode terminar enquanto ela
 * estiver em cena. Assinar o depósito seria maquinário para um evento que não
 * pode acontecer.
 *
 * O `Escape` é da pílula de voltar (`TopoDeTela` usa o próprio
 * `VoltarAoMenu`). A única sobreposição daqui, a troca de retrato, segura as
 * próprias teclas (`avatar/TrocaDeRetrato.tsx`): com ela aberta, Esc fecha
 * só ela.
 */

/** Índices da entrada em cascata: cabeçalho 0, fichas 1–4, depois os painéis. */
const CASCATA_PAINEIS = 5
const CASCATA_PARTIDAS = 7

const SEM_CORES: ReadonlyMap<string, readonly string[]> = new Map()

export interface ProfileScreenProps {
  onBack: () => void
}

export function ProfileScreen({ onBack }: ProfileScreenProps): ReactElement {
  const [partidas, setPartidas] = useState<PartidaRegistrada[]>(() => lerHistorico())
  // Distingue o vazio de abertura do vazio que o usuário acabou de criar: só
  // o segundo precisa recolher o foco do botão que sumiu.
  const [apagou, setApagou] = useState(false)
  const cores = useCoresDosBaralhos(partidas.length > 0)
  const resumo = useMemo(() => resumirHistorico(partidas), [partidas])
  // O depósito guarda em ordem cronológica; a tela lê ao contrário.
  const recentes = useMemo(() => [...partidas].reverse(), [partidas])

  function apagar(): void {
    limparHistorico()
    setPartidas([])
    setApagou(true)
  }

  const vazio = partidas.length === 0

  return (
    <section
      className="mod-tela fixed inset-0 z-[100]"
      aria-labelledby="perfil-titulo"
    >
      <FundoAurora intensidade={0.6} />
      <Brasas quantidade={14} semente={53} />

      <div className="perfil-rolagem">
        <div className="perfil-conteudo">
          <TopoDeTela
            titulo="Perfil"
            tituloId="perfil-titulo"
            subtitulo={
              vazio
                ? 'histórico local desta máquina'
                : `${partidas.length} ${partidas.length === 1 ? 'partida registrada' : 'partidas registradas'} nesta máquina`
            }
            onVoltar={onBack}
            focoVoltar
            direita={<SeuRetrato />}
            className="mod-entrada"
          />

          {vazio ? (
            <PerfilVazio onVoltar={onBack} focar={apagou} />
          ) : (
            <>
              <PainelDeResumo resumo={resumo} cores={cores} />

              <div className="perfil-paineis">
                <Painel titulo="Por baralho" cascata={CASCATA_PAINEIS}>
                  <TabelaDeBaralhos
                    baralhos={resumo.baralhos}
                    cores={cores}
                    cascataInicial={CASCATA_PAINEIS + 1}
                  />
                </Painel>

                <Painel titulo="Por formato" cascata={CASCATA_PAINEIS + 1}>
                  <CartoesDeFormato
                    formatos={resumo.formatos}
                    cascataInicial={CASCATA_PAINEIS + 2}
                  />
                </Painel>
              </div>

              <section className="perfil-partidas" aria-labelledby="perfil-partidas-titulo">
                <div className="perfil-partidas__cabeca mod-entrada" style={estiloCascata(CASCATA_PARTIDAS)}>
                  <h2 id="perfil-partidas-titulo" className="mod-titulo-secao">
                    Últimas partidas
                  </h2>
                  <ApagarHistorico onApagar={apagar} />
                </div>
                <ListaDePartidas partidas={recentes} cascataInicial={CASCATA_PARTIDAS + 1} />
              </section>
            </>
          )}
        </div>
      </div>
    </section>
  )
}

/**
 * Identidade de cor por deck, de `GET /api/decks`. Só pergunta quando há o que
 * colorir; falha (motor fora do ar, modo de demonstração) deixa o mapa vazio.
 */
function useCoresDosBaralhos(ativo: boolean): ReadonlyMap<string, readonly string[]> {
  const [cores, setCores] = useState<ReadonlyMap<string, readonly string[]>>(SEM_CORES)

  useEffect(() => {
    if (!ativo) return
    const controle = new AbortController()
    fetchDecks(controle.signal)
      .then((decks) => setCores(mapaDeCores(decks)))
      .catch(() => {
        // Sem servidor não há cor a mostrar, e não há o que avisar: os pontos
        // são enfeite, e o histórico inteiro continua na tela.
      })
    return () => controle.abort()
  }, [ativo])

  return cores
}

interface PainelProps {
  titulo: string
  cascata: number
  children: ReactNode
}

function Painel({ titulo, cascata, children }: PainelProps) {
  return (
    <PainelVidro
      elemento="section"
      className="perfil-painel mod-entrada"
      style={estiloCascata(cascata)}
      aria-label={titulo}
    >
      <h2 className="perfil-painel__titulo mod-titulo-secao">{titulo}</h2>
      {children}
    </PainelVidro>
  )
}

/**
 * O seu retrato, no canto do cabeçalho: um botão só (disco + texto) que abre
 * a troca. O mesmo retrato aparece no lobby, na mesa e no fim de partida.
 */
function SeuRetrato(): ReactElement {
  const retrato = useRetrato('voce')
  const [aberto, setAberto] = useState(false)
  return (
    <>
      <button
        type="button"
        className="mod-vidro mod-vidro--item mod-vidro--interativo perfil-retrato"
        aria-haspopup="dialog"
        onClick={() => setAberto(true)}
      >
        <span className="perfil-retrato__disco">
          <IconePessoa />
          <ImagemDoRetrato retrato={retrato} />
        </span>
        <span className="perfil-retrato__textos">
          <span className="perfil-retrato__rotulo">Seu retrato</span>
          <span className="perfil-retrato__acao">{retrato === null ? 'Escolher foto ou arte' : 'Trocar'}</span>
        </span>
      </button>
      {aberto ? <JanelaDeRetrato chave="voce" contexto="perfil" onFechar={() => setAberto(false)} /> : null}
    </>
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
    <Botao
      variante="perigo"
      tamanho="compacto"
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
    </Botao>
  )
}

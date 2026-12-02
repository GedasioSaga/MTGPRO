import { clsx } from 'clsx'
import type { ReactElement } from 'react'
import { Botao } from '../../design/moderno'
import { fraseDoResumo, resumirPlano } from './planoDoForge'
import type { PlanoDoForge, ResultadoDoPlano } from './planoDoForge'
import type { EstadoDaImportacaoDoForge } from './useImportacaoDoForge'
import './importarDoForge.css'

/** Quantos nomes fora do catálogo a linha de um deck cita antes do "e mais N". */
const NOMES_CITADOS = 5

export interface ImportarDoForgeProps {
  estado: EstadoDaImportacaoDoForge
  onImportar: () => void
  /** O botão é a ação principal da área (estado vazio) ou uma de apoio. */
  primario?: boolean
  className?: string
}

/**
 * O botão "Importar do Forge" e o resumo do que aconteceu: quantos decks
 * entraram, foram atualizados ou ficaram como estavam, e — deck a deck — as
 * cartas que o catálogo ainda não conhece. Mora no Editor ("Meus baralhos") e
 * no estado vazio do lobby.
 */
export function ImportarDoForge({
  estado,
  onImportar,
  primario = false,
  className,
}: ImportarDoForgeProps): ReactElement {
  const importando = estado.fase === 'importando'
  return (
    <div className={clsx('editor-forge', className)}>
      <div className="editor-forge__acoes">
        <Botao
          variante={primario ? 'primario' : 'secundario'}
          tamanho="compacto"
          onClick={onImportar}
          disabled={importando}
        >
          {importando ? 'importando do Forge…' : 'Importar do Forge'}
        </Botao>
        {estado.fase === 'falhou' ? (
          <span className="editor-forge__falha" role="alert">
            Nada foi importado: {estado.erro}.
          </span>
        ) : null}
      </div>
      {estado.fase === 'feito' ? <ResumoDoForge plano={estado.plano} gravacao={estado.gravacao} /> : null}
    </div>
  )
}

function ResumoDoForge({ plano, gravacao }: { plano: PlanoDoForge; gravacao: ResultadoDoPlano }): ReactElement {
  const resumo = resumirPlano(plano)
  const comErros = plano.decks.filter((d) => d.erros.length > 0)
  return (
    <div className="editor-forge__resumo" data-testid="editor-resumo-forge">
      <p className="editor-forge__frase" role="status">
        {fraseDoResumo(resumo)}
        {plano.pasta.length > 0 ? <span className="editor-forge__pasta"> · de {plano.pasta}</span> : null}
      </p>
      {gravacao.falha !== null ? (
        <p className="editor-forge__falha" role="alert">
          Parou depois de gravar {gravacao.gravados}: {gravacao.falha}.
        </p>
      ) : null}
      {plano.aviso !== null ? <p className="editor-forge__aviso">{plano.aviso}</p> : null}
      {resumo.editados.length > 0 ? (
        <p className="editor-forge__aviso">
          Não sobrescrevi {resumo.editados.length === 1 ? 'o deck' : 'os decks'} que você editou desde a última
          importação, embora o Forge tenha versão nova: {resumo.editados.map((d) => d.nome).join(', ')}. Para trazer
          a do Forge, apague o seu e importe de novo.
        </p>
      ) : null}
      {resumo.comCartasFora.length > 0 ? (
        <>
          <p className="editor-forge__titulo">
            Fora do catálogo — entraram pelo nome, sem imagem nem texto; o Forge joga, o MTGPRO não:
          </p>
          <ul className="editor-forge__lista">
            {resumo.comCartasFora.map((deck) => (
              <li key={deck.id}>
                <strong>{deck.nome}</strong> ({deck.foraDoCatalogo.length}):{' '}
                {deck.foraDoCatalogo.slice(0, NOMES_CITADOS).join(', ')}
                {deck.foraDoCatalogo.length > NOMES_CITADOS ? ` e mais ${deck.foraDoCatalogo.length - NOMES_CITADOS}` : ''}
              </li>
            ))}
          </ul>
        </>
      ) : null}
      {comErros.length > 0 || plano.ignorados.length > 0 ? (
        <ul className="editor-forge__lista editor-forge__lista--erro">
          {comErros.map((deck) => (
            <li key={`erros-${deck.id}`}>
              {deck.nome}: {deck.erros.length} linha(s) que não deram para ler (a primeira, {deck.erros[0].numero}:{' '}
              {deck.erros[0].motivo})
            </li>
          ))}
          {plano.ignorados.map((item) => (
            <li key={`ignorado-${item.arquivo}`}>
              {item.arquivo}: {item.motivo}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}

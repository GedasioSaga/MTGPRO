import type { CSSProperties, ReactElement } from 'react'
import { Botao } from '../../design/moderno'
import { botaoOcupado, textoEmDia } from '../../atualizacao/logica'
import type { AtualizacaoDoApp } from './useAtualizacao'
import './atualizacao.css'

/**
 * O aviso "Versão X pronta", no canto do palco, acima do rodapé.
 *
 * Cartão e não modal: o menu continua clicável e a pessoa decide. Fica sobre
 * a vitrine (decorativa), nunca sobre a coluna do menu. Some na ignição do
 * Duelo junto com o resto do menu.
 */
export function AvisoDeAtualizacao({ atualizacao }: { atualizacao: AtualizacaoDoApp }): ReactElement | null {
  const { fase } = atualizacao
  if (!atualizacao.disponivel) return null
  if (fase.tipo !== 'disponivel' && fase.tipo !== 'baixando' && fase.tipo !== 'baixada' && fase.tipo !== 'instalando') {
    return null
  }

  const titulo = fase.tipo === 'baixada' ? `Versão ${fase.versao} baixada` : `Versão ${fase.versao} pronta`
  const notas = fase.tipo === 'disponivel' || fase.tipo === 'baixando' || fase.tipo === 'baixada' ? fase.notas : ''

  return (
    <section className="mod-vidro mod-vidro--forte menu-atualizacao" aria-labelledby="menu-atualizacao-titulo">
      <p className="mod-rotulo menu-atualizacao__rotulo">Atualização</p>
      <h2 id="menu-atualizacao-titulo" className="menu-atualizacao__titulo">
        {titulo}
      </h2>
      {notas !== '' ? <p className="menu-atualizacao__notas">{notas}</p> : null}

      {fase.tipo === 'baixando' ? <BarraDeProgresso percentual={fase.percentual} /> : null}

      {fase.tipo === 'instalando' ? (
        <p className="menu-atualizacao__estado" role="status">
          Instalando. O MTGPRO vai fechar e abrir de novo sozinho.
        </p>
      ) : null}

      {fase.tipo === 'disponivel' || fase.tipo === 'baixada' ? (
        <div className="menu-atualizacao__acoes">
          <Botao variante="primario" tamanho="compacto" onClick={() => void atualizacao.atualizarAgora()}>
            {fase.tipo === 'baixada' ? 'Instalar agora' : 'Atualizar agora'}
          </Botao>
          <Botao variante="fantasma" tamanho="compacto" onClick={atualizacao.depois}>
            Depois
          </Botao>
        </div>
      ) : null}
    </section>
  )
}

/**
 * Barra própria em vez de `<progress>`: o preenchimento anda por `transform`
 * (só composição), e o estilo nativo do `<progress>` não segue o vidro.
 */
function BarraDeProgresso({ percentual }: { percentual: number | null }): ReactElement {
  const conhecido = percentual !== null
  const estilo = { '--progresso': conhecido ? percentual / 100 : 0 } as CSSProperties
  return (
    <div className="menu-atualizacao__progresso">
      <div
        className="menu-atualizacao__trilho"
        role="progressbar"
        aria-label="Baixando a atualização"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={conhecido ? percentual : undefined}
        data-indeterminado={!conhecido}
        style={estilo}
      >
        <span className="menu-atualizacao__preenchido" />
      </div>
      <span className="menu-atualizacao__estado mod-numero">
        {conhecido ? `Baixando… ${percentual}%` : 'Baixando…'}
      </span>
    </div>
  )
}

/**
 * "Procurar atualização" no rodapé, com a resposta curta ao lado quando não
 * há aviso a mostrar. Fora do exe não aparece.
 */
export function BotaoProcurarAtualizacao({ atualizacao }: { atualizacao: AtualizacaoDoApp }): ReactElement | null {
  if (!atualizacao.disponivel) return null
  const { fase } = atualizacao
  const resposta = fase.tipo === 'em-dia' ? textoEmDia(fase.versaoAtual) : fase.tipo === 'aviso' ? fase.mensagem : null
  return (
    <span className="menu-atualizacao__procurar">
      <span className="menu-atualizacao__resposta" role="status" data-aviso={fase.tipo === 'aviso'}>
        {resposta}
      </span>
      <button
        type="button"
        className="menu-atualizacao__botao"
        disabled={botaoOcupado(fase)}
        onClick={() => void atualizacao.procurar('botao')}
      >
        {fase.tipo === 'procurando' ? 'Procurando…' : 'Procurar atualização'}
      </button>
    </span>
  )
}

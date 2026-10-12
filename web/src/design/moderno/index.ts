/**
 * Base visual moderna — tudo o que as telas redesenhadas consomem.
 *
 * Os tokens e as classes `mod-*` vêm de `moderno.css`, que `index.css` já
 * importa para o app inteiro: não importe a folha de novo.
 * Especificação: `docs/design/redesign-moderno.md`.
 */

export { FundoAurora } from './FundoAurora'
export type { FundoAuroraProps } from './FundoAurora'

export { Brasas } from './Brasas'
export type { BrasasProps } from './Brasas'

export { PainelVidro } from './PainelVidro'
export type { ElementoPainel, PainelVidroProps } from './PainelVidro'

export { Botao } from './Botao'
export type { BotaoProps, TamanhoBotao, VarianteBotao } from './Botao'

export { Seletor } from './Seletor'
export type { OpcaoSeletor, SeletorProps } from './Seletor'

export { TopoDeTela } from './TopoDeTela'
export type { TopoDeTelaProps } from './TopoDeTela'

export { Pilula } from './Pilula'
export type { PilulaProps, TomPilula } from './Pilula'

export { PontosDeMana } from './PontosDeMana'
export type { PontosDeManaProps } from './PontosDeMana'

export { CartaVitrine } from './CartaVitrine'
export type { CartaVitrineProps } from './CartaVitrine'

export { useParallaxPonteiro, MOLA_PARALLAX } from './useParallaxPonteiro'
export type { OpcoesParallax, Parallax } from './useParallaxPonteiro'

export { useMovimentoReduzido } from './useMovimentoReduzido'

export {
  ALTURA_NATIVA_CARTA,
  CASCATA_PASSO_MS,
  CASCATA_TETO,
  LARGURA_NATIVA_CARTA,
  atrasoCascataMs,
  deslocamentoParallax,
  descreverCores,
  estiloCascata,
  larguraSegura,
  normalizarCores,
} from './contas'
export type { CorDeMana } from './contas'

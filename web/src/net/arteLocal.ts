/**
 * Arte local opcional, que vence a do Scryfall quando existe.
 *
 * # Por que isto existe
 *
 * O Scryfall é a fonte padrão de arte e **não passa de 745px de largura** para
 * o Nicol Bolas — medido nas 12 impressões pela API, não suposto. Numa placa de
 * menu de 1920px isso é upscale de 2,6×, e nenhuma composição esconde isso por
 * completo.
 *
 * Existe arte melhor na internet aberta (960×1200 na artofmtg), mas ela **não é
 * carregável**: o servidor devolve 403 para requisição com `Referer` de outro
 * site. Testado, não presumido.
 *
 * Então o caminho é o usuário largar o arquivo dele em `data/art/`, ao lado do
 * `catalog.db`. A rota `/api/art/:nome` serve; sem arquivo, ela responde 404 e
 * quem chamou cai no Scryfall sozinho.
 *
 * # Por que a arte nunca entra no repositório
 *
 * `data/` está no `.gitignore`. Arte da Wizards fica na máquina de quem baixou,
 * e o repositório continua só com código — que é a regra do projeto desde o
 * começo, e a razão de a arte sempre ter vindo em runtime.
 */

/**
 * Resolve a arte de um slot, preferindo o arquivo local.
 *
 * Devolve a URL local quando o arquivo existe, e `fallback` quando não. A
 * checagem é um `HEAD`: baixar a imagem só para descobrir se ela existe
 * gastaria a banda duas vezes no caso comum, que é o arquivo estar lá.
 *
 * Falha de rede cai no `fallback` de propósito. Um menu sem arte por causa de
 * um 500 no servidor local seria pior que um menu com a arte do Scryfall.
 */
export async function resolverArteLocal(
  slot: string,
  fallback: string | null,
  signal?: AbortSignal,
): Promise<string | null> {
  const local = urlDaArteLocal(slot)
  try {
    const resposta = await fetch(local, { method: 'HEAD', signal })
    return resposta.ok ? local : fallback
  } catch {
    return fallback
  }
}

/**
 * URL da arte local de um slot. Origem relativa, porque a porta do servidor é
 * escolhida em tempo de execução — o app desktop não usa 8787 quando ela está
 * ocupada, e porta fixa escrita no cliente estaria errada justamente aí.
 */
export function urlDaArteLocal(slot: string): string {
  return `/api/art/${slot}`
}

/** O slot da placa do menu. Constante para os dois lados nunca divergirem. */
export const SLOT_MENU = 'menu-bolas'

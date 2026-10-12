/**
 * As fotos de retrato no IndexedDB, uma por chave (`voce`, `assento-2`...).
 *
 * IndexedDB e não `localStorage`: o `localStorage` só guarda texto, tem teto
 * de uns 5 MB para a origem inteira e é síncrono — uma foto em base64 ali
 * travaria a abertura do app. Aqui vai o `Blob` já reduzido a 256 px.
 *
 * Toda função rejeita em vez de explodir: aba privada, armazenamento
 * bloqueado e cota cheia viram uma promessa rejeitada que quem chama trata
 * (e o retrato cai nas iniciais).
 */

const BANCO = 'mtgpro-retratos'
const VERSAO = 1
const LOJA = 'fotos'

let conexao: Promise<IDBDatabase> | null = null

function abrir(): Promise<IDBDatabase> {
  if (conexao !== null) return conexao
  const tentativa = new Promise<IDBDatabase>((resolver, rejeitar) => {
    if (typeof indexedDB === 'undefined') {
      rejeitar(new Error('IndexedDB indisponível neste navegador'))
      return
    }
    let pedido: IDBOpenDBRequest
    try {
      pedido = indexedDB.open(BANCO, VERSAO)
    } catch (erro) {
      rejeitar(erro instanceof Error ? erro : new Error(String(erro)))
      return
    }
    pedido.onupgradeneeded = () => {
      if (!pedido.result.objectStoreNames.contains(LOJA)) pedido.result.createObjectStore(LOJA)
    }
    pedido.onsuccess = () => resolver(pedido.result)
    pedido.onerror = () => rejeitar(pedido.error ?? new Error('não abriu o IndexedDB'))
    pedido.onblocked = () => rejeitar(new Error('IndexedDB bloqueado por outra aba'))
  })
  // Falhou uma vez, pode dar certo na próxima (outra aba fechou, por exemplo):
  // não guarda a promessa rejeitada.
  conexao = tentativa.catch((erro: unknown) => {
    conexao = null
    throw erro
  })
  return conexao
}

function transacao<T>(modo: IDBTransactionMode, agir: (loja: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return abrir().then(
    (banco) =>
      new Promise<T>((resolver, rejeitar) => {
        let pedido: IDBRequest<T>
        try {
          const tx = banco.transaction(LOJA, modo)
          pedido = agir(tx.objectStore(LOJA))
          // Escrita só conta quando a transação fecha, não quando o pedido volta.
          tx.oncomplete = () => resolver(pedido.result)
          tx.onerror = () => rejeitar(tx.error ?? new Error('transação falhou'))
          tx.onabort = () => rejeitar(tx.error ?? new Error('transação abortada'))
        } catch (erro) {
          rejeitar(erro instanceof Error ? erro : new Error(String(erro)))
        }
      }),
  )
}

export function lerFoto(chave: string): Promise<Blob | null> {
  return transacao<unknown>('readonly', (loja) => loja.get(chave)).then((valor) =>
    valor instanceof Blob ? valor : null,
  )
}

export function gravarFoto(chave: string, foto: Blob): Promise<void> {
  return transacao('readwrite', (loja) => loja.put(foto, chave)).then(() => undefined)
}

export function apagarFoto(chave: string): Promise<void> {
  return transacao('readwrite', (loja) => loja.delete(chave)).then(() => undefined)
}

/**
 * Carta de duas faces e carta virada para baixo, do jeito que a mesa desenha.
 *
 * A ponte manda a face que não está para cima à parte (`otherFace`: verso da
 * transformável, lado terreno da modal; `realFace`: face real do morph que o
 * observador pode olhar). A face real vira a `CardView` desenhada (`comFaceReal`);
 * a outra face aparece ao lado, no detalhe (`OutraFace.tsx`), porque o detalhe
 * segue o cursor e um "clique para virar" perderia a carta no caminho.
 */
import type { CardView, FaceView } from '../../types/protocol'

/** Tem outra face para o detalhe mostrar (Delver, Emeria's Call). */
export function temOutraFace(card: CardView): boolean {
  return card.otherFace !== undefined && card.otherFace !== null
}

/** Transformada mostra a frente; o resto, "a outra face" (modal pode estar de qualquer lado). */
export function rotuloDaOutraFace(card: CardView): string {
  return card.transformed === true ? 'Frente' : 'Outra face'
}

/** P/T ou lealdade impressos da face, para a linha de tipo; `null` se não tem. */
export function numerosDaFace(face: FaceView): string | null {
  if (face.power !== null && face.toughness !== null) return `${face.power}/${face.toughness}`
  if (face.loyalty !== null) return `Lealdade ${face.loyalty}`
  return null
}

/**
 * A carta virada que o observador pode olhar, desenhada com a face real.
 * P/T continuam os de agora (o morph é 2/2 até desvirar) e `realFace` fica,
 * para o detalhe saber que é virada. Sem face real, a MESMA referência:
 * `CardFace` é memo raso e conta com `card` estável (`matchState.ts`).
 */
export function comFaceReal(card: CardView): CardView {
  const real = card.realFace
  if (!card.faceDown || real === undefined || real === null) return card
  return {
    ...card,
    name: real.name,
    manaCost: real.manaCost,
    typeLine: real.typeLine,
    oracleText: real.oracleText,
    flavorText: null,
    colors: real.colors,
    artKey: real.artKey,
    faceDown: false,
    basePower: null,
    baseToughness: null,
  }
}

/** Virada para baixo que só o observador está vendo pela face real. */
export function viradaVistaPeloDono(card: CardView): boolean {
  return card.realFace !== undefined && card.realFace !== null
}

/** Compara duas faces opcionais por valor (ausente = nenhuma). */
export function mesmaFace(a: FaceView | null | undefined, b: FaceView | null | undefined): boolean {
  if (a === b) return true
  if (a === undefined || a === null || b === undefined || b === null) {
    return (a ?? null) === (b ?? null)
  }
  return (
    a.name === b.name &&
    a.manaCost === b.manaCost &&
    a.typeLine === b.typeLine &&
    a.oracleText === b.oracleText &&
    a.colors === b.colors &&
    a.power === b.power &&
    a.toughness === b.toughness &&
    a.loyalty === b.loyalty &&
    a.artKey === b.artKey
  )
}

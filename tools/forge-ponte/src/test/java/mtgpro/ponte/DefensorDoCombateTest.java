package mtgpro.ponte;

import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.Defensor;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;

/**
 * O defensor de cada atacante no {@code view}. Reproduzido em 05/12/2026 (Mothman contra
 * Krenko, Grand Arbiter e Ulalek, turno 37): o planeswalker atacado morreu no dano de
 * iniciativa e o Forge devolveu o defensor dos atacantes que sobraram com id -1. O Rust
 * le o id como {@code ObjectId(u32)}, recusava a linha inteira e a partida caia com
 * "o motor do Forge respondeu fora do contrato".
 */
public class DefensorDoCombateTest {

    @Test
    public void planeswalkerNoCampoContinuaPlaneswalker() {
        final Fabrica f = new Fabrica();
        final CardView jace = f.carta(42, "Jace Beleren", f.p1, ZoneType.Battlefield, "1 U U",
                "Legendary Planeswalker Jace", 2, null, null);
        assertEquals(Tradutor.defensor(jace, f.assentos()), Defensor.planeswalker(42));
    }

    @Test
    public void planeswalkerQueSaiuComIdNegativoViraOJogadorQueOControlava() {
        final Fabrica f = new Fabrica();
        final CardView sumiu = f.carta(-1, "Jace Beleren", f.p1, ZoneType.Graveyard, "1 U U",
                "Legendary Planeswalker Jace", 2, null, null);
        assertEquals(Tradutor.defensor(sumiu, f.assentos()), Defensor.jogador(1));
    }

    @Test
    public void idNegativoSemControladorFicaSemDefensor() {
        final Fabrica f = new Fabrica();
        final CardView sumiu = f.carta(-1, "Jace Beleren", f.p1, ZoneType.Graveyard, "1 U U",
                "Legendary Planeswalker Jace", 2, null, null);
        sumiu.set(TrackableProperty.Controller, null);
        assertNull(Tradutor.defensor(sumiu, f.assentos()));
    }
}

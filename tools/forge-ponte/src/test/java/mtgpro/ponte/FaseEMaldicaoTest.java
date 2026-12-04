package mtgpro.ponte;

import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * Duas coisas que o Forge sabe da carta e a mesa nao via: permanente em fase (o Forge deixa a
 * carta na lista do campo, so marca {@code PhasedOut}) e aura presa a um JOGADOR (o
 * {@code getAttachedTo} so devolve carta; jogador vem por {@code getEnchantedPlayer}).
 */
public class FaseEMaldicaoTest {

    /** Depois de um Teferi's Protection a criatura continua no campo, mas marcada em fase. */
    @Test
    public void permanenteEmFaseSaiMarcado() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CardView urso = f.urso(7, f.p0, ZoneType.Battlefield);
        assertFalse(t.carta(urso, true, Tradutor.Combate.VAZIO).phasedOut, "presente: fora de fase");

        urso.set(TrackableProperty.PhasedOut, true);
        assertTrue(t.carta(urso, true, Tradutor.Combate.VAZIO).phasedOut);
        // Fase e publica: a marca sai mesmo para quem nao ve a carta.
        assertTrue(t.carta(urso, false, Tradutor.Combate.VAZIO).phasedOut);
    }

    /** Curse of Opulence lancada pelo assento 0 no assento 1: a mesa precisa saber quem e o amaldicoado. */
    @Test
    public void auraEmJogadorDizQualAssento() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CardView maldicao = f.carta(9, "Curse of Opulence", f.p0, ZoneType.Battlefield,
                "R", "Enchantment Aura Curse", 8, null, null);
        maldicao.set(TrackableProperty.EntityAttachedTo, f.p1);

        final CartaVisao v = t.carta(maldicao, true, Tradutor.Combate.VAZIO);
        assertEquals(v.enchantedPlayer, Integer.valueOf(1));
        assertNull(v.attachedTo, "nao esta presa a carta nenhuma");
    }

    /** Aura em criatura continua como antes: hospedeiro em attachedTo, nenhum jogador. */
    @Test
    public void auraEmCriaturaNaoTemJogador() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CardView urso = f.urso(7, f.p1, ZoneType.Battlefield);
        final CardView aura = f.carta(9, "Rancor", f.p1, ZoneType.Battlefield,
                "G", "Enchantment Aura", 16, null, null);
        aura.set(TrackableProperty.EntityAttachedTo, urso);

        final CartaVisao v = t.carta(aura, true, Tradutor.Combate.VAZIO);
        assertEquals(v.attachedTo, Long.valueOf(7));
        assertNull(v.enchantedPlayer);
    }
}

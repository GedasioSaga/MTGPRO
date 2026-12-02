package mtgpro.ponte;

import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;

/**
 * P/T de base no campo (relato jogando, 01/12/2026: "equipei e não vi quanto de poder a mais").
 * O {@code CardStateView} só traz o P/T final; a base vem do modelo, por id. Sem ela a mesa não
 * tem como destacar o bônus do equipamento.
 */
public class BaseDoPoderTest {

    private static CartaVisao carta(Tradutor t, CardView cv) {
        return t.carta(cv, true, Tradutor.Combate.VAZIO);
    }

    @Test
    public void criaturaEquipadaNoCampoLevaPoderFinalEBase() {
        final Fabrica f = new Fabrica();
        // Grizzly Bears 2/2 com +2/+2 de equipamento: o view do Forge diz 4/4.
        final CardView urso = f.carta(50, "Grizzly Bears", f.p0, ZoneType.Battlefield, "1 G", "Creature Bear", 16, 4, 4);
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(0)).comBase(id -> id == 50 ? new int[] {2, 2} : null);

        final CartaVisao v = carta(t, urso);

        assertEquals(v.power, Integer.valueOf(4));
        assertEquals(v.toughness, Integer.valueOf(4));
        assertEquals(v.basePower, Integer.valueOf(2));
        assertEquals(v.baseToughness, Integer.valueOf(2));
    }

    @Test
    public void semJogoLigadoABaseFicaNula() {
        final Fabrica f = new Fabrica();
        final CardView urso = f.urso(51, f.p0, ZoneType.Battlefield);

        final CartaVisao v = carta(new Tradutor(f.assentos(), Observador.jogador(0)), urso);

        assertEquals(v.power, Integer.valueOf(2));
        assertNull(v.basePower);
        assertNull(v.baseToughness);
    }

    @Test
    public void foraDoCampoNaoConsultaABase() {
        final Fabrica f = new Fabrica();
        final CardView urso = f.urso(52, f.p0, ZoneType.Hand);
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(0)).comBase(id -> new int[] {9, 9});

        assertNull(carta(t, urso).basePower);
    }

    @Test
    public void deFaceParaBaixoABaseFicaNula() {
        final Fabrica f = new Fabrica();
        final CardView morph = f.urso(53, f.p0, ZoneType.Battlefield);
        morph.set(TrackableProperty.Facedown, true);
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(0)).comBase(id -> new int[] {5, 5});

        assertNull(carta(t, morph).basePower);
    }
}

package mtgpro.ponte;

import forge.card.CardRarity;
import forge.card.CardStateName;
import forge.card.CardType;
import forge.card.ColorSet;
import forge.card.mana.ManaCost;
import forge.game.card.CardView;
import forge.game.card.CardView.CardStateView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNotNull;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * Carta de duas faces e carta virada para baixo. O Forge guarda a outra face em
 * {@code AlternateState} (verso da transformavel, lado terreno da modal, face real do morph);
 * a ponte so lia {@code getCurrentState}, e a mesa nao tinha como mostrar o verso do Delver na
 * mao, o lado terreno da Emeria's Call nem a face real do proprio morph.
 */
public class DuasFacesTest {

    /** Delver of Secrets na mao: o jogador le a Insectile Aberration antes de transformar. */
    @Test
    public void transformavelNaMaoLevaOVerso() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(0));
        final CardView delver = delver(f, ZoneType.Hand, false);

        final CartaVisao v = t.carta(delver, true, Tradutor.Combate.VAZIO);
        assertEquals(v.name, "Delver of Secrets");
        assertFalse(v.transformed, "na mao, de frente");
        assertNotNull(v.otherFace, "o verso precisa sair");
        assertEquals(v.otherFace.name, "Insectile Aberration");
        assertEquals(v.otherFace.typeLine, "Creature — Human Insect");
        assertEquals(v.otherFace.power, Integer.valueOf(3));
        assertEquals(v.otherFace.toughness, Integer.valueOf(2));
        assertEquals(v.otherFace.artKey, "Insectile Aberration");
        assertEquals(v.otherFace.colors, 2, "azul");
    }

    /** Depois de transformar: a mesa marca a carta e o detalhe ainda deixa ver a frente. */
    @Test
    public void transformadaNoCampoSaiMarcadaComAFrente() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CardView delver = delver(f, ZoneType.Battlefield, true);

        final CartaVisao v = t.carta(delver, true, Tradutor.Combate.VAZIO);
        assertEquals(v.name, "Insectile Aberration");
        assertTrue(v.transformed);
        assertNotNull(v.otherFace);
        assertEquals(v.otherFace.name, "Delver of Secrets");
        assertEquals(v.otherFace.power, Integer.valueOf(1));
    }

    /** Emeria's Call na mao: o lado terreno precisa ser legivel; modal nao "transforma". */
    @Test
    public void modalNaMaoLevaOLadoTerreno() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(0));
        final CardView mdfc = f.carta(5, "Emeria's Call", f.p0, ZoneType.Hand, "4 W W W",
                "Sorcery", 1, null, null);
        mdfc.set(TrackableProperty.DoubleFaced, true);
        mdfc.set(TrackableProperty.Modal, true);
        mdfc.set(TrackableProperty.AlternateState, face(mdfc, CardStateName.Backside,
                "Emeria, Shattered Skyclave", null, "Land", 0, null, null));

        final CartaVisao v = t.carta(mdfc, true, Tradutor.Combate.VAZIO);
        assertFalse(v.transformed);
        assertNotNull(v.otherFace);
        assertEquals(v.otherFace.name, "Emeria, Shattered Skyclave");
        assertEquals(v.otherFace.typeLine, "Land");
        assertEquals(v.otherFace.manaCost, "", "terreno nao tem custo (igual a frente sem custo)");
        assertNull(v.otherFace.power);

        // Jogada pelo lado terreno: verso para cima, mas modal nao conta como transformada.
        mdfc.set(TrackableProperty.CurrentState, face(mdfc, CardStateName.Backside,
                "Emeria, Shattered Skyclave", null, "Land", 0, null, null));
        mdfc.set(TrackableProperty.AlternateState,
                face(mdfc, CardStateName.Original, "Emeria's Call", "4 W W W", "Sorcery", 1, null, null));
        assertFalse(t.carta(mdfc, true, Tradutor.Combate.VAZIO).transformed);
    }

    /** Mao do oponente: a outra face e tao secreta quanto a frente. */
    @Test
    public void cartaOcultaNaoVazaAOutraFace() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(1));
        final CardView delver = delver(f, ZoneType.Hand, false);

        final CartaVisao v = t.carta(delver, false, Tradutor.Combate.VAZIO);
        assertNull(v.name);
        assertNull(v.otherFace);
        assertNull(v.realFace);
    }

    /** Morph do proprio jogador: o Forge deixa o dono olhar, a ponte manda a face real a parte. */
    @Test
    public void viradaParaBaixoDoDonoLevaAFaceReal() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.jogador(0));
        final CardView morph = f.carta(8, "", f.p0, ZoneType.Battlefield, null, "Creature", 0, 2, 2);
        morph.set(TrackableProperty.Facedown, true);
        morph.set(TrackableProperty.AlternateState, face(morph, CardStateName.Original,
                "Den Protector", "1 G", "Creature Human Warrior", 16, 2, 1));

        final CartaVisao dono = t.carta(morph, true, Tradutor.Combate.VAZIO);
        assertTrue(dono.faceDown);
        assertNull(dono.otherFace, "face real nao e 'outra face' de dupla");
        assertNotNull(dono.realFace);
        assertEquals(dono.realFace.name, "Den Protector");
        assertEquals(dono.realFace.manaCost, "{1}{G}");

        final CartaVisao rival = t.carta(morph, false, Tradutor.Combate.VAZIO);
        assertNull(rival.realFace, "quem nao pode olhar nao recebe a face real");
    }

    /** Carta de uma face so: nada muda. */
    @Test
    public void cartaComumNaoTemOutraFace() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CartaVisao v = t.carta(f.urso(7, f.p0, ZoneType.Battlefield), true, Tradutor.Combate.VAZIO);
        assertNull(v.otherFace);
        assertNull(v.realFace);
        assertFalse(v.transformed);
    }

    private static CardView delver(Fabrica f, ZoneType zona, boolean transformado) {
        final CardView c = f.carta(3, "Delver of Secrets", f.p0, zona, "U", "Creature Human Wizard", 2, 1, 1);
        c.set(TrackableProperty.DoubleFaced, true);
        final CardStateView frente = c.getCurrentState();
        final CardStateView verso = face(c, CardStateName.Backside, "Insectile Aberration", null,
                "Creature Human Insect", 2, 3, 2);
        if (transformado) {
            c.set(TrackableProperty.CurrentState, verso);
            c.set(TrackableProperty.AlternateState, frente);
            c.set(TrackableProperty.Name, "Insectile Aberration");
        } else {
            c.set(TrackableProperty.AlternateState, verso);
        }
        return c;
    }

    private static CardStateView face(CardView c, CardStateName estado, String nome, String custo,
                                      String tipo, int cores, Integer poder, Integer resistencia) {
        final CardStateView e = c.createAlternateState(estado);
        e.set(TrackableProperty.Name, nome);
        e.set(TrackableProperty.OracleName, nome);
        e.set(TrackableProperty.ManaCost, custo == null ? ManaCost.NO_COST : new ManaCost(custo));
        e.set(TrackableProperty.Type, CardType.parse(tipo, false));
        e.set(TrackableProperty.Colors, ColorSet.fromMask(cores));
        e.set(TrackableProperty.OracleText, "Texto de " + nome);
        e.set(TrackableProperty.Rarity, CardRarity.Common);
        if (poder != null) {
            e.set(TrackableProperty.Power, poder);
            e.set(TrackableProperty.Toughness, resistencia);
        }
        return e;
    }
}

package mtgpro.ponte;

import com.google.common.collect.HashMultiset;
import com.google.common.collect.Multiset;
import forge.game.card.CardView;
import forge.game.card.CounterEnumType;
import forge.game.card.CounterType;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.JogadorVisao;
import mtgpro.ponte.modelo.Par;
import org.testng.annotations.Test;

import java.util.List;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * O que o Forge guarda e a mesa nao via: marcadores do JOGADOR alem de veneno (energia,
 * experiencia, rad, ticket), a carta que exilou esta (Oblivion Ring, Hostage Taker) e as
 * escolhas feitas ao entrar (tipo, nome, jogador, cor).
 */
public class ContadoresEEscolhasTest {

    /** Meren com 4 de experiencia e um deck Fallout com rad: tudo sai, veneno segue no campo antigo. */
    @Test
    public void jogadorLevaTodosOsMarcadores() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final Multiset<CounterType> m = HashMultiset.create();
        m.add(CounterEnumType.EXPERIENCE, 4);
        m.add(CounterEnumType.ENERGY, 3);
        m.add(CounterEnumType.RAD, 2);
        m.add(CounterEnumType.POISON, 1);
        f.p0.set(TrackableProperty.Counters, m);

        final JogadorVisao j = t.jogador(f.p0, f.p0, List.of(f.p0, f.p1));
        assertEquals(j.poison, 1);
        assertEquals(j.counters, List.of(Par.de("Energy", 3), Par.de("Experience", 4),
                Par.de("Poison", 1), Par.de("Rad", 2)));
        assertTrue(j.isActive);

        final JogadorVisao semNada = t.jogador(f.p1, f.p0, List.of(f.p0, f.p1));
        assertTrue(semNada.counters.isEmpty());
        assertFalse(semNada.isActive);
    }

    /** Oblivion Ring: a carta exilada diz quem a prendeu; a O-Ring nao muda. */
    @Test
    public void exiladaDizQuemExilou() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CardView anel = f.carta(9, "Oblivion Ring", f.p0, ZoneType.Battlefield,
                "2 W", "Enchantment", 1, null, null);
        final CardView urso = f.urso(7, f.p1, ZoneType.Exile);
        urso.set(TrackableProperty.ExiledWith, anel);

        assertEquals(t.carta(urso, true, Tradutor.Combate.VAZIO).exiledWith, Long.valueOf(9));
        assertNull(t.carta(anel, true, Tradutor.Combate.VAZIO).exiledWith);
        // O vinculo e publico mesmo com a carta exilada de face para baixo.
        assertEquals(t.carta(urso, false, Tradutor.Combate.VAZIO).exiledWith, Long.valueOf(9));

        // Saiu do exilio (voltou ao campo): o vinculo velho do Forge nao vale mais.
        urso.set(TrackableProperty.Zone, ZoneType.Battlefield);
        assertNull(t.carta(urso, true, Tradutor.Combate.VAZIO).exiledWith);
    }

    /** Vanquisher's Banner (tipo), Pithing Needle (nome), Stuffy Doll (jogador), cor escolhida. */
    @Test
    public void escolhasAoEntrarSaem() {
        final Fabrica f = new Fabrica();
        final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);
        final CardView estandarte = f.carta(10, "Vanquisher's Banner", f.p0, ZoneType.Battlefield,
                "5", "Artifact", 0, null, null);
        estandarte.set(TrackableProperty.ChosenType, "Elf");
        estandarte.set(TrackableProperty.ChosenColors, List.of("green", "white"));
        final CardView agulha = f.carta(11, "Pithing Needle", f.p0, ZoneType.Battlefield,
                "1", "Artifact", 0, null, null);
        agulha.set(TrackableProperty.NamedCard, List.of("Sol Ring"));
        final CardView boneco = f.carta(12, "Stuffy Doll", f.p0, ZoneType.Battlefield,
                "5", "Artifact Creature Construct", 0, 0, 1);
        boneco.set(TrackableProperty.ChosenPlayer, f.p1);

        final CartaVisao b = t.carta(estandarte, true, Tradutor.Combate.VAZIO);
        assertEquals(b.chosenType, "Elf");
        assertEquals(b.chosenColors, List.of("green", "white"));
        assertTrue(b.namedCards.isEmpty());
        assertNull(b.chosenPlayer);
        assertEquals(t.carta(agulha, true, Tradutor.Combate.VAZIO).namedCards, List.of("Sol Ring"));
        assertEquals(t.carta(boneco, true, Tradutor.Combate.VAZIO).chosenPlayer, Integer.valueOf(1));

        // Carta oculta nao vaza a escolha (mesma regra do nome).
        final CartaVisao oculta = t.carta(agulha, false, Tradutor.Combate.VAZIO);
        assertTrue(oculta.namedCards.isEmpty());
        final CartaVisao bOculta = t.carta(estandarte, false, Tradutor.Combate.VAZIO);
        assertNull(bOculta.chosenType);
        assertTrue(bOculta.chosenColors.isEmpty());
        // Tipo vazio (o Forge limpa com "") nao conta como escolha.
        estandarte.set(TrackableProperty.ChosenType, "");
        assertNull(t.carta(estandarte, true, Tradutor.Combate.VAZIO).chosenType);
    }
}

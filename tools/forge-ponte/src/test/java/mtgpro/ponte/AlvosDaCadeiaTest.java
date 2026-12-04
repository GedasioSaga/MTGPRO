package mtgpro.ponte;

import forge.game.card.CardView;
import forge.game.event.GameEventSpellAbilityCast;
import forge.game.player.PlayerView;
import forge.game.spellability.StackItemView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableCollection;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.Evento;
import mtgpro.ponte.modelo.ItemPilhaVisao;
import org.testng.annotations.Test;

import java.util.List;

import static org.testng.Assert.assertEquals;

/**
 * Magica modal (Kolaghan's Command): cada modo depois do primeiro e uma subinstancia do item da
 * pilha, com os proprios alvos. O {@code TargetingOverlay} do Forge percorre a cadeia; a ponte
 * so lia o topo e a mesa ficava sem seta nos modos seguintes.
 */
public class AlvosDaCadeiaTest {
    private final Fabrica f = new Fabrica();
    private final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);

    private StackItemView item(int id, CardView fonte, List<CardView> cartas, List<PlayerView> jogadores) {
        final StackItemView si = new StackItemView(id, f.tracker);
        si.set(TrackableProperty.SourceCard, fonte);
        si.set(TrackableProperty.ActivatingPlayer, f.p0);
        si.set(TrackableProperty.Description, "Kolaghan's Command");
        si.set(TrackableProperty.TargetCards, new TrackableCollection<>(cartas));
        si.set(TrackableProperty.TargetPlayers, new TrackableCollection<>(jogadores));
        return si;
    }

    /** Modo 1 mira o jogador 1; modo 2 mira a criatura 31; modo 3 repete a 31 (uma seta so). */
    private StackItemView comando() {
        final CardView fonte = f.carta(40, "Kolaghan's Command", f.p0, ZoneType.Stack, "1 B R",
                "Instant", 0, null, null);
        final CardView urso = f.urso(31, f.p1, ZoneType.Battlefield);
        final StackItemView topo = item(7, fonte, List.of(), List.of(f.p1));
        final StackItemView modo2 = item(8, fonte, List.of(urso), List.of());
        final StackItemView modo3 = item(9, fonte, List.of(urso), List.of());
        topo.set(TrackableProperty.SubInstance, modo2);
        modo2.set(TrackableProperty.SubInstance, modo3);
        return topo;
    }

    @Test
    public void itemDaPilhaLevaOsAlvosDeTodosOsModos() {
        final ItemPilhaVisao it = t.itemDaPilha(comando());
        assertEquals(it.targets, List.of(31L));
        assertEquals(it.targetPlayers, List.of(1));
    }

    @Test
    public void lancamentoLevaOsAlvosDeTodosOsModos() {
        final List<Evento> ev = t.traduzir(new GameEventSpellAbilityCast(null, comando(), 0, ""), null);
        assertEquals(ev, List.of(new Evento.SpellCast(40, 0, List.of(31L))));
    }
}

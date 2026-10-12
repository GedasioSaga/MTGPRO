package mtgpro.ponte;

import com.google.common.collect.HashMultimap;
import com.google.common.collect.Multimap;
import forge.game.GameEntityView;
import forge.game.card.CardView;
import forge.game.card.CounterEnumType;
import forge.game.event.GameEventAttackersDeclared;
import forge.game.event.GameEventBlockersDeclared;
import forge.game.event.GameEventCardChangeZone;
import forge.game.event.GameEventCardCounters;
import forge.game.event.GameEventCardTapped;
import forge.game.event.GameEventPlayerDamaged;
import forge.game.event.GameEventPlayerLivesChanged;
import forge.game.event.GameEventPlayerPoisoned;
import forge.game.event.GameEventPlayerPriority;
import forge.game.event.GameEventTurnBegan;
import forge.game.event.GameEventTurnPhase;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;
import forge.game.zone.ZoneView;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Evento;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Passo;
import mtgpro.ponte.modelo.Zona;
import org.testng.annotations.Test;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertTrue;

/** Eventos reais do Forge (records publicos) -> nossos {@code MatchEvent}, na ordem do nosso motor. */
public class ContratoEventosTest {
    private final Fabrica f = new Fabrica();
    private final Tradutor t = new Tradutor(f.assentos(), Observador.ESPECTADOR);

    private List<Evento> traduzir(forge.game.event.GameEvent ev) {
        return t.traduzir(ev, null);
    }

    @Test
    public void turnoEPassoUsamAssentoERotulo() {
        assertEquals(traduzir(new GameEventTurnBegan(f.p1, 3)), List.of(new Evento.TurnStart(3, 1)));
        assertEquals(traduzir(new GameEventTurnPhase(f.p1, PhaseType.COMBAT_DECLARE_ATTACKERS, "")),
                List.of(new Evento.StepChange(Passo.DeclareAttackers, "Declare Attackers")));
    }

    @Test
    public void prioridadeNaoViraEventoMasAtualizaODono() {
        assertTrue(traduzir(new GameEventPlayerPriority(f.p0, PhaseType.MAIN1, f.p1)).isEmpty());
        assertEquals(t.prioridade(), Integer.valueOf(1));
    }

    @Test
    public void compraViraCardMovedECardDrawn() {
        final CardView c = f.urso(20, f.p0, ZoneType.Hand);
        assertEquals(traduzir(new GameEventCardChangeZone(c, new ZoneView(f.p0, ZoneType.Library),
                        new ZoneView(f.p0, ZoneType.Hand))),
                List.of(new Evento.CardMoved(20, Zona.Library, Zona.Hand, 0, false), new Evento.CardDrawn(20, 0)));
    }

    @Test
    public void criaturaQueMorreViraDiedAntesDeCardMoved() {
        final CardView c = f.urso(21, f.p1, ZoneType.Graveyard);
        assertEquals(traduzir(new GameEventCardChangeZone(c, new ZoneView(f.p1, ZoneType.Battlefield),
                        new ZoneView(f.p1, ZoneType.Graveyard))),
                List.of(new Evento.Died(21), new Evento.CardMoved(21, Zona.Battlefield, Zona.Graveyard, 1, true)));
    }

    @Test
    public void exilioViraExiledAntesDeCardMoved() {
        final CardView c = f.urso(22, f.p1, ZoneType.Exile);
        assertEquals(traduzir(new GameEventCardChangeZone(c, new ZoneView(f.p1, ZoneType.Battlefield),
                        new ZoneView(f.p1, ZoneType.Exile))),
                List.of(new Evento.Exiled(22), new Evento.CardMoved(22, Zona.Battlefield, Zona.Exile, 1, true)));
    }

    @Test
    public void tokenSurgindoViraSoTokenCreated() {
        final CardView c = f.urso(23, f.p0, ZoneType.Battlefield);
        c.set(TrackableProperty.Token, true);
        assertEquals(traduzir(new GameEventCardChangeZone(c, null, new ZoneView(f.p0, ZoneType.Battlefield))),
                List.of(new Evento.TokenCreated(23, 0)));
    }

    @Test
    public void zonaQueAMesaNaoConheceNaoViraEvento() {
        final CardView c = f.urso(24, f.p0, ZoneType.Sideboard);
        assertTrue(traduzir(new GameEventCardChangeZone(c, new ZoneView(f.p0, ZoneType.Hand),
                new ZoneView(f.p0, ZoneType.Sideboard))).isEmpty());
    }

    @Test
    public void virarEDesvirar() {
        final CardView c = f.urso(25, f.p0, ZoneType.Battlefield);
        assertEquals(traduzir(new GameEventCardTapped(c, true)), List.of(new Evento.Tapped(25)));
        assertEquals(traduzir(new GameEventCardTapped(c, false)), List.of(new Evento.Untapped(25)));
    }

    @Test
    public void vidaVenenoEMarcadores() {
        assertEquals(traduzir(new GameEventPlayerLivesChanged(f.p1, 20, 17)), List.of(new Evento.LifeChanged(1, -3, 17)));
        assertEquals(traduzir(new GameEventPlayerPoisoned(f.p0, f.p1, 2, 3)), List.of(new Evento.PoisonChanged(0, 3, 5)));
        final CardView c = f.urso(26, f.p0, ZoneType.Battlefield);
        assertEquals(traduzir(new GameEventCardCounters(c, CounterEnumType.P1P1, 1, 3)),
                List.of(new Evento.CountersChanged(26, "+1/+1", 2)));
    }

    @Test
    public void danoAJogadorSemFonteUsaObjectIdNone() {
        assertEquals(traduzir(new GameEventPlayerDamaged(f.p1, null, 4, false, false)),
                List.of(new Evento.DamageToPlayer(Tradutor.OBJETO_NENHUM, 1, 4)));
        final CardView fonte = f.urso(27, f.p0, ZoneType.Battlefield);
        assertEquals(traduzir(new GameEventPlayerDamaged(f.p1, fonte, 2, true, false)),
                List.of(new Evento.DamageToPlayer(27, 1, 2)));
    }

    @Test
    public void atacantesOrdenadosPorIdComDefensor() {
        final CardView a1 = f.urso(31, f.p0, ZoneType.Battlefield);
        final CardView a2 = f.urso(30, f.p0, ZoneType.Battlefield);
        final CardView pw = f.carta(40, "Chandra Nalaar", f.p1, ZoneType.Battlefield, "3 R R",
                "Legendary Planeswalker Chandra", 8, null, null);
        final Multimap<GameEntityView, CardView> m = HashMultimap.create();
        m.put(f.p1, a1);
        m.put(pw, a2);
        assertEquals(traduzir(new GameEventAttackersDeclared(f.p0, m)), List.of(new Evento.AttackersDeclared(List.of(
                Par.de(30L, Defensor.planeswalker(40)), Par.de(31L, Defensor.jogador(1))))));
    }

    @Test
    public void combateSemAtacanteNaoGeraEvento() {
        assertTrue(traduzir(new GameEventAttackersDeclared(f.p0, HashMultimap.create())).isEmpty());
    }

    @Test
    public void atacanteLivreNaoContaComoBloqueado() {
        final CardView atacante = f.urso(50, f.p0, ZoneType.Battlefield);
        final CardView livre = f.urso(51, f.p0, ZoneType.Battlefield);
        final CardView b1 = f.urso(52, f.p1, ZoneType.Battlefield);
        final CardView b2 = f.urso(53, f.p1, ZoneType.Battlefield);
        final Multimap<CardView, CardView> porAtacante = HashMultimap.create();
        porAtacante.put(atacante, b2);
        porAtacante.put(atacante, b1);
        porAtacante.put(livre, livre); // e assim que o PhaseHandler marca "ninguem bloqueou"
        final Map<GameEntityView, Multimap<CardView, CardView>> mapa = new HashMap<>();
        mapa.put(f.p1, porAtacante);
        final List<Evento> evs = traduzir(new GameEventBlockersDeclared(f.p1, mapa));
        assertEquals(evs.size(), 1);
        final Evento.BlockersDeclared b = (Evento.BlockersDeclared) evs.get(0);
        assertEquals(b.blocks().size(), 1);
        assertEquals(b.blocks().get(0).primeiro(), Long.valueOf(50));
        assertEquals(b.blocks().get(0).segundo().stream().sorted().toList(), List.of(52L, 53L));
    }

    @Test
    public void ninguemBloqueouNaoGeraEvento() {
        final CardView livre = f.urso(60, f.p0, ZoneType.Battlefield);
        final Multimap<CardView, CardView> porAtacante = HashMultimap.create();
        porAtacante.put(livre, livre);
        final Map<GameEntityView, Multimap<CardView, CardView>> mapa = new HashMap<>();
        mapa.put(f.p1, porAtacante);
        assertTrue(traduzir(new GameEventBlockersDeclared(f.p1, mapa)).isEmpty());
    }
}

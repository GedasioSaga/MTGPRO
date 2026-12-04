package mtgpro.ponte;

import forge.card.CardRarity;
import forge.card.CardType;
import forge.card.ColorSet;
import forge.card.mana.ManaCost;
import forge.game.card.CardView;
import forge.game.card.CardView.CardStateView;
import forge.game.player.PlayerView;
import forge.game.zone.ZoneType;
import forge.trackable.Tracker;
import forge.trackable.TrackableProperty;

import java.util.List;
import java.util.Map;

/**
 * Monta objetos de view do Forge de verdade ({@code CardView}, {@code PlayerView}) sem subir
 * o {@code FModel} nem criar {@code Game}: as views sao sacolas de propriedade com {@code set}
 * publico. Assim o teste exercita o {@code Tradutor} contra as classes reais do Forge.
 */
final class Fabrica {
    static final int ID_P0 = 101;
    static final int ID_P1 = 102;

    static {
        prepararIdioma();
    }

    /**
     * Enums do Forge ({@code PhaseType}) leem o rotulo no {@code Localizer} ao carregar a
     * classe; sem idioma carregado da NPE. Aponta para um en-US minimo dos recursos de teste.
     */
    static void prepararIdioma() {
        try {
            final java.net.URL url = Fabrica.class.getResource("/idiomas/en-US.properties");
            final String pasta = new java.io.File(url.toURI()).getParent() + java.io.File.separator;
            forge.util.Localizer.getInstance().initialize("en-US", pasta);
        } catch (java.net.URISyntaxException e) {
            throw new IllegalStateException(e);
        }
    }

    final Tracker tracker = new Tracker();
    final PlayerView p0 = jogador(ID_P0, "Vermelho Ágil");
    final PlayerView p1 = jogador(ID_P1, "Verde Robusto");

    Assentos assentos() {
        return Assentos.dePares(Map.of(ID_P0, 0, ID_P1, 1), List.of("Vermelho Ágil", "Verde Robusto"));
    }

    PlayerView jogador(int id, String nome) {
        final PlayerView p = new PlayerView(id, tracker);
        p.set(TrackableProperty.Name, nome);
        return p;
    }

    CardView carta(int id, String nome, PlayerView dono, ZoneType zona, String custo, String tipo,
                   int cores, Integer poder, Integer resistencia) {
        final CardView c = new CardView(id, tracker, nome);
        c.set(TrackableProperty.Owner, dono);
        c.set(TrackableProperty.Controller, dono);
        c.set(TrackableProperty.Zone, zona);
        final CardStateView e = c.getCurrentState();
        e.set(TrackableProperty.OracleName, nome);
        e.set(TrackableProperty.ManaCost, custo == null ? ManaCost.NO_COST : new ManaCost(custo));
        e.set(TrackableProperty.Type, CardType.parse(tipo, false));
        e.set(TrackableProperty.Colors, ColorSet.fromMask(cores));
        e.set(TrackableProperty.OracleText, "Texto de " + nome);
        e.set(TrackableProperty.Rarity, CardRarity.Common);
        e.set(TrackableProperty.SetCode, "M10");
        if (poder != null) {
            e.set(TrackableProperty.Power, poder);
            e.set(TrackableProperty.Toughness, resistencia);
        }
        return c;
    }

    CardView urso(int id, PlayerView dono, ZoneType zona) {
        // Tipo no formato do script do Forge ("Types:Creature Bear"), sem o travessao.
        return carta(id, "Grizzly Bears", dono, zona, "1 G", "Creature Bear", 16, 2, 2);
    }
}

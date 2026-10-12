package mtgpro.ponte;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import forge.game.card.CardView;
import forge.game.player.PlayerView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Zona;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * Redacao (secao 5.2, cuidado 4): carta que o observador nao pode ver sai com nome, custo,
 * tipo, texto, cor, arte, raridade e colecao vazios — como o {@code viewgen.rs}. O que e
 * publico (zona, dono, virada, P/T no campo) continua.
 */
public class ContratoRedacaoTest {
    private final Fabrica f = new Fabrica();

    private CartaVisao ver(Observador obs, CardView c, PlayerView olhador) {
        final Tradutor t = new Tradutor(f.assentos(), obs);
        return t.carta(c, t.visivel(c, olhador), Tradutor.Combate.VAZIO);
    }

    private static void assertOculta(CartaVisao v) {
        assertNull(v.name, "name");
        assertNull(v.manaCost, "manaCost");
        assertEquals(v.manaValue, 0, "manaValue");
        assertNull(v.typeLine, "typeLine");
        assertNull(v.oracleText, "oracleText");
        assertNull(v.flavorText, "flavorText");
        assertEquals(v.colors, 0, "colors");
        assertNull(v.artKey, "artKey");
        assertNull(v.rarity, "rarity");
        assertNull(v.setCode, "setCode");
    }

    @Test
    public void maoDoOponenteEOcultaParaOJogador() {
        final CardView c = f.urso(7, f.p1, ZoneType.Hand);
        final CartaVisao v = ver(Observador.jogador(0), c, f.p0);
        assertOculta(v);
        assertNull(v.power, "P/T fora do campo e oculto");
        assertTrue(v.keywords.isEmpty());
        assertEquals(v.zone, Zona.Hand);
        assertEquals(v.owner, 1);
        assertEquals(v.controller, 1);
        assertEquals(v.id, 7L);
    }

    @Test
    public void maoPropriaApareceInteira() {
        final CardView c = f.urso(8, f.p0, ZoneType.Hand);
        final CartaVisao v = ver(Observador.jogador(0), c, f.p0);
        assertEquals(v.name, "Grizzly Bears");
        assertEquals(v.manaCost, "{1}{G}");
        assertEquals(v.manaValue, 2);
        assertEquals(v.typeLine, "Creature — Bear");
        assertEquals(v.colors, 16);
        assertEquals(v.power, Integer.valueOf(2));
        assertEquals(v.toughness, Integer.valueOf(2));
        assertEquals(v.artKey, "Grizzly Bears", "arte buscada pelo nome em ingles");
        assertEquals(v.rarity, "Common");
        assertEquals(v.setCode, "M10");
    }

    @Test
    public void espectadorNaoVeMaoNenhuma() {
        assertOculta(ver(Observador.ESPECTADOR, f.urso(9, f.p0, ZoneType.Hand), null));
        assertOculta(ver(Observador.ESPECTADOR, f.urso(10, f.p1, ZoneType.Hand), null));
    }

    @Test
    public void espectadorVeZonaPublica() {
        assertEquals(ver(Observador.ESPECTADOR, f.urso(11, f.p1, ZoneType.Graveyard), null).name, "Grizzly Bears");
        assertEquals(ver(Observador.ESPECTADOR, f.urso(12, f.p1, ZoneType.Battlefield), null).name, "Grizzly Bears");
        assertEquals(ver(Observador.ESPECTADOR, f.urso(13, f.p1, ZoneType.Exile), null).name, "Grizzly Bears");
    }

    @Test
    public void faceParaBaixoNoCampoEscondeACartaMasNaoOsNumeros() {
        final CardView c = f.urso(14, f.p1, ZoneType.Battlefield);
        c.set(TrackableProperty.Facedown, true);
        final CartaVisao v = ver(Observador.jogador(0), c, f.p0);
        assertOculta(v);
        assertTrue(v.faceDown);
        assertEquals(v.power, Integer.valueOf(2), "P/T de permanente e publico (viewgen.rs)");
        // O dono de uma carta de face para baixo no campo sabe o que ela e.
        assertEquals(ver(Observador.jogador(1), c, f.p1).name, "Grizzly Bears");
    }

    @Test
    public void exilioDeFaceParaBaixoEOcultoAoEspectador() {
        final CardView c = f.urso(15, f.p1, ZoneType.Exile);
        c.set(TrackableProperty.Facedown, true);
        assertOculta(ver(Observador.ESPECTADOR, c, null));
    }

    @Test
    public void bibliotecaNuncaAparece() {
        final CardView c = f.urso(16, f.p0, ZoneType.Library);
        assertOculta(ver(Observador.jogador(0), c, f.p0));
        assertOculta(ver(Observador.ESPECTADOR, c, null));
    }

    @Test
    public void oniscienteVeTudo() {
        assertEquals(ver(Observador.ONISCIENTE, f.urso(17, f.p1, ZoneType.Hand), null).name, "Grizzly Bears");
    }

    @Test
    public void cartaOcultaSaiComNullExplicitoNoJson() {
        final CartaVisao v = ver(Observador.jogador(0), f.urso(18, f.p1, ZoneType.Hand), f.p0);
        final JsonObject o = JsonParser.parseString(Json.linha(v)).getAsJsonObject();
        assertTrue(o.has("name") && o.get("name").isJsonNull(), "name: null presente no JSON");
        assertTrue(o.get("artKey").isJsonNull());
        assertFalse(Json.linha(v).contains("Grizzly"), "nenhum vestigio do nome no JSON");
        assertEquals(o.get("zone").getAsString(), "Hand");
    }

    @Test
    public void observadorLidoDaLinhaDeComando() {
        assertEquals(Observador.ler("onisciente"), Observador.ONISCIENTE);
        assertEquals(Observador.ler("2"), Observador.jogador(2));
        assertEquals(Observador.ler("9"), Observador.ESPECTADOR, "fora da faixa cai no erro seguro");
        assertEquals(Observador.ler("lixo"), Observador.ESPECTADOR);
        assertEquals(Observador.ler(null), Observador.ESPECTADOR);
    }
}

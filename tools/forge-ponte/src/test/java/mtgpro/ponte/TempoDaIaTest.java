package mtgpro.ponte;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertTrue;

/**
 * Segundos por decisao da IA ({@code aiTimeoutS} do {@code start}). Ausente ou 0 fica o padrao do
 * Forge; negativo e recusado (faria a IA passar toda vez).
 */
public class TempoDaIaTest {

    private static final String ASSENTOS = "\"seats\":["
            + "{\"name\":\"A\",\"cards\":[{\"name\":\"Mountain\",\"count\":60}]},"
            + "{\"name\":\"B\",\"cards\":[{\"name\":\"Forest\",\"count\":60}]}]";

    private static PedidoDePartida pedido(String extra) {
        final JsonObject o = JsonParser.parseString("{\"type\":\"start\"," + extra + ASSENTOS + "}").getAsJsonObject();
        return PedidoDePartida.deJson(o);
    }

    @Test
    public void semOCampoFicaOPadraoDoForge() {
        final PedidoDePartida p = pedido("");
        assertEquals(p.tempoDaIaS(), 0);
        assertEquals(Partida.tempoDaIa(p.tempoDaIaS(), 5), 5);
        assertTrue(p.problemas().isEmpty(), p.problemas().toString());
    }

    @Test
    public void campoPositivoVale() {
        final PedidoDePartida p = pedido("\"aiTimeoutS\":15,");
        assertEquals(Partida.tempoDaIa(p.tempoDaIaS(), 5), 15);
        assertTrue(p.problemas().isEmpty(), p.problemas().toString());
    }

    @Test
    public void zeroFicaNoPadraoENegativoERecusado() {
        assertEquals(Partida.tempoDaIa(pedido("\"aiTimeoutS\":0,").tempoDaIaS(), 5), 5);
        final PedidoDePartida negativo = pedido("\"aiTimeoutS\":-3,");
        assertTrue(negativo.problemas().stream().anyMatch(s -> s.contains("aiTimeoutS")), negativo.problemas().toString());
    }
}

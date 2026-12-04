package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Visao;
import org.testng.annotations.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNotNull;
import static org.testng.Assert.assertTrue;

/**
 * Relato P8 (04/12/2026): "Metallic Mimic (tipo escolhido Myr) em campo mas nao tem nenhum
 * indicador que os meus Myr ficaram +1/+1".
 *
 * <p>Trecho real: {@code roteiro-mimic-quadros.jsonl}, os quadros {@code events} do
 * {@code roteiros/metallic-mimic.jsonl} (cenario fixo, Forge de verdade) do Mimic resolvido ate o
 * Iron Myr no campo, mais o {@code done}. Regravar: rodar o roteiro e guardar essas linhas da
 * saida. O roteiro em si e o teste de ponta a ponta (sai 0 so se um quadro trouxe o marcador).
 */
public class ContratoMimicTest {
    private static final Path PASTA = Path.of("src", "test", "resources", "contrato");

    private static List<JsonObject> quadros() throws IOException {
        final List<JsonObject> out = new ArrayList<>();
        for (String l : Files.readAllLines(PASTA.resolve("roteiro-mimic-quadros.jsonl"), StandardCharsets.UTF_8)) {
            if (!l.isBlank()) {
                out.add(JsonParser.parseString(l).getAsJsonObject());
            }
        }
        return out;
    }

    private static JsonObject carta(JsonObject quadro, String nome) {
        for (JsonElement c : quadro.getAsJsonObject("view").getAsJsonArray("cards")) {
            if (nome.equals(c.getAsJsonObject().get("name").getAsString())) {
                return c.getAsJsonObject();
            }
        }
        return null;
    }

    /** O quadro em que o Iron Myr sai da pilha para o campo. */
    private static JsonObject quadroDaEntrada(List<JsonObject> qs, long id) {
        for (JsonObject q : qs) {
            if (!"events".equals(q.get("type").getAsString())) {
                continue;
            }
            for (JsonElement e : q.getAsJsonArray("events")) {
                final JsonObject ev = e.getAsJsonObject();
                if ("cardMoved".equals(ev.get("type").getAsString()) && ev.get("card").getAsLong() == id
                        && "Battlefield".equals(ev.get("to").getAsString())) {
                    return q;
                }
            }
        }
        return null;
    }

    /**
     * O marcador chega no MESMO quadro em que o Myr entra: contador, P/T final e base. Se o quadro
     * so saisse no proximo evento traduzido, a mesa ficaria com o 1/1 sem selo ate la.
     */
    @Test
    public void myrQueEntraDepoisDoMimicChegaComOMarcadorNoQuadro() throws IOException {
        final List<JsonObject> qs = quadros();
        final JsonObject mimic = carta(qs.get(0), "Metallic Mimic");
        assertNotNull(mimic);
        assertEquals(mimic.get("chosenType").getAsString(), "Myr");
        final long idIron = carta(qs.get(0), "Iron Myr").get("id").getAsLong();

        final JsonObject entrada = quadroDaEntrada(qs, idIron);
        assertNotNull(entrada, "nenhum quadro com o Iron Myr entrando no campo");
        boolean contou = false;
        for (JsonElement e : entrada.getAsJsonArray("events")) {
            final JsonObject ev = e.getAsJsonObject();
            contou |= "countersChanged".equals(ev.get("type").getAsString()) && ev.get("card").getAsLong() == idIron
                    && "+1/+1".equals(ev.get("kind").getAsString()) && ev.get("delta").getAsInt() == 1;
        }
        assertTrue(contou, "o evento do marcador no quadro da entrada: " + entrada.getAsJsonArray("events"));

        final JsonObject iron = carta(entrada, "Iron Myr");
        assertEquals(iron.get("zone").getAsString(), "Battlefield");
        final JsonArray marcadores = iron.getAsJsonArray("counters");
        assertEquals(marcadores.size(), 1, marcadores.toString());
        assertEquals(marcadores.get(0).getAsJsonArray().get(0).getAsString(), "+1/+1");
        assertEquals(marcadores.get(0).getAsJsonArray().get(1).getAsInt(), 1);
        assertEquals(iron.get("power").getAsInt(), 2);
        assertEquals(iron.get("toughness").getAsInt(), 2);
        assertEquals(iron.get("basePower").getAsInt(), 1, "a base mostra que o 2/2 e bonus");
        assertEquals(iron.get("baseToughness").getAsInt(), 1);
    }

    /** A regra: o Myr que ja estava no campo quando o Mimic entrou nao ganha nada. */
    @Test
    public void myrQueJaEstavaNoCampoFicaSemMarcador() throws IOException {
        for (JsonObject q : quadros()) {
            if (!"events".equals(q.get("type").getAsString())) {
                continue;
            }
            final JsonObject gold = carta(q, "Gold Myr");
            assertEquals(gold.getAsJsonArray("counters").size(), 0, "Gold Myr: " + gold);
            assertEquals(gold.get("power").getAsInt(), 1);
        }
    }

    @Test
    public void partidaTerminou() throws IOException {
        final List<JsonObject> qs = quadros();
        final JsonObject fim = qs.get(qs.size() - 1);
        assertEquals(fim.get("type").getAsString(), "done");
        assertEquals(fim.get("status").getAsString(), "ok");
    }

    // -----------------------------------------------------------------------
    // O require "marcador:" do roteiro, sem o Forge
    // -----------------------------------------------------------------------

    private static Visao visao(List<Par<String, Integer>> marcadores, boolean noCampo) {
        final Visao v = new Visao();
        final CartaVisao c = new CartaVisao();
        c.id = 82;
        c.name = "Iron Myr";
        c.counters.addAll(marcadores);
        v.cards.add(c);
        v.battlefield.add(noCampo ? List.of(82L) : List.of());
        return v;
    }

    @Test
    public void requireMarcadorSoCasaComOMarcadorNoCampo() {
        assertTrue(Roteiro.marcadoresNoCampo(visao(List.of(Par.de("+1/+1", 1)), true)).contains("Iron Myr=+1/+1"));
        assertFalse(Roteiro.marcadoresNoCampo(visao(List.of(), true)).contains("Iron Myr=+1/+1"),
                "sem marcador no quadro, o roteiro nao passa");
        assertFalse(Roteiro.marcadoresNoCampo(visao(List.of(Par.de("+1/+1", 1)), false)).contains("Iron Myr=+1/+1"),
                "fora do campo nao conta");
        assertFalse(Roteiro.marcadoresNoCampo(visao(List.of(Par.de("+1/+1", 0)), true)).contains("Iron Myr=+1/+1"));
        assertTrue(Roteiro.marcadoresNoCampo(null).isEmpty());
    }
}

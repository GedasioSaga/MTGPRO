package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import org.testng.SkipException;
import org.testng.annotations.Test;

import java.io.BufferedReader;
import java.io.File;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNotNull;
import static org.testng.Assert.assertTrue;

/**
 * Integracao: uma partida IA x IA de verdade, numa JVM propria (como o Laboratorio: uma JVM = uma
 * partida), e o {@code summary} do {@code done} conferido por invariantes.
 *
 * <p>Commander de 2 com baralhos de 60 (o Forge so avisa que nao e Commander legal e joga): tem
 * comandante, vida 40 e dura segundos. Commander de 4 IA leva minutos por partida e ficou fora da
 * suite (roda a mao com um {@code start} de 4 assentos). Sem a pasta {@code forge-gui} do Forge
 * (ou {@code -Dforge.assets}), o teste e pulado.
 */
public class ResumoNaPartidaTest {
    private static final long PRAZO_DO_TESTE_S = 420;
    private static final int PRAZO_DA_PARTIDA_S = 300;

    @Test
    public void partidaIaXIaSaiComResumoCoerente() throws Exception {
        final JsonObject done = jogar(start());
        assertEquals(done.get("status").getAsString(), "ok", "a partida tem de terminar sozinha");
        assertTrue(done.has("summary"), "o done da partida pedida por start traz o resumo");
        final JsonObject s = done.getAsJsonObject("summary");
        System.err.println("[teste] summary: " + s);

        final JsonElement vencedor = s.get("winnerSeat");
        final JsonElement outcome = done.get("outcome");
        final JsonArray seats = s.getAsJsonArray("seats");
        assertEquals(seats.size(), 2);
        assertEquals(s.get("turns").getAsInt(), done.get("turns").getAsInt());
        assertTrue(s.get("rounds").getAsInt() >= 1 && s.get("rounds").getAsInt() <= s.get("turns").getAsInt());

        // Exatamente um won=true quando ha vencedor, e e o mesmo assento do outcome.
        int vencedores = 0;
        for (int i = 0; i < seats.size(); i++) {
            final JsonObject a = seats.get(i).getAsJsonObject();
            assertEquals(a.get("seat").getAsInt(), i);
            assertEquals(a.get("name").getAsString(), "Forge", "os dois assentos tem o mesmo nome de proposito");
            if (a.get("won").getAsBoolean()) {
                vencedores++;
                assertTrue(a.get("lossReason").isJsonNull());
            }
        }
        if (vencedor.isJsonNull()) {
            assertEquals(outcome.getAsString(), "Draw");
            assertEquals(vencedores, 0);
        } else {
            assertEquals(vencedores, 1);
            assertEquals(vencedor.getAsInt(), outcome.getAsJsonObject().get("Winner").getAsInt());
            assertTrue(seats.get(vencedor.getAsInt()).getAsJsonObject().get("won").getAsBoolean());
            final JsonObject perdedor = seats.get(1 - vencedor.getAsInt()).getAsJsonObject();
            assertFalse(perdedor.get("lossReason").isJsonNull(), "quem perdeu tem motivo");
            // A volta da derrota: nao antes dos turnos que ele fechou, nem depois da ultima volta.
            assertFalse(perdedor.get("lossRound").isJsonNull(), "quem perdeu tem a volta da derrota");
            final int volta = perdedor.get("lossRound").getAsInt();
            assertTrue(volta >= perdedor.getAsJsonArray("landsByTurn").size() && volta <= s.get("rounds").getAsInt(),
                    "lossRound " + volta + " fora da faixa");
            assertTrue(seats.get(vencedor.getAsInt()).getAsJsonObject().get("lossRound").isJsonNull());
        }

        for (JsonElement e : seats) {
            conferirAssento(e.getAsJsonObject());
        }
    }

    private static void conferirAssento(JsonObject a) {
        final String quem = "assento " + a.get("seat").getAsInt() + ": ";
        final int mulligans = a.get("mulligans").getAsInt();
        final JsonArray mao = a.getAsJsonArray("openingHand");
        assertTrue(mao.size() <= 7 && mao.size() >= 7 - mulligans, quem + "mao inicial " + mao.size());
        assertTrue(a.get("landsInOpeningHand").getAsInt() <= mao.size());

        // landsByTurn nao decresce (os baralhos nao destroem terreno).
        final List<Integer> terrenos = inteiros(a.getAsJsonArray("landsByTurn"));
        for (int i = 1; i < terrenos.size(); i++) {
            assertTrue(terrenos.get(i) >= terrenos.get(i - 1), quem + "landsByTurn decresceu: " + terrenos);
        }
        final int turnosProprios = terrenos.size();
        assertTrue(turnosProprios >= 1, quem + "jogou pelo menos um turno");

        // Sem magica de compra nos baralhos: uma compra por turno proprio (o 1o jogador pula a 1a).
        final int compradas = soma(a.getAsJsonObject("drawn"));
        assertTrue(compradas >= turnosProprios - 2 && compradas <= turnosProprios + 1,
                quem + "compras " + compradas + " em " + turnosProprios + " turnos");
        final int terrenosJogados = soma(a.getAsJsonObject("landsPlayed"));
        assertTrue(terrenosJogados <= turnosProprios, quem + "um terreno por turno no maximo");
        assertTrue(terrenos.get(terrenos.size() - 1) <= terrenosJogados);

        final List<Integer> comandante = inteiros(a.getAsJsonArray("commanderCastTurns"));
        for (int i = 1; i < comandante.size(); i++) {
            assertTrue(comandante.get(i) >= comandante.get(i - 1), quem + "commanderCastTurns fora de ordem");
        }
        assertTrue(a.get("damageDealt").getAsInt() >= 0);

        // Dupla face sai pelo nome do catalogo, nunca so pela frente.
        for (String mapa : List.of("drawn", "cast", "landsPlayed")) {
            for (Map.Entry<String, JsonElement> e : a.getAsJsonObject(mapa).entrySet()) {
                assertFalse(e.getKey().equals("Bonecrusher Giant") || e.getKey().equals("Kazandu Mammoth"),
                        quem + mapa + " com nome so da frente: " + e.getKey());
                assertTrue(e.getValue().getAsInt() > 0);
            }
        }
        for (JsonElement c : mao) {
            assertFalse(c.getAsString().equals("Bonecrusher Giant") || c.getAsString().equals("Kazandu Mammoth"));
        }
    }

    private static List<Integer> inteiros(JsonArray a) {
        final List<Integer> l = new ArrayList<>();
        a.forEach(e -> l.add(e.getAsInt()));
        return l;
    }

    private static int soma(JsonObject m) {
        int n = 0;
        for (Map.Entry<String, JsonElement> e : m.entrySet()) {
            n += e.getValue().getAsInt();
        }
        return n;
    }

    private static String start() {
        return "{\"type\":\"start\",\"format\":\"commander\",\"seed\":3,\"timeoutMs\":600000,\"matchTimeoutS\":"
                + PRAZO_DA_PARTIDA_S + ",\"seats\":["
                + "{\"name\":\"Forge\",\"human\":false,\"aiProfile\":\"Default\",\"commanders\":[\"Krenko, Mob Boss\"],"
                + "\"cards\":[{\"name\":\"Mountain\",\"count\":24},{\"name\":\"Raging Goblin\",\"count\":4},"
                + "{\"name\":\"Goblin Piker\",\"count\":4},{\"name\":\"Gray Ogre\",\"count\":4},"
                + "{\"name\":\"Bonecrusher Giant // Stomp\",\"count\":4},{\"name\":\"Canyon Minotaur\",\"count\":4},"
                + "{\"name\":\"Fire Elemental\",\"count\":4},{\"name\":\"Lightning Bolt\",\"count\":4},"
                + "{\"name\":\"Shock\",\"count\":4},{\"name\":\"Lava Axe\",\"count\":3}]},"
                + "{\"name\":\"Forge\",\"human\":false,\"aiProfile\":\"Default\",\"commanders\":[\"Ezuri, Renegade Leader\"],"
                + "\"cards\":[{\"name\":\"Forest\",\"count\":22},{\"name\":\"Kazandu Mammoth // Kazandu Valley\",\"count\":4},"
                + "{\"name\":\"Llanowar Elves\",\"count\":4},{\"name\":\"Grizzly Bears\",\"count\":4},"
                + "{\"name\":\"Runeclaw Bear\",\"count\":4},{\"name\":\"Centaur Courser\",\"count\":4},"
                + "{\"name\":\"Giant Spider\",\"count\":4},{\"name\":\"Craw Wurm\",\"count\":4},"
                + "{\"name\":\"Giant Growth\",\"count\":4},{\"name\":\"Rabid Bite\",\"count\":3}]}]}";
    }

    /** Pasta forge-gui do clone local do Forge; sem ela o teste e pulado. */
    private static Path assets() {
        final String prop = System.getProperty("forge.assets");
        if (prop != null && !prop.isBlank()) {
            return Path.of(prop);
        }
        final String local = System.getenv("LOCALAPPDATA");
        return local == null ? null : Path.of(local, "mtgpro", "forge", "forge-gui");
    }

    /**
     * Sobe a ponte numa JVM nova com o classpath do teste, manda o {@code start} pelo stdin e devolve
     * o {@code done}. O stdin fica aberto ate o {@code done} (EOF encerra a ponte); a JVM sempre morre
     * no fim, passe o teste ou nao.
     */
    private static JsonObject jogar(String start) throws Exception {
        final Path assets = assets();
        if (assets == null || !Files.isDirectory(assets.resolve("res").resolve("cardsfolder"))) {
            throw new SkipException("sem a pasta forge-gui do Forge (use -Dforge.assets=...)");
        }
        final String cp = System.getProperty("surefire.test.class.path", System.getProperty("java.class.path"));
        final String java = Path.of(System.getProperty("java.home"), "bin", "java").toString();
        final File erros = Path.of("target", "resumo-na-partida.err").toFile();
        final Process p = new ProcessBuilder(java, "-Dfile.encoding=UTF-8", "-cp", cp, "mtgpro.ponte.Principal",
                "--assets", assets.toString())
                .redirectError(erros)
                .start();
        final ExecutorService leitor = Executors.newSingleThreadExecutor();
        try {
            final OutputStream entrada = p.getOutputStream();
            final Future<JsonObject> done = leitor.submit(() -> {
                try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
                    String linha;
                    while ((linha = r.readLine()) != null) {
                        if (linha.startsWith("{\"type\":\"ready\"")) {
                            entrada.write((start + "\n").getBytes(StandardCharsets.UTF_8));
                            entrada.flush();
                        } else if (linha.startsWith("{\"type\":\"done\"") || linha.startsWith("{\"type\":\"error\"")) {
                            return JsonParser.parseString(linha).getAsJsonObject();
                        }
                    }
                    return null;
                }
            });
            final JsonObject quadro = done.get(PRAZO_DO_TESTE_S, TimeUnit.SECONDS);
            assertNotNull(quadro, "a ponte fechou o stdout sem done; veja " + erros);
            assertEquals(quadro.get("type").getAsString(), "done", "a ponte respondeu: " + quadro);
            entrada.close();
            p.waitFor(30, TimeUnit.SECONDS);
            return quadro;
        } finally {
            leitor.shutdownNow();
            if (p.isAlive()) {
                p.destroyForcibly();
                p.waitFor(30, TimeUnit.SECONDS);
            }
            try {
                p.getOutputStream().close();
            } catch (IOException ignorada) {
                // a JVM ja morreu
            }
        }
    }
}

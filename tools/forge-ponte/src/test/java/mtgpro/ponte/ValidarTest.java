package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import org.testng.SkipException;
import org.testng.annotations.AfterClass;
import org.testng.annotations.BeforeClass;
import org.testng.annotations.Test;

import java.io.IOException;
import java.io.OutputStream;
import java.net.URISyntaxException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.TimeUnit;
import java.util.stream.Stream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNotEquals;
import static org.testng.Assert.assertNotNull;
import static org.testng.Assert.assertTrue;
import static org.testng.Assert.fail;

/**
 * {@code --validar}: a ponte sobe o Forge num ambiente de staging (a res de base com o
 * {@code cardsfolder.zip}, mais os scripts novos soltos) e diz quais cartas novas ficam e quais
 * esperam atualizacao do app. Roda a ponte num processo filho, como o servidor Rust faz: o
 * {@code FModel} e unico por JVM e o lote quebrado precisa de um {@code initialize} proprio.
 *
 * <p>A res de base vem do clone do Forge ({@code MTG_FORGE_ASSETS} ou
 * {@code %LOCALAPPDATA%\mtgpro\forge\forge-gui}), so lida: o ambiente e montado numa pasta
 * temporaria com poucas cartas no zip, para o {@code initialize} levar segundos.
 */
public class ValidarTest {
    private static final long PRAZO_PROCESSO_S = 240;
    private static final int SAIDA_LOTE_RECUSADO = 3;
    /** O que a ponte precisa da res, sem o cardsfolder (data/ponte-forge/res-minima.md). */
    private static final List<String> PASTAS_DA_RES = List.of("ai", "blockdata", "editions", "formats", "setlookup",
            "tokenscripts");
    private static final List<String> LISTAS = List.of("TypeLists.txt", "NonStackingKWList.txt",
            "commander-bracket-combos.txt", "gamechangers.txt", "mass-land-denial.txt", "extra-turns.txt",
            "chained-extra-turns.txt");
    private static final List<String> CARTAS_DA_BASE = List.of("p/plains.txt", "i/island.txt", "s/swamp.txt",
            "m/mountain.txt", "f/forest.txt", "g/grizzly_bears.txt");

    static final String VALIDA = "cardsfolder/m/mtgpro_urso_valido.txt";
    static final String PALAVRA = "cardsfolder/m/mtgpro_palavra_inventada.txt";
    static final String HABILIDADE = "cardsfolder/m/mtgpro_habilidade_inexistente.txt";
    static final String TOKEN = "cardsfolder/m/mtgpro_token_faltando.txt";
    static final String EDICAO = "editions/Mtgpro Teste.txt";
    static final String EDICAO_QUEBRADA = "editions/Mtgpro Quebrada.txt";
    /** Passa na checagem estatica e lanca NumberFormatException quando o gatilho resolve. */
    static final String QUEBRA = "cardsfolder/m/mtgpro_quebra_na_partida.txt";
    static final String EDICAO_FUMACA = "editions/Mtgpro Fumaca.txt";
    static final String TOKEN_NOVO = "tokenscripts/g_1_1_mtgpro_florp.txt";
    static final String USA_TOKEN_NOVO = "cardsfolder/m/mtgpro_chamador_de_florp.txt";
    /** Script novo com o nome de uma carta da base: o Forge trocaria a carta antiga em silencio. */
    static final String NOME_REPETIDO = "cardsfolder/g/mtgpro_grizzly_bears_trocado.txt";
    /** {@code SETCOLORID:abc}: o leitor de cartas do Forge lanca excecao e o pool de threads a engole. */
    static final String ILEGIVEL = "cardsfolder/m/mtgpro_cor_ilegivel.txt";
    /** Token novo com {@code K:Florpwalk}: recusado, e arrasta a carta que o cria. */
    static final String TOKEN_RECUSADO = "tokenscripts/g_1_1_mtgpro_florpwalker.txt";
    static final String USA_TOKEN_RECUSADO = "cardsfolder/m/mtgpro_chamador_de_florpwalker.txt";
    /** Edicao nova com o {@code Code=DOM} de Dominaria: o Forge trocaria a chave em silencio. */
    static final String EDICAO_CODIGO_REPETIDO = "editions/Mtgpro Codigo Repetido.txt";

    private Path base;
    private Path raiz;

    @BeforeClass
    public void localizarForge() throws IOException {
        final String env = System.getenv("MTG_FORGE_ASSETS");
        final Path assets = env != null && !env.isBlank() ? Path.of(env)
                : Path.of(System.getenv().getOrDefault("LOCALAPPDATA", ""), "mtgpro", "forge", "forge-gui");
        base = assets.resolve("res");
        if (!Files.isDirectory(base.resolve("cardsfolder")) || !Files.isDirectory(base.resolve("editions"))) {
            throw new SkipException("sem a res do Forge em " + base + " (MTG_FORGE_ASSETS)");
        }
        raiz = Files.createTempDirectory("validar");
    }

    @AfterClass(alwaysRun = true)
    public void apagar() throws IOException {
        if (raiz == null) {
            return;
        }
        try (Stream<Path> s = Files.walk(raiz)) {
            s.sorted(Comparator.reverseOrder()).forEach(p -> p.toFile().delete());
        }
    }

    @Test
    public void loteBomAceitaAValidaERecusaAsTresComMotivo() throws Exception {
        final Rodada r = validar("bom", List.of(VALIDA, PALAVRA, HABILIDADE, TOKEN, EDICAO));
        assertEquals(r.saida, 0, r.diagnostico());
        final JsonObject j = r.json();
        assertEquals(j.get("v").getAsInt(), 1);
        assertTrue(j.get("ok").getAsBoolean(), r.diagnostico());
        assertTrue(j.get("lote").isJsonNull(), r.diagnostico());

        final JsonArray aceitas = j.getAsJsonArray("aceitas");
        assertEquals(aceitas.size(), 1, r.diagnostico());
        final JsonObject a = aceitas.get(0).getAsJsonObject();
        assertEquals(a.get("arquivo").getAsString(), VALIDA);
        assertEquals(a.get("nome").getAsString(), "Mtgpro Urso Valido");
        assertEquals(a.get("set").getAsString(), "MTGPROT");
        assertEquals(a.get("tipo").getAsString(), "carta");

        final JsonArray recusadas = j.getAsJsonArray("recusadas");
        assertEquals(recusadas.size(), 3, r.diagnostico());
        assertTrue(motivo(recusadas, PALAVRA).contains("Florpwalk"), r.diagnostico());
        assertTrue(motivo(recusadas, PALAVRA).startsWith("palavra-chave desconhecida"), r.diagnostico());
        assertTrue(motivo(recusadas, HABILIDADE).contains("Florpificar"), r.diagnostico());
        assertTrue(motivo(recusadas, TOKEN).startsWith("token inexistente"), r.diagnostico());
        assertTrue(motivo(recusadas, TOKEN).contains("mtgpro_token_que_nao_existe"), r.diagnostico());
        for (JsonElement e : recusadas) {
            assertEquals(e.getAsJsonObject().get("set").getAsString(), "MTGPROT", r.diagnostico());
            assertFalse(e.getAsJsonObject().get("nome").isJsonNull(), r.diagnostico());
        }
        assertTrue(j.get("cartasNaBase").getAsInt() >= CARTAS_DA_BASE.size(), r.diagnostico());
        assertTrue(j.get("fumaca").isJsonNull(), "sem --fumaca nao ha partida de fumaca");
    }

    @Test
    public void tokenNovoValeTokenRecusadoArrastaQuemUsaENomeDaBaseERecusado() throws Exception {
        final Rodada r = validar("token", List.of(TOKEN_NOVO, USA_TOKEN_NOVO, NOME_REPETIDO, TOKEN_RECUSADO,
                USA_TOKEN_RECUSADO));
        assertEquals(r.saida, 0, r.diagnostico());
        final JsonObject j = r.json();
        final JsonArray aceitas = j.getAsJsonArray("aceitas");
        assertEquals(aceitas.size(), 2, r.diagnostico());
        for (JsonElement e : aceitas) {
            final JsonObject a = e.getAsJsonObject();
            if (TOKEN_NOVO.equals(a.get("arquivo").getAsString())) {
                assertEquals(a.get("tipo").getAsString(), "token");
                assertEquals(a.get("nome").getAsString(), "Florp Token");
            } else {
                assertEquals(a.get("arquivo").getAsString(), USA_TOKEN_NOVO, r.diagnostico());
            }
        }
        final JsonArray recusadas = j.getAsJsonArray("recusadas");
        assertTrue(motivo(recusadas, NOME_REPETIDO).startsWith("nome ja existe na base"), r.diagnostico());
        assertTrue(motivo(recusadas, TOKEN_RECUSADO).startsWith("palavra-chave desconhecida"), r.diagnostico());
        // O Forge carregou o token solto; sem a recusa em cadeia a carta ficaria citando um token que o
        // orquestrador tira do ambiente.
        final String m = motivo(recusadas, USA_TOKEN_RECUSADO);
        assertTrue(m.startsWith("token inexistente: g_1_1_mtgpro_florpwalker"), r.diagnostico());
        assertTrue(m.contains("recusado neste lote"), r.diagnostico());
    }

    @Test
    public void scriptQueOLeitorNaoLeRecusaOLoteMesmoSemOInitializeLancar() throws Exception {
        final Rodada r = validar("ilegivel", List.of(VALIDA, ILEGIVEL));
        assertEquals(r.saida, SAIDA_LOTE_RECUSADO, r.diagnostico());
        final JsonObject j = r.json();
        assertFalse(j.get("ok").getAsBoolean(), r.diagnostico());
        assertTrue(j.get("lote").getAsString().startsWith("o Forge nao leu o lote"), r.diagnostico());
        assertEquals(j.getAsJsonArray("aceitas").size(), 0, r.diagnostico());
        final JsonArray recusadas = j.getAsJsonArray("recusadas");
        assertEquals(recusadas.size(), 1, "so o ilegivel sai; a valida volta no proximo lote: " + r.diagnostico());
        assertTrue(motivo(recusadas, ILEGIVEL).startsWith("o Forge nao leu o script"), r.diagnostico());
        assertTrue(motivo(recusadas, ILEGIVEL).contains("abc"), r.diagnostico());
    }

    @Test
    public void caminhoComPontoPontoEEdicaoComCodigoDaBaseSaoRecusados() throws Exception {
        final String disfarcada = "editions/../" + VALIDA;
        final String foraDasPastas = "cardsfolder/../lists/TypeLists.txt";
        final Rodada r = validar("caminhos", List.of(VALIDA, EDICAO_CODIGO_REPETIDO),
                List.of(VALIDA, EDICAO_CODIGO_REPETIDO, disfarcada, foraDasPastas));
        assertEquals(r.saida, 0, r.diagnostico());
        final JsonObject j = r.json();
        final JsonArray aceitas = j.getAsJsonArray("aceitas");
        assertEquals(aceitas.size(), 1, r.diagnostico());
        assertEquals(aceitas.get(0).getAsJsonObject().get("arquivo").getAsString(), VALIDA);

        final JsonArray recusadas = j.getAsJsonArray("recusadas");
        assertEquals(recusadas.size(), 3, r.diagnostico());
        for (String fora : List.of(disfarcada, foraDasPastas)) {
            assertTrue(motivo(recusadas, fora).startsWith("caminho fora de cardsfolder, editions e tokenscripts"),
                    r.diagnostico());
            assertTrue(recusada(recusadas, fora).get("tipo").isJsonNull(), r.diagnostico());
        }
        final JsonObject edicao = recusada(recusadas, EDICAO_CODIGO_REPETIDO);
        assertEquals(edicao.get("tipo").getAsString(), "edicao", r.diagnostico());
        assertTrue(edicao.get("motivo").getAsString().startsWith("codigo de edicao ja existe: DOM"), r.diagnostico());
        assertEquals(j.getAsJsonArray("edicoes").size(), 0, r.diagnostico());
    }

    @Test
    public void fumacaRecusaACartaQueLancaExcecaoNaPartida() throws Exception {
        final Rodada r = validar("fumaca", List.of(VALIDA, QUEBRA, EDICAO_FUMACA), "--fumaca", "120", "--seed", "7");
        assertEquals(r.saida, 0, r.diagnostico());
        final JsonObject j = r.json();
        assertTrue(j.get("ok").getAsBoolean(), r.diagnostico());

        final JsonArray aceitas = j.getAsJsonArray("aceitas");
        assertEquals(aceitas.size(), 1, r.diagnostico());
        assertEquals(aceitas.get(0).getAsJsonObject().get("arquivo").getAsString(), VALIDA);
        final String m = motivo(j.getAsJsonArray("recusadas"), QUEBRA);
        assertTrue(m.startsWith("excecao na partida de fumaca"), r.diagnostico());
        assertTrue(m.contains("Florp"), r.diagnostico());

        final JsonObject f = j.getAsJsonObject("fumaca");
        assertNotNull(f, r.diagnostico());
        assertEquals(f.get("semente").getAsLong(), 7L);
        assertEquals(f.get("excecoes").getAsInt(), 1, r.diagnostico());
        assertTrue(f.get("partidas").getAsInt() >= 2, "depois da recusa joga de novo sem a carta: " + r.diagnostico());
        assertTrue(f.getAsJsonArray("jogadas").toString().contains("Mtgpro Urso Valido"), r.diagnostico());
        assertTrue(f.get("ms").getAsLong() < 120_000L, r.diagnostico());
    }

    @Test
    public void edicaoQuebradaRecusaOLoteInteiro() throws Exception {
        final Rodada r = validar("quebrado", List.of(VALIDA, EDICAO_QUEBRADA));
        assertNotEquals(r.saida, 0, r.diagnostico());
        assertEquals(r.saida, SAIDA_LOTE_RECUSADO, r.diagnostico());
        final JsonObject j = r.json();
        assertFalse(j.get("ok").getAsBoolean(), r.diagnostico());
        assertFalse(j.get("lote").isJsonNull(), r.diagnostico());
        assertTrue(j.get("lote").getAsString().startsWith("o Forge nao subiu"), r.diagnostico());
        assertEquals(j.getAsJsonArray("aceitas").size(), 0, r.diagnostico());
    }

    // ------------------------------------------------------------------ ambiente e processo

    static final class Rodada {
        final int saida;
        final Path json;
        final Path erro;

        Rodada(int saida, Path json, Path erro) {
            this.saida = saida;
            this.json = json;
            this.erro = erro;
        }

        JsonObject json() throws IOException {
            assertTrue(Files.isRegularFile(json), "a ponte nao gravou " + json + "\n" + diagnostico());
            return JsonParser.parseString(Files.readString(json, StandardCharsets.UTF_8)).getAsJsonObject();
        }

        String diagnostico() {
            final StringBuilder b = new StringBuilder("exit=").append(saida).append('\n');
            try {
                if (Files.isRegularFile(json)) {
                    b.append(Files.readString(json, StandardCharsets.UTF_8)).append('\n');
                }
                final String e = Files.readString(erro, StandardCharsets.UTF_8);
                b.append("--- stderr (fim) ---\n").append(e, Math.max(0, e.length() - 6000), e.length());
            } catch (IOException ex) {
                b.append(ex);
            }
            return b.toString();
        }
    }

    Rodada validar(String nome, List<String> novas, String... extra) throws IOException, InterruptedException,
            URISyntaxException {
        return validar(nome, novas, novas, extra);
    }

    /** {@code fixtures} vao soltas para o ambiente; {@code linhas} e a lista como o orquestrador escreve. */
    Rodada validar(String nome, List<String> fixtures, List<String> linhas, String... extra) throws IOException,
            InterruptedException, URISyntaxException {
        final Path assets = ambiente(nome, fixtures);
        final Path lista = raiz.resolve(nome + "-novas.txt");
        Files.write(lista, linhas, StandardCharsets.UTF_8);
        final Path saida = raiz.resolve(nome + "-saida.json");
        final Path erro = raiz.resolve(nome + "-stderr.txt");

        final List<String> cmd = new ArrayList<>(List.of(
                Path.of(System.getProperty("java.home"), "bin", "java").toString(),
                "-Xmx768m", "-Djava.awt.headless=true", "-Dfile.encoding=UTF-8",
                "-cp", System.getProperty("java.class.path"), "mtgpro.ponte.Principal",
                "--assets", assets.toString(), "--validar", "--novas", lista.toString(), "--saida", saida.toString()));
        cmd.addAll(List.of(extra));
        final Process p = new ProcessBuilder(cmd)
                .redirectOutput(raiz.resolve(nome + "-stdout.txt").toFile())
                .redirectError(erro.toFile())
                .start();
        // Sem --validar a ponte esperaria comandos no stdin: EOF faz ela sair em vez de travar o teste.
        try (OutputStream in = p.getOutputStream()) {
            in.flush();
        }
        if (!p.waitFor(PRAZO_PROCESSO_S, TimeUnit.SECONDS)) {
            p.destroyForcibly();
            fail("a ponte nao terminou em " + PRAZO_PROCESSO_S + " s");
        }
        return new Rodada(p.exitValue(), saida, erro);
    }

    /** Pasta no molde do staging do orquestrador: res de base, zip com a base e as novas soltas. */
    private Path ambiente(String nome, List<String> novas) throws IOException, URISyntaxException {
        final Path assets = raiz.resolve(nome).resolve("forge-gui");
        final Path res = assets.resolve("res");
        for (String pasta : PASTAS_DA_RES) {
            copiarArvore(base.resolve(pasta), res.resolve(pasta));
        }
        Files.createDirectories(res.resolve("languages"));
        Files.copy(base.resolve("languages/en-US.properties"), res.resolve("languages/en-US.properties"));
        Files.createDirectories(res.resolve("lists"));
        for (String l : LISTAS) {
            Files.copy(base.resolve("lists").resolve(l), res.resolve("lists").resolve(l));
        }
        Files.createDirectories(res.resolve("cardsfolder"));
        try (ZipOutputStream z = new ZipOutputStream(Files.newOutputStream(res.resolve("cardsfolder/cardsfolder.zip")))) {
            for (String c : CARTAS_DA_BASE) {
                z.putNextEntry(new ZipEntry(c));
                z.write(Files.readAllBytes(base.resolve("cardsfolder").resolve(c)));
                z.closeEntry();
            }
        }
        final Path fixtures = Path.of(ValidarTest.class.getResource("/validar").toURI());
        for (String n : novas) {
            final Path destino = res.resolve(n);
            Files.createDirectories(destino.getParent());
            Files.copy(fixtures.resolve(n), destino, StandardCopyOption.REPLACE_EXISTING);
        }
        final String perfil = assets.resolve("perfil").toString().replace('\\', '/');
        Files.writeString(assets.resolve("forge.profile.properties"),
                "userDir=" + perfil + "/data/\ncacheDir=" + perfil + "/cache/\n", StandardCharsets.UTF_8);
        return assets;
    }

    private static void copiarArvore(Path de, Path para) throws IOException {
        try (Stream<Path> s = Files.walk(de)) {
            for (Path p : (Iterable<Path>) s::iterator) {
                final Path destino = para.resolve(de.relativize(p).toString());
                if (Files.isDirectory(p)) {
                    Files.createDirectories(destino);
                } else {
                    Files.copy(p, destino);
                }
            }
        }
    }

    static String motivo(JsonArray recusadas, String arquivo) {
        return recusada(recusadas, arquivo).get("motivo").getAsString();
    }

    static JsonObject recusada(JsonArray recusadas, String arquivo) {
        for (JsonElement e : recusadas) {
            final JsonObject o = e.getAsJsonObject();
            if (arquivo.equals(o.get("arquivo").getAsString())) {
                return o;
            }
        }
        fail(arquivo + " nao esta nas recusadas: " + recusadas);
        return new JsonObject();
    }
}

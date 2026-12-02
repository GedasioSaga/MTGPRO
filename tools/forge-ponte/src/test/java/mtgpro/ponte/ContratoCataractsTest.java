package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import mtgpro.ponte.modelo.Pagamento;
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
 * Relato de 02/12/2026 (mesa Commander): com Cascading Cataracts ("{5}, {T}: Add five mana in any
 * combination of colors.") e 3 Myr de mana, o humano nao conseguia usar a segunda habilidade.
 *
 * <p>Trecho real: {@code roteiro-cataracts-asks.jsonl}, as perguntas do
 * {@code roteiros/cascading-cataracts.jsonl} (cenario fixo pelo GameState do Forge, Forge de
 * verdade). Regravar: rodar o roteiro e guardar as linhas {@code ask}/{@code rejected}/{@code done}
 * da saida. O roteiro em si e o teste de ponta a ponta (sai 0 so com as duas Dreadmaws no campo).
 */
public class ContratoCataractsTest {
    private static final Path PASTA = Path.of("src", "test", "resources", "contrato");
    private static final String GERAR_COMBO = "Gerar mana com Cascading Cataracts: {5}, {T}:";

    private static List<JsonObject> asks() throws IOException {
        final List<JsonObject> out = new ArrayList<>();
        for (String l : Files.readAllLines(PASTA.resolve("roteiro-cataracts-asks.jsonl"), StandardCharsets.UTF_8)) {
            if (!l.isBlank()) {
                out.add(JsonParser.parseString(l).getAsJsonObject());
            }
        }
        return out;
    }

    private static List<String> rotulos(JsonObject ask) {
        final List<String> out = new ArrayList<>();
        for (JsonElement o : ask.getAsJsonArray("options")) {
            out.add(o.getAsJsonObject().get("label").getAsString());
        }
        return out;
    }

    private static JsonObject opcao(JsonObject ask, String prefixo) {
        for (JsonElement o : ask.getAsJsonArray("options")) {
            if (o.getAsJsonObject().get("label").getAsString().startsWith(prefixo)) {
                return o.getAsJsonObject();
            }
        }
        return null;
    }

    private static boolean ehAsk(JsonObject q, String kind, String prefixoDoPrompt) {
        return "ask".equals(q.get("type").getAsString()) && kind.equals(q.get("kind").getAsString())
                && q.get("prompt").getAsString().startsWith(prefixoDoPrompt);
    }

    /** Sintoma 1: a prioridade oferece a habilidade de mana, e a magica que so ela paga aparece. */
    @Test
    public void prioridadeOfereceGerarManaEAMagicaQueSoOComboPaga() throws IOException {
        int comAsDuas = 0;
        for (JsonObject q : asks()) {
            if (!ehAsk(q, "priority", "Sua vez")) {
                continue;
            }
            final JsonObject combo = opcao(q, GERAR_COMBO);
            if (combo == null) {
                continue;
            }
            assertEquals(combo.getAsJsonArray("objects").size(), 1, "a fonte em objects: " + combo);
            assertNotNull(opcao(q, "Passar"));
            if (opcao(q, "Conjurar Colossal Dreadmaw") != null) {
                comAsDuas++;
            }
        }
        // Turnos 3 e 5, com Dreadmaw na mao: a IA nao enxerga o combo e escondia a magica.
        assertTrue(comAsDuas >= 2, "prioridades com o combo E a Dreadmaw: " + comAsDuas);
    }

    /**
     * Sintoma 2: pagar com o Cataracts dentro do pagamento. A escolha da habilidade vem como botoes
     * (sem a carta em objects) e o pagamento aninhado do {5} sai uma vez por passo, entre o
     * pagamento de fora e a volta dele com o que falta.
     */
    @Test
    public void pagamentoAninhadoDoCincoSaiEmOrdemESemPerguntaDuplicada() throws IOException {
        final List<JsonObject> qs = asks();
        int fora = -1;
        int escolha = -1;
        int volta = -1;
        final List<String> aninhados = new ArrayList<>();
        for (int i = 0; i < qs.size(); i++) {
            final JsonObject q = qs.get(i);
            if (fora < 0 && ehAsk(q, "payMana", "Pagar {4}{G}{G} para Colossal Dreadmaw")
                    && opcao(q, "Pagar com Cascading Cataracts") != null) {
                fora = i;
            } else if (fora >= 0 && escolha < 0 && ehAsk(q, "pickOne", "Qual habilidade de Cascading Cataracts")) {
                escolha = i;
                for (JsonElement o : q.getAsJsonArray("options")) {
                    assertEquals(o.getAsJsonObject().getAsJsonArray("objects").size(), 0,
                            "habilidade como botao, nao como clique na carta: " + o);
                }
                assertNotNull(opcao(q, "{5}, {T}: Add five mana"), String.valueOf(rotulos(q)));
            } else if (escolha >= 0 && volta < 0 && ehAsk(q, "payMana", "Pagar {")
                    && q.get("prompt").getAsString().contains(" para Cascading Cataracts")) {
                aninhados.add(q.getAsJsonObject("mana").get("remaining").getAsString());
            } else if (escolha >= 0 && volta < 0 && ehAsk(q, "payMana", "Pagar {1} para Colossal Dreadmaw")) {
                volta = i;
            }
        }
        assertTrue(fora >= 0 && escolha > fora && volta > escolha, "fora=" + fora + " escolha=" + escolha + " volta=" + volta);
        // Uma pergunta por passo do {5}: duas threads montando o mesmo Input repetiam o passo.
        assertEquals(aninhados, List.of("{5}", "{4}", "{3}", "{2}", "{1}"));
    }

    /** Sintoma 3: a criatura com enjoo nao some calada; o pagamento diz quem e por que. */
    @Test
    public void fonteComEnjooVemComOMotivo() throws IOException {
        int comMotivo = 0;
        for (JsonObject q : asks()) {
            if (!ehAsk(q, "payMana", "Pagar ") || !q.getAsJsonObject("mana").has("unavailable")) {
                continue;
            }
            comMotivo++;
            final JsonArray u = q.getAsJsonObject("mana").getAsJsonArray("unavailable");
            assertEquals(u.size(), 1, u.toString());
            final JsonObject leaden = u.get(0).getAsJsonObject();
            assertEquals(leaden.get("label").getAsString(), "Leaden Myr");
            assertEquals(leaden.getAsJsonArray("objects").size(), 1);
            assertEquals(leaden.get("reason").getAsString(), Textos.MOTIVO_ENJOO);
            assertTrue(q.get("prompt").getAsString().contains("não paga: Leaden Myr"), q.get("prompt").getAsString());
            assertTrue(opcao(q, "Pagar com Leaden Myr") == null, "fonte sem opcao nao e clicavel: " + rotulos(q));
        }
        assertTrue(comMotivo >= 1, "nenhum pagamento com o motivo do enjoo");
    }

    /** Sintoma 4: "qualquer combinacao de cores" e UMA pergunta de dividir 5 mana entre as 5 cores. */
    @Test
    public void qualquerCombinacaoDeCoresEhUmaDivisaoDe5() throws IOException {
        int divisoes = 0;
        for (JsonObject q : asks()) {
            if (!ehAsk(q, "divide", "Divida 5 mana de Cascading Cataracts")) {
                continue;
            }
            divisoes++;
            final JsonObject d = q.getAsJsonObject("divide");
            assertEquals(d.get("unit").getAsString(), "mana");
            assertEquals(d.get("total").getAsInt(), 5);
            final List<String> cores = new ArrayList<>();
            for (JsonElement a : d.getAsJsonArray("targets")) {
                cores.add(a.getAsJsonObject().get("label").getAsString());
            }
            assertEquals(cores, List.of("{W} Branco", "{U} Azul", "{B} Preto", "{R} Vermelho", "{G} Verde"));
        }
        assertTrue(divisoes >= 1);
    }

    @Test
    public void partidaTerminou() throws IOException {
        final List<JsonObject> qs = asks();
        final JsonObject fim = qs.get(qs.size() - 1);
        assertEquals(fim.get("type").getAsString(), "done");
        assertEquals(fim.get("status").getAsString(), "ok");
        for (JsonObject q : qs) {
            assertFalse("rejected".equals(q.get("type").getAsString()), "nenhuma recusa: " + q);
        }
    }

    // -----------------------------------------------------------------------
    // Pecas do conserto, sem o Forge
    // -----------------------------------------------------------------------

    @Test
    public void soManaNaoFazPerguntar() {
        final Cardapio soMana = new Cardapio("Sua vez de agir", "priority");
        soMana.padrao = soMana.add("Passar", () -> true);
        soMana.soMana.add(soMana.add("Gerar mana com Island: {T}: Add {U}.", List.of(5L), List.of(), () -> true));
        soMana.soMana.add(soMana.add("Gerar mana com Forest: {T}: Add {G}.", List.of(6L), List.of(), () -> true));
        assertTrue(Cardapio.seguirSozinho(soMana, false), "Passar + so mana: segue sozinho, como antes");
        assertFalse(Cardapio.seguirSozinho(soMana, true), "parada armada vence");

        final Cardapio comMagica = new Cardapio("Sua vez de agir", "priority");
        comMagica.padrao = comMagica.add("Passar", () -> true);
        comMagica.add("Conjurar Shock", List.of(7L), List.of(), () -> true);
        comMagica.soMana.add(comMagica.add("Gerar mana com Mountain: {T}: Add {R}.", List.of(8L), List.of(), () -> true));
        assertFalse(Cardapio.seguirSozinho(comMagica, false));
    }

    @Test
    public void pagamentoSoLevaUnavailableQuandoHa() {
        final String sem = Json.linha(new Pagamento("{1}", 0, 1, List.of(), List.of(), null));
        assertFalse(sem.contains("unavailable"), sem);
        assertTrue(sem.contains("\"life\":null"), "o resto continua com null explicito: " + sem);
        final String com = Json.linha(new Pagamento("{1}", 0, 1, List.of(), List.of(), null,
                List.of(new Pagamento.Indisponivel("Leaden Myr", List.of(9L), Textos.MOTIVO_ENJOO))));
        final JsonObject o = JsonParser.parseString(com).getAsJsonObject();
        assertEquals(o.getAsJsonArray("unavailable").get(0).getAsJsonObject().get("label").getAsString(), "Leaden Myr");
        assertEquals(Textos.fontesIndisponiveis(List.of()), "");
        assertEquals(Textos.fontesIndisponiveis(List.of(new Pagamento.Indisponivel("Leaden Myr", List.of(9L), "x"))),
                " (não paga: Leaden Myr x)");
    }

    @Test
    public void startLeOCenario() {
        final Comando c = Comando.ler("{\"type\":\"start\",\"seats\":[{\"name\":\"A\",\"human\":true,\"cards\":[{\"name\":\"Island\",\"count\":40}]},"
                + "{\"name\":\"B\",\"cards\":[{\"name\":\"Forest\",\"count\":40}]}],\"scenario\":[\"turn=3\",\" activephase=UPKEEP \"]}");
        assertEquals(((Comando.Start) c).pedido().cenario(), List.of("turn=3", "activephase=UPKEEP"));
        final Comando sem = Comando.ler("{\"type\":\"start\",\"seats\":[{\"name\":\"A\",\"cards\":[{\"name\":\"Island\"}]},"
                + "{\"name\":\"B\",\"cards\":[{\"name\":\"Forest\"}]}]}");
        assertEquals(((Comando.Start) sem).pedido().cenario(), List.of(), "sem scenario: a partida de sempre");
    }
}

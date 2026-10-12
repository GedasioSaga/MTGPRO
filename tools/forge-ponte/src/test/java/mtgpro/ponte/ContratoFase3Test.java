package mtgpro.ponte;

import com.google.gson.Gson;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Divisao;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Ordem;
import mtgpro.ponte.modelo.Pagamento;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertTrue;

/**
 * Fixtures de contrato da Fase 3 (dividir, reordenar, pagar com o modo manual), para o lado Rust
 * reusar — mesma regra do {@link ContratoPerguntasTest}, num arquivo proprio:
 *
 * <ul>
 *   <li>Java para Rust: {@code quadro-ask-dividir.json}, {@code quadro-ask-reordenar.json},
 *   {@code quadro-ask-videncia.json}, {@code quadro-ask-pagar-manual.json}. Golden: regravar com
 *   {@code mvn test -Dtest=ContratoFase3Test -Dcontrato.regravar=true}.</li>
 *   <li>Rust para Java: {@code quadro-answer-dividir.json}, {@code quadro-answer-ordenar.json} e
 *   {@code quadro-answer-videncia.json}, escritos a mao no formato que o Rust manda.</li>
 * </ul>
 */
public class ContratoFase3Test {
    private static final Path PASTA = Path.of("src", "test", "resources", "contrato");
    private static final boolean REGRAVAR = Boolean.getBoolean("contrato.regravar");
    private static final Gson BONITO = Json.gson().newBuilder().setPrettyPrinting().create();
    private static final long PRAZO = 600_000;

    private static Opcao o(int i, String rotulo, List<Long> objetos) {
        return new Opcao(i, rotulo, objetos, List.of());
    }

    private static Opcao o(int i, String rotulo) {
        return Opcao.simples(i, rotulo);
    }

    /** A carta inteira como a ponte manda no item da ordem (Tradutor de verdade, views de verdade). */
    private static CartaVisao carta(Fabrica f, CardView cv) {
        return new Tradutor(f.assentos(), Observador.jogador(0)).carta(cv, true, Tradutor.Combate.VAZIO);
    }

    @DataProvider
    public Object[][] quadros() {
        final Fabrica f = new Fabrica();
        final CardView ponder = f.carta(43, "Ponder", f.p0, ZoneType.Hand, "U", "Sorcery", 2, null, null);
        final CardView ilha = f.carta(42, "Island", f.p0, ZoneType.Hand, "", "Basic Land Island", 0, null, null);
        final CardView urso = f.urso(41, f.p0, ZoneType.Hand);
        return new Object[][] {
            // Arc Lightning em dois alvos (criatura do oponente e o oponente): 3 de dano, 1 no minimo.
            {"quadro-ask-dividir.json", new Quadro.AskDividir(31, 0, "Divida 3 de dano de Arc Lightning entre os alvos",
                    List.of(o(0, "Divisão padrão")), PRAZO, 0,
                    new Divisao(3, 1, "dano", 9L, List.of(
                            new Divisao.AlvoDaDivisao("Grizzly Bears", List.of(30L), List.of(), 3, 2),
                            new Divisao.AlvoDaDivisao("Forge IA (Verde)", List.of(), List.of(1), 3, 1))))},
            // Ponder: as tres de cima, numa ordem so (1º = mais perto do topo).
            {"quadro-ask-reordenar.json", new Quadro.AskOrdenar(32, 0, "Escolha a ordem das cartas que vão para o grimório",
                    List.of(o(0, "Manter esta ordem")), PRAZO, 0,
                    new Ordem(Ordem.SEQUENCIA, List.of(
                            new Ordem.ItemDaOrdem("Grizzly Bears", List.of(41L), carta(f, urso)),
                            new Ordem.ItemDaOrdem("Island", List.of(42L), carta(f, ilha)),
                            new Ordem.ItemDaOrdem("Ponder", List.of(43L), carta(f, ponder))),
                            "Mais perto do topo", null, null, false))},
            // Videncia 2: topo e fundo numa pergunta so.
            {"quadro-ask-videncia.json", new Quadro.AskOrdenar(34, 0,
                    "Vidência 2: ordene o topo e mande para o fundo o que não quiser",
                    List.of(o(0, "Manter esta ordem")), PRAZO, 0,
                    new Ordem(Ordem.TOPO_E_FUNDO, List.of(
                            new Ordem.ItemDaOrdem("Island", List.of(42L), carta(f, ilha)),
                            new Ordem.ItemDaOrdem("Ponder", List.of(43L), carta(f, ponder))),
                            "Topo", "Topo do grimório", "Fundo do grimório", true))},
            // Pagamento com o modo manual: automatico primeiro (o botao principal), uma opcao por
            // fonte (cada Mountain a sua, a carta em objects), a mana flutuando, e cancelar.
            {"quadro-ask-pagar-manual.json", new Quadro.AskPagar(33, 0, "Pagar {2}{R} para Arc Lightning", List.of(
                    o(0, "Pagar automaticamente"),
                    o(1, "Pagar com Mountain", List.of(11L)),
                    o(2, "Pagar com Mountain", List.of(12L)),
                    o(3, "Pagar com Island", List.of(13L)),
                    o(4, "Usar {R} do pool"),
                    o(5, "Cancelar")), PRAZO, 5,
                    new Pagamento("{2}{R}", 0, 5, List.of(1, 2, 3), List.of(4), null))},
        };
    }

    @Test(dataProvider = "quadros")
    public void quadroBateComOFixture(String arquivo, Object quadro) throws IOException {
        final JsonElement gerado = BONITO.toJsonTree(quadro);
        final Path alvo = PASTA.resolve(arquivo);
        if (REGRAVAR) {
            Files.createDirectories(PASTA);
            Files.writeString(alvo, BONITO.toJson(gerado) + "\n", StandardCharsets.UTF_8);
        }
        final JsonElement fixture = JsonParser.parseString(Files.readString(alvo, StandardCharsets.UTF_8));
        assertEquals(gerado, fixture, "o JSON de " + arquivo + " mudou; se foi de proposito, regrave");
        assertTrue(!Json.linha(quadro).contains("\n"));
        final JsonObject ask = fixture.getAsJsonObject();
        assertEquals(ask.get("type").getAsString(), "ask", "pergunta rica continua sendo ask");
        for (String campo : List.of("seq", "player", "prompt", "kind", "options", "timeoutMs", "defaultIndex")) {
            assertTrue(ask.has(campo), arquivo + " sem " + campo);
        }
    }

    /** Cada pergunta rica leva exatamente UM campo a mais, o do seu tipo, e nenhum nulo dos outros. */
    @Test(dependsOnMethods = "quadroBateComOFixture")
    public void cadaPerguntaRicaTemSoOSeuDetalhe() throws IOException {
        conferirDetalhe("quadro-ask-dividir.json", "divide");
        conferirDetalhe("quadro-ask-reordenar.json", "order");
        conferirDetalhe("quadro-ask-videncia.json", "order");
        conferirDetalhe("quadro-ask-pagar-manual.json", "mana");
        // As perguntas de sempre nao ganharam campo nenhum.
        final JsonObject antiga = ler("quadro-ask-pagar.json").getAsJsonObject();
        for (String campo : List.of("divide", "order", "mana")) {
            assertTrue(!antiga.has(campo), "quadro-ask-pagar.json ganhou " + campo);
        }
    }

    private static void conferirDetalhe(String arquivo, String campo) throws IOException {
        final JsonObject ask = ler(arquivo).getAsJsonObject();
        for (String c : List.of("divide", "order", "mana")) {
            assertEquals(ask.has(c), c.equals(campo), arquivo + ": campo " + c);
        }
    }

    @Test
    public void respostasDoRustSaoEntendidas() throws IOException {
        assertEquals(Comando.ler(ler("quadro-answer-dividir.json").toString()), new Comando.Dividir(31, List.of(1, 2)));
        assertEquals(Comando.ler(ler("quadro-answer-ordenar.json").toString()),
                new Comando.Ordenar(32, List.of(2, 0, 1), List.of()));
        assertEquals(Comando.ler(ler("quadro-answer-videncia.json").toString()),
                new Comando.Ordenar(34, List.of(1), List.of(0)));
    }

    @Test
    public void respostaMalformadaViraInvalidoENaoDerrubaALeitora() {
        assertTrue(Comando.ler("{\"type\":\"divide\",\"seq\":1,\"amounts\":[\"x\"]}") instanceof Comando.Invalido);
        assertTrue(Comando.ler("{\"type\":\"divide\",\"amounts\":[1]}") instanceof Comando.Invalido, "sem seq");
        assertTrue(Comando.ler("{\"type\":\"order\",\"seq\":1,\"top\":{}}") instanceof Comando.Invalido);
        // Ausente vale lista vazia; quem recusa e a GuiPonte, com o motivo na tela.
        assertEquals(Comando.ler("{\"type\":\"order\",\"seq\":3}"), new Comando.Ordenar(3, List.of(), List.of()));
        final StringBuilder enorme = new StringBuilder("{\"type\":\"divide\",\"seq\":1,\"amounts\":[");
        for (int i = 0; i <= Comando.MAX_ITENS; i++) {
            enorme.append(i == 0 ? "" : ",").append(1);
        }
        enorme.append("]}");
        final Comando c = Comando.ler(enorme.toString());
        assertTrue(c instanceof Comando.Invalido inv && inv.motivo().contains("teto"), String.valueOf(c));
        assertEquals(Comando.seqDe(new Comando.Dividir(7, List.of())), 7);
        assertEquals(Comando.seqDe(new Comando.Ordenar(8, List.of(), List.of())), 8);
    }

    /**
     * A partida real do {@code roteiros/fase3-dividir-ordenar-pagar.jsonl} (humano Izzet x IA verde,
     * Forge de verdade): toda pergunta rica que saiu tem o seu detalhe, os indices do pagamento
     * apontam para as opcoes certas, e a divisao errada voltou como {@code rejected} com o motivo.
     */
    @Test
    public void trechoRealDaFase3() throws IOException {
        final List<String> linhas = Files.readAllLines(PASTA.resolve("roteiro-fase3-asks.jsonl"), StandardCharsets.UTF_8);
        int dividir = 0;
        int ordenar = 0;
        int videncia = 0;
        int pagar = 0;
        boolean recusaDaDivisao = false;
        for (String l : linhas) {
            final JsonObject q = JsonParser.parseString(l).getAsJsonObject();
            final String tipo = q.get("type").getAsString();
            if ("rejected".equals(tipo) && q.get("message").getAsString().startsWith("a soma tem de dar")) {
                recusaDaDivisao = true;
            }
            if (!"ask".equals(tipo)) {
                continue;
            }
            switch (q.get("kind").getAsString()) {
                case "divide" -> {
                    dividir++;
                    final JsonObject d = q.getAsJsonObject("divide");
                    int soma = 0;
                    for (JsonElement a : d.getAsJsonArray("targets")) {
                        soma += a.getAsJsonObject().get("suggested").getAsInt();
                    }
                    assertEquals(soma, d.get("total").getAsInt(), "o padrao fecha o total: " + l);
                }
                case "order" -> {
                    final JsonObject o = q.getAsJsonObject("order");
                    if (Ordem.TOPO_E_FUNDO.equals(o.get("mode").getAsString())) {
                        videncia++;
                    } else {
                        ordenar++;
                    }
                    for (JsonElement it : o.getAsJsonArray("items")) {
                        assertTrue(it.getAsJsonObject().get("card").isJsonObject(), "carta do item: " + it);
                    }
                }
                case "payMana" -> {
                    pagar++;
                    final JsonObject m = q.getAsJsonObject("mana");
                    final int n = q.getAsJsonArray("options").size();
                    for (JsonElement i : m.getAsJsonArray("sources")) {
                        final JsonObject op = q.getAsJsonArray("options").get(i.getAsInt()).getAsJsonObject();
                        assertTrue(op.get("label").getAsString().startsWith("Pagar com "), op.toString());
                        assertEquals(op.getAsJsonArray("objects").size(), 1, "a fonte e a carta: " + op);
                    }
                    assertEquals(q.getAsJsonArray("options").get(m.get("auto").getAsInt()).getAsJsonObject()
                            .get("label").getAsString(), "Pagar automaticamente");
                    assertTrue(m.get("cancel").getAsInt() < n);
                }
                default -> { }
            }
        }
        assertTrue(dividir >= 1 && ordenar >= 1 && videncia >= 1 && pagar >= 5,
                "dividir=" + dividir + " ordenar=" + ordenar + " videncia=" + videncia + " pagar=" + pagar);
        assertTrue(recusaDaDivisao, "a divisao errada do roteiro tem de voltar recusada");
        assertEquals(JsonParser.parseString(linhas.get(linhas.size() - 1)).getAsJsonObject().get("type").getAsString(), "done");
    }

    private static JsonElement ler(String arquivo) throws IOException {
        return JsonParser.parseString(Files.readString(PASTA.resolve(arquivo), StandardCharsets.UTF_8));
    }
}

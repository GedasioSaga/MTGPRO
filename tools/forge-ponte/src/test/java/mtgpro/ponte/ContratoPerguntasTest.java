package mtgpro.ponte;

import com.google.gson.Gson;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertTrue;

/**
 * Fixtures de contrato da Fase 2 ({@code src/test/resources/contrato/}), para o lado Rust reusar:
 *
 * <ul>
 *   <li>Java para Rust: {@code quadro-ask-*.json} (uma por tipo de pergunta, rotulos copiados
 *   das corridas do {@code --roteiro}; a de prioridade ganhou uma "Ativar" de exemplo), {@code quadro-rejected.json}, {@code quadro-notice.json},
 *   {@code quadro-error-cartas.json}. Golden: regravar com
 *   {@code mvn test -Dtest=ContratoPerguntasTest -Dcontrato.regravar=true}.</li>
 *   <li>Rust para Java: {@code quadro-answer-*.json} e {@code quadro-start.json}, escritos a mao
 *   no formato que o Rust deve mandar; o teste prova que a ponte os entende.</li>
 *   <li>Trechos reais: {@code roteiro-humano-asks.jsonl} e {@code roteiro-dialogos-asks.jsonl}
 *   (todo ask/notice/rejected/done de uma partida de cada roteiro).</li>
 * </ul>
 */
public class ContratoPerguntasTest {
    private static final Path PASTA = Path.of("src", "test", "resources", "contrato");
    private static final boolean REGRAVAR = Boolean.getBoolean("contrato.regravar");
    private static final Gson BONITO = Json.gson().newBuilder().setPrettyPrinting().create();
    private static final long PRAZO = 600_000;

    private static Opcao o(int i, String rotulo, List<Long> objetos, List<Integer> jogadores) {
        return new Opcao(i, rotulo, objetos, jogadores);
    }

    private static Opcao o(int i, String rotulo) {
        return Opcao.simples(i, rotulo);
    }

    /** Carta do grimorio como a ponte manda no {@code cards} (Tradutor e views de verdade). */
    private static CartaVisao cartaDoGrimorio(int id, String nome, String custo, String tipo) {
        final Fabrica f = new Fabrica();
        final CardView c = f.carta(id, nome, f.p0, ZoneType.Library, custo, tipo, 0, null, null);
        return new Tradutor(f.assentos(), Observador.jogador(0)).carta(c, true, Tradutor.Combate.VAZIO);
    }

    @DataProvider
    public Object[][] quadros() {
        return new Object[][] {
            {"quadro-ask-prioridade.json", new Quadro.Ask(6, 0, "Sua vez de agir", "priority", List.of(
                    o(0, "Passar"),
                    o(1, "Conjurar Shock", List.of(24L), List.of()),
                    o(2, "Jogar Mountain", List.of(48L, 49L), List.of()),
                    o(3, "Ativar Prodigal Pyromancer: {T}: Causa 1 ponto de dano a qualquer alvo.", List.of(70L), List.of())),
                    PRAZO, 0)},
            {"quadro-ask-alvos.json", new Quadro.Ask(7, 0, "Escolha qualquer alvo para Shock", "targets", List.of(
                    o(0, "Alvo: Você (Vermelho)", List.of(24L), List.of(0)),
                    o(1, "Alvo: Forge IA (Verde)", List.of(24L), List.of(1)),
                    o(2, "Alvo: Llanowar Elves", List.of(24L, 81L), List.of()),
                    o(3, "Cancelar")), PRAZO, 3)},
            {"quadro-ask-pagar.json", new Quadro.Ask(8, 0, "Pagar {R} para Shock", "payMana", List.of(o(0, "Pagar automaticamente"), o(1, "Cancelar")), PRAZO, 1)},
            {"quadro-ask-mulligan.json", new Quadro.Ask(2, 0, "Ficar com esta mão?", "mulligan", List.of(
                    o(0, "Ficar com a mão", List.of(), List.of()),
                    o(1, "Mulligan")), PRAZO, 0)},
            {"quadro-ask-londres.json", new Quadro.Ask(3, 0, "Devolver 1 carta(s) ao fundo do deck", "pickMany", List.of(
                    o(0, "Devolver Shock ao fundo (1 de 1)", List.of(23L), List.of()),
                    o(1, "Devolver Mountain ao fundo (1 de 1)", List.of(41L), List.of()),
                    o(2, "Escolher automaticamente")), PRAZO, 2)},
            // Duelo: o oponente fica implicito no rotulo, mas vai em players (Fase 4).
            {"quadro-ask-atacantes.json", new Quadro.Ask(18, 0, "Declarar atacantes", "attack", List.of(
                    o(0, "Não atacar"),
                    o(1, "Atacar com tudo", List.of(58L, 57L), List.of(1)),
                    o(2, "Atacar com Raging Goblin", List.of(58L), List.of(1)),
                    o(3, "Atacar com Raging Goblin", List.of(57L), List.of(1))), PRAZO, 0)},
            // Mesa de 4 (Fase 4): todo rotulo diz contra quem; jogador em players, planeswalker so no rotulo
            // (fora de objects: a mesa trata a uniao dos objects como "quem pode atacar").
            {"quadro-ask-atacantes-mesa4.json", new Quadro.Ask(14, 1, "Declarar atacantes", "attack", List.of(
                    o(0, "Não atacar"),
                    o(1, "Atacar Forge 3 com tudo", List.of(212L, 230L), List.of(2)),
                    o(2, "Atacar Forge 4 com tudo", List.of(212L, 230L), List.of(3)),
                    o(3, "Atacar Forge 1 com tudo", List.of(212L, 230L), List.of(0)),
                    o(4, "Atacar Forge 3 com Aether Adept", List.of(212L), List.of(2)),
                    o(5, "Atacar Forge 4 com Aether Adept", List.of(212L), List.of(3)),
                    o(6, "Atacar Forge 1 com Aether Adept", List.of(212L), List.of(0)),
                    o(7, "Atacar Forge 3 com Adeliz, the Cinder Wind", List.of(230L), List.of(2)),
                    o(8, "Atacar Forge 4 com Adeliz, the Cinder Wind", List.of(230L), List.of(3)),
                    o(9, "Atacar Forge 1 com Adeliz, the Cinder Wind", List.of(230L), List.of(0)),
                    o(10, "Atacar Chandra, Torch of Defiance com Adeliz, the Cinder Wind", List.of(230L), List.of())),
                    PRAZO, 0)},
            {"quadro-ask-zona-de-comando.json", new Quadro.Ask(29, 1,
                    "Adeliz, the Cinder Wind foi para o cemitério ou o exílio: devolver à zona de comando?", "confirm",
                    List.of(o(0, "Sim"), o(1, "Não")), PRAZO, 0)},
            {"quadro-ask-bloqueadores.json", new Quadro.Ask(22, 0, "Declarar bloqueadores", "block", List.of(
                    o(0, "Não bloquear"),
                    o(1, "Bloquear Llanowar Elves com Goblin Piker", List.of(13L, 82L), List.of()),
                    o(2, "Bloquear Llanowar Elves com Raging Goblin", List.of(57L, 82L), List.of())), PRAZO, 0)},
            {"quadro-ask-confirmar.json", new Quadro.Ask(1, 0, "Você (Vermelho), você ganhou no cara ou coroa.\n"
                    + "Você quer jogar primeiro ou comprar?", "confirm", List.of(o(0, "Jogar"), o(1, "Comprar")), PRAZO, 1)},
            {"quadro-ask-escolher-um.json", new Quadro.Ask(44, 0, "Você (Izzet) ativou Izzet Charm — escolha um modo",
                    "pickOne", List.of(
                    o(0, "Izzet Charm deals 2 damage to target creature.", List.of(32L), List.of()),
                    o(1, "Draw two cards, then discard two cards.", List.of(32L), List.of())), PRAZO, 0)},
            {"quadro-ask-escolher-varios.json", new Quadro.Ask(14, 0, "Careful Study (15)\nDescartar 1 carta(s)",
                    "pickMany", List.of(
                    o(0, "Desmarcar Gray Ogre", List.of(21L), List.of()),
                    o(1, "Lightning Bolt", List.of(4L), List.of()),
                    o(2, "Blaze", List.of(10L), List.of())), PRAZO, 0)},
            // O escolher-varios com a faixa (GuiPonte.escolherVarios: piso 1, teto 2, um ja marcado,
            // Concluir aberto). Escrito a mao; e o unico ask com min/max — nos outros sao null e o
            // campo nem sai (Json.java), por isso os fixtures acima nao mudaram.
            {"quadro-ask-escolher-varios-faixa.json", new Quadro.Ask(16, 0, "Escolha de 1 a 2 cartas para exilar",
                    "pickMany", List.of(
                    o(0, "Desmarcar Gray Ogre", List.of(21L), List.of()),
                    o(1, "Lightning Bolt", List.of(4L), List.of()),
                    o(2, "Blaze", List.of(10L), List.of()),
                    o(3, "Concluir (1 selecionados)")), PRAZO, 3, 1, 2)},
            {"quadro-ask-numero.json", new Quadro.Ask(5, 0, "Escolha X para Blaze", "number", List.of(
                    o(0, "0"), o(1, "1"), o(2, "2"), o(3, "3"), o(4, "4")), PRAZO, 0)},
            {"quadro-ask-ordenar.json", new Quadro.Ask(27, 0,
                    "Escolha a ordem das cartas que vão para o grimório — qual vai em 1º?", "order", List.of(
                    o(0, "Ponder", List.of(5L), List.of()),
                    o(1, "Mountain", List.of(37L), List.of()),
                    o(2, "Island", List.of(59L), List.of())), PRAZO, 0)},
            {"quadro-rejected.json", new Quadro.Rejeitada(18, "Raging Goblin não pode atacar Forge IA (Verde)")},
            {"quadro-notice.json", new Quadro.Aviso(0, "O prazo de resposta acabou; a ponte escolheu sozinha: Passar.")},
            // Cartas fora do view (EF-CARTAS-FORA-DA-MESA): o grimorio do tutor e a revelacao.
            {"quadro-ask-grimorio.json", new Quadro.Ask(31, 0, "Procure uma carta no seu grimório", "pickOne", List.of(
                    o(0, "Sol Ring", List.of(60L), List.of()),
                    o(1, "Command Tower", List.of(61L), List.of()),
                    o(2, "Nenhum")), PRAZO, 2, null, null,
                    List.of(cartaDoGrimorio(60, "Sol Ring", "1", "Artifact"),
                            cartaDoGrimorio(61, "Command Tower", "", "Land")))},
            {"quadro-notice-revelar.json", new Quadro.Aviso(0, "Dark Confidant revela: Lightning Bolt",
                    List.of(cartaDoGrimorio(62, "Lightning Bolt", "R", "Instant")))},
            {"quadro-error-cartas.json", new Quadro.ErroDeBaralho(
                    "o Forge não conhece 2 carta(s): Cartao Que Nao Existe, Raio Falso",
                    List.of("Cartao Que Nao Existe", "Raio Falso"))},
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
        assertEquals(JsonParser.parseString(Json.linha(quadro)), fixture);
    }

    /**
     * {@code min}/{@code max} so saem quando a ponte sabe (um lado sai sozinho); os outros campos nulos
     * continuam saindo como {@code null} ({@code serializeNulls}), como antes do adaptador do Ask.
     */
    @Test
    public void faixaDoAskSoSaiQuandoSeSabe() {
        final List<Opcao> uma = List.of(o(0, "a"));
        final JsonObject sem = JsonParser.parseString(Json.linha(
                new Quadro.Ask(1, 0, "p", "pickMany", uma, PRAZO, 0))).getAsJsonObject();
        assertFalse(sem.has("min") || sem.has("max"), sem.toString());
        final JsonObject soTeto = JsonParser.parseString(Json.linha(
                new Quadro.Ask(1, 0, "p", "pickMany", uma, PRAZO, 0, null, 3))).getAsJsonObject();
        assertFalse(soTeto.has("min"), soTeto.toString());
        assertEquals(soTeto.get("max").getAsInt(), 3);
        final JsonObject zero = JsonParser.parseString(Json.linha(
                new Quadro.Ask(1, 0, "p", "pickMany", uma, PRAZO, 0, 0, 0))).getAsJsonObject();
        assertEquals(zero.get("min").getAsInt(), 0, "zero e faixa, nao ausencia");
        final JsonObject semKind = JsonParser.parseString(Json.linha(
                new Quadro.Ask(1, 0, "p", null, uma, PRAZO, 0))).getAsJsonObject();
        assertTrue(semKind.has("kind") && semKind.get("kind").isJsonNull(), semKind.toString());
    }

    /** Cada {@code ask} tem os campos que o {@code ServerFrame::Choice} precisa, e o padrao aponta para uma opcao. */
    @Test(dependsOnMethods = "quadroBateComOFixture")
    public void asksTemOFormatoDoChoice() throws IOException {
        try (var arquivos = Files.list(PASTA)) {
            for (Path p : arquivos.filter(x -> x.getFileName().toString().startsWith("quadro-ask-")).toList()) {
                conferirAsk(JsonParser.parseString(Files.readString(p, StandardCharsets.UTF_8)).getAsJsonObject(), p.toString());
            }
        }
    }

    private static void conferirAsk(JsonObject a, String onde) {
        assertEquals(a.get("type").getAsString(), "ask", onde);
        for (String campo : List.of("seq", "player", "prompt", "kind", "options", "timeoutMs", "defaultIndex")) {
            assertTrue(a.has(campo), onde + " sem " + campo);
        }
        final int n = a.getAsJsonArray("options").size();
        assertTrue(n > 0, onde + " sem opcoes");
        for (int i = 0; i < n; i++) {
            final JsonObject op = a.getAsJsonArray("options").get(i).getAsJsonObject();
            assertEquals(op.get("index").getAsInt(), i, onde + ": index fora de ordem");
            assertTrue(op.has("label") && op.has("objects") && op.has("players"), onde + ": opcao incompleta " + op);
        }
        final int padrao = a.get("defaultIndex").getAsInt();
        assertTrue(padrao >= 0 && padrao < n, onde + ": defaultIndex fora da faixa");
    }

    @Test
    public void respostasDoRustSaoEntendidas() throws IOException {
        assertEquals(ler("quadro-answer-indice.json"), new Comando.Resposta(6, 2));
        assertEquals(ler("quadro-answer-ataque.json"), new Comando.Ataque(18,
                List.of(Par.de(58L, Defensor.jogador(1)), Par.de(57L, Defensor.jogador(1)))));
        assertEquals(ler("quadro-answer-bloqueio.json"), new Comando.Bloqueio(22, List.of(Par.de(13L, 82L))));
        assertEquals(ler("quadro-answer-conceder.json"), new Comando.Conceder());
        // Mesa de 4: cada criatura num defensor (jogador do assento 2 e 3, planeswalker por id).
        assertEquals(ler("quadro-answer-ataque-mesa4.json"), new Comando.Ataque(14, List.of(
                Par.de(212L, Defensor.jogador(2)), Par.de(230L, Defensor.planeswalker(311)),
                Par.de(231L, Defensor.jogador(3)))));
        final Comando s = ler("quadro-start.json");
        assertTrue(s instanceof Comando.Start, String.valueOf(s));
        final PedidoDePartida p = ((Comando.Start) s).pedido();
        assertTrue(p.problemas().isEmpty(), p.problemas().toString());
        assertEquals(p.humanos(), List.of(0));
        assertEquals(p.assentos().get(0).tamanhoDoPrincipal(), 60);
        assertEquals(p.assentos().get(1).tamanhoDoPrincipal(), 60);
    }

    /** O fixture e bonito (varias linhas); o fio e uma linha so: o teste compacta como o Rust faria. */
    private static Comando ler(String arquivo) throws IOException {
        final JsonElement e = JsonParser.parseString(Files.readString(PASTA.resolve(arquivo), StandardCharsets.UTF_8));
        return Comando.ler(e.toString());
    }

    @Test
    public void trechosReaisDosRoteiros() throws IOException {
        for (String arquivo : List.of("roteiro-humano-asks.jsonl", "roteiro-dialogos-asks.jsonl", "roteiro-commander-asks.jsonl")) {
            final List<String> linhas = Files.readAllLines(PASTA.resolve(arquivo), StandardCharsets.UTF_8);
            final Set<String> tipos = new HashSet<>();
            long seqAnterior = 0;
            for (String l : linhas) {
                final JsonObject q = JsonParser.parseString(l).getAsJsonObject();
                tipos.add(q.get("type").getAsString());
                if ("ask".equals(q.get("type").getAsString())) {
                    conferirAsk(q, arquivo);
                    final long seq = q.get("seq").getAsLong();
                    assertTrue(seq > seqAnterior, arquivo + ": seq nao cresce em " + l);
                    seqAnterior = seq;
                }
            }
            assertTrue(tipos.contains("ask") && tipos.contains("done"), arquivo + ": " + tipos);
            assertEquals(JsonParser.parseString(linhas.get(linhas.size() - 1)).getAsJsonObject().get("type").getAsString(), "done");
        }
    }
}

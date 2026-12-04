package mtgpro.ponte;

import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import forge.util.Localizer;
import mtgpro.ponte.modelo.Divisao;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Ordem;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.BeforeMethod;
import org.testng.annotations.Test;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * As perguntas ricas da Fase 3 de ponta a ponta, sem Forge rodando: views reais do Forge
 * ({@link Fabrica}), {@link Perguntas} de verdade e a "mesa" respondendo por OUTRA thread, como a
 * leitora do stdin. Cobre o caminho feliz, a recusa com o motivo (a pergunta continua aberta) e
 * o padrao pelo indice.
 */
public class PerguntasRicasTest {
    private static final long PRAZO = 30_000;
    private static final long ESPERA_S = 5;

    private final List<Object> saida = new CopyOnWriteArrayList<>();
    private Fabrica f;
    private Perguntas perguntas;
    private PerguntasRicas ricas;

    @BeforeMethod
    public void preparar() {
        saida.clear();
        f = new Fabrica();
        perguntas = new Perguntas(saida::add, PRAZO);
        ricas = new PerguntasRicas(perguntas, 0, f.assentos(), () -> { }, () -> false, new Cobertura(), () -> f.p0);
    }

    private <T> CompletableFuture<T> emOutraThread(Supplier<T> s) {
        return CompletableFuture.supplyAsync(s);
    }

    /** O n-esimo quadro de saida (0 = o primeiro), esperando ele aparecer. */
    private Object quadro(int n) throws InterruptedException {
        final long ate = System.currentTimeMillis() + TimeUnit.SECONDS.toMillis(ESPERA_S);
        while (saida.size() <= n && System.currentTimeMillis() < ate) {
            Thread.sleep(5);
        }
        assertTrue(saida.size() > n, "o quadro " + n + " nao saiu: " + saida);
        return saida.get(n);
    }

    private void mesa(String linha) {
        perguntas.entregar(Comando.ler(linha));
    }

    // -----------------------------------------------------------------
    // Dividir
    // -----------------------------------------------------------------

    private Map<Object, Integer> alvosDoArcLightning() {
        final Map<Object, Integer> alvos = new LinkedHashMap<>();
        alvos.put(f.urso(30, f.p1, ZoneType.Battlefield), 3);
        alvos.put(f.p1, 3);
        return alvos;
    }

    @Test
    public void dividirMandaOsAlvosEAceitaADivisaoDaMesa() throws Exception {
        final CardView arc = f.carta(9, "Arc Lightning", f.p0, ZoneType.Stack, "2 R", "Sorcery", 8, null, null);
        final Map<Object, Integer> alvos = alvosDoArcLightning();
        final CompletableFuture<Map<Object, Integer>> r = emOutraThread(() -> ricas.dividir(arc, alvos, 3, true, "damage"));

        final Quadro.AskDividir ask = (Quadro.AskDividir) quadro(0);
        assertEquals(ask.kind(), "divide");
        assertEquals(ask.prompt(), "Divida 3 de dano de Arc Lightning entre os alvos");
        final Divisao d = ask.divide();
        assertEquals(d.total(), 3);
        assertEquals(d.min(), 1);
        assertEquals(d.unit(), "dano");
        assertEquals(d.source(), Long.valueOf(9));
        assertEquals(d.targets().size(), 2);
        assertEquals(d.targets().get(0).label(), "Grizzly Bears");
        assertEquals(d.targets().get(0).objects(), List.of(30L));
        assertEquals(d.targets().get(1).label(), "Verde Robusto");
        assertEquals(d.targets().get(1).players(), List.of(1));
        assertEquals(d.targets().get(0).suggested() + d.targets().get(1).suggested(), 3, "o padrao fecha o total");
        assertEquals(ask.options().size(), 1, "uma opcao so: a divisao padrao");

        mesa("{\"type\":\"divide\",\"seq\":" + ask.seq() + ",\"amounts\":[1,2]}");
        final Map<Object, Integer> m = r.get(ESPERA_S, TimeUnit.SECONDS);
        assertEquals(List.copyOf(m.values()), List.of(1, 2));
        assertEquals(perguntas.quantasAbertas(), 0);
    }

    @Test
    public void divisaoInvalidaERecusadaComOMotivoEAPerguntaContinua() throws Exception {
        final Map<Object, Integer> alvos = alvosDoArcLightning();
        final CompletableFuture<Map<Object, Integer>> r = emOutraThread(() -> ricas.dividir(null, alvos, 3, true, "damage"));
        final Quadro.AskDividir ask = (Quadro.AskDividir) quadro(0);
        final long seq = ask.seq();

        mesa("{\"type\":\"divide\",\"seq\":" + seq + ",\"amounts\":[2,2]}");
        assertEquals(((Quadro.Rejeitada) quadro(1)).message(), "a soma tem de dar 3 (deu 4)");
        mesa("{\"type\":\"divide\",\"seq\":" + seq + ",\"amounts\":[0,3]}");
        assertEquals(((Quadro.Rejeitada) quadro(2)).message(), "cada alvo recebe pelo menos 1 (Grizzly Bears ficou com 0)");
        mesa("{\"type\":\"divide\",\"seq\":" + seq + ",\"amounts\":[3]}");
        assertTrue(((Quadro.Rejeitada) quadro(3)).message().contains("2 alvo(s)"));
        // Ordem numa pergunta de dividir: forma errada, recusada pelas Perguntas.
        mesa("{\"type\":\"order\",\"seq\":" + seq + ",\"top\":[0,1],\"bottom\":[]}");
        assertEquals(((Quadro.Rejeitada) quadro(4)).message(), "esta pergunta não é de ordenar");
        assertTrue(!r.isDone(), "a pergunta continua aberta depois das recusas");

        mesa("{\"type\":\"divide\",\"seq\":" + seq + ",\"amounts\":[2,1]}");
        assertEquals(List.copyOf(r.get(ESPERA_S, TimeUnit.SECONDS).values()), List.of(2, 1));
    }

    @Test
    public void indiceDaDivisaoPadraoDevolveOPadrao() throws Exception {
        final Map<Object, Integer> alvos = alvosDoArcLightning();
        final CompletableFuture<Map<Object, Integer>> r = emOutraThread(() -> ricas.dividir(null, alvos, 3, true, "damage"));
        final Quadro.AskDividir ask = (Quadro.AskDividir) quadro(0);
        assertEquals(ask.prompt(), "Divida 3 de dano entre os alvos");
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":0}");
        assertEquals(List.copyOf(r.get(ESPERA_S, TimeUnit.SECONDS).values()), List.of(2, 1));
    }

    @Test
    public void umAlvoSoNaoPergunta() {
        final Map<Object, Integer> alvos = new LinkedHashMap<>();
        alvos.put(f.p1, 4);
        assertEquals(ricas.dividir(null, alvos, 4, true, "damage"), Map.of(f.p1, 4));
        assertEquals(ricas.dividir(null, Map.of(), 4, true, "damage"), Map.of());
        assertTrue(saida.isEmpty(), "sem escolha, sem ask: " + saida);
    }

    @Test
    public void manaEmQualquerCombinacaoTemTetoPorCor() throws Exception {
        final Map<Object, Integer> cores = new LinkedHashMap<>();
        cores.put(forge.card.MagicColor.Color.RED, 1);
        cores.put(forge.card.MagicColor.Color.GREEN, 1);
        cores.put(forge.card.MagicColor.Color.BLUE, 1);
        final CompletableFuture<Map<Object, Integer>> r = emOutraThread(() -> ricas.dividir(null, cores, 2, false, "mana"));
        final Quadro.AskDividir ask = (Quadro.AskDividir) quadro(0);
        assertEquals(ask.prompt(), "Divida 2 mana entre os alvos");
        assertEquals(ask.divide().targets().get(0).label(), "{R} Vermelho");
        assertEquals(ask.divide().targets().get(0).max(), 1);
        mesa("{\"type\":\"divide\",\"seq\":" + ask.seq() + ",\"amounts\":[2,0,0]}");
        assertEquals(((Quadro.Rejeitada) quadro(1)).message(), "{R} Vermelho recebe no máximo 1 (veio 2)");
        mesa("{\"type\":\"divide\",\"seq\":" + ask.seq() + ",\"amounts\":[0,1,1]}");
        assertEquals(List.copyOf(r.get(ESPERA_S, TimeUnit.SECONDS).values()), List.of(0, 1, 1));
    }

    // -----------------------------------------------------------------
    // Ordenar
    // -----------------------------------------------------------------

    private List<CardView> tresCartasDaMao() {
        return List.of(f.urso(41, f.p0, ZoneType.Hand),
                f.carta(42, "Island", f.p0, ZoneType.Hand, "", "Basic Land Island", 0, null, null),
                f.carta(43, "Ponder", f.p0, ZoneType.Hand, "U", "Sorcery", 2, null, null));
    }

    @Test
    public void ordenarMandaAsCartasEAplicaAOrdemDaMesa() throws Exception {
        final List<CardView> cartas = tresCartasDaMao();
        final CompletableFuture<List<CardView>> r = emOutraThread(
                () -> ricas.ordenar("Choose order of cards to put into the library", "Closest to top", cartas, null));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertEquals(ask.kind(), "order");
        assertEquals(ask.prompt(), "Escolha a ordem das cartas que vão para o grimório");
        final Ordem o = ask.order();
        assertEquals(o.mode(), Ordem.SEQUENCIA);
        assertEquals(o.firstLabel(), "Mais perto do topo");
        assertNull(o.topLabel());
        assertEquals(o.items().size(), 3);
        assertEquals(o.items().get(2).label(), "Ponder");
        assertEquals(o.items().get(2).objects(), List.of(43L));
        assertEquals(o.items().get(2).card().artKey, "Ponder", "a carta vai inteira, com a arte");

        mesa("{\"type\":\"order\",\"seq\":" + ask.seq() + ",\"top\":[2,0,0],\"bottom\":[]}");
        assertEquals(((Quadro.Rejeitada) quadro(1)).message(), "item 0 veio duas vezes");
        mesa("{\"type\":\"order\",\"seq\":" + ask.seq() + ",\"top\":[2,0],\"bottom\":[1]}");
        assertEquals(((Quadro.Rejeitada) quadro(2)).message(), "esta ordem não tem fundo: mande tudo em top");
        mesa("{\"type\":\"divide\",\"seq\":" + ask.seq() + ",\"amounts\":[1]}");
        assertEquals(((Quadro.Rejeitada) quadro(3)).message(), "esta pergunta não é de dividir");
        mesa("{\"type\":\"order\",\"seq\":" + ask.seq() + ",\"top\":[2,0,1],\"bottom\":[]}");
        final List<CardView> ordem = r.get(ESPERA_S, TimeUnit.SECONDS);
        assertEquals(ordem.stream().map(CardView::getId).toList(), List.of(43, 41, 42));
    }

    @Test
    public void ordenarPeloIndiceMantemAOrdemEOsJaOrdenadosVemNaFrente() throws Exception {
        final List<CardView> cartas = tresCartasDaMao();
        // Gatilhos simultaneos "reordenar de novo": tudo em destino, fonte vazia.
        final CompletableFuture<List<CardView>> r = emOutraThread(
                () -> ricas.ordenar("Reorder simultaneous abilities", "Resolve first", List.of(), cartas));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertEquals(ask.prompt(), "Reordene as habilidades simultâneas");
        assertEquals(ask.order().firstLabel(), "Resolve primeiro");
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":0}");
        assertEquals(r.get(ESPERA_S, TimeUnit.SECONDS), cartas);
        // Um item so: nao e escolha.
        assertEquals(ricas.ordenar("x", null, List.of(cartas.get(0)), null), List.of(cartas.get(0)));
        assertEquals(saida.size(), 1);
    }

    @Test
    public void videnciaViraUmaPerguntaSoDeTopoEFundo() throws Exception {
        final List<CardView> topN = tresCartasDaMao();
        final String titulo = Localizer.getInstance().getMessage("lblSelectCardsToBeOutOnTheBottomOfYourLibrary");
        final CompletableFuture<List<CardView>> fundo = emOutraThread(() -> ricas.topoOuFundo(titulo, topN));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertEquals(ask.order().mode(), Ordem.TOPO_E_FUNDO);
        assertEquals(ask.order().topLabel(), "Topo do grimório");
        assertEquals(ask.order().bottomLabel(), "Fundo do grimório");
        assertTrue(ask.order().bottomOrdered());
        assertTrue(ask.prompt().startsWith("Vidência 3"), ask.prompt());

        mesa("{\"type\":\"order\",\"seq\":" + ask.seq() + ",\"top\":[2,0],\"bottom\":[1]}");
        assertEquals(fundo.get(ESPERA_S, TimeUnit.SECONDS).stream().map(CardView::getId).toList(), List.of(42));

        // O Forge pergunta a ordem do topo depois: sai a escolhida, sem outro ask.
        final List<CardView> restoDoTopo = List.of(topN.get(0), topN.get(2));
        final List<CardView> ordem = ricas.ordenar("Arrange cards to be put on top of your library", "Top of Library",
                restoDoTopo, null);
        assertEquals(ordem.stream().map(CardView::getId).toList(), List.of(43, 41));
        assertEquals(saida.size(), 1, "a ordem do topo nao virou outra pergunta");
    }

    @Test
    public void vigiarMandaAoCemiterioEOutroManyNaoEInterceptado() throws Exception {
        final List<CardView> topN = tresCartasDaMao();
        final String titulo = Localizer.getInstance().getMessage("lblSelectCardsToBePutIntoTheGraveyard");
        final CompletableFuture<List<CardView>> cemiterio = emOutraThread(() -> ricas.topoOuFundo(titulo, topN));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertEquals(ask.order().bottomLabel(), "Cemitério");
        assertTrue(!ask.order().bottomOrdered());
        mesa("{\"type\":\"order\",\"seq\":" + ask.seq() + ",\"top\":[],\"bottom\":[0,1,2]}");
        assertEquals(cemiterio.get(ESPERA_S, TimeUnit.SECONDS).size(), 3);

        assertNull(ricas.topoOuFundo("Select cards to discard", topN), "outro many segue o caminho de sempre");
        assertNull(ricas.topoOuFundo(titulo, List.of(topN.get(0))), "uma carta so e o confirm topo/fundo do Forge");
        assertNull(ricas.topoOuFundo(titulo, List.of("a", "b")), "itens que nao sao carta");
    }

    @Test
    public void manipularDevolveOGrimorioInteiroNaOrdemNova() throws Exception {
        final List<CardView> grimorio = List.of(
                f.urso(1, f.p0, ZoneType.Hand), f.urso(2, f.p0, ZoneType.Hand), f.urso(3, f.p0, ZoneType.Hand),
                f.urso(4, f.p0, ZoneType.Library), f.urso(5, f.p0, ZoneType.Library));
        final List<CardView> mexiveis = grimorio.subList(0, 3);
        final CompletableFuture<List<CardView>> r = emOutraThread(
                () -> ricas.manipular("Move cards to top or bottom of library", grimorio, mexiveis, true, true));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertEquals(ask.order().items().size(), 3, "so as mexiveis vao ao painel");
        assertEquals(ask.prompt(), "Mande as cartas para o topo ou o fundo do grimório");
        mesa("{\"type\":\"order\",\"seq\":" + ask.seq() + ",\"top\":[2],\"bottom\":[0,1]}");
        assertEquals(r.get(ESPERA_S, TimeUnit.SECONDS).stream().map(CardView::getId).toList(), List.of(3, 4, 5, 1, 2));
    }

    @Test
    public void cartaDeZonaQueAMesaNaoTemVaiSoComORotulo() throws Exception {
        final List<CardView> cartas = List.of(f.urso(61, f.p0, ZoneType.Sideboard), f.urso(62, f.p0, ZoneType.Hand));
        final CompletableFuture<List<CardView>> r = emOutraThread(() -> ricas.ordenar("x", "Put first", cartas, null));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertNull(ask.order().items().get(0).card(), "zone nulo derrubaria o serde do servidor");
        assertEquals(ask.order().items().get(0).objects(), List.of(61L));
        assertEquals(ask.order().items().get(1).card().zone, mtgpro.ponte.modelo.Zona.Hand);
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":0}");
        r.get(ESPERA_S, TimeUnit.SECONDS);
    }

    @Test
    public void cartaQueOHumanoNaoVeSaiRedigida() throws Exception {
        final List<CardView> cartas = List.of(f.urso(51, f.p1, ZoneType.Hand), f.urso(52, f.p1, ZoneType.Hand));
        final CompletableFuture<List<CardView>> r = emOutraThread(() -> ricas.ordenar("x", "Put first", cartas, null));
        final Quadro.AskOrdenar ask = (Quadro.AskOrdenar) quadro(0);
        assertEquals(ask.order().items().get(0).label(), "carta oculta");
        assertNull(ask.order().items().get(0).card().name, "mao do oponente nao abre no painel");
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":0}");
        r.get(ESPERA_S, TimeUnit.SECONDS);
    }

    // -----------------------------------------------------------------
    // Pilhas (Fact or Fiction)
    // -----------------------------------------------------------------

    /**
     * {@code PlayerControllerHuman.chooseCardsPile}: cabecalho falso (id MIN_VALUE), cartas da pilha
     * 1, cabecalho MIN_VALUE+1, cartas da pilha 2, e repete a pergunta ate clicar num cabecalho.
     */
    private List<CardView> pilhasDoFactOrFiction() {
        final List<CardView> itens = new java.util.ArrayList<>();
        itens.add(new CardView(Integer.MIN_VALUE, null, "-- Pile 1 (2 cards) --"));
        itens.add(f.urso(50, f.p0, ZoneType.Library));
        itens.add(f.carta(51, "Forest", f.p0, ZoneType.Library, "", "Basic Land Forest", 0, null, null));
        itens.add(new CardView(Integer.MIN_VALUE + 1, null, "-- Pile 2 (1 cards) --"));
        itens.add(f.carta(52, "Sol Ring", f.p0, ZoneType.Library, "1", "Artifact", 0, null, null));
        return itens;
    }

    @Test
    public void pilhasViramDuasOpcoesComAsCartasDeCadaUma() throws Exception {
        final List<CardView> itens = pilhasDoFactOrFiction();
        final CompletableFuture<Integer> r = emOutraThread(() -> ricas.pilhas("Choose a Pile", itens));
        final Quadro.Ask ask = (Quadro.Ask) quadro(0);
        assertEquals(ask.kind(), "piles");
        assertEquals(ask.options().size(), 2, "so as pilhas; carta solta nao e resposta");
        assertEquals(ask.options().get(0).label(), "Pilha 1 (2 cartas)");
        assertEquals(ask.options().get(0).objects(), List.of(50L, 51L));
        assertEquals(ask.options().get(1).label(), "Pilha 2 (1 carta)");
        assertEquals(ask.options().get(1).objects(), List.of(52L));
        assertEquals(ask.cards().size(), 3, "as cartas do grimorio vao inteiras");
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":1}");
        assertEquals(r.get(ESPERA_S, TimeUnit.SECONDS), Integer.valueOf(3), "o indice do cabecalho da pilha 2");
    }

    // -----------------------------------------------------------------
    // Numero (X)
    // -----------------------------------------------------------------

    @Test
    public void numeroDeFaixaLargaEUmaPerguntaSoComOIndiceValendoMinMaisI() throws Exception {
        final CompletableFuture<Integer> r = emOutraThread(() -> ricas.numero("Choose X", 2, 252));
        final Quadro.Ask ask = (Quadro.Ask) quadro(0);
        assertEquals(ask.kind(), "number");
        assertEquals(ask.min(), Integer.valueOf(2));
        assertEquals(ask.max(), Integer.valueOf(252));
        assertEquals(ask.options().get(0).label(), "2", "as opcoes sao os primeiros valores, em ordem");
        assertEquals(ask.options().get(5).label(), "7");
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":251}");
        assertTrue(((Quadro.Rejeitada) quadro(1)).message().contains("0..250"));
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":148}");
        assertEquals(r.get(ESPERA_S, TimeUnit.SECONDS), Integer.valueOf(150), "X acima de 99 numa pergunta so");
    }

    @Test
    public void numeroSemTetoGanhaUmTetoBemAcimaDe99() throws Exception {
        final CompletableFuture<Integer> r = emOutraThread(() -> ricas.numero("Choose X", 0, Integer.MAX_VALUE));
        final Quadro.Ask ask = (Quadro.Ask) quadro(0);
        assertTrue(ask.max() >= 999, "teto " + ask.max());
        mesa("{\"type\":\"answer\",\"seq\":" + ask.seq() + ",\"index\":0}");
        assertEquals(r.get(ESPERA_S, TimeUnit.SECONDS), Integer.valueOf(0));
    }

    /**
     * Faixa com negativo nao vai no min/max do ask (u32 no servidor) e a mesa nao abre o campo
     * numerico: so os botoes valem. Cortar nos 21 primeiros deixava -9..30 inalcancaveis; a faixa
     * estreita em blocos e todo valor continua alcancavel.
     */
    @Test
    public void numeroComFaixaNegativaEstreitaEmBlocosAteOValor() throws Exception {
        final CompletableFuture<Integer> r = emOutraThread(() -> ricas.numero("Choose X", -30, 30));
        final Quadro.Ask faixa = (Quadro.Ask) quadro(0);
        assertEquals(faixa.kind(), "number");
        assertNull(faixa.min(), "negativo nao vai no fio");
        assertTrue(faixa.options().size() <= GuiPonte.NUMEROS_POR_PERGUNTA);
        assertEquals(faixa.options().get(0).label(), "-30 a -27");
        final Opcao ultimo = faixa.options().get(faixa.options().size() - 1);
        assertEquals(ultimo.label(), "30 a 30", "o topo da faixa continua alcancavel");
        int bloco = -1;
        for (Opcao o : faixa.options()) {
            if (o.label().equals("22 a 25")) {
                bloco = o.index();
            }
        }
        assertTrue(bloco >= 0, "sem o bloco de 25: " + faixa.options());
        mesa("{\"type\":\"answer\",\"seq\":" + faixa.seq() + ",\"index\":" + bloco + "}");
        final Quadro.Ask valor = (Quadro.Ask) quadro(1);
        assertEquals(valor.options().get(0).label(), "22");
        mesa("{\"type\":\"answer\",\"seq\":" + valor.seq() + ",\"index\":3}");
        assertEquals(r.get(ESPERA_S, TimeUnit.SECONDS), Integer.valueOf(25));
    }

    @Test
    public void listaSemCabecalhoDePilhaNaoEPilha() {
        assertEquals(ricas.pilhas("Choose", List.of(f.urso(50, f.p0, ZoneType.Library), f.p1)), -1);
        assertTrue(saida.isEmpty(), "nao pergunta nada");
    }
}

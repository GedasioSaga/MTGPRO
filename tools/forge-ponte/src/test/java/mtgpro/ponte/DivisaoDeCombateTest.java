package mtgpro.ponte;

import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import forge.game.card.CardView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.DivisaoDeDano;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.TimeUnit;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * A divisao do dano de combate (pergunta {@code divideCombatDamage}): a regra que a resposta da
 * mesa tem de cumprir, o que vai no {@code ask}, a volta {@code assignCombatDamage} e a recusa
 * que mantem a pergunta aberta.
 */
public class DivisaoDeCombateTest {
    private static final List<Par<Long, Integer>> PADRAO = List.of(Par.de(1L, 2), Par.de(2L, 3));

    private static DivisaoDeDano divisao(int dano, boolean comDefensor, boolean qualquerOrdem, boolean letalAntes) {
        return new DivisaoDeDano(9, "Craw Wurm", dano,
                List.of(new DivisaoDeDano.Bloqueador(1, "Grizzly Bears", 2), new DivisaoDeDano.Bloqueador(2, "Hill Giant", 3)),
                comDefensor ? Defensor.jogador(1) : null, comDefensor, false, qualquerOrdem, letalAntes, PADRAO, 0);
    }

    private static List<Par<Long, Integer>> pares(int a, int b) {
        return List.of(Par.de(1L, a), Par.de(2L, b));
    }

    @Test
    public void divisaoQueFechaVale() {
        final DivisaoDeDano d = divisao(6, false, true, true);
        assertNull(DivisaoDeCombate.problema(d, pares(2, 4), 0));
        assertNull(DivisaoDeCombate.problema(d, pares(6, 0), 0), "em qualquer ordem: tudo no primeiro");
        assertNull(DivisaoDeCombate.problema(d, pares(0, 6), 0), "em qualquer ordem: tudo no segundo");
        // Bloqueador ausente da lista = 0.
        assertNull(DivisaoDeCombate.problema(d, List.of(Par.de(2L, 6)), 0));
    }

    @Test
    public void somaErradaEPedacoQueNaoExisteSaoRecusados() {
        final DivisaoDeDano d = divisao(6, false, true, true);
        assertEquals(DivisaoDeCombate.problema(d, pares(2, 3), 0), "a divisão soma 5, e o dano a dividir é 6");
        assertEquals(DivisaoDeCombate.problema(d, pares(4, 4), 0), "a divisão soma 8, e o dano a dividir é 6");
        assertEquals(DivisaoDeCombate.problema(d, List.of(Par.de(77L, 6)), 0), "a carta 77 não está nesta divisão de dano");
        assertEquals(DivisaoDeCombate.problema(d, List.of(Par.de(1L, 3), Par.de(1L, 3)), 0),
                "Grizzly Bears aparece duas vezes na divisão");
        assertEquals(DivisaoDeCombate.problema(d, pares(-1, 7), 0), "dano negativo em Grizzly Bears");
        assertEquals(DivisaoDeCombate.problema(d, pares(2, 4), -1), "dano negativo ao defensor");
        // Borda: lista vazia e nada ao defensor nao fecha o dano.
        assertEquals(DivisaoDeCombate.problema(d, List.of(), 0), "a divisão soma 0, e o dano a dividir é 6");
    }

    @Test
    public void defensorSoComAtropelarEDepoisDoLetal() {
        assertEquals(DivisaoDeCombate.problema(divisao(6, false, true, true), pares(2, 3), 1),
                "sem atropelar, o dano não pode ir ao jogador defensor");
        final DivisaoDeDano atropelar = divisao(7, true, true, true);
        assertNull(DivisaoDeCombate.problema(atropelar, pares(2, 3), 2));
        assertEquals(DivisaoDeCombate.problema(atropelar, pares(1, 3), 3),
                "antes do jogador, Grizzly Bears precisa de dano letal (2)");
        // "Divida como quiser": o defensor recebe sem o letal antes.
        assertNull(DivisaoDeCombate.problema(divisao(7, true, true, false), pares(0, 0), 7));
    }

    @Test
    public void ordemAntigaExigeLetalEmOrdem() {
        final DivisaoDeDano d = divisao(4, false, false, true);
        assertNull(DivisaoDeCombate.problema(d, pares(2, 2), 0));
        assertNull(DivisaoDeCombate.problema(d, pares(4, 0), 0));
        assertEquals(DivisaoDeCombate.problema(d, pares(1, 3), 0),
                "em ordem: Grizzly Bears precisa de dano letal (2) antes de Hill Giant receber dano");
    }

    @Test
    public void letalComToqueMortalEUmEOMortoNaoPedeNada() {
        final Fabrica f = new Fabrica();
        final CardView urso = f.urso(500, f.p1, ZoneType.Battlefield);
        urso.set(TrackableProperty.LethalDamage, 2);
        assertEquals(DivisaoDeCombate.letal(urso, false), 2);
        assertEquals(DivisaoDeCombate.letal(urso, true), 1, "toque mortal: 1 basta (CR 702.2c)");
        urso.set(TrackableProperty.LethalDamage, 0);
        assertEquals(DivisaoDeCombate.letal(urso, true), 0, "ja morto: nada a dar");
    }

    @Test
    public void montarLevaBloqueadoresEmOrdemComLetalEOPadrao() {
        final Fabrica f = new Fabrica();
        final CardView atacante = f.carta(400, "Craw Wurm", f.p0, ZoneType.Battlefield, "4 G G", "Creature Wurm", 16, 6, 4);
        final CardView a = f.urso(401, f.p1, ZoneType.Battlefield);
        a.set(TrackableProperty.LethalDamage, 2);
        final CardView b = f.urso(402, f.p1, ZoneType.Battlefield);
        b.set(TrackableProperty.LethalDamage, 3);
        final Map<CardView, Integer> padrao = GuiPonte.danoPadrao(atacante, List.of(a, b), 6, f.p1);
        final DivisaoDeDano d = DivisaoDeCombate.montar(atacante, List.of(a, b), 6, f.p1, true, padrao, f.assentos()::de);
        assertEquals(d.attacker(), 400);
        assertEquals(d.attackerName(), "Craw Wurm");
        assertEquals(d.damage(), 6);
        assertEquals(d.blockers(), List.of(new DivisaoDeDano.Bloqueador(401, "Grizzly Bears", 2),
                new DivisaoDeDano.Bloqueador(402, "Grizzly Bears", 3)));
        assertNull(d.defender(), "sem atropelar a sobra nao vai ao jogador");
        assertEquals(d.defaultAssignment(), List.of(Par.de(401L, 2), Par.de(402L, 4)));
        assertEquals(d.defaultToDefender(), 0);
        assertTrue(d.anyOrder());
        assertTrue(d.lethalBeforeDefender());
        // O padrao passa pela propria regra.
        assertNull(DivisaoDeCombate.problema(d, d.defaultAssignment(), d.defaultToDefender()));
        final Map<CardView, Integer> volta = DivisaoDeCombate.mapa(List.of(a, b), List.of(Par.de(402L, 6)), 0);
        assertEquals(volta.get(a), Integer.valueOf(0));
        assertEquals(volta.get(b), Integer.valueOf(6));
        assertTrue(!volta.containsKey(null), "nada ao defensor: sem chave null");
        assertEquals(DivisaoDeCombate.mapa(List.of(a, b), pares(2, 3), 1).get(null), Integer.valueOf(1));
    }

    /** O ask sai com o campo novo; a resposta par a par entra, a errada e recusada e a pergunta segue. */
    @Test
    public void perguntaRecusaComMotivoEAceitaADivisao() throws Exception {
        final List<Object> saida = new CopyOnWriteArrayList<>();
        final Perguntas p = new Perguntas(saida::add, 30_000);
        final DivisaoDeDano d = divisao(5, false, true, true);
        final Perguntas.Aberta a = p.abrirDivisaoDeDano(1, "Divida o dano", List.of(Opcao.simples(0, "Distribuição padrão")), 0, d);
        final Quadro.AskDano ask = (Quadro.AskDano) saida.get(0);
        assertEquals(ask.type(), "ask");
        assertEquals(ask.kind(), "divideCombatDamage");
        assertEquals(ask.combatDamage(), d);
        final String linha = Json.linha(ask);
        assertTrue(linha.contains("\"combatDamage\":{\"attacker\":9,\"attackerName\":\"Craw Wurm\",\"damage\":5,"
                + "\"blockers\":[{\"id\":1,\"name\":\"Grizzly Bears\",\"lethal\":2}"), linha);
        assertTrue(linha.contains("\"defaultAssignment\":[[1,2],[2,3]],\"defaultToDefender\":0}"), linha);

        // Um ataque nesta pergunta: recusado pela forma.
        p.entregar(Comando.ler("{\"type\":\"attack\",\"seq\":1,\"assignments\":[]}"));
        assertEquals(((Quadro.Rejeitada) saida.get(1)).message(), "esta pergunta nao e de ataque");

        final CompletableFuture<Comando> esperando = CompletableFuture.supplyAsync(() -> {
            try {
                return a.esperar(() -> false);
            } catch (InterruptedException e) {
                throw new IllegalStateException(e);
            }
        });
        p.entregar(Comando.ler("{\"type\":\"assignCombatDamage\",\"seq\":1,\"assignments\":[[1,2],[2,3]],\"toDefender\":0}"));
        final Comando r = esperando.get(5, TimeUnit.SECONDS);
        assertTrue(r instanceof Comando.DanoDeCombate, String.valueOf(r));
        final Comando.DanoDeCombate dc = (Comando.DanoDeCombate) r;
        assertEquals(dc.pares(), List.of(Par.de(1L, 2), Par.de(2L, 3)));
        assertEquals(dc.defensor(), 0);
        a.fechar();

        // Divisao numa pergunta que nao e de dano: recusada.
        final Perguntas.Aberta outra = p.abrir(1, "x", "priority", List.of(Opcao.simples(0, "Passar")), 0);
        p.entregar(Comando.ler("{\"type\":\"assignCombatDamage\",\"seq\":" + outra.seq() + ",\"assignments\":[]}"));
        final Quadro.Rejeitada recusa = (Quadro.Rejeitada) saida.get(saida.size() - 1);
        assertEquals(recusa.message(), "esta pergunta nao e de divisao de dano de combate");
        outra.fechar();
    }

    /**
     * Fixtures do contrato que o lado Rust tambem le ({@code forge/fio.rs}): o ask com o campo
     * {@code combatDamage} e a resposta {@code assignCombatDamage} (escrita a mao no formato que o
     * Rust manda). A resposta da fixture e uma divisao legal que nao e a padrao.
     */
    @Test
    public void fixturesDoContrato() throws IOException {
        final Path pasta = Path.of("src", "test", "resources", "contrato");
        final DivisaoDeDano d = new DivisaoDeDano(220, "Craw Wurm", 7,
                List.of(new DivisaoDeDano.Bloqueador(221, "Grizzly Bears", 2), new DivisaoDeDano.Bloqueador(222, "Hill Giant", 3)),
                Defensor.jogador(1), true, false, true, true, List.of(Par.de(221L, 2), Par.de(222L, 3)), 2);
        final Quadro.AskDano ask = new Quadro.AskDano(31, 0, "Divida o dano de combate de Craw Wurm (7)",
                Perguntas.TIPO_DIVISAO_DE_DANO, List.of(Opcao.simples(0, "Distribuição padrão")), 600_000, 0, d);
        final JsonElement fixture = JsonParser.parseString(
                Files.readString(pasta.resolve("quadro-ask-dividir-dano.json"), StandardCharsets.UTF_8));
        assertEquals(JsonParser.parseString(Json.linha(ask)), fixture, "o JSON do ask de divisao mudou");

        final String resposta = JsonParser.parseString(
                Files.readString(pasta.resolve("quadro-answer-dividir-dano.json"), StandardCharsets.UTF_8)).toString();
        final Comando c = Comando.ler(resposta);
        assertEquals(c, new Comando.DanoDeCombate(31, List.of(Par.de(221L, 3), Par.de(222L, 3)), 1));
        final Comando.DanoDeCombate dc = (Comando.DanoDeCombate) c;
        assertNull(DivisaoDeCombate.problema(d, dc.pares(), dc.defensor()), "a resposta da fixture e legal");
    }

    @Test
    public void comandoSemToDefenderEZeroEMalformadoEInvalido() {
        final Comando c = Comando.ler("{\"type\":\"assignCombatDamage\",\"seq\":3,\"assignments\":[[7,4]]}");
        assertEquals(c, new Comando.DanoDeCombate(3, new ArrayList<>(List.of(Par.de(7L, 4))), 0));
        assertTrue(Comando.ler("{\"type\":\"assignCombatDamage\",\"seq\":3,\"assignments\":[[7]]}") instanceof Comando.Invalido);
        assertTrue(Comando.ler("{\"type\":\"assignCombatDamage\",\"assignments\":[]}") instanceof Comando.Invalido);
        assertEquals(Comando.seqDe(c), 3);
    }
}

package mtgpro.ponte;

import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Par;
import org.testng.annotations.Test;

import java.util.List;
import java.util.Set;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertTrue;

/** O stdin (Rust para Java): parse puro de cada linha e validacao do {@code start}. */
public class ComandoTest {

    @Test
    public void respostaPorIndiceAceitaAnswerEChoice() {
        assertEquals(Comando.ler("{\"type\":\"answer\",\"seq\":4,\"index\":2}"), new Comando.Resposta(4, 2));
        assertEquals(Comando.ler("{\"type\":\"choice\",\"seq\":4,\"index\":2}"), new Comando.Resposta(4, 2));
    }

    @Test
    public void ataqueEBloqueioParAPar() {
        final Comando a = Comando.ler("{\"type\":\"attack\",\"seq\":9,\"assignments\":"
                + "[[58,{\"Player\":1}],[57,{\"Planeswalker\":90}],[56,{\"Battle\":91}]]}");
        assertEquals(a, new Comando.Ataque(9, List.of(Par.de(58L, Defensor.jogador(1)),
                Par.de(57L, Defensor.planeswalker(90)), Par.de(56L, Defensor.batalha(91)))));
        final Comando b = Comando.ler("{\"type\":\"block\",\"seq\":10,\"assignments\":[[13,82],[14,82]]}");
        assertEquals(b, new Comando.Bloqueio(10, List.of(Par.de(13L, 82L), Par.de(14L, 82L))));
        assertEquals(Comando.seqDe(a), 9);
        assertEquals(Comando.seqDe(b), 10);
        assertEquals(Comando.ler("{\"type\":\"attack\",\"seq\":3,\"assignments\":[]}"), new Comando.Ataque(3, List.of()));
    }

    @Test
    public void concederEArmarParada() {
        assertEquals(Comando.ler("{\"type\":\"concede\"}"), new Comando.Conceder());
        assertEquals(Comando.ler("{\"type\":\"armStop\",\"step\":\"Upkeep\",\"armed\":true}"),
                new Comando.ArmarParada("Upkeep", true));
        assertEquals(Comando.seqDe(new Comando.Conceder()), -1);
    }

    @Test
    public void linhaRuimViraInvalidoSemExcecao() {
        for (String l : List.of("lixo", "[1,2]", "{}", "{\"type\":\"voar\"}", "{\"type\":\"answer\",\"seq\":1}",
                "{\"type\":\"attack\",\"seq\":1,\"assignments\":[[1,{\"Ninguem\":1}]]}")) {
            assertTrue(Comando.ler(l) instanceof Comando.Invalido, l);
        }
    }

    @Test
    public void startCompletoViraPedido() {
        final Comando c = Comando.ler("{\"type\":\"start\",\"format\":\"Commander\",\"seed\":7,\"timeoutMs\":5000,"
                + "\"matchTimeoutS\":120,\"observer\":\"0\",\"seats\":["
                + "{\"name\":\"Você\",\"human\":true,\"cards\":[{\"name\":\"Forest\",\"count\":98},{\"name\":\"Llanowar Elves\"}],"
                + "\"sideboard\":[{\"name\":\"Giant Growth\",\"count\":2}],\"commanders\":[\"Azusa, Lost but Seeking\"]},"
                + "{\"name\":\"IA\",\"human\":false,\"aiProfile\":\"Reckless\",\"cards\":[{\"name\":\"Island\",\"count\":99}],"
                + "\"commanders\":[{\"name\":\"Talrand, Sky Summoner\"}]}]}");
        final PedidoDePartida p = ((Comando.Start) c).pedido();
        assertEquals(p.formato(), "commander");
        assertTrue(p.comandante());
        assertEquals(p.semente(), 7);
        assertEquals(p.prazoRespostaMs(), 5000);
        assertEquals(p.prazoPartidaS(), 120);
        assertEquals(p.observador(), "0");
        assertEquals(p.humanos(), List.of(0));
        assertEquals(p.assentos().get(0).tamanhoDoPrincipal(), 99);
        assertEquals(p.assentos().get(0).reserva().get(0), new PedidoDePartida.Linha("Giant Growth", 2));
        assertEquals(p.assentos().get(1).perfilIa(), "Reckless");
        assertEquals(p.assentos().get(1).comandantes(), List.of("Talrand, Sky Summoner"));
        assertTrue(p.problemas().isEmpty(), p.problemas().toString());
    }

    @Test
    public void startMinimoUsaPadroes() {
        final PedidoDePartida p = ((Comando.Start) Comando.ler("{\"type\":\"start\",\"seats\":["
                + "{\"cards\":[{\"name\":\"Mountain\",\"count\":60}]},{\"cards\":[{\"name\":\"Forest\",\"count\":60}]}]}")).pedido();
        assertEquals(p.formato(), PedidoDePartida.CONSTRUIDO);
        assertEquals(p.prazoRespostaMs(), PedidoDePartida.PRAZO_RESPOSTA_PADRAO_MS);
        assertEquals(p.assentos().get(0).nome(), "Jogador 1");
        assertFalse(p.assentos().get(0).humano());
        assertTrue(p.problemas().isEmpty());
    }

    @Test
    public void problemasDeForma() {
        final PedidoDePartida p = ((Comando.Start) Comando.ler("{\"type\":\"start\",\"format\":\"vintage\",\"timeoutMs\":0,"
                + "\"seats\":[{\"human\":true,\"cards\":[{\"name\":\"Mountain\",\"count\":0}]},"
                + "{\"human\":true,\"cards\":[]},{\"cards\":[{\"name\":\"Forest\",\"count\":60}]}]}")).pedido();
        final String tudo = String.join(" | ", p.problemas());
        assertTrue(tudo.contains("format desconhecido"), tudo);
        assertFalse(tudo.contains("assentos, veio"), "mesa de 3 vale desde a Fase 4: " + tudo);
        assertTrue(tudo.contains("1 assento humano"), tudo);
        assertTrue(tudo.contains("positivos"), tudo);
        assertTrue(tudo.contains("assento 1 sem cartas"), tudo);
        assertTrue(tudo.contains("quantidade invalida"), tudo);
        assertTrue(Comando.ler("{\"type\":\"start\"}") instanceof Comando.Invalido, "start sem seats");
    }

    /** Fase 4: de 2 a 4 assentos; 1 e 5 continuam recusados, com a faixa na mensagem. */
    @Test
    public void mesaDeDoisAQuatroAssentos() {
        final String forest = "{\"cards\":[{\"name\":\"Forest\",\"count\":60}]}";
        for (int n = 1; n <= 5; n++) {
            final PedidoDePartida p = ((Comando.Start) Comando.ler("{\"type\":\"start\",\"seats\":["
                    + String.join(",", java.util.Collections.nCopies(n, forest)) + "]}")).pedido();
            final String tudo = String.join(" | ", p.problemas());
            if (n >= 2 && n <= 4) {
                assertTrue(p.problemas().isEmpty(), n + " assentos: " + tudo);
            } else {
                assertTrue(tudo.contains("de 2 a 4 assentos, veio " + n), n + " assentos: " + tudo);
            }
        }
    }

    /** Commander de 4 com comandante em cada assento passa; um assento sem comandante e recusado. */
    @Test
    public void commanderDeQuatroExigeComandanteEmCadaAssento() {
        final String comCmd = "{\"cards\":[{\"name\":\"Forest\",\"count\":99}],\"commanders\":[\"Titania, Protector of Argoth\"]}";
        final String semCmd = "{\"cards\":[{\"name\":\"Forest\",\"count\":99}]}";
        final PedidoDePartida ok = ((Comando.Start) Comando.ler("{\"type\":\"start\",\"format\":\"commander\",\"seats\":["
                + String.join(",", comCmd, comCmd, comCmd, comCmd) + "]}")).pedido();
        assertTrue(ok.comandante());
        assertTrue(ok.problemas().isEmpty(), ok.problemas().toString());
        final PedidoDePartida falta = ((Comando.Start) Comando.ler("{\"type\":\"start\",\"format\":\"commander\",\"seats\":["
                + String.join(",", comCmd, comCmd, semCmd, comCmd) + "]}")).pedido();
        assertEquals(falta.problemas(), List.of("assento 2 sem comandante num jogo commander"));
    }

    @Test
    public void desconhecidasSemRepeticaoNaOrdem() {
        final PedidoDePartida p = ((Comando.Start) Comando.ler("{\"type\":\"start\",\"format\":\"commander\",\"seats\":["
                + "{\"cards\":[{\"name\":\"Forest\",\"count\":50},{\"name\":\"Carta Falsa\",\"count\":2}],"
                + "\"sideboard\":[{\"name\":\"Outra Falsa\",\"count\":1}],\"commanders\":[\"Comandante Falso\"]},"
                + "{\"cards\":[{\"name\":\"Carta Falsa\",\"count\":4}],\"commanders\":[\"Forest\"]}]}")).pedido();
        final Set<String> conhecidas = Set.of("Forest");
        assertEquals(p.desconhecidas(conhecidas::contains), List.of("Carta Falsa", "Outra Falsa", "Comandante Falso"));
    }
}

package mtgpro.ponte;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import forge.game.card.CardView;
import forge.game.player.PlayerView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableCollection;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.BeforeMethod;
import org.testng.annotations.Test;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertTrue;

/**
 * Cartas que a pergunta mostra e o {@code view} nao tem (EF-CARTAS-FORA-DA-MESA): o grimorio do
 * Demonic Tutor, as cartas olhadas do Commune with Nature, a revelacao do Dark Confidant. Sem a
 * carta inteira no fio a mesa so tinha o nome para desenhar um botao.
 */
public class CartasForaDaMesaTest {
    private static final long PRAZO = 30_000;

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

    /** O {@code tempShowCards} do Forge: durante a busca o dono pode olhar a carta do grimorio. */
    private CardView olhada(CardView c, PlayerView quem) {
        c.set(TrackableProperty.PlayerMayLook, new TrackableCollection<>(quem));
        return c;
    }

    private static List<Long> ids(List<CartaVisao> cartas) {
        final List<Long> out = new ArrayList<>();
        for (CartaVisao c : cartas) {
            out.add(c.id);
        }
        return out;
    }

    @Test
    public void cartaDoGrimorioVaiInteiraEQuemJaEstaNaMesaNao() {
        final CardView buscada = olhada(f.carta(60, "Sol Ring", f.p0, ZoneType.Library, "1", "Artifact", 0, null, null), f.p0);
        final CardView noCampo = f.urso(61, f.p0, ZoneType.Battlefield);
        final CardView noCemiterio = f.urso(62, f.p1, ZoneType.Graveyard);

        final List<CartaVisao> cartas = ricas.cartasForaDaMesa(List.of(buscada, noCampo, noCemiterio, f.p1), List.of());

        assertEquals(ids(cartas), List.of(60L));
        assertEquals(cartas.get(0).name, "Sol Ring");
        assertFalse(cartas.get(0).faceDown, "o Forge mostrou a carta ao dono; nao pode sair redigida");
    }

    @Test
    public void cartasOlhadasDaRevelacaoAdiadaVemJuntoSemRepetir() {
        // Commune with Nature: so a criatura e opcao, mas as cinco foram olhadas.
        final CardView criatura = olhada(f.urso(70, f.p0, ZoneType.Library), f.p0);
        final CardView terreno = olhada(f.carta(71, "Forest", f.p0, ZoneType.Library, "", "Basic Land Forest", 0, null, null), f.p0);

        final List<CartaVisao> cartas = ricas.cartasForaDaMesa(List.of(criatura), List.of(criatura, terreno));

        assertEquals(ids(cartas), List.of(70L, 71L));
    }

    @Test
    public void maoDoOponenteMostradaVaiInteira() {
        // Thoughtseize: a mao do oponente esta no view, mas redigida; na escolha ela foi mostrada.
        final CardView daMaoDele = olhada(f.urso(80, f.p1, ZoneType.Hand), f.p0);
        final CardView daMinhaMao = f.urso(81, f.p0, ZoneType.Hand);

        assertEquals(ids(ricas.cartasForaDaMesa(List.of(daMaoDele, daMinhaMao), List.of())), List.of(80L));
    }

    @Test
    public void revelarMandaOAvisoComAsCartas() {
        final CardView revelada = olhada(f.carta(90, "Lightning Bolt", f.p1, ZoneType.Library, "R", "Instant", 8, null, null), f.p0);

        ricas.revelar("Dark Confidant reveals", List.of(revelada));

        assertEquals(saida.size(), 1, saida.toString());
        final Quadro.Aviso aviso = (Quadro.Aviso) saida.get(0);
        assertTrue(aviso.message().contains("Lightning Bolt"), aviso.message());
        assertEquals(ids(aviso.cards()), List.of(90L));
        assertEquals(aviso.cards().get(0).name, "Lightning Bolt");
    }

    @Test
    public void confirmacaoLevaACartaInteiraEmQualquerZona() {
        // InputConfirm (vigiar, "usar a habilidade de X?"): a carta da pergunta vai no cards mesmo
        // estando no campo; a do grimorio tambem.
        final CardView noCampo = f.urso(61, f.p0, ZoneType.Battlefield);
        final CardView doGrimorio = olhada(f.carta(60, "Sol Ring", f.p0, ZoneType.Library, "1", "Artifact", 0, null, null), f.p0);

        assertEquals(ids(ricas.cartasDaConfirmacao(noCampo)), List.of(61L));
        assertEquals(ids(ricas.cartasDaConfirmacao(doGrimorio)), List.of(60L));
        assertEquals(ricas.cartasDaConfirmacao(doGrimorio).get(0).name, "Sol Ring");
        assertTrue(ricas.cartasDaConfirmacao(null).isEmpty(), "sem carta, sem cards");
    }

    @Test
    public void askComCartasForaDaMesaLevaOCampoCardsEOsOutrosNao() {
        final CardView buscada = olhada(f.carta(60, "Sol Ring", f.p0, ZoneType.Library, "1", "Artifact", 0, null, null), f.p0);
        final List<CartaVisao> cartas = ricas.cartasForaDaMesa(List.of(buscada), List.of());
        final List<Opcao> opcoes = List.of(new Opcao(0, "Sol Ring", List.of(60L), List.of()), Opcao.simples(1, "Nenhum"));

        perguntas.abrirComFaixa(0, "Procure uma carta", "pickOne", opcoes, 1, null, null, cartas);
        perguntas.abrirComFaixa(0, "Sem carta de fora", "pickOne", opcoes, 1, null, null, List.of());

        final JsonObject com = JsonParser.parseString(Json.linha(saida.get(0))).getAsJsonObject();
        assertEquals(com.getAsJsonArray("cards").size(), 1, com.toString());
        assertEquals(com.getAsJsonArray("cards").get(0).getAsJsonObject().get("id").getAsLong(), 60L);
        final JsonObject sem = JsonParser.parseString(Json.linha(saida.get(1))).getAsJsonObject();
        assertFalse(sem.has("cards"), "pergunta de sempre continua sem o campo: " + sem);
        final JsonObject aviso = JsonParser.parseString(Json.linha(new Quadro.Aviso(0, "oi"))).getAsJsonObject();
        assertFalse(aviso.has("cards"), "aviso de sempre continua sem o campo: " + aviso);
    }
}

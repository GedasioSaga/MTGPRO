package mtgpro.ponte;

import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.Test;

import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNotNull;
import static org.testng.Assert.assertTrue;

/**
 * O clique que o proprio Forge recusa ({@code Acao.executar} devolve {@code false}, por exemplo uma
 * ativacao que nao da para pagar). {@code GuiPonte.perguntarEAplicar} fecha a pergunta logo depois
 * e o laco do {@code awaitInput} abre outra, com seq novo. A mesa ja tirou a pergunta da tela ao
 * responder ({@code partida.ts}, {@code answerChoice}) e so mostra {@code rejected} cujo seq e o da
 * pergunta aberta ({@code ForgeMatch.tsx}): um {@code rejected} no seq que fechou some sem aparecer.
 */
public class RecusaDoForgeTest {
    private static final long PRAZO_LONGO = 30_000;
    private static final List<Opcao> DUAS = List.of(Opcao.simples(0, "Passar"), Opcao.simples(1, "Ativar Gilded Lotus"));

    @Test
    public void motivoDaRecusaChegaAoJogadorMesmoComAPerguntaReaberta() {
        final List<Object> saida = new CopyOnWriteArrayList<>();
        final Perguntas p = new Perguntas(saida::add, PRAZO_LONGO);
        final Perguntas.Aberta a = p.abrir(2, "Sua vez de agir", "priority", DUAS, 0);
        // A sequencia de perguntarEAplicar: recusa, fecha, e o awaitInput pergunta de novo.
        GuiPonte.contarRecusa(p, a, "Ativar Gilded Lotus");
        a.fechar();
        final Perguntas.Aberta b = p.abrir(2, "Sua vez de agir", "priority", DUAS, 0);

        Object recusa = null;
        for (Object q : saida) {
            if (q instanceof Quadro.Aviso av && av.message().contains("o Forge recusou: Ativar Gilded Lotus")
                    || q instanceof Quadro.Rejeitada r && r.message().contains("o Forge recusou: Ativar Gilded Lotus")) {
                recusa = q;
            }
        }
        assertNotNull(recusa, "o motivo da recusa saiu no fio: " + saida);
        // Rejected so aparece na mesa com o seq da pergunta aberta (b); o de a ja fechou.
        assertTrue(recusa instanceof Quadro.Aviso
                        || recusa instanceof Quadro.Rejeitada r && r.seq() == b.seq(),
                "a recusa tem de chegar como notice (a pergunta " + a.seq() + " fechou): " + recusa);
        assertEquals(((Quadro.Aviso) recusa).player(), 2, "o aviso vai ao jogador da pergunta");
        b.fechar();
    }
}

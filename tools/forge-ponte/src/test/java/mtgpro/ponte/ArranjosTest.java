package mtgpro.ponte;

import org.testng.annotations.Test;

import java.util.Arrays;
import java.util.List;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/** As contas de dividir e ordenar da Fase 3, sem Forge. */
public class ArranjosTest {
    private static final List<String> DOIS = List.of("Grizzly Bears", "Forge IA");

    @Test
    public void divisaoPadraoDaMinimoEEncheOPrimeiro() {
        // Arc Lightning em dois alvos: 1 em cada, a sobra no primeiro (o padrao do Forge desktop).
        assertEquals(Arranjos.divisaoPadrao(3, 1, new int[] {3, 3}), new int[] {2, 1});
        // Sem minimo (escudos): tudo no primeiro.
        assertEquals(Arranjos.divisaoPadrao(4, 0, new int[] {4, 4, 4}), new int[] {4, 0, 0});
        // Teto por alvo (mana de cores diferentes, 1 de cada): enche respeitando o teto.
        assertEquals(Arranjos.divisaoPadrao(3, 0, new int[] {1, 1, 1, 1, 1}), new int[] {1, 1, 1, 0, 0});
    }

    @Test
    public void divisaoPadraoNasBordas() {
        // Total menor que o numero de alvos com minimo 1: os primeiros ficam com 1, o resto com 0.
        assertEquals(Arranjos.divisaoPadrao(2, 1, new int[] {5, 5, 5}), new int[] {1, 1, 0});
        // Zero, negativo e lista vazia nao quebram.
        assertEquals(Arranjos.divisaoPadrao(0, 1, new int[] {3, 3}), new int[] {0, 0});
        assertEquals(Arranjos.divisaoPadrao(-4, 1, new int[] {3}), new int[] {0});
        assertEquals(Arranjos.divisaoPadrao(3, 1, new int[0]), new int[0]);
        // Tetos que nao comportam o total: a sobra fica sem lugar (o Forge tambem nao fecharia).
        assertEquals(Arranjos.divisaoPadrao(10, 0, new int[] {2, 3}), new int[] {2, 3});
        // Teto negativo vindo do Forge conta como zero.
        assertEquals(Arranjos.divisaoPadrao(2, 0, new int[] {-1, 5}), new int[] {0, 2});
    }

    @Test
    public void divisaoValidaPassa() {
        assertNull(Arranjos.validarDivisao(3, 1, new int[] {3, 3}, DOIS, List.of(1, 2)));
        assertNull(Arranjos.validarDivisao(3, 0, new int[] {3, 3}, DOIS, List.of(0, 3)));
    }

    @Test
    public void divisaoInvalidaDizPorque() {
        assertEquals(Arranjos.validarDivisao(3, 1, new int[] {3, 3}, DOIS, List.of(2, 2)), "a soma tem de dar 3 (deu 4)");
        assertEquals(Arranjos.validarDivisao(3, 1, new int[] {3, 3}, DOIS, List.of(0, 3)),
                "cada alvo recebe pelo menos 1 (Grizzly Bears ficou com 0)");
        assertEquals(Arranjos.validarDivisao(3, 0, new int[] {1, 3}, DOIS, List.of(2, 1)),
                "Grizzly Bears recebe no máximo 1 (veio 2)");
        assertEquals(Arranjos.validarDivisao(3, 0, new int[] {3, 3}, DOIS, List.of(-1, 4)),
                "Grizzly Bears não pode receber quantia negativa");
        assertEquals(Arranjos.validarDivisao(3, 1, new int[] {3, 3}, DOIS, List.of(3)),
                "a divisão tem 2 alvo(s) e vieram 1 quantia(s)");
        assertEquals(Arranjos.validarDivisao(3, 1, new int[] {3, 3}, DOIS, null),
                "a divisão tem 2 alvo(s) e vieram 0 quantia(s)");
        assertTrue(Arranjos.validarDivisao(3, 1, new int[] {3, 3}, DOIS, Arrays.asList(1, null)).contains("negativa"));
        // Soma que estouraria int: conta em long, nao da a volta.
        assertEquals(Arranjos.validarDivisao(3, 0, new int[] {Integer.MAX_VALUE, Integer.MAX_VALUE}, DOIS,
                List.of(Integer.MAX_VALUE, Integer.MAX_VALUE)), "a soma tem de dar 3 (deu 4294967294)");
    }

    @Test
    public void ordemValidaEInvalida() {
        assertNull(Arranjos.validarOrdem(3, false, List.of(2, 0, 1), List.of()));
        assertNull(Arranjos.validarOrdem(3, true, List.of(2), List.of(0, 1)));
        assertNull(Arranjos.validarOrdem(0, false, List.of(), List.of()));
        assertEquals(Arranjos.validarOrdem(3, false, List.of(0, 0, 1), List.of()), "item 0 veio duas vezes");
        assertEquals(Arranjos.validarOrdem(3, false, List.of(0, 1, 3), List.of()), "item 3 não existe (são 3)");
        assertEquals(Arranjos.validarOrdem(3, false, List.of(0, -1, 2), List.of()), "item -1 não existe (são 3)");
        assertEquals(Arranjos.validarOrdem(3, false, List.of(0, 1), List.of()), "faltou ordenar 1 de 3 item(ns)");
        assertEquals(Arranjos.validarOrdem(3, false, List.of(0, 1), List.of(2)), "esta ordem não tem fundo: mande tudo em top");
        assertEquals(Arranjos.validarOrdem(2, true, null, null), "faltou ordenar 2 de 2 item(ns)");
        assertTrue(Arranjos.validarOrdem(2, false, Arrays.asList(0, null), List.of()).contains("não existe"));
    }

    @Test
    public void grimorioPoeTopoMeioEFundo() {
        final List<String> todas = List.of("a", "b", "c", "d", "e");
        final List<String> mexiveis = List.of("a", "b", "c");
        assertEquals(Arranjos.grimorio(todas, mexiveis, List.of("c"), List.of("a", "b")), List.of("c", "d", "e", "a", "b"));
        assertEquals(Arranjos.grimorio(todas, mexiveis, List.of("b", "a", "c"), List.of()), List.of("b", "a", "c", "d", "e"));
        assertEquals(Arranjos.pegar(List.of("x", "y", "z"), List.of(2, 0)), List.of("z", "x"));
    }
}

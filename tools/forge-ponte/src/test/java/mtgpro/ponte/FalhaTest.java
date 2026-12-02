package mtgpro.ponte;

import org.testng.annotations.Test;

import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertTrue;
import static org.testng.Assert.expectThrows;

/**
 * O crash de verdade (arraycopy com length -1 na thread de jogo) tem de chegar ao stderr com o
 * stack trace inteiro, no formato que o {@code mtg-server} sobe para o log ({@link Falha}).
 */
public class FalhaTest {
    private static final int FUNDO = 40;

    /** Afunda {@code n} quadros e quebra como o Forge quebrou: {@code arraycopy: length -1}. */
    private static void afundarEQuebrar(int n) {
        if (n > 0) {
            afundarEQuebrar(n - 1);
            return;
        }
        System.arraycopy(new int[1], 0, new int[1], 0, -1);
    }

    private static String[] linhas(ByteArrayOutputStream bytes) {
        return bytes.toString(StandardCharsets.UTF_8).split("\n");
    }

    @Test
    public void threadQueMorreSaiComOStackTraceInteiroNaMarca() throws Exception {
        final ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        final PrintStream saida = new PrintStream(bytes, true, StandardCharsets.UTF_8);
        final Thread t = new Thread(() -> afundarEQuebrar(FUNDO), "jogo");
        t.setUncaughtExceptionHandler(Falha.manipulador(saida));
        t.start();
        t.join();

        final String[] l = linhas(bytes);
        assertTrue(l[0].startsWith(Falha.MARCA + " a thread jogo morreu: java.lang.ArrayIndexOutOfBoundsException"), l[0]);
        assertTrue(l[0].contains("length -1"), l[0]);
        assertEquals(l[1], "\tat java.base/java.lang.System.arraycopy(Native Method)");
        long nossos = 0;
        for (int i = 1; i < l.length; i++) {
            assertTrue(l[i].startsWith("\t"), "linha sem TAB quebra o bloco no mtg-server: " + l[i]);
            if (l[i].contains("FalhaTest.afundarEQuebrar")) {
                nossos++;
            }
        }
        assertEquals(nossos, FUNDO + 1, "todos os quadros, sem corte");
    }

    /** O caminho da {@code Partida}: a thread de jogo num executor, a falha vem embrulhada. */
    @Test
    public void execucaoEmbrulhadaSaiPelaCausaComCausasEncadeadas() throws Exception {
        final ExecutorService exec = Executors.newSingleThreadExecutor();
        final Future<?> f = exec.submit(() -> {
            try {
                afundarEQuebrar(FUNDO);
            } catch (ArrayIndexOutOfBoundsException e) {
                throw new IllegalStateException("regra do Forge quebrou", e);
            }
        });
        final Exception e = expectThrows(Exception.class, () -> f.get());
        exec.shutdownNow();

        final String texto = Falha.formatar("a thread de jogo morreu", e);
        final String[] l = texto.split("\n");
        assertTrue(l[0].startsWith(Falha.MARCA + " a thread de jogo morreu: java.lang.IllegalStateException: regra do Forge quebrou"), l[0]);
        assertTrue(texto.contains("\n\tCaused by: java.lang.ArrayIndexOutOfBoundsException"), texto);
        assertTrue(!texto.contains("more\n"), "sem o corte ... N more: " + texto);
        long nossos = texto.split("FalhaTest.afundarEQuebrar", -1).length - 1L;
        assertEquals(nossos, FUNDO + 1);
        for (int i = 1; i < l.length; i++) {
            assertTrue(l[i].startsWith("\t"), l[i]);
        }
    }

    @Test
    public void causaEmCicloNaoTravaOFormatador() {
        final RuntimeException a = new RuntimeException("a");
        final RuntimeException b = new RuntimeException("b", a);
        a.initCause(b);
        final String texto = Falha.formatar("teste", a);
        assertTrue(texto.contains("Caused by (ciclo): java.lang.RuntimeException: a"), texto);
    }
}

package mtgpro.ponte;

import java.io.PrintStream;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.Set;
import java.util.concurrent.ExecutionException;

/**
 * O stack trace COMPLETO de quem matou uma thread da ponte, no stderr.
 *
 * <p>Numa partida real o Forge morreu com {@code ArrayIndexOutOfBoundsException} em
 * {@code System.arraycopy} (length -1) e o log do servidor nao trouxe stack trace. Motivos: o
 * {@code mtg-server} mandava o stderr da JVM para o {@code tracing} em {@code debug} (fora do
 * filtro {@code info} padrao); o que morria na {@code ponte-edt} sumia no {@code Future} do
 * {@code submit}; e o {@code printStackTrace} do Java corta os quadros comuns da causa
 * ({@code ... N more}).
 *
 * <p>Formato, que o {@code mtg-server} reconhece ({@code forge::processo}) para subir ao log em
 * {@code error}: a primeira linha comeca com {@link #MARCA}; as demais, todas, com TAB — cada
 * quadro, cada {@code Caused by:} e cada {@code Suppressed:}, sem corte. O bloco sai num
 * {@code print} so: outra thread escrevendo no stderr nao intercala linha no meio dele.
 */
final class Falha {
    /** Comeco da primeira linha do bloco. O {@code mtg-server} depende deste texto. */
    static final String MARCA = "[ponte] FALHA";

    private Falha() { }

    /**
     * Toda thread que morrer com excecao nao tratada (a {@code partida}, a leitora do stdin no
     * {@code main}, a do {@code roteiro}, as do proprio Forge) sai no stderr com o stack trace.
     */
    static void instalar() {
        Thread.setDefaultUncaughtExceptionHandler(manipulador(System.err));
    }

    static Thread.UncaughtExceptionHandler manipulador(PrintStream saida) {
        return (t, e) -> relatar(saida, "a thread " + t.getName() + " morreu", e);
    }

    /** No stderr. {@code ExecutionException} e desembrulhada: a causa e o que morreu. */
    static void relatar(String onde, Throwable e) {
        relatar(System.err, onde, e);
    }

    static void relatar(PrintStream saida, String onde, Throwable e) {
        saida.print(formatar(onde, e));
        saida.flush();
    }

    static String formatar(String onde, Throwable e) {
        final Throwable raiz = e instanceof ExecutionException && e.getCause() != null ? e.getCause() : e;
        final StringBuilder b = new StringBuilder();
        b.append(MARCA).append(' ').append(onde).append(": ").append(raiz).append('\n');
        final Set<Throwable> vistos = Collections.newSetFromMap(new IdentityHashMap<>());
        quadros(b, raiz, "\t", vistos);
        return b.toString();
    }

    /** Quadros de {@code e}, os suprimidos e a cadeia de causas, sem o corte {@code ... N more}. */
    private static void quadros(StringBuilder b, Throwable e, String recuo, Set<Throwable> vistos) {
        vistos.add(e);
        for (StackTraceElement q : e.getStackTrace()) {
            b.append(recuo).append("at ").append(q).append('\n');
        }
        for (Throwable s : e.getSuppressed()) {
            if (vistos.contains(s)) {
                b.append(recuo).append("Suppressed (ciclo): ").append(s).append('\n');
                continue;
            }
            b.append(recuo).append("Suppressed: ").append(s).append('\n');
            quadros(b, s, recuo + "\t", vistos);
        }
        final Throwable causa = e.getCause();
        if (causa == null) {
            return;
        }
        if (vistos.contains(causa)) {
            b.append(recuo).append("Caused by (ciclo): ").append(causa).append('\n');
            return;
        }
        b.append(recuo).append("Caused by: ").append(causa).append('\n');
        quadros(b, causa, recuo, vistos);
    }
}

package mtgpro.ponte;

import java.io.BufferedWriter;
import java.io.IOException;
import java.io.OutputStream;
import java.io.OutputStreamWriter;
import java.io.UncheckedIOException;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.util.function.Consumer;

/**
 * O fio para o Rust: uma mensagem JSON por linha, UTF-8, terminada em {@code '\n'}
 * (nunca {@code println}, que no Windows escreve {@code \r\n}). Um escritor so, com
 * lock: a thread de jogo e a leitora do stdin podem escrever ao mesmo tempo.
 */
public final class Fio {
    private final Writer saida;
    private long linhas;
    private long bytes;
    private volatile Consumer<Object> ouvinte;

    public Fio(OutputStream destino) {
        this.saida = new BufferedWriter(new OutputStreamWriter(destino, StandardCharsets.UTF_8), 1 << 16);
    }

    /**
     * Quem quer ver cada quadro depois de escrito (o {@code --roteiro} faz o papel do Rust
     * assim). Roda dentro do lock: nao pode bloquear.
     */
    public void aoEnviar(Consumer<Object> ouvinte) {
        this.ouvinte = ouvinte;
    }

    public synchronized void enviar(Object quadro) {
        final String texto = Json.linha(quadro);
        try {
            saida.write(texto);
            saida.write('\n');
            saida.flush();
        } catch (IOException e) {
            // Stdout fechado = o Rust foi embora; nao ha a quem avisar.
            throw new UncheckedIOException("fio para o Rust fechado", e);
        }
        linhas++;
        bytes += texto.getBytes(StandardCharsets.UTF_8).length + 1L;
        final Consumer<Object> o = ouvinte;
        if (o != null) {
            o.accept(quadro);
        }
    }

    public synchronized long linhas() {
        return linhas;
    }

    public synchronized long bytes() {
        return bytes;
    }
}

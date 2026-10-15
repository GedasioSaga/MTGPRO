package mtgpro.ponte;

import mtgpro.ponte.modelo.Quadro;

import java.util.function.IntConsumer;

/**
 * O que a leitora do stdin faz com cada {@link Comando} (secao 4.4): {@code start} sobe a
 * partida numa thread propria; respostas vao direto para {@link Perguntas#entregar}, sem
 * passar por nenhuma outra thread. Uma JVM = uma partida.
 */
final class Sessao {
    private final Fio fio;
    private final IntConsumer aoTerminar;
    private volatile Perguntas perguntas;
    private volatile Partida partida;

    /** {@code aoTerminar} recebe o codigo de saida da partida (o modo stdin chama {@code System.exit}). */
    Sessao(Fio fio, IntConsumer aoTerminar) {
        this.fio = fio;
        this.aoTerminar = aoTerminar;
    }

    synchronized void receber(Comando c) {
        if (c instanceof Comando.Start s) {
            iniciar(s.pedido());
        } else if (c instanceof Comando.Resposta || c instanceof Comando.Ataque || c instanceof Comando.Bloqueio
                || c instanceof Comando.Dividir || c instanceof Comando.Ordenar) {
            final Perguntas p = perguntas;
            if (p == null) {
                fio.enviar(new Quadro.Erro("resposta sem partida em andamento"));
            } else {
                p.entregar(c);
            }
        } else if (c instanceof Comando.DanoDeCombate) {
            final Perguntas p = perguntas;
            if (p == null) {
                fio.enviar(new Quadro.Erro("resposta sem partida em andamento"));
            } else {
                p.entregar(c);
            }
        } else if (c instanceof Comando.Conceder) {
            final Partida p = partida;
            if (p != null) {
                p.conceder();
            }
        } else if (c instanceof Comando.ArmarParada a) {
            armarParada(a);
        } else if (c instanceof Comando.Invalido inv) {
            fio.enviar(new Quadro.Erro(inv.motivo()));
        }
    }

    /**
     * Parada por passo da mesa: vale para a pergunta seguinte da partida em andamento. Sem
     * partida, ou com passo que nao existe, so fica no stderr — {@code armStop} nao e resposta
     * de nada e nao derruba a leitora.
     */
    private void armarParada(Comando.ArmarParada a) {
        final Partida p = partida;
        if (p == null) {
            System.err.println("[ponte] armStop " + a.passo() + " sem partida em andamento; ignorado");
            return;
        }
        if (!p.armarParada(a.passo(), a.armada())) {
            System.err.println("[ponte] armStop com passo desconhecido: " + a.passo() + "; ignorado");
        }
    }

    private void iniciar(PedidoDePartida pedido) {
        if (partida != null) {
            fio.enviar(new Quadro.Erro("ja existe uma partida nesta ponte (uma JVM = uma partida)"));
            return;
        }
        final Object recusa = Partida.recusar(pedido);
        if (recusa != null) {
            fio.enviar(recusa);
            return;
        }
        perguntas = new Perguntas(fio::enviar, pedido.prazoRespostaMs());
        partida = new Partida(fio, pedido, perguntas);
        final Partida p = partida;
        final Thread t = new Thread(() -> aoTerminar.accept(p.rodar()), "partida");
        t.setDaemon(true);
        t.start();
    }

    /** EOF do stdin ou fim do roteiro: ninguem mais responde. */
    void encerrar() {
        final Perguntas p = perguntas;
        if (p != null) {
            p.encerrar();
        }
    }

    Partida partida() {
        return partida;
    }
}

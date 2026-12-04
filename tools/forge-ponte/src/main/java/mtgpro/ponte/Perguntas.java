package mtgpro.ponte;

import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Divisao;
import mtgpro.ponte.modelo.DivisaoDeDano;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Ordem;
import mtgpro.ponte.modelo.Pagamento;
import mtgpro.ponte.modelo.Quadro;

import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;

/**
 * Perguntas abertas ao humano e o despacho das respostas por {@code seq} (secao 4.4).
 *
 * <p>Quem pergunta (thread de jogo ou {@code ponte-edt}) chama {@link #abrir} e bloqueia em
 * {@link Aberta#esperar}; quem responde e SO a leitora do stdin, via {@link #entregar}, que
 * poe a resposta direto na fila da pergunta — nunca passa pela {@code ponte-edt}, que pode ser justamente a
 * thread esperando (dialogo aberto de dentro de um clique). Puro: nao toca no Forge.
 *
 * <p>Regras: resposta com {@code seq} que nao esta aberto e ignorada (fica no stderr);
 * indice fora da faixa ou forma errada (ataque numa pergunta que nao e de ataque) vira
 * {@code rejected} e a pergunta continua aberta; o prazo e calculado uma vez, na abertura,
 * e ao estourar vale o padrao seguro com {@code notice}.
 */
public final class Perguntas {
    /** De quanto em quanto tempo quem espera confere se a pergunta perdeu o sentido (fim de jogo). */
    static final long INTERVALO_DE_CONFERENCIA_MS = 100;

    /** Vai para a fila para acordar quem espera sem resposta: conceder, EOF ou fim de jogo. */
    private static final Optional<Comando> SEM_RESPOSTA = Optional.empty();

    public enum Forma { INDICE, ATAQUE, BLOQUEIO, DIVISAO, ORDEM, NUMERO }

    private final Consumer<Object> saida;
    private final long prazoMs;
    private final AtomicLong seqs = new AtomicLong();
    private final Map<Long, Aberta> abertas = new ConcurrentHashMap<>();
    private volatile boolean encerradas;

    public Perguntas(Consumer<Object> saida, long prazoMs) {
        this.saida = saida;
        this.prazoMs = prazoMs;
    }

    public long prazoMs() {
        return prazoMs;
    }

    /** Abre a pergunta e emite o {@code ask}. {@code padrao} e o indice do padrao seguro. */
    public Aberta abrir(int jogador, String prompt, String tipo, List<Opcao> opcoes, int padrao, Forma... extras) {
        return abrirComFaixa(jogador, prompt, tipo, opcoes, padrao, null, null, extras);
    }

    /**
     * Como {@link #abrir}, com a faixa do escolher-varios ({@code pickMany}): quantos itens a resposta
     * pode ter, no {@code min}/{@code max} do {@code ask}. {@code null} = a ponte nao sabe, e o campo
     * nao sai no fio.
     */
    public Aberta abrirComFaixa(int jogador, String prompt, String tipo, List<Opcao> opcoes, int padrao,
                                Integer min, Integer max, Forma... extras) {
        return abrirComFaixa(jogador, prompt, tipo, opcoes, padrao, min, max, List.of(), extras);
    }

    /**
     * Como o de cima, com as cartas que as opcoes tocam e o {@code view} nao tem (o {@code cards}
     * do {@code ask}): a mesa desenha a carta do grimorio, e nao so o nome dela.
     */
    public Aberta abrirComFaixa(int jogador, String prompt, String tipo, List<Opcao> opcoes, int padrao,
                                Integer min, Integer max, List<CartaVisao> cartas, Forma... extras) {
        final long seq = seqs.incrementAndGet();
        final Aberta a = new Aberta(seq, jogador, tipo, opcoes, padrao, extras);
        if (a.aceita(Forma.NUMERO) && min != null && max != null) {
            // Pergunta de numero: o indice vale min + indice ate o max, alem das opcoes de botao.
            a.ultimoIndice = Math.max(a.ultimoIndice, max - min);
        }
        abertas.put(seq, a);
        if (encerradas) {
            a.respostas.offer(SEM_RESPOSTA); // ninguem mais responde: nao adianta perguntar
        } else {
            saida.accept(new Quadro.Ask(seq, jogador, prompt, tipo, opcoes, prazoMs, padrao, min, max, cartas));
        }
        return a;
    }

    /**
     * Como {@link #abrir}, para a divisao de dano de combate: o {@code ask} sai com
     * {@code kind} {@link #TIPO_DIVISAO_DE_DANO} e o campo {@code combatDamage}. Aceita a
     * resposta por indice (as opcoes, como "Distribuicao padrao") e o
     * {@link Comando.DanoDeCombate}.
     */
    public Aberta abrirDivisaoDeDano(int jogador, String prompt, List<Opcao> opcoes, int padrao,
                                     DivisaoDeDano divisao) {
        final long seq = seqs.incrementAndGet();
        final Aberta a = new Aberta(seq, jogador, TIPO_DIVISAO_DE_DANO, opcoes, padrao, new Forma[0]);
        abertas.put(seq, a);
        if (encerradas) {
            a.respostas.offer(SEM_RESPOSTA);
        } else {
            saida.accept(new Quadro.AskDano(seq, jogador, prompt, TIPO_DIVISAO_DE_DANO, opcoes, prazoMs, padrao, divisao));
        }
        return a;
    }

    /**
     * Como {@link #abrir}, com o detalhe das perguntas ricas da Fase 3 no {@code ask}: um
     * {@link Divisao}, {@link Ordem} ou {@link Pagamento} vira o record de {@code ask} com o campo
     * a mais ({@link Quadro.AskDividir}, {@link Quadro.AskOrdenar}, {@link Quadro.AskPagar});
     * {@code null} ou outro tipo sai como o {@link Quadro.Ask} de sempre.
     */
    public Aberta abrirDetalhada(int jogador, String prompt, String tipo, List<Opcao> opcoes, int padrao,
                                 Object detalhe, Forma... extras) {
        final long seq = seqs.incrementAndGet();
        final Aberta a = new Aberta(seq, jogador, tipo, opcoes, padrao, extras);
        abertas.put(seq, a);
        if (encerradas) {
            a.respostas.offer(SEM_RESPOSTA);
        } else {
            saida.accept(quadroComDetalhe(seq, jogador, prompt, tipo, opcoes, padrao, detalhe));
        }
        return a;
    }

    /** O {@code kind} da pergunta de divisao do dano de combate. */
    public static final String TIPO_DIVISAO_DE_DANO = "divideCombatDamage";

    private Object quadroComDetalhe(long seq, int jogador, String prompt, String tipo, List<Opcao> opcoes,
                                    int padrao, Object detalhe) {
        if (detalhe instanceof Divisao d) {
            return new Quadro.AskDividir(seq, jogador, prompt, opcoes, prazoMs, padrao, d);
        }
        if (detalhe instanceof Ordem o) {
            return new Quadro.AskOrdenar(seq, jogador, prompt, opcoes, prazoMs, padrao, o);
        }
        if (detalhe instanceof Pagamento p) {
            return new Quadro.AskPagar(seq, jogador, prompt, opcoes, prazoMs, padrao, p);
        }
        return new Quadro.Ask(seq, jogador, prompt, tipo, opcoes, prazoMs, padrao);
    }

    public void avisar(int jogador, String mensagem) {
        saida.accept(new Quadro.Aviso(jogador, mensagem));
    }

    /** Aviso com as cartas reveladas ou olhadas, para a mesa mostrar. */
    public void avisar(int jogador, String mensagem, List<CartaVisao> cartas) {
        saida.accept(new Quadro.Aviso(jogador, mensagem, cartas));
    }

    /** Chamado pela leitora do stdin. Nunca bloqueia. */
    public void entregar(Comando c) {
        final long seq = Comando.seqDe(c);
        final Aberta a = abertas.get(seq);
        if (a == null) {
            System.err.println("[ponte] resposta para seq " + seq + " ignorada: nao ha pergunta aberta com esse numero");
            return;
        }
        if (c instanceof Comando.Resposta r) {
            if (r.indice() < 0 || r.indice() > a.ultimoIndice) {
                saida.accept(new Quadro.Rejeitada(seq, "indice " + r.indice() + " fora da faixa 0.." + a.ultimoIndice));
                return;
            }
        } else if (c instanceof Comando.Ataque && !a.aceita(Forma.ATAQUE)) {
            saida.accept(new Quadro.Rejeitada(seq, "esta pergunta nao e de ataque"));
            return;
        } else if (c instanceof Comando.Bloqueio && !a.aceita(Forma.BLOQUEIO)) {
            saida.accept(new Quadro.Rejeitada(seq, "esta pergunta nao e de bloqueio"));
            return;
        } else if (c instanceof Comando.DanoDeCombate && !TIPO_DIVISAO_DE_DANO.equals(a.tipo)) {
            saida.accept(new Quadro.Rejeitada(seq, "esta pergunta nao e de divisao de dano de combate"));
            return;
        } else if (c instanceof Comando.Dividir && !a.aceita(Forma.DIVISAO)) {
            saida.accept(new Quadro.Rejeitada(seq, "esta pergunta não é de dividir"));
            return;
        } else if (c instanceof Comando.Ordenar && !a.aceita(Forma.ORDEM)) {
            saida.accept(new Quadro.Rejeitada(seq, "esta pergunta não é de ordenar"));
            return;
        }
        a.respostas.offer(Optional.of(c));
    }

    /**
     * Conceder, EOF ou fim de jogo: toda pergunta aberta (e toda que abrir depois) devolve
     * {@code null} na hora, e cada quem espera aplica o proprio padrao sem esperar o prazo.
     */
    public void encerrar() {
        encerradas = true;
        for (Aberta a : abertas.values()) {
            a.respostas.offer(SEM_RESPOSTA);
        }
    }

    public boolean encerradas() {
        return encerradas;
    }

    public int quantasAbertas() {
        return abertas.size();
    }

    /** Uma pergunta em aberto. */
    public final class Aberta {
        final long seq;
        final int jogador;
        final String tipo;
        final List<Opcao> opcoes;
        final int padrao;
        private final Forma[] extras;
        private final long prazoFinal;
        /*
         * Fila e nao um future unico: com future, a resposta que chegava entre esperar() devolver
         * a anterior e rejeitar() trocar o future batia num future ja completado e sumia, e a
         * pergunta ficava aberta sem ninguem na mesa ate o prazo.
         */
        private final BlockingQueue<Optional<Comando>> respostas = new LinkedBlockingQueue<>();
        private volatile boolean estourou;
        /** O maior indice aceito: o da ultima opcao, ou o de {@link Forma#NUMERO}. */
        private int ultimoIndice;

        private Aberta(long seq, int jogador, String tipo, List<Opcao> opcoes, int padrao, Forma[] extras) {
            this.seq = seq;
            this.jogador = jogador;
            this.tipo = tipo;
            this.opcoes = List.copyOf(opcoes);
            this.padrao = padrao;
            this.extras = extras.clone();
            this.ultimoIndice = this.opcoes.size() - 1;
            this.prazoFinal = System.currentTimeMillis() + prazoMs;
        }

        public long seq() {
            return seq;
        }

        public String tipo() {
            return tipo;
        }

        public List<Opcao> opcoes() {
            return opcoes;
        }

        /** O prazo acabou e a resposta foi o padrao. */
        public boolean estourou() {
            return estourou;
        }

        boolean aceita(Forma f) {
            for (Forma x : extras) {
                if (x == f) {
                    return true;
                }
            }
            return false;
        }

        /**
         * Bloqueia ate a resposta. Devolve o comando recebido; no prazo estourado, a
         * {@link Comando.Resposta} com o padrao (e emite {@code notice}); {@code null} se
         * {@code desistir} virar verdade (a pergunta perdeu o sentido) ou se as perguntas
         * foram encerradas.
         */
        public Comando esperar(BooleanSupplier desistir) throws InterruptedException {
            while (true) {
                if (encerradas || desistir.getAsBoolean()) {
                    return null;
                }
                final long resta = prazoFinal - System.currentTimeMillis();
                if (resta <= 0) {
                    estourou = true;
                    final Opcao o = opcoes.isEmpty() ? null : opcoes.get(Math.max(0, Math.min(padrao, opcoes.size() - 1)));
                    avisar(jogador, "O prazo de resposta acabou; a ponte escolheu sozinha: "
                            + (o == null ? "nada" : o.label()) + ".");
                    return new Comando.Resposta(seq, o == null ? 0 : o.index());
                }
                final Optional<Comando> r = respostas.poll(Math.min(resta, INTERVALO_DE_CONFERENCIA_MS), TimeUnit.MILLISECONDS);
                if (r != null) {
                    return r.orElse(null);
                }
                // nada chegou: confere desistir/encerradas e o prazo na proxima volta
            }
        }

        /**
         * Recusa a resposta recebida e mantem a pergunta aberta, com o mesmo seq e o mesmo prazo.
         * Nao mexe na fila: uma resposta que chegou enquanto a recusada era validada continua
         * nela e e a proxima que {@link #esperar} devolve.
         */
        public void rejeitar(String motivo) {
            saida.accept(new Quadro.Rejeitada(seq, motivo));
        }

        public void fechar() {
            abertas.remove(seq);
        }
    }
}

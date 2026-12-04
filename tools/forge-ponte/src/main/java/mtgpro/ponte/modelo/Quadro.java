package mtgpro.ponte.modelo;

import java.util.List;

/**
 * Linhas do fio Java -> Rust (secao 4.3 do plano). Uma linha JSON por quadro, com
 * {@code type} primeiro. O Rust embrulha {@code init}/{@code events}/{@code done} em
 * {@code ServerFrame} sem reinterpretar, entao {@code view} e {@code events} seguem o
 * contrato de {@code mtg_core::view}; os campos extras (seed, winner, status...) sao
 * informativos e o lado Rust pode ignora-los.
 */
public final class Quadro {
    private Quadro() { }

    public record Ready(String type, String forgeCommit, String forgeCommitReal, int cards,
                        long initMs, String java, long heapMaxMb, String ponte) {
        public Ready(String forgeCommit, String forgeCommitReal, int cards, long initMs,
                     String java, long heapMaxMb, String ponte) {
            this("ready", forgeCommit, forgeCommitReal, cards, initMs, java, heapMaxMb, ponte);
        }
    }

    public record Init(String type, List<String> players, Visao view) {
        public Init(List<String> players, Visao view) {
            this("init", players, view);
        }
    }

    public record Events(String type, List<Evento> events, Visao view) {
        public Events(List<Evento> events, Visao view) {
            this("events", events, view);
        }
    }

    /**
     * {@code summary}: o {@link Resumo} da partida (Laboratorio); {@code null} = o campo nem sai
     * no JSON ({@link mtgpro.ponte.Json}), e os fixtures e o {@code --selftest} de antes nao mudam.
     */
    public record Done(String type, Resultado outcome, int turns, long durationMs,
                       long seed, String winner, String status, Resumo summary) {
        public Done(Resultado outcome, int turns, long durationMs, long seed, String winner, String status) {
            this(outcome, turns, durationMs, seed, winner, status, null);
        }

        public Done(Resultado outcome, int turns, long durationMs, long seed, String winner, String status,
                    Resumo summary) {
            this("done", outcome, turns, durationMs, seed, winner, status, summary);
        }
    }

    public record Erro(String type, String message) {
        public Erro(String message) {
            this("error", message);
        }
    }

    /**
     * {@code start} recusado por carta que o Forge nao conhece. Mesmo {@code type} de
     * {@link Erro} (o Rust le so {@code message}); {@code unknownCards} e a lista crua,
     * para o lobby mostrar quais cartas trocar.
     */
    public record ErroDeBaralho(String type, String message, List<String> unknownCards) {
        public ErroDeBaralho(String message, List<String> unknownCards) {
            this("error", message, List.copyOf(unknownCards));
        }
    }

    /**
     * Pergunta ao assento humano (secao 4.3): vira {@code ServerFrame::Choice}. {@code kind}
     * e informativo ate a Fase 3; {@code defaultIndex} e o que a ponte escolhe sozinha
     * quando {@code timeoutMs} estoura.
     *
     * <p>{@code min}/{@code max}: so no {@code pickMany}, quantos itens a resposta pode ter
     * (a mesa mostra "Escolhidas X de N"). {@code null} quando a ponte nao sabe a faixa, e ai o
     * campo nem sai no JSON ({@link mtgpro.ponte.Json}): as perguntas de sempre nao mudam.
     *
     * <p>{@code cards}: as cartas que as opcoes tocam e o {@code view} nao tem (grimorio do
     * tutor, mao do oponente mostrada, as olhadas de uma revelacao adiada), inteiras, para a mesa
     * desenhar a carta e nao so o nome. Vazio nao sai no JSON.
     */
    public record Ask(String type, long seq, int player, String prompt, String kind,
                      List<Opcao> options, long timeoutMs, int defaultIndex, Integer min, Integer max,
                      List<CartaVisao> cards)
            implements Pergunta {
        public Ask(long seq, int player, String prompt, String kind, List<Opcao> options,
                   long timeoutMs, int defaultIndex) {
            this(seq, player, prompt, kind, options, timeoutMs, defaultIndex, null, null);
        }

        public Ask(long seq, int player, String prompt, String kind, List<Opcao> options,
                   long timeoutMs, int defaultIndex, Integer min, Integer max) {
            this(seq, player, prompt, kind, options, timeoutMs, defaultIndex, min, max, List.of());
        }

        public Ask(long seq, int player, String prompt, String kind, List<Opcao> options,
                   long timeoutMs, int defaultIndex, Integer min, Integer max, List<CartaVisao> cards) {
            this("ask", seq, player, prompt, kind, List.copyOf(options), timeoutMs, defaultIndex, min, max,
                    List.copyOf(cards));
        }
    }

    /**
     * O {@link Ask} da divisao de dano de combate: o mesmo {@code ask}, com {@code kind}
     * {@code divideCombatDamage} e o campo {@code combatDamage}. Tipo proprio para os outros
     * {@code ask} continuarem sem o campo (nem {@code null}) no fio e nas fixtures.
     */
    public record AskDano(String type, long seq, int player, String prompt, String kind,
                          List<Opcao> options, long timeoutMs, int defaultIndex, DivisaoDeDano combatDamage)
            implements Pergunta {
        public AskDano(long seq, int player, String prompt, String kind, List<Opcao> options,
                       long timeoutMs, int defaultIndex, DivisaoDeDano combatDamage) {
            this("ask", seq, player, prompt, kind, List.copyOf(options), timeoutMs, defaultIndex, combatDamage);
        }
    }

    /**
     * O que todo {@code ask} tem, com ou sem detalhe. As perguntas ricas da Fase 3 (dividir,
     * reordenar, pagar com o modo manual) sao {@code ask} com UM campo a mais cada uma; um record
     * por forma, e nao campos nulos no {@link Ask}, porque o Gson daqui escreve nulo explicito
     * ({@code serializeNulls}) e toda pergunta de sempre ganharia tres campos {@code null}.
     */
    public interface Pergunta {
        long seq();

        int player();

        String prompt();

        String kind();

        List<Opcao> options();

        long timeoutMs();

        int defaultIndex();
    }

    /** {@code ask} de dividir quantia ({@code kind} {@code divide}), com o {@link Divisao} em {@code divide}. */
    public record AskDividir(String type, long seq, int player, String prompt, String kind,
                             List<Opcao> options, long timeoutMs, int defaultIndex, Divisao divide) implements Pergunta {
        public AskDividir(long seq, int player, String prompt, List<Opcao> options, long timeoutMs,
                          int defaultIndex, Divisao divide) {
            this("ask", seq, player, prompt, "divide", List.copyOf(options), timeoutMs, defaultIndex, divide);
        }
    }

    /** {@code ask} de reordenar ({@code kind} {@code order}), com o {@link Ordem} em {@code order}. */
    public record AskOrdenar(String type, long seq, int player, String prompt, String kind,
                             List<Opcao> options, long timeoutMs, int defaultIndex, Ordem order) implements Pergunta {
        public AskOrdenar(long seq, int player, String prompt, List<Opcao> options, long timeoutMs,
                          int defaultIndex, Ordem order) {
            this("ask", seq, player, prompt, "order", List.copyOf(options), timeoutMs, defaultIndex, order);
        }
    }

    /** {@code ask} de pagar mana ({@code kind} {@code payMana}), com o {@link Pagamento} em {@code mana}. */
    public record AskPagar(String type, long seq, int player, String prompt, String kind,
                           List<Opcao> options, long timeoutMs, int defaultIndex, Pagamento mana) implements Pergunta {
        public AskPagar(long seq, int player, String prompt, List<Opcao> options, long timeoutMs,
                        int defaultIndex, Pagamento mana) {
            this("ask", seq, player, prompt, "payMana", List.copyOf(options), timeoutMs, defaultIndex, mana);
        }
    }

    /** Resposta recusada; a pergunta {@code seq} continua aberta ({@code ServerFrame::Rejected}). */
    public record Rejeitada(String type, long seq, String message) {
        public Rejeitada(long seq, String message) {
            this("rejected", seq, message);
        }
    }

    /**
     * Aviso sem pergunta ({@code ServerFrame::Notice}): prazo estourado, primitiva sem traducao,
     * revelacao. {@code cards}: as cartas reveladas ou
     * olhadas (Dark Confidant, Telepathy), inteiras, para a mesa mostrar e nao so listar nomes.
     * Vazio nao sai no JSON.
     */
    public record Aviso(String type, int player, String message, List<CartaVisao> cards) {
        public Aviso(int player, String message) {
            this(player, message, List.of());
        }

        public Aviso(int player, String message, List<CartaVisao> cards) {
            this("notice", player, message, List.copyOf(cards));
        }
    }
}

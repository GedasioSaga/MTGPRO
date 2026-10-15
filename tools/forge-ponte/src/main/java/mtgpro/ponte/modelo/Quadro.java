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

    public record Done(String type, Resultado outcome, int turns, long durationMs,
                       long seed, String winner, String status) {
        public Done(Resultado outcome, int turns, long durationMs, long seed, String winner, String status) {
            this("done", outcome, turns, durationMs, seed, winner, status);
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
     */
    public record Ask(String type, long seq, int player, String prompt, String kind,
                      List<Opcao> options, long timeoutMs, int defaultIndex) {
        public Ask(long seq, int player, String prompt, String kind, List<Opcao> options,
                   long timeoutMs, int defaultIndex) {
            this("ask", seq, player, prompt, kind, List.copyOf(options), timeoutMs, defaultIndex);
        }
    }

    /**
     * O {@link Ask} da divisao de dano de combate: o mesmo {@code ask}, com {@code kind}
     * {@code divideCombatDamage} e o campo {@code combatDamage}. Tipo proprio para os outros
     * {@code ask} continuarem sem o campo (nem {@code null}) no fio e nas fixtures.
     */
    public record AskDano(String type, long seq, int player, String prompt, String kind,
                          List<Opcao> options, long timeoutMs, int defaultIndex, DivisaoDeDano combatDamage) {
        public AskDano(long seq, int player, String prompt, String kind, List<Opcao> options,
                       long timeoutMs, int defaultIndex, DivisaoDeDano combatDamage) {
            this("ask", seq, player, prompt, kind, List.copyOf(options), timeoutMs, defaultIndex, combatDamage);
        }

        /** A mesma pergunta sem o campo novo, para quem so le {@link Ask} (o {@code --roteiro}). */
        public Ask comoAsk() {
            return new Ask(type, seq, player, prompt, kind, options, timeoutMs, defaultIndex);
        }
    }

    /** Resposta recusada; a pergunta {@code seq} continua aberta ({@code ServerFrame::Rejected}). */
    public record Rejeitada(String type, long seq, String message) {
        public Rejeitada(long seq, String message) {
            this("rejected", seq, message);
        }
    }

    /** Aviso sem pergunta ({@code ServerFrame::Notice}): prazo estourado, primitiva sem traducao. */
    public record Aviso(String type, int player, String message) {
        public Aviso(int player, String message) {
            this("notice", player, message);
        }
    }
}

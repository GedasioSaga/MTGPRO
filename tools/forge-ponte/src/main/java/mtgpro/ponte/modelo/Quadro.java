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
}

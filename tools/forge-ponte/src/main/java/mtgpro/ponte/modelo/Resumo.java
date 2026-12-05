package mtgpro.ponte.modelo;

import java.util.List;
import java.util.Map;

/**
 * Resumo de uma partida, no campo {@code summary} do quadro {@code done} (Laboratorio: N partidas
 * IA x IA e as estatisticas por baralho). Quem monta e o {@link mtgpro.ponte.ResumoDePartida}.
 *
 * <p>{@code winnerSeat}: indice do assento (0-based, na ordem do {@code start}); {@code null} em
 * empate ou prazo. {@code turns}: turno global do Forge (o mesmo do {@code done}). {@code rounds}:
 * a volta da mesa, o maior numero de turnos proprios de um assento (segue contando depois que o
 * primeiro jogador sai).
 */
public record Resumo(Integer winnerSeat, int turns, int rounds, List<Assento> seats) {

    /**
     * Um assento. {@code lossReason}: {@code life}, {@code poison}, {@code commanderDamage},
     * {@code emptyLibrary}, {@code conceded} ou {@code other}; {@code null} para quem nao perdeu.
     * {@code landsByTurn}: terrenos no campo no fim de cada turno PROPRIO do jogador.
     * {@code commanderCastTurns}: turnos globais em que o comandante foi conjurado, em ordem.
     * {@code drawn}: compras depois da mao inicial (nao conta a mao nem os mulligans);
     * {@code damageDealt}: dano causado a OUTROS jogadores por fontes que ele controlava.
     * Nomes de carta de duas faces saem como "Frente // Verso" (o nome do catalogo).
     * {@code lossRound}: a volta da mesa ({@code rounds}) em que o jogador perdeu; {@code null} para
     * quem nao perdeu. Nao sai de {@code landsByTurn}: quem morre antes de fechar o proprio turno
     * na volta k tem k-1 entradas la.
     * {@code aiUnplayable}: cartas do baralho que a IA do Forge nunca joga ({@code AI:RemoveDeck:All}
     * no script: o {@code AiController} tira as magicas e habilidades delas da lista de jogadas).
     * {@code firstSeen}: carta -> o turno PROPRIO do jogador em que ela chegou a mao pela primeira
     * vez por compra; {@code 0} = mao inicial. Tutor nao conta, como em {@code drawn}.
     */
    public record Assento(int seat, String name, boolean won, String lossReason, int finalLife,
                          int mulligans, List<String> openingHand, int landsInOpeningHand,
                          List<Integer> landsByTurn, List<Integer> commanderCastTurns,
                          Map<String, Integer> drawn, Map<String, Integer> cast,
                          Map<String, Integer> landsPlayed, int damageDealt, Integer lossRound,
                          List<String> aiUnplayable, Map<String, Integer> firstSeen) {
        public Assento {
            openingHand = List.copyOf(openingHand);
            landsByTurn = List.copyOf(landsByTurn);
            commanderCastTurns = List.copyOf(commanderCastTurns);
            aiUnplayable = List.copyOf(aiUnplayable);
        }
    }

    public Resumo {
        seats = List.copyOf(seats);
    }
}

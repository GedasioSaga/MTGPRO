package mtgpro.ponte;

import forge.game.player.GameLossReason;
import mtgpro.ponte.modelo.Resumo;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.function.IntFunction;
import java.util.function.IntUnaryOperator;

/**
 * A agregacao do {@link Resumo}, sem o Forge: recebe fatos ja traduzidos para assento e nome
 * ("o assento 2 comprou Sol Ring") e conta. Quem le o {@code EventBus} e traduz e o
 * {@link ColetorDeResumo}; aqui fica o que da para testar com eventos sinteticos.
 *
 * <p>Assento fora da mesa ({@code -1} ou alem do ultimo) e ignorado: o resumo nunca derruba a
 * partida. Compras antes do 1o turno (a mao inicial e os mulligans) nao contam em {@code drawn}.
 */
public final class ResumoDePartida {
    private final List<String> nomes;
    private final List<Jogador> jogadores = new ArrayList<>();
    private int turno;
    private int rodadas;
    private boolean comecou;

    /** O que se sabe de um assento ate agora. */
    private static final class Jogador {
        int mulligans;
        List<String> maoInicial = List.of();
        int terrenosNaMao;
        final List<Integer> terrenosPorTurno = new ArrayList<>();
        final List<Integer> turnosDoComandante = new ArrayList<>();
        final Map<String, Integer> compradas = new TreeMap<>();
        final Map<String, Integer> conjuradas = new TreeMap<>();
        final Map<String, Integer> terrenosJogados = new TreeMap<>();
        final Set<String> iaNaoJoga = new TreeSet<>();
        /** Carta -> turno proprio em que chegou a mao pela 1a vez; 0 = mao inicial. */
        final Map<String, Integer> vistaNoTurno = new TreeMap<>();
        int dano;
        int turnosProprios;
        /** A volta da mesa quando o jogador perdeu; {@code null} = nao perdeu (ate agora). */
        Integer voltaDaDerrota;
    }

    public ResumoDePartida(List<String> nomes) {
        this.nomes = List.copyOf(nomes);
        for (int i = 0; i < nomes.size(); i++) {
            jogadores.add(new Jogador());
        }
    }

    private Jogador de(int assento) {
        return assento >= 0 && assento < jogadores.size() ? jogadores.get(assento) : null;
    }

    public void mulligan(int assento) {
        final Jogador j = de(assento);
        if (j != null) {
            j.mulligans++;
        }
    }

    /** A mao com que o jogador comecou (depois dos mulligans) e quantos terrenos ela tem. */
    public void maoInicial(int assento, List<String> cartas, int terrenos) {
        final Jogador j = de(assento);
        if (j != null) {
            j.maoInicial = List.copyOf(cartas);
            j.terrenosNaMao = terrenos;
            for (String carta : cartas) {
                j.vistaNoTurno.putIfAbsent(carta, 0);
            }
        }
    }

    /** Carta do baralho do {@code assento} que a IA do Forge nunca joga ({@code AI:RemoveDeck:All}). */
    public void iaNaoJoga(int assento, String carta) {
        final Jogador j = de(assento);
        if (j != null) {
            j.iaNaoJoga.add(carta);
        }
    }

    /** {@code turno} e o global do Forge; a 1a chamada liga a contagem de compras. */
    public void inicioDeTurno(int turno, int assento) {
        this.turno = turno;
        comecou = true;
        // A volta e o maior numero de turnos proprios de um assento, e nao os turnos de quem
        // comecou: o Forge nao da mais turno a quem perdeu, e em Commander o primeiro a jogar
        // costuma sair antes do fim, o que congelaria a contagem.
        final Jogador j = de(assento);
        if (j != null) {
            j.turnosProprios++;
            rodadas = Math.max(rodadas, j.turnosProprios);
        }
    }

    /** Fim de um turno do proprio {@code assento}, com os terrenos que ele controla no campo. */
    public void fimDeTurno(int assento, int terrenosNoCampo) {
        final Jogador j = de(assento);
        if (j != null) {
            j.terrenosPorTurno.add(terrenosNoCampo);
        }
    }

    /**
     * O assento acabou de perder: guarda a volta de agora. Vale a primeira chamada. Os turnos
     * proprios nao servem para isso: quem morre antes de fechar o proprio turno na volta k teria
     * k-1 entradas em {@code landsByTurn} e pareceria ter saido uma volta antes.
     */
    public void perdeu(int assento) {
        final Jogador j = de(assento);
        if (j != null && j.voltaDaDerrota == null) {
            j.voltaDaDerrota = Math.max(1, rodadas);
        }
    }

    public void comprou(int assento, String carta) {
        final Jogador j = de(assento);
        if (j != null && comecou) {
            j.compradas.merge(carta, 1, Integer::sum);
            // Compra fora do proprio turno antes do 1o turno dele ainda e "turno 1", nao mao inicial.
            j.vistaNoTurno.putIfAbsent(carta, Math.max(1, j.turnosProprios));
        }
    }

    /** Magica conjurada (nao copia, nao habilidade); {@code comandante}: guarda o turno global. */
    public void conjurou(int assento, String carta, boolean comandante) {
        final Jogador j = de(assento);
        if (j == null) {
            return;
        }
        j.conjuradas.merge(carta, 1, Integer::sum);
        if (comandante) {
            j.turnosDoComandante.add(turno);
        }
    }

    public void jogouTerreno(int assento, String carta) {
        final Jogador j = de(assento);
        if (j != null) {
            j.terrenosJogados.merge(carta, 1, Integer::sum);
        }
    }

    /** Dano a jogador: conta para quem controla a fonte, e so se o alvo for outro jogador. */
    public void dano(int deAssento, int paraAssento, int quantia) {
        final Jogador j = de(deAssento);
        if (j != null && deAssento != paraAssento && quantia > 0) {
            j.dano += quantia;
        }
    }

    public int turno() {
        return turno;
    }

    /**
     * O resumo final. {@code vencedor}: assento ou {@code null} (empate/prazo); {@code motivo}:
     * por que o assento perdeu ({@code null} = nao perdeu); {@code vida}: a vida no fim.
     */
    public Resumo fechar(Integer vencedor, int turnos, IntFunction<GameLossReason> motivo, IntUnaryOperator vida) {
        final List<Resumo.Assento> saida = new ArrayList<>();
        for (int a = 0; a < jogadores.size(); a++) {
            final Jogador j = jogadores.get(a);
            final boolean venceu = vencedor != null && vencedor == a;
            saida.add(new Resumo.Assento(a, nomes.get(a), venceu, venceu ? null : codigo(motivo.apply(a)),
                    vida.applyAsInt(a), j.mulligans, j.maoInicial, j.terrenosNaMao, j.terrenosPorTurno,
                    j.turnosDoComandante, fixo(j.compradas), fixo(j.conjuradas), fixo(j.terrenosJogados), j.dano,
                    venceu ? null : j.voltaDaDerrota, List.copyOf(j.iaNaoJoga), fixo(j.vistaNoTurno)));
        }
        return new Resumo(vencedor, turnos, rodadas, saida);
    }

    private static Map<String, Integer> fixo(Map<String, Integer> m) {
        return Collections.unmodifiableMap(new TreeMap<>(m));
    }

    /** O {@code GameLossReason} do Forge no codigo do resumo; {@code null} = nao perdeu. */
    public static String codigo(GameLossReason r) {
        if (r == null) {
            return null;
        }
        switch (r) {
            case LifeReachedZero: return "life";
            case Poisoned: return "poison";
            case CommanderDamage: return "commanderDamage";
            case Milled: return "emptyLibrary";
            case Conceded: return "conceded";
            default: return "other";
        }
    }
}

package mtgpro.ponte;

import forge.game.Game;
import forge.game.player.Player;
import forge.game.player.PlayerView;
import forge.game.player.RegisteredPlayer;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Tabela "jogador do Forge -> assento do lobby" (secao 5.1 do plano).
 *
 * <p>O {@code PlayerId} do nosso lado e o indice do assento, nao a ordem do Forge:
 * {@code HostedMatch} reordena humanos para a frente. Toda traducao de jogador passa
 * por aqui (view, eventos, resultado).
 */
public final class Assentos {
    /** id do {@code PlayerView} -> assento. */
    private final Map<Integer, Integer> porIdDoForge;
    private final Map<RegisteredPlayer, Integer> porRegistro;
    private final List<String> nomes;

    private Assentos(Map<Integer, Integer> porIdDoForge, Map<RegisteredPlayer, Integer> porRegistro, List<String> nomes) {
        this.porIdDoForge = porIdDoForge;
        this.porRegistro = porRegistro;
        this.nomes = nomes;
    }

    /**
     * Monta a tabela a partir do jogo ja criado. {@code ordem} e a lista de
     * {@code RegisteredPlayer} na ordem dos assentos do lobby; {@code nomes} o nome de cada um.
     */
    public static Assentos deJogo(Game jogo, List<RegisteredPlayer> ordem, List<String> nomes) {
        final Map<Integer, Integer> porId = new HashMap<>();
        final Map<RegisteredPlayer, Integer> porReg = new HashMap<>();
        for (int i = 0; i < ordem.size(); i++) {
            porReg.put(ordem.get(i), i);
        }
        for (Player p : jogo.getPlayers()) {
            final Integer assento = porReg.get(p.getRegisteredPlayer());
            if (assento == null) {
                throw new IllegalStateException("jogador do Forge sem assento: " + p.getName());
            }
            porId.put(p.getView().getId(), assento);
        }
        return new Assentos(porId, porReg, List.copyOf(nomes));
    }

    /** Para teste: id do {@code PlayerView} -> assento, sem {@code Game}. */
    public static Assentos dePares(Map<Integer, Integer> idParaAssento, List<String> nomes) {
        return new Assentos(new HashMap<>(idParaAssento), new HashMap<>(), List.copyOf(nomes));
    }

    /** Assento do jogador; -1 se ele nao for da mesa (nao deveria acontecer). */
    public int de(PlayerView p) {
        if (p == null) {
            return -1;
        }
        return porIdDoForge.getOrDefault(p.getId(), -1);
    }

    public int de(RegisteredPlayer rp) {
        return rp == null ? -1 : porRegistro.getOrDefault(rp, -1);
    }

    public int quantos() {
        return nomes.size();
    }

    public List<String> nomes() {
        return nomes;
    }

    /** Os {@code PlayerView} em ordem de assento (quem nao tem assento fica de fora). */
    public List<PlayerView> ordenar(Iterable<PlayerView> jogadores) {
        final List<PlayerView> lista = new ArrayList<>(Collections.nCopies(quantos(), (PlayerView) null));
        for (PlayerView p : jogadores) {
            final int a = de(p);
            if (a >= 0 && a < lista.size()) {
                lista.set(a, p);
            }
        }
        lista.removeIf(java.util.Objects::isNull);
        return lista;
    }
}

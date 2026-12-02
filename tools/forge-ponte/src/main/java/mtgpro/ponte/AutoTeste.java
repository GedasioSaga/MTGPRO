package mtgpro.ponte;

import forge.LobbyPlayer;
import forge.deck.Deck;
import forge.game.Game;
import forge.game.GameEndReason;
import forge.game.GameOutcome;
import forge.game.GameRules;
import forge.game.GameType;
import forge.game.Match;
import forge.game.player.RegisteredPlayer;
import forge.player.GamePlayerUtil;
import forge.util.MyRandom;
import mtgpro.ponte.modelo.Quadro;
import mtgpro.ponte.modelo.Resultado;

import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import java.util.Random;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

/**
 * {@code --selftest}: uma partida IA x IA do comeco ao fim, emitindo {@code init},
 * {@code events} e {@code done} no fio. Receita do {@code SimulateMatch.simulateSingleMatch}
 * do Forge ({@code Match}, {@code createGame}, {@code setNoGUIUser}, {@code startGame}),
 * que mora no modulo Swing e por isso nao e usado direto.
 *
 * <p>Os dois baralhos sao os da Fase 0 (so cartas basicas e comuns), com nome acentuado
 * de proposito: o fio precisa provar UTF-8 em nome de jogador.
 */
final class AutoTeste {
    static final String NOME_VERMELHO = "Vermelho Ágil";
    static final String NOME_VERDE = "Verde Robusto";
    private static final String PERFIL_IA = "Default";

    private AutoTeste() { }

    /** Roda a partida e devolve o codigo de saida do processo (0 = terminou com resultado). */
    static int rodar(Fio fio, long semente, Observador observador, int prazoS) {
        MyRandom.setRandom(new Random(semente));
        final GameRules regras = new GameRules(GameType.Constructed);
        regras.setAppliedVariants(EnumSet.of(GameType.Constructed));
        regras.setSimTimeout(prazoS);

        final List<String> nomes = List.of(NOME_VERMELHO, NOME_VERDE);
        final List<RegisteredPlayer> ordem = new ArrayList<>();
        ordem.add(jogadorIa(baralhoVermelho(), NOME_VERMELHO, 0));
        ordem.add(jogadorIa(baralhoVerde(), NOME_VERDE, 1));
        final Match partida = new Match(regras, ordem, "MTGPRO autoteste");

        final long t0 = System.currentTimeMillis();
        final Game jogo = partida.createGame();
        jogo.setNoGUIUser();
        final Assentos assentos = Assentos.deJogo(jogo, ordem, nomes);
        final Tradutor tradutor = new Tradutor(assentos, observador, Partida.motivosDaDerrota(jogo, assentos))
                .comCartasDe(jogo);
        final OuvinteDePartida ouvinte = new OuvinteDePartida(tradutor, fio, jogo.getView(), nomes);
        jogo.subscribeToEvents(ouvinte);

        final ExecutorService exec = Executors.newSingleThreadExecutor(r -> new Thread(r, "jogo"));
        final Future<?> f = exec.submit(() -> partida.startGame(jogo));
        String status = "ok";
        try {
            f.get(prazoS, TimeUnit.SECONDS);
        } catch (TimeoutException e) {
            status = "prazo";
            f.cancel(true);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            status = "interrompido";
        } catch (Exception e) {
            status = "erro: " + e.getCause();
            Falha.relatar("a thread de jogo morreu", e);
        }
        exec.shutdownNow();
        if (!jogo.isGameOver()) {
            jogo.setGameOver(GameEndReason.Draw);
        }
        ouvinte.descarregar();
        if (ouvinte.falhas() > 0 && "ok".equals(status)) {
            status = "falhas de traducao: " + ouvinte.falhas() + " (1a: " + ouvinte.primeiraFalha() + ")";
        }

        final GameOutcome o = jogo.getOutcome();
        final LobbyPlayer vencedor = o == null || o.isDraw() ? null : o.getWinningLobbyPlayer();
        final Resultado resultado = o == null || o.isDraw() || o.getWinningPlayer() == null
                ? Resultado.EMPATE : Resultado.vencedor(assentos.de(o.getWinningPlayer()));
        fio.enviar(new Quadro.Done(resultado, jogo.getPhaseHandler().getTurn(),
                System.currentTimeMillis() - t0, semente,
                vencedor == null ? null : vencedor.getName(), status));
        System.err.println("[ponte] autoteste: eventos do Forge=" + ouvinte.eventosDoForge()
                + " nossos=" + ouvinte.eventosNossos() + " quadros events=" + ouvinte.quadros()
                + " linhas=" + fio.linhas() + " bytes=" + fio.bytes());
        return "ok".equals(status) ? 0 : 1;
    }

    private static RegisteredPlayer jogadorIa(Deck d, String nome, int avatar) {
        final RegisteredPlayer rp = new RegisteredPlayer(d);
        rp.setPlayer(GamePlayerUtil.createAiPlayer(nome, avatar, PERFIL_IA));
        return rp;
    }

    private static Deck baralhoVermelho() {
        final Deck d = new Deck(NOME_VERMELHO);
        d.getMain().add("Mountain", 24);
        d.getMain().add("Raging Goblin", 4);
        d.getMain().add("Goblin Piker", 4);
        d.getMain().add("Gray Ogre", 4);
        d.getMain().add("Hill Giant", 4);
        d.getMain().add("Canyon Minotaur", 4);
        d.getMain().add("Fire Elemental", 4);
        d.getMain().add("Lightning Bolt", 4);
        d.getMain().add("Shock", 4);
        d.getMain().add("Lava Axe", 4);
        return d;
    }

    private static Deck baralhoVerde() {
        final Deck d = new Deck(NOME_VERDE);
        d.getMain().add("Forest", 24);
        d.getMain().add("Llanowar Elves", 4);
        d.getMain().add("Grizzly Bears", 4);
        d.getMain().add("Runeclaw Bear", 4);
        d.getMain().add("Centaur Courser", 4);
        d.getMain().add("Trained Armodon", 4);
        d.getMain().add("Giant Spider", 4);
        d.getMain().add("Craw Wurm", 4);
        d.getMain().add("Giant Growth", 4);
        d.getMain().add("Rabid Bite", 4);
        return d;
    }
}

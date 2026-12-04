package mtgpro.ponte;

import com.google.common.eventbus.Subscribe;
import forge.card.CardType;
import forge.card.ColorSet;
import forge.card.MagicColor;
import forge.deck.Deck;
import forge.game.Game;
import forge.game.GameEndReason;
import forge.game.GameRules;
import forge.game.GameType;
import forge.game.Match;
import forge.game.card.CardView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventCardChangeZone;
import forge.game.event.GameEventSpellAbilityCast;
import forge.game.event.GameEventSpellResolved;
import forge.game.player.RegisteredPlayer;
import forge.game.spellability.SpellAbility;
import forge.game.spellability.SpellAbilityStackInstance;
import forge.game.spellability.SpellAbilityView;
import forge.game.zone.ZoneType;
import forge.item.PaperCard;
import forge.player.GamePlayerUtil;
import forge.util.MyRandom;

import java.util.ArrayList;
import java.util.EnumSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.Set;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.stream.Collectors;

/**
 * {@code --fumaca SEGUNDOS} do {@code --validar}: partidas IA x IA com as cartas novas aceitas
 * (e so terrenos basicos, para a culpa de uma excecao cair numa carta nova), semente fixa,
 * ate todas as cartas terem sido jogadas ou o prazo acabar. A carta que lancar excecao na
 * partida sai do baralho e a partida seguinte roda sem ela. Pega script que passa na checagem
 * estatica e quebra quando resolve ({@code Number$} invalido, parametro que so e lido no efeito).
 */
final class Fumaca {
    private static final String PERFIL_IA = "Default";
    private static final int CARTAS_NO_BARALHO = 23;
    private static final int TERRENOS_NO_BARALHO = 17;
    private static final int COPIAS_MAX = 4;
    private static final int TERRENOS_DA_MENTIRA = 20;

    /** O que vai no JSON do {@code --validar}. {@code status}: ok, prazo, sem-cartas ou "excecao sem culpada: ...". */
    record Resumo(int segundos, long semente, int partidas, int turnos, long ms, int excecoes, List<String> jogadas,
            String status) { }

    /** O resumo e, por nome de carta, o motivo da recusa. */
    record Saida(Resumo resumo, Map<String, String> culpadas) { }

    private record Rodada(int turnos, Set<String> jogadas, Throwable excecao, String culpada, boolean estourou) { }

    private Fumaca() { }

    /** Partida montada e nunca comecada: o dono das cartas que o {@code --validar} cria. */
    static Game jogoDeMentira() {
        final GameRules regras = new GameRules(GameType.Constructed);
        regras.setAppliedVariants(EnumSet.of(GameType.Constructed));
        final List<RegisteredPlayer> jogadores = List.of(
                jogador(soTerrenos("Forest"), "Validador A", 0),
                jogador(soTerrenos("Island"), "Validador B", 1));
        return new Match(regras, jogadores, "MTGPRO validar").createGame();
    }

    static Saida rodar(List<PaperCard> cartas, long semente, int segundos) {
        final long t0 = System.currentTimeMillis();
        final long fim = t0 + segundos * 1000L;
        final List<PaperCard> baralho = new ArrayList<>();
        for (PaperCard pc : cartas) {
            if (cabeNoBaralho(pc.getRules().getType())) {
                baralho.add(pc);
            }
        }
        final Set<String> jogadas = new LinkedHashSet<>();
        final Map<String, String> culpadas = new LinkedHashMap<>();
        int partidas = 0;
        int turnos = 0;
        int excecoes = 0;
        String status = baralho.isEmpty() ? "sem-cartas" : "ok";
        while (!baralho.isEmpty() && System.currentTimeMillis() < fim && !jogadas.containsAll(nomes(baralho))) {
            final Rodada r = jogar(baralho, semente + partidas, fim - System.currentTimeMillis());
            partidas++;
            turnos += r.turnos;
            jogadas.addAll(r.jogadas);
            if (r.excecao != null) {
                excecoes++;
                if (r.culpada == null) {
                    status = "excecao sem culpada: " + Validar.causa(r.excecao);
                    break;
                }
                culpadas.put(r.culpada, "excecao na partida de fumaca: " + Validar.causa(r.excecao));
                baralho.removeIf(pc -> pc.getName().equals(r.culpada));
                jogadas.remove(r.culpada);
                status = baralho.isEmpty() ? "sem-cartas" : "ok";
                continue;
            }
            if (r.estourou) {
                status = "prazo";
                break;
            }
        }
        final long ms = System.currentTimeMillis() - t0;
        System.err.println("[ponte] fumaca: partidas=" + partidas + " turnos=" + turnos + " ms=" + ms
                + " jogadas=" + jogadas.size() + "/" + nomes(baralho).size() + " culpadas=" + culpadas.keySet());
        return new Saida(new Resumo(segundos, semente, partidas, turnos, ms, excecoes, List.copyOf(jogadas), status),
                culpadas);
    }

    private static Rodada jogar(List<PaperCard> cartas, long semente, long prazoMs) {
        MyRandom.setRandom(new Random(semente));
        final GameRules regras = new GameRules(GameType.Constructed);
        regras.setAppliedVariants(EnumSet.of(GameType.Constructed));
        final List<RegisteredPlayer> jogadores = List.of(
                jogador(baralho(cartas), "Fumaca A", 0),
                jogador(baralho(cartas), "Fumaca B", 1));
        final Match partida = new Match(regras, jogadores, "MTGPRO fumaca");
        final Game jogo = partida.createGame();
        jogo.setNoGUIUser();
        final Rastro rastro = new Rastro(nomes(cartas));
        jogo.subscribeToEvents(rastro);

        final ExecutorService exec = Executors.newSingleThreadExecutor(r -> new Thread(r, "fumaca"));
        final Future<?> f = exec.submit(() -> partida.startGame(jogo));
        Throwable excecao = null;
        boolean estourou = false;
        try {
            f.get(Math.max(1L, prazoMs), TimeUnit.MILLISECONDS);
        } catch (TimeoutException e) {
            estourou = true;
            f.cancel(true);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            estourou = true;
        } catch (ExecutionException e) {
            excecao = e.getCause() == null ? e : e.getCause();
            Falha.relatar("a partida de fumaca lancou excecao", excecao);
        }
        final String culpada = excecao == null ? null : culpada(excecao, jogo, rastro, cartas);
        exec.shutdownNow();
        if (!jogo.isGameOver()) {
            jogo.setGameOver(GameEndReason.Draw);
        }
        return new Rodada(jogo.getPhaseHandler().getTurn(), rastro.jogadas(), excecao, culpada, estourou);
    }

    /**
     * De quem e a excecao: o nome no texto dela; senao a carta nova na pilha; senao a ultima carta
     * nova que mexeu (conjurada, resolvida, mudou de zona). Os baralhos so tem terrenos basicos alem
     * das novas, entao uma carta nova sempre esta por perto.
     */
    private static String culpada(Throwable e, Game jogo, Rastro rastro, List<PaperCard> cartas) {
        final String texto = Falha.formatar("", e);
        String melhor = null;
        for (String n : nomes(cartas)) {
            if (texto.contains(n) && (melhor == null || n.length() > melhor.length())) {
                melhor = n;
            }
        }
        if (melhor != null) {
            return melhor;
        }
        final Set<String> novas = nomes(cartas);
        try {
            for (SpellAbilityStackInstance si : jogo.getStack()) {
                final SpellAbility sa = si.getSpellAbility();
                if (sa != null && sa.getHostCard() != null && novas.contains(sa.getHostCard().getName())) {
                    return sa.getHostCard().getName();
                }
            }
        } catch (RuntimeException ignorada) {
            // A pilha de uma partida que quebrou pode estar no meio de uma mudanca; o rastro resolve.
        }
        return rastro.ultima();
    }

    private static Set<String> nomes(List<PaperCard> cartas) {
        return cartas.stream().map(PaperCard::getName).collect(Collectors.toCollection(LinkedHashSet::new));
    }

    /** Fora do baralho: plano, esquema, vanguarda, conspiracao, masmorra, atracao e engenhoca. */
    private static boolean cabeNoBaralho(CardType t) {
        return !(t.isPlane() || t.isPhenomenon() || t.isScheme() || t.isVanguard() || t.isConspiracy()
                || t.isDungeon() || t.isAttraction() || t.isContraption());
    }

    /**
     * Ate 4 copias de cada carta nova em 23 lugares e 17 basicos na proporcao das cores delas.
     * Com mais de 23 novas, uma de cada e os terrenos crescem junto.
     */
    private static Deck baralho(List<PaperCard> cartas) {
        final Deck d = new Deck("Fumaca");
        final int copias = Math.max(1, Math.min(COPIAS_MAX, CARTAS_NO_BARALHO / Math.max(1, cartas.size())));
        final int[] peso = new int[MagicColor.WUBRG.length];
        for (PaperCard pc : cartas) {
            d.getMain().add(pc, copias);
            final ColorSet cor = pc.getRules().getColor();
            for (int i = 0; i < peso.length; i++) {
                if (cor.hasAnyColor(MagicColor.WUBRG[i])) {
                    peso[i] += copias;
                }
            }
        }
        final int terrenos = Math.max(TERRENOS_NO_BARALHO, cartas.size() * copias * TERRENOS_NO_BARALHO
                / CARTAS_NO_BARALHO);
        int soma = 0;
        for (int p : peso) {
            soma += p;
        }
        int postos = 0;
        for (int i = 0; i < peso.length; i++) {
            final int n = soma == 0 ? terrenos / peso.length : terrenos * peso[i] / soma;
            if (n > 0) {
                d.getMain().add(MagicColor.Constant.BASIC_LANDS.get(i), n);
                postos += n;
            }
        }
        // O que o arredondamento comeu vai para a cor mais pedida (ou Wastes, sem cor).
        if (postos < terrenos) {
            int maior = -1;
            for (int i = 0; i < peso.length; i++) {
                if (peso[i] > 0 && (maior < 0 || peso[i] > peso[maior])) {
                    maior = i;
                }
            }
            d.getMain().add(maior < 0 ? "Wastes" : MagicColor.Constant.BASIC_LANDS.get(maior), terrenos - postos);
        }
        return d;
    }

    private static Deck soTerrenos(String terreno) {
        final Deck d = new Deck("Validar");
        d.getMain().add(terreno, TERRENOS_DA_MENTIRA);
        return d;
    }

    private static RegisteredPlayer jogador(Deck d, String nome, int avatar) {
        final RegisteredPlayer rp = new RegisteredPlayer(d);
        rp.setPlayer(GamePlayerUtil.createAiPlayer(nome, avatar, PERFIL_IA));
        return rp;
    }

    /** Quais cartas novas a partida jogou e qual mexeu por ultimo. Os eventos chegam na thread do jogo. */
    static final class Rastro {
        private final Set<String> novas;
        private final Set<String> jogadas = new LinkedHashSet<>();
        private String ultima;

        Rastro(Set<String> novas) {
            this.novas = novas;
        }

        @Subscribe
        public synchronized void receber(GameEvent ev) {
            if (ev instanceof GameEventSpellAbilityCast c) {
                anotar(host(c.sa()), true);
            } else if (ev instanceof GameEventSpellResolved r) {
                anotar(host(r.spell()), true);
            } else if (ev instanceof GameEventCardChangeZone z) {
                anotar(z.card(), z.to() != null && z.to().zoneType() == ZoneType.Battlefield);
            }
        }

        private static CardView host(SpellAbilityView sa) {
            return sa == null ? null : sa.getHostCard();
        }

        private void anotar(CardView c, boolean jogou) {
            if (c == null || c.getName() == null || !novas.contains(c.getName())) {
                return;
            }
            ultima = c.getName();
            if (jogou) {
                jogadas.add(c.getName());
            }
        }

        synchronized Set<String> jogadas() {
            return new LinkedHashSet<>(jogadas);
        }

        synchronized String ultima() {
            return ultima;
        }
    }
}

package mtgpro.ponte;

import com.google.common.eventbus.Subscribe;
import forge.LobbyPlayer;
import forge.deck.Deck;
import forge.deck.DeckFormat;
import forge.deck.DeckSection;
import forge.game.Game;
import forge.game.GameEndReason;
import forge.game.GameOutcome;
import forge.game.GameRules;
import forge.game.GameType;
import forge.game.Match;
import forge.game.event.GameEvent;
import forge.game.event.GameEventGameOutcome;
import forge.game.event.GameEventPlayerPriority;
import forge.game.event.GameEventTurnPhase;
import forge.game.phase.PhaseHandler;
import forge.game.phase.PhaseType;
import forge.localinstance.properties.ForgePreferences.FPref;
import forge.game.player.GameLossReason;
import forge.game.player.Player;
import forge.game.player.PlayerOutcome;
import forge.game.player.RegisteredPlayer;
import forge.gui.FThreads;
import forge.model.FModel;
import forge.player.GamePlayerUtil;
import forge.player.PlayerControllerHuman;
import forge.util.MyRandom;
import mtgpro.ponte.PedidoDePartida.Assento;
import mtgpro.ponte.PedidoDePartida.Linha;
import mtgpro.ponte.modelo.Quadro;
import mtgpro.ponte.modelo.Resultado;
import mtgpro.ponte.modelo.Resumo;

import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import java.util.Random;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.function.IntFunction;

/**
 * Uma partida pedida por {@code start} (Fase 2): monta os {@code Deck} do Forge pelos nomes,
 * liga o assento humano a uma {@link GuiPonte} e joga ate {@code done}.
 *
 * <p>Threads (secao 4.4): a partida roda numa thread cujo nome comeca com "Game" — o
 * {@code ThreadUtil.isGameThread} do Forge decide por esse prefixo se uma acao roda direto
 * ou vai para o pool de jogo; a {@code ponte-edt} faz os cliques; a leitora do stdin so
 * despacha respostas.
 */
final class Partida {
    static final String NOME_DA_THREAD = "Game-ponte";

    private final Fio fio;
    private final PedidoDePartida pedido;
    private final Perguntas perguntas;
    private final Cobertura cobertura = new Cobertura();
    /** Existe desde o {@code start}: um {@code armStop} pode chegar antes do jogo montar. */
    private final Paradas paradas = new Paradas();
    private volatile PlayerControllerHuman humano;
    /** O jogo em curso, para um {@code armStop} valer ja no passo atual. */
    private volatile Game jogoAtual;

    Partida(Fio fio, PedidoDePartida pedido, Perguntas perguntas) {
        this.fio = fio;
        this.pedido = pedido;
        this.perguntas = perguntas;
    }

    /** {@code null} se o pedido pode virar partida; senao o quadro de erro a mandar. */
    static Object recusar(PedidoDePartida p) {
        final List<String> problemas = p.problemas();
        if (!problemas.isEmpty()) {
            return new Quadro.Erro("start recusado: " + String.join("; ", problemas));
        }
        final List<String> fora = p.desconhecidas(Partida::conhecida);
        if (!fora.isEmpty()) {
            return new Quadro.ErroDeBaralho("o Forge não conhece " + fora.size() + " carta(s): "
                    + String.join(", ", fora), fora);
        }
        return null;
    }

    static boolean conhecida(String nome) {
        return nomeNoForge(nome) != null;
    }

    /**
     * O nome com que o Forge guarda a carta, ou {@code null} se ele nao conhece.
     *
     * O nosso catalogo (Scryfall) escreve toda carta de duas faces como
     * "Frente // Verso". O Forge so guarda assim as cartas divididas (Fire // Ice);
     * as de dupla face, modais, aventuras e afins ele guarda pelo nome da FRENTE
     * ("Birgi, God of Storytelling"). Sem este passo o Forge recusava o baralho
     * inteiro por elas (relato do usuario, 12/10/2026: Valakut Awakening //
     * Valakut Stoneforge, Emeritus of Conflict // Lightning Bolt e outras).
     */
    static String nomeNoForge(String nome) {
        if (nome == null || nome.isBlank()) {
            return null;
        }
        final String exato = nome.strip();
        if (FModel.getMagicDb().getCommonCards().getCard(exato) != null) {
            return exato;
        }
        final int barras = exato.indexOf(" // ");
        if (barras > 0) {
            final String frente = exato.substring(0, barras).strip();
            if (FModel.getMagicDb().getCommonCards().getCard(frente) != null) {
                return frente;
            }
        }
        return null;
    }

    /** O nome que vai para o {@link Deck}: o do Forge quando ele conhece, senao o original. */
    private static String paraOForge(String nome) {
        final String n = nomeNoForge(nome);
        return n != null ? n : nome;
    }

    Cobertura cobertura() {
        return cobertura;
    }

    Paradas paradas() {
        return paradas;
    }

    /**
     * Arma ou desarma uma parada ({@code armStop}) e ja vale para o passo em curso: quem arma
     * o passo em que o jogo esta quer ser parado nele, nao so na proxima vez.
     */
    boolean armarParada(String passo, boolean armada) {
        final boolean ok = paradas.aplicar(passo, armada);
        final Game j = jogoAtual;
        if (ok && j != null) {
            aplicarParadaNoForge(j.getPhaseHandler().getPhase());
        }
        return ok;
    }

    /** O auto-pass do Forge do humano conforme a parada do passo ({@link Paradas#autoPasseDoForge}). */
    void aplicarParadaNoForge(PhaseType fase) {
        final PlayerControllerHuman h = humano;
        if (h != null) {
            h.getYieldController().setPref(FPref.YIELD_AUTO_PASS_NO_ACTIONS, paradas.autoPasseDoForge(fase));
        }
    }

    /**
     * Desistencia do humano: fecha as perguntas abertas e marca o jogador como quem concedeu.
     *
     * <p>So MARCA ({@code Player.concede}, um campo): quem tira o jogador da mesa e a propria
     * thread de jogo, na proxima checagem de acoes de estado ({@code checkGameOverCondition}).
     * Antes a ponte chamava {@code PlayerControllerHuman.concede} na {@code ponte-edt}, como a
     * tela do Forge, e ele mesmo roda o {@code checkGameOverCondition}: numa mesa de 3-4 a partida
     * SEGUE, e a saida do jogador ({@code onPlayerLost}, gatilhos de quem sai) corria na edt ao
     * mesmo tempo que a thread de jogo — {@code ConcurrentModificationException} no
     * {@code TriggerHandler} e a partida morria no meio (roteiro commander-conceder-no-meio,
     * 12/10/2026). Se o humano estiver com uma pergunta aberta, a {@link GuiPonte} solta o Input
     * dele ({@code foraDaMesa}) e a thread de jogo segue ate a checagem.
     */
    void conceder() {
        perguntas.encerrar();
        final PlayerControllerHuman h = humano;
        if (h != null) {
            FThreads.invokeInEdtLater(() -> h.getPlayer().concede());
        }
    }

    /** Joga a partida inteira; devolve o codigo de saida (0 = terminou com resultado). */
    int rodar() {
        MyRandom.setRandom(new Random(pedido.semente()));
        final GameType tipo = pedido.comandante() ? GameType.Commander : GameType.Constructed;
        final GameRules regras = new GameRules(tipo);
        regras.setAppliedVariants(EnumSet.of(tipo));

        final List<String> nomes = new ArrayList<>();
        final List<RegisteredPlayer> ordem = new ArrayList<>();
        final List<String> avisos = new ArrayList<>();
        for (int i = 0; i < pedido.assentos().size(); i++) {
            final Assento a = pedido.assentos().get(i);
            nomes.add(a.nome());
            final Deck d = baralho(a);
            // Commander: vida 40 e o(s) comandante(s) da secao Commander do Deck na zona de
            // comando; imposto, dano de comandante e a volta a zona de comando sao do Forge.
            final RegisteredPlayer rp = pedido.comandante() ? RegisteredPlayer.forCommander(d) : new RegisteredPlayer(d);
            rp.setPlayer(a.humano() ? jogadorHumano(a.nome()) : GamePlayerUtil.createAiPlayer(a.nome(), i, a.perfilIa()));
            ordem.add(rp);
            final String problema = problemaDeCommander(d);
            if (problema != null) {
                avisos.add("O Forge diz que o baralho de " + a.nome() + " não segue as regras de Commander ("
                        + problema + "); a partida segue mesmo assim.");
            }
        }
        final Match partida = new Match(regras, ordem, "MTGPRO");

        final long t0 = System.currentTimeMillis();
        final Game jogo = partida.createGame();
        jogo.AI_TIMEOUT = tempoDaIa(pedido.tempoDaIaS(), jogo.AI_TIMEOUT);
        final Assentos assentos = Assentos.deJogo(jogo, ordem, nomes);
        final Tradutor tradutor = new Tradutor(assentos, observador(), motivosDaDerrota(jogo, assentos))
                .comCartasDe(jogo);
        final OuvinteDePartida ouvinte = new OuvinteDePartida(tradutor, fio, jogo.getView(), nomes);
        jogo.subscribeToEvents(ouvinte);
        final ColetorDeResumo coletor = new ColetorDeResumo(jogo, assentos);
        jogo.subscribeToEvents(coletor);
        for (String aviso : avisos) {
            System.err.println("[ponte] " + aviso);
        }
        ligarHumano(jogo, assentos, ouvinte, avisos);
        jogo.subscribeToEvents(new FimDeJogo(this));
        jogo.subscribeToEvents(new ParadaPorPasso(this));
        jogo.subscribeToEvents(new PrioridadeSemQuemSaiu(jogo));
        jogoAtual = jogo;

        final ExecutorService exec = Executors.newSingleThreadExecutor(r -> new Thread(r, NOME_DA_THREAD));
        final Runnable cenario = cenario(jogo);
        final Future<?> f = exec.submit(() -> partida.startGame(jogo, cenario));
        String status = "ok";
        try {
            f.get(pedido.prazoPartidaS(), TimeUnit.SECONDS);
        } catch (TimeoutException e) {
            status = "prazo";
            perguntas.encerrar();
            f.cancel(true);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            status = "interrompido";
        } catch (Exception e) {
            status = "erro: " + e.getCause();
            Falha.relatar("a thread de jogo morreu", e);
        }
        exec.shutdownNow();
        perguntas.encerrar();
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
                System.currentTimeMillis() - t0, pedido.semente(),
                vencedor == null ? null : vencedor.getName(), status,
                resumo(coletor, terminouSozinha(status) ? resultado : Resultado.EMPATE)));
        System.err.println("[ponte] partida: eventos do Forge=" + ouvinte.eventosDoForge()
                + " nossos=" + ouvinte.eventosNossos() + " quadros events=" + ouvinte.quadros()
                + " linhas=" + fio.linhas() + " bytes=" + fio.bytes());
        System.err.println("[ponte] cobertura: " + cobertura.resumo());
        return "ok".equals(status) ? 0 : 1;
    }

    /**
     * A partida acabou pelas regras (e nao pelo prazo, interrupcao ou erro da thread de jogo). So
     * entao o resumo tem vencedor: no prazo o {@code setGameOver(Draw)} do Forge ainda pode apontar
     * um "vencedor" (medido: mesa de 4 IA, seed 5, prazo 300 s, {@code outcome} Winner 3), e o
     * Laboratorio contaria vitoria de partida que nao terminou.
     */
    static boolean terminouSozinha(String status) {
        return !("prazo".equals(status) || "interrompido".equals(status) || status.startsWith("erro"));
    }

    /**
     * Segundos por decisao da IA: o {@code aiTimeoutS} do pedido, se positivo, ou o padrao do Forge
     * (5 s, o mesmo do Forge desktop). Estourado o tempo, o {@code AiController} passa a vez sem jogar
     * nada: a decisao perdida e jogada pior, e o resultado passa a depender do relogio. Medido em
     * 05/12/2026 (17 mesas, mesma semente): com 5 s, 31 decisoes perdidas em 7 mesas; com 15 s, 1; as
     * mesas sem timeout deram o mesmo resultado nos dois.
     */
    static int tempoDaIa(int pedido, int padrao) {
        return pedido > 0 ? pedido : padrao;
    }

    /** O resumo para o {@code done}; se ele mesmo falhar, o {@code done} sai sem {@code summary}. */
    private static Resumo resumo(ColetorDeResumo coletor, Resultado resultado) {
        try {
            final Resumo r = coletor.fechar(resultado);
            if (coletor.falhas() > 0) {
                System.err.println("[ponte] resumo: " + coletor.falhas() + " evento(s) com falha; o resumo pode faltar dado");
            }
            return r;
        } catch (RuntimeException e) {
            Falha.relatar("o resumo da partida falhou", e);
            return null;
        }
    }

    /**
     * O {@code scenario} do {@code start} (so teste e roteiro): o estado de jogo pronto do Forge
     * ({@code GameState}, o mesmo dos puzzles e do modo dev), aplicado no gancho de inicio — depois
     * do mulligan, antes do 1o turno, na thread de jogo — como o {@code CSubmenuPuzzleSolve} faz.
     * {@code null} sem cenario. As chaves {@code human}/{@code ai} sao os assentos 0 e 1
     * ({@code p0}..{@code p3} na mesa de 3-4); o GameState limpa toda zona, entao o cenario traz o
     * grimorio de cada um.
     */
    private Runnable cenario(Game jogo) {
        if (pedido.cenario().isEmpty()) {
            return null;
        }
        final forge.game.GameState estado = new forge.game.GameState();
        estado.parse(pedido.cenario());
        return () -> {
            estado.applyToGame(jogo);
            System.err.println("[ponte] cenario aplicado: " + pedido.cenario().size() + " linhas");
        };
    }

    /**
     * Assento -> motivo da derrota, lido do modelo ({@code PlayerOutcome.lossState}): o
     * {@code PlayerView} so diz QUE o jogador perdeu. {@code getRegisteredPlayers} inclui quem
     * ja saiu da mesa ({@code getPlayers} nao).
     */
    static IntFunction<GameLossReason> motivosDaDerrota(Game jogo, Assentos assentos) {
        return a -> {
            for (Player p : jogo.getRegisteredPlayers()) {
                if (assentos.de(p.getView()) == a) {
                    final PlayerOutcome o = p.getOutcome();
                    return o == null ? null : o.lossState;
                }
            }
            return null;
        };
    }

    /** O primeiro humano usa o {@code LobbyPlayer} "da tela" do Forge ({@code isGuiPlayer()}), como no desktop. */
    private static LobbyPlayer jogadorHumano(String nome) {
        final LobbyPlayer lp = GamePlayerUtil.getGuiPlayer();
        lp.setName(nome);
        return lp;
    }

    private Observador observador() {
        if (pedido.observador() != null) {
            return Observador.ler(pedido.observador());
        }
        final List<Integer> h = pedido.humanos();
        return h.isEmpty() ? Observador.ESPECTADOR : Observador.jogador(h.get(0));
    }

    /**
     * A legalidade de Commander pelo proprio Forge ({@code DeckFormat.Commander}: 100 cartas,
     * singleton, identidade de cor, comandante valido, banidas). {@code null} = sem problema, ou
     * nao e Commander. So aviso: o lobby nao confere a lista no modo Forge (NOTA_DO_FORGE), e a
     * regra que vale na mesa e a do motor.
     */
    private String problemaDeCommander(Deck d) {
        if (!pedido.comandante()) {
            return null;
        }
        try {
            return DeckFormat.Commander.getDeckConformanceProblem(d);
        } catch (RuntimeException e) {
            return null; // conferir e cortesia; erro aqui nao derruba a partida
        }
    }

    /**
     * O mesmo que o {@code HostedMatch.startGame} faz com a GUI de cada humano. {@code avisos}
     * saem para o humano uma vez, depois do {@code init} e antes da 1a pergunta.
     */
    private void ligarHumano(Game jogo, Assentos assentos, OuvinteDePartida ouvinte, List<String> avisos) {
        for (Player p : jogo.getPlayers()) {
            if (p.getController() instanceof PlayerControllerHuman h) {
                final int assento = assentos.de(p.getView());
                final List<String> pendentes = new ArrayList<>(avisos);
                final Runnable antes = () -> {
                    ouvinte.prepararPergunta();
                    synchronized (pendentes) {
                        for (String aviso : pendentes) {
                            perguntas.avisar(assento, aviso);
                        }
                        pendentes.clear();
                    }
                };
                final GuiPonte gui = new GuiPonte(h, jogo, p, assentos, perguntas, antes, cobertura,
                        paradas);
                h.setGui(gui);
                gui.setGameView(null);
                gui.setGameView(jogo.getView());
                gui.setOriginalGameController(p.getView(), h);
                gui.ativar();
                humano = h;
            }
        }
        for (Player p : jogo.getPlayers()) {
            p.updateOpponentsForView();
        }
    }

    static Deck baralho(Assento a) {
        final Deck d = new Deck(a.nome());
        for (Linha l : a.principal()) {
            d.getMain().add(paraOForge(l.nome()), l.quantidade());
        }
        for (Linha l : a.reserva()) {
            d.getOrCreate(DeckSection.Sideboard).add(paraOForge(l.nome()), l.quantidade());
        }
        for (String c : a.comandantes()) {
            d.getOrCreate(DeckSection.Commander).add(paraOForge(c), 1);
        }
        return d;
    }

    /**
     * A cada passo (o {@code EventBus} do Forge e sincrono: roda na thread de jogo, antes da
     * prioridade do passo), liga ou desliga o auto-pass do Forge do humano conforme a parada
     * armada naquele passo.
     */
    public static final class ParadaPorPasso {
        private final Partida partida;

        ParadaPorPasso(Partida partida) {
            this.partida = partida;
        }

        @Subscribe
        public void receber(GameEvent ev) {
            if (ev instanceof GameEventTurnPhase f) {
                partida.aplicarParadaNoForge(f.phase());
            }
        }
    }

    /**
     * Quem saiu da mesa nao pode ser o "primeiro a ter prioridade" da rodada de passes.
     *
     * <p>O {@code PhaseHandler} do Forge fecha o passo quando a prioridade volta a
     * {@code pFirstPriority}; se esse jogador saiu (concedeu, ou perdeu numa mesa de 3-4), a
     * prioridade gira entre os que ficaram para sempre, sem evento novo — o Forge so corrige o
     * caso do jogador ATIVO que concede com a prioridade na mao, e so se a marca chegar antes do
     * passe. Medido no roteiro commander-conceder-no-meio (15/10/2026): o humano concedeu na
     * propria compra, os 3 bots passaram em roda ate o prazo da partida e o {@code done} saiu
     * com {@code prazo}. Aqui, a cada prioridade (o {@code EventBus} e sincrono: thread de jogo,
     * depois das acoes de estado que tiram o jogador da mesa), o primeiro vira o proximo em
     * jogo depois dele, que e quem a roda alcanca primeiro.
     */
    public static final class PrioridadeSemQuemSaiu {
        private final Game jogo;
        private boolean avisou;

        PrioridadeSemQuemSaiu(Game jogo) {
            this.jogo = jogo;
        }

        @Subscribe
        public void receber(GameEvent ev) {
            if (!(ev instanceof GameEventPlayerPriority)) {
                return;
            }
            final PhaseHandler ph = jogo.getPhaseHandler();
            final Player primeiro = Campos.ler(ph, "pFirstPriority", Player.class);
            if (primeiro == null || jogo.getPlayers().contains(primeiro)) {
                return;
            }
            final Player proximo = jogo.getNextPlayerAfter(primeiro);
            if (proximo != null && Campos.escrever(ph, "pFirstPriority", proximo) && !avisou) {
                avisou = true;
                System.err.println("[ponte] " + primeiro.getName() + " saiu da mesa sendo o primeiro da rodada de"
                        + " prioridade; a rodada passa a fechar em " + proximo.getName());
            }
        }
    }

    /**
     * Fim de jogo solta todo Input do humano (o papel do {@code FControlGameEventHandler}
     * do Forge, que a ponte nao usa) e encerra as perguntas abertas.
     */
    public static final class FimDeJogo {
        private final Partida partida;

        FimDeJogo(Partida partida) {
            this.partida = partida;
        }

        @Subscribe
        public void receber(GameEvent ev) {
            if (ev instanceof GameEventGameOutcome) {
                partida.perguntas.encerrar();
                final PlayerControllerHuman h = partida.humano;
                if (h != null) {
                    h.getInputQueue().onGameOver(true);
                }
            }
        }
    }
}

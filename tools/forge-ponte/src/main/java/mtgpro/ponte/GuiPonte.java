package mtgpro.ponte;

import forge.LobbyPlayer;
import forge.deck.CardPool;
import forge.game.Game;
import forge.game.GameEntityView;
import forge.game.GameState;
import forge.game.card.CardView;
import forge.game.player.DelayedReveal;
import forge.game.player.IHasIcon;
import forge.game.player.Player;
import forge.game.player.PlayerView;
import forge.game.phase.PhaseType;
import forge.game.spellability.SpellAbilityView;
import forge.gamemodes.match.AbstractGuiGame;
import forge.game.undo.UndoManager;
import forge.gamemodes.match.input.Input;
import forge.gamemodes.match.input.InputPassPriority;
import forge.gui.FThreads;
import forge.item.PaperCard;
import forge.localinstance.skin.FSkinProp;
import forge.player.PlayerControllerHuman;
import forge.trackable.TrackableCollection;
import forge.util.FSerializableFunction;
import forge.util.ITriggerEvent;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.DivisaoDeDano;
import mtgpro.ponte.modelo.Opcao;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import java.util.function.Function;

/**
 * O {@code IGuiGame} do assento humano, sem tela (secao 4.4 do plano). Duas portas:
 *
 * <ol>
 *   <li><b>Modo Input</b>: o Forge para a thread de jogo em {@link #awaitInput}. A ponte le o
 *   {@code Input} aberto, monta o cardapio ({@link Entradas}), pergunta e reencena o clique
 *   escolhido na {@code ponte-edt}, ate o Input terminar.</li>
 *   <li><b>Modo dialogo</b>: {@code getChoices}, {@code confirm}, {@code getInteger}... viram
 *   pergunta direto, na thread que chamou (jogo ou {@code ponte-edt}).</li>
 * </ol>
 *
 * <p>Nenhuma das duas completa resposta: quem completa e a leitora do stdin
 * ({@link Perguntas#entregar}). Assim um dialogo aberto de dentro de um clique (na
 * {@code ponte-edt}) nunca espera pela propria thread.
 */
public final class GuiPonte extends AbstractGuiGame {
    /** Quanto esperar um clique sincrono assentar antes de olhar o Input de novo. */
    private static final long ASSENTAR_MS = 20;
    /** Teto para o efeito de um clique que termina em outra thread (pagamento automatico). */
    private static final long ASSENTAR_ASSINCRONO_MS = 10_000;
    /** Sem cardapio (tela travada): de quanto em quanto tempo olhar de novo. */
    private static final long SEM_PERGUNTA_MS = 50;
    /** {@code getInteger}: ate quantos numeros cabem numa pergunta so (secao 6.3). */
    static final int NUMEROS_POR_PERGUNTA = 21;
    /** {@code showInputDialog} numerico: o mesmo corte do Forge (o X sem teto usa {@link PerguntasRicas#TETO_SEM_MAXIMO}). */
    private static final int CORTE_SEM_TETO = 99;

    private static volatile GuiPonte ativa;

    /** Os dois botoes como o Input do Forge os deixou. */
    public record Botoes(String rotulo1, String rotulo2, boolean habilitado1, boolean habilitado2) {
        static final Botoes NENHUM = new Botoes("", "", false, false);
    }

    private final PlayerControllerHuman controlador;
    private final Game jogo;
    /** O jogador humano, para saber se ele ja saiu da mesa ({@link #foraDaMesa}). */
    private final Player humano;
    private final Assentos assentos;
    private final int assento;
    private final Perguntas perguntas;
    private final Runnable antesDePerguntar;
    private final Cobertura cobertura;
    private final Entradas entradas;
    private final Paradas paradas;
    /** Dividir, reordenar e a videncia/vigilancia num passo so (Fase 3). */
    private final PerguntasRicas ricas;

    /** O ultimo prompt publicado por qualquer Input (os dialogos e o Input sem registro proprio). */
    private volatile String prompt = "";
    private volatile Botoes botoes = Botoes.NENHUM;
    /**
     * Prompt e botoes POR Input: cada Input publica os seus quando esta no topo da fila. Um
     * pagamento pode abrir outro dentro dele (a fonte "{5}, {T}: Add five mana..." do Cascading
     * Cataracts paga o proprio custo num InputPayMana aninhado, em outra thread de jogo), e os
     * campos unicos acima ficavam com os botoes do aninhado quando a thread de fora montava o seu
     * cardapio (relato de 02/12/2026). Fraco: o Input fechado sai sozinho.
     */
    private final Map<Input, String> promptPorInput = Collections.synchronizedMap(new java.util.WeakHashMap<>());
    private final Map<Input, Botoes> botoesPorInput = Collections.synchronizedMap(new java.util.WeakHashMap<>());
    /** A carta que acompanha o prompt do Input ({@code InputConfirm}), para o {@code cards} da pergunta. */
    private final Map<Input, CardView> cartaPorInput = Collections.synchronizedMap(new java.util.WeakHashMap<>());
    private final List<CardView> selecionaveis = Collections.synchronizedList(new ArrayList<>());
    /**
     * A cena em que o humano passou a prioridade por ultimo ({@link Cardapio#cena}). Voltar a
     * MESMA cena (mesmo passo, mesma pilha, mesmo cardapio) passa sozinho: e a memoria
     * {@code Cena} do motor MTGPRO ({@code human.rs}). Medido jogando em 12/10/2026: com um
     * Shock na mao, o Forge devolvia a prioridade duas vezes no mesmo passo de dano e a mesa
     * perguntava duas vezes a mesma coisa.
     */
    private volatile String cenaDoUltimoPasse;
    private boolean avisouDesfazer;

    GuiPonte(PlayerControllerHuman controlador, Game jogo, Player humano, Assentos assentos,
             Perguntas perguntas, Runnable antesDePerguntar, Cobertura cobertura, Paradas paradas) {
        this.controlador = controlador;
        this.jogo = jogo;
        this.humano = humano;
        this.assentos = assentos;
        this.assento = assentos.de(humano.getView());
        this.perguntas = perguntas;
        this.antesDePerguntar = antesDePerguntar;
        this.cobertura = cobertura;
        this.paradas = paradas;
        this.entradas = new Entradas(jogo, humano, assentos, this, cobertura);
        this.ricas = new PerguntasRicas(perguntas, assento, assentos, antesDePerguntar, this::acabou, cobertura,
                humano::getView);
    }

    /** A GUI da partida em andamento, para os dialogos globais do {@link GuiBasePonte}. */
    static GuiPonte ativa() {
        return ativa;
    }

    void ativar() {
        ativa = this;
    }

    /** O prompt que {@code inp} publicou; sem registro dele, o ultimo publicado. */
    String ultimoPrompt(Input inp) {
        final String doInput = inp == null ? null : promptPorInput.get(inp);
        final String p = doInput != null ? doInput : prompt;
        return p == null || p.isBlank() ? "Escolha" : p.trim();
    }

    /**
     * A carta que {@code inp} publicou junto do prompt, ou {@code null}. So a do proprio Input: a
     * ultima de outro Input poria na pergunta uma carta que nao e dela.
     */
    CardView cartaDoPrompt(Input inp) {
        return inp == null ? null : cartaPorInput.get(inp);
    }

    /** A carta da confirmacao inteira, em qualquer zona ({@link PerguntasRicas#cartasDaConfirmacao}). */
    List<CartaVisao> cartasDaConfirmacao(CardView c) {
        return ricas.cartasDaConfirmacao(c);
    }

    /** Os botoes que {@code inp} publicou; sem registro dele, os ultimos publicados. */
    Botoes botoes(Input inp) {
        final Botoes doInput = inp == null ? null : botoesPorInput.get(inp);
        return doInput != null ? doInput : botoes;
    }

    List<CardView> selecionaveis() {
        synchronized (selecionaveis) {
            return new ArrayList<>(selecionaveis);
        }
    }

    Input inputAberto() {
        return controlador.getInputQueue().getInput();
    }

    void avisar(String mensagem) {
        perguntas.avisar(assento, mensagem);
    }

    private boolean acabou() {
        return jogo.isGameOver();
    }

    /**
     * O humano saiu da mesa (concedeu, ou perdeu numa mesa de 3-4) e a partida segue entre os
     * bots. Medido jogando em 12/10/2026: conceder com o descarte do fim de turno aberto deixava
     * a thread de jogo presa para sempre nesse Input — as cartas da mao ja tinham saido do jogo
     * (CR 800.4a), o cardapio ficava vazio e ninguem mais ia responder.
     */
    private boolean foraDaMesa() {
        return humano.hasLost() || humano.getOutcome() != null && !humano.getOutcome().hasWon();
    }

    /**
     * Solta o Input de quem saiu como o Forge solta no fim de jogo ({@code InputQueue.onGameOver}):
     * a thread de jogo segue com a resposta vazia, e o Forge, que ja tirou o jogador da mesa,
     * nao pergunta mais nada a ele.
     */
    private void soltarInputsDeQuemSaiu(CountDownLatch feito) {
        controlador.getInputQueue().onGameOver(true);
        feito.countDown();
        cobertura.traduziu("input de quem saiu da mesa solto");
    }

    // -----------------------------------------------------------------------
    // Modo Input
    // -----------------------------------------------------------------------

    @Override
    public void awaitInput(final CountDownLatch feito) throws InterruptedException {
        FThreads.assertExecutedByEdt(false);
        // O Input desta espera: o InputSyncronizedBase.showAndWait o pos no topo da fila logo antes
        // de chamar aqui. Esta thread so pergunta por ELE. Outro Input por cima e de outra thread de
        // jogo (o pagamento aninhado de uma fonte com custo de mana) e quem pergunta e ela; antes, as
        // duas threads montavam cardapio do mesmo Input do topo.
        final Input meu = inputAberto();
        // O Input que esta espera ja respondeu sozinha: se ele continuar aberto, a resposta sozinha
        // nao o fechou, e repeti-la seria um laco sem fim (a pergunta vai ao humano).
        boolean respondeuSozinha = false;
        while (feito.getCount() > 0 && !acabou()) {
            // showMessageInitial do Input roda na ponte-edt (InputProxy.update); espera ele publicar
            // prompt, botoes e selecionaveis antes de ler.
            FThreads.invokeInEdtAndWait(() -> { });
            if (feito.getCount() == 0 || acabou()) {
                return;
            }
            if (foraDaMesa()) {
                soltarInputsDeQuemSaiu(feito);
                return;
            }
            final Input aberto = inputAberto();
            if (meu != null && aberto != meu && aberto != null) {
                feito.await(SEM_PERGUNTA_MS, TimeUnit.MILLISECONDS); // aninhado por cima: e da outra thread
                continue;
            }
            if (aberto instanceof InputPassPriority) {
                semDesfazer();
            }
            final Cardapio c = entradas.montar(aberto);
            if (c == null || c.vazio()) {
                feito.await(SEM_PERGUNTA_MS, TimeUnit.MILLISECONDS);
                continue;
            }
            final boolean armada = paradaArmadaAgora();
            final String cena = "priority".equals(c.tipo) ? cenaAgora(c) : null;
            final boolean jaPassouAqui = !armada && cena != null && cena.equals(cenaDoUltimoPasse);
            if (!respondeuSozinha && (Cardapio.seguirSozinho(c, armada) || jaPassouAqui)) {
                respondeuSozinha = true;
                if (aplicarSozinho(c, feito)) {
                    continue;
                }
            }
            final int escolhida = perguntarEAplicar(c, feito);
            // So o passe e lembrado: qualquer outra escolha muda o jogo (human.rs, Cena).
            cenaDoUltimoPasse = cena != null && escolhida == c.padrao ? cena : null;
        }
    }

    /**
     * Desliga o desfazer do Forge, que a mesa nao oferece (D7). Antes de TODA prioridade do
     * humano o {@code PlayerControllerHuman} chama {@code UndoManager.checkpoint}, que copia o
     * grafo inteiro do jogo ({@code GameMemento}) e guarda as duas ultimas copias. Medido numa mesa
     * de Commander de 4 (12/10/2026, roteiro de 102 turnos, -Xmx768m): o histograma do heap no meio
     * da partida trazia 726 mil {@code GameMemento$Node} e 622 mil {@code SeqSnap}; o vivo no fim era
     * 383 MB e o pico de RSS 1.027 MB. Sem a copia, a MESMA partida (mesmos eventos): 295 MB e 738 MB,
     * e 9% mais rapida. Aqui: {@code barrier} solta as copias guardadas, e {@code justRestored} faz o
     * PROXIMO {@code checkpoint} voltar sem copiar (o mesmo atalho que o Forge usa logo depois de
     * um desfazer). Se o Forge renomear o campo, a ponte so perde a economia.
     */
    private void semDesfazer() {
        final UndoManager u = jogo.getUndoManager();
        u.barrier("a mesa do MTGPRO não tem desfazer");
        if (!Campos.escrever(u, "justRestored", true) && !avisouDesfazer) {
            avisouDesfazer = true;
            System.err.println("[ponte] nao consegui desligar o desfazer do Forge; segue com o custo de memoria");
        }
    }

    /** A cena da prioridade agora: turno, passo, tamanho da pilha e o cardapio ({@link Cardapio#cena}). */
    private String cenaAgora(Cardapio c) {
        final PhaseType fase = jogo.getPhaseHandler().getPhase();
        return Cardapio.cena(jogo.getPhaseHandler().getTurn(), fase == null ? null : Tradutor.passo(fase),
                jogo.getStack().size(), c);
    }

    /** O passo em que o jogo esta agora tem parada armada pela mesa ({@code armStop}). */
    private boolean paradaArmadaAgora() {
        final PhaseType fase = jogo.getPhaseHandler().getPhase();
        return fase != null && paradas.armada(Tradutor.passo(fase));
    }

    /**
     * A opcao unica, sem perguntar (ver {@link Cardapio#seguirSozinho}). Devolve {@code false}
     * quando o proprio Forge recusou o clique: ai a pergunta vai ao humano, que ve o porque.
     */
    private boolean aplicarSozinho(Cardapio c, CountDownLatch feito) throws InterruptedException {
        // Uma opcao so: ela. Cena repetida da prioridade: o padrao, que e "Passar".
        final int indice = c.opcoes.size() == 1 ? 0 : c.padrao;
        final boolean[] aceito = {true};
        final Cardapio.Acao acao = c.acoes.get(indice);
        FThreads.invokeInEdtAndWait(() -> aceito[0] = acao.executar());
        assentar(c, indice, feito);
        cobertura.traduziu("seguiu sozinho: " + c.tipo);
        return aceito[0] || feito.getCount() == 0;
    }

    /** Pergunta e reencena a resposta. Devolve o indice escolhido, ou -1 (par a par, ou nada). */
    private int perguntarEAplicar(Cardapio c, CountDownLatch feito) throws InterruptedException {
        antesDePerguntar.run();
        final Perguntas.Aberta a = c.detalhe != null
                ? perguntas.abrirDetalhada(assento, c.prompt, c.tipo, c.opcoes, c.padrao, c.detalhe)
                : c.formaDosPares == null
                ? perguntas.abrirComFaixa(assento, c.prompt, c.tipo, c.opcoes, c.padrao, c.min, c.max, c.cartas)
                : perguntas.abrirComFaixa(assento, c.prompt, c.tipo, c.opcoes, c.padrao, c.min, c.max, c.cartas,
                        c.formaDosPares);
        try {
            while (true) {
                Comando r = a.esperar(() -> feito.getCount() == 0 || acabou());
                if (r == null) {
                    if (feito.getCount() == 0 || acabou()) {
                        return -1;
                    }
                    r = new Comando.Resposta(a.seq(), c.padrao); // perguntas encerradas: padrao seguro
                }
                if (r instanceof Comando.Resposta resp) {
                    final boolean[] aceito = {true};
                    final Cardapio.Acao acao = c.acoes.get(resp.indice());
                    FThreads.invokeInEdtAndWait(() -> aceito[0] = acao.executar());
                    assentar(c, resp.indice(), feito);
                    if (!aceito[0] && feito.getCount() > 0) {
                        contarRecusa(perguntas, a, c.opcoes.get(resp.indice()).label());
                    }
                    return resp.indice();
                }
                final Comando par = r;
                final String[] erro = {null};
                FThreads.invokeInEdtAndWait(() -> erro[0] = c.pares.apply(par));
                if (erro[0] != null) {
                    a.rejeitar(erro[0]);
                    continue;
                }
                feito.await(ASSENTAR_MS, TimeUnit.MILLISECONDS);
                return -1;
            }
        } finally {
            a.fechar();
        }
    }

    /**
     * O Forge recusou o clique e o Input segue aberto: conta o porque ao jogador da pergunta. Vai
     * como {@code notice}, nao {@code rejected}: quem chama fecha {@code a} logo depois e o laco do
     * {@link #awaitInput} pergunta de novo com outro seq, e a mesa so mostra {@code rejected} com o
     * seq da pergunta aberta — o motivo sumia e a mesma pergunta voltava sem explicacao.
     */
    static void contarRecusa(Perguntas perguntas, Perguntas.Aberta a, String rotulo) {
        perguntas.avisar(a.jogador, "o Forge recusou: " + rotulo);
    }

    /**
     * Espera o efeito do clique {@code indice} assentar antes de olhar o Input de novo. Opcao com
     * condicao ({@link Cardapio#assentaQuando}, a fonte do pagamento manual) espera ate ela valer,
     * com o prazo de uma pergunta de teto — no meio pode haver uma pergunta (a cor de uma fonte de
     * varias cores) e o humano tem esse prazo para responder; assincrona sem condicao (pagar
     * automaticamente) espera ate o Input fechar ou o teto; sincrona, so o assentar curto. Passado o
     * teto com um pagamento aninhado ainda aberto, o laco de {@link #awaitInput} continua esperando
     * sem perguntar: o aninhado e de outra thread.
     */
    private void assentar(Cardapio c, int indice, CountDownLatch feito) throws InterruptedException {
        final BooleanSupplier pronto = c.assentaQuando.get(indice);
        if (pronto == null) {
            feito.await(c.assincronas.contains(indice) ? ASSENTAR_ASSINCRONO_MS : ASSENTAR_MS, TimeUnit.MILLISECONDS);
            return;
        }
        final long ate = System.currentTimeMillis() + perguntas.prazoMs();
        while (feito.getCount() > 0 && !acabou() && System.currentTimeMillis() < ate && !pronto.getAsBoolean()) {
            feito.await(ASSENTAR_MS, TimeUnit.MILLISECONDS);
        }
    }

    @Override
    public void showPromptMessage(final PlayerView playerView, final String message, final CardView card) {
        prompt = message;
        final Input topo = inputAberto();
        if (topo != null && message != null) {
            promptPorInput.put(topo, message);
            if (card == null) {
                cartaPorInput.remove(topo);
            } else {
                cartaPorInput.put(topo, card);
            }
        }
    }

    @Override
    public void updateButtons(final PlayerView owner, final String label1, final String label2,
                              final boolean enable1, final boolean enable2, final boolean focus1) {
        final Botoes b = new Botoes(label1, label2, enable1, enable2);
        botoes = b;
        final Input topo = inputAberto();
        if (topo != null) {
            botoesPorInput.put(topo, b);
        }
    }

    @Override
    public void setSelectables(final Iterable<CardView> cards, final int min, final int max) {
        super.setSelectables(cards, min, max);
        synchronized (selecionaveis) {
            for (CardView cv : cards) {
                if (!selecionaveis.contains(cv)) {
                    selecionaveis.add(cv);
                }
            }
        }
    }

    @Override
    public void clearSelectables() {
        super.clearSelectables();
        selecionaveis.clear();
    }

    // -----------------------------------------------------------------------
    // Modo dialogo
    // -----------------------------------------------------------------------

    /**
     * Uma pergunta de dialogo; devolve o indice escolhido (padrao no prazo ou no fim). O texto
     * do Forge (en-US) passa por {@link Textos#traduzir}: linha conhecida sai em portugues.
     */
    private int perguntar(String texto, String tipo, List<Opcao> opcoes, int padrao, boolean[] estourou) {
        return perguntar(texto, tipo, opcoes, padrao, estourou, null, null, List.of());
    }

    /**
     * Como o de cima, com a faixa do {@code pickMany} ({@code min}/{@code max} do {@code ask}) e as
     * cartas fora da mesa que as opcoes tocam ({@code cards} do {@code ask}).
     */
    private int perguntar(String texto, String tipo, List<Opcao> opcoes, int padrao, boolean[] estourou,
                          Integer min, Integer max, List<CartaVisao> cartas) {
        antesDePerguntar.run();
        final Perguntas.Aberta a = perguntas.abrirComFaixa(assento, Textos.traduzir(texto), tipo, opcoes, padrao,
                min, max, cartas);
        try {
            final Comando r = a.esperar(this::acabou);
            if (r instanceof Comando.Resposta resp) {
                if (estourou != null) {
                    estourou[0] = a.estourou();
                }
                return resp.indice();
            }
            if (estourou != null) {
                estourou[0] = true;
            }
            return padrao;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return padrao;
        } finally {
            a.fechar();
        }
    }

    private <T> Opcao opcaoDe(int i, T item, Function<T, String> rotulo) {
        final String texto = rotulo != null ? rotulo.apply(item) : rotuloDe(item);
        if (item instanceof CardView cv) {
            return new Opcao(i, texto, List.of((long) cv.getId()), List.of());
        }
        if (item instanceof PlayerView pv) {
            return new Opcao(i, texto, List.of(), List.of(Math.max(assentos.de(pv), 0)));
        }
        if (item instanceof SpellAbilityView sav && sav.getHostCard() != null) {
            return new Opcao(i, texto, List.of((long) sav.getHostCard().getId()), List.of());
        }
        return Opcao.simples(i, texto);
    }

    private String rotuloDe(Object o) {
        if (o instanceof CardView cv) {
            final String n = cv.getName();
            return n == null || n.isBlank() ? "carta " + cv.getId() : n;
        }
        if (o instanceof PlayerView pv) {
            final int a = assentos.de(pv);
            return a >= 0 && a < assentos.nomes().size() ? assentos.nomes().get(a) : pv.getName();
        }
        if (o instanceof SpellAbilityView sav) {
            return Entradas.curto(sav.toString());
        }
        if (o instanceof forge.card.MagicColor.Color cor) {
            // A cor de uma fonte de 3+ cores no pagamento manual ("{R} Vermelho", nao "RED").
            return Textos.cor(cor.getShortName());
        }
        return Entradas.curto(String.valueOf(o));
    }

    /** Escolher 1 (secao 6.3). Devolve o indice em {@code itens}, ou -1 para "Nenhum". */
    <T> int escolherUm(String texto, List<T> itens, Function<T, String> rotulo, boolean opcional, int padrao) {
        return escolherUm(texto, itens, rotulo, opcional, padrao, List.of());
    }

    /**
     * Como o de cima, com as cartas olhadas de uma revelacao adiada ({@code DelayedReveal}): vao no
     * {@code cards} da pergunta junto das opcoes; sem pergunta de verdade, viram o aviso de revelar.
     */
    <T> int escolherUm(String texto, List<T> itens, Function<T, String> rotulo, boolean opcional, int padrao,
                       List<CardView> olhadas) {
        if (itens.isEmpty() || itens.size() == 1 && !opcional) {
            if (!olhadas.isEmpty()) {
                ricas.revelar(texto, olhadas);
            }
            return itens.isEmpty() ? -1 : 0; // nao ha escolha de verdade
        }
        final List<Opcao> opcoes = new ArrayList<>();
        for (int i = 0; i < itens.size(); i++) {
            opcoes.add(opcaoDe(i, itens.get(i), rotulo));
        }
        int p = Math.max(0, Math.min(padrao, itens.size() - 1));
        if (opcional) {
            opcoes.add(Opcao.simples(itens.size(), "Nenhum"));
            p = itens.size(); // opcional = nao
        }
        cobertura.traduziu("escolherUm");
        final int i = perguntar(texto, "pickOne", opcoes, p, null, null, null, ricas.cartasForaDaMesa(itens, olhadas));
        return i >= itens.size() ? -1 : i;
    }

    /**
     * Escolher varios incremental (secao 6.3, D4): cada opcao alterna um item;
     * "Concluir (k selecionados)" aparece quando k esta em [min, max]. No prazo estourado,
     * completa ate o minimo com os primeiros itens e conclui.
     */
    <T> List<T> escolherVarios(String texto, List<T> itens, int min, int max, Function<T, String> rotulo) {
        return escolherVarios(texto, itens, min, max, rotulo, List.of());
    }

    /** Como o de cima, com as cartas olhadas de uma revelacao adiada (ver {@link #escolherUm}). */
    <T> List<T> escolherVarios(String texto, List<T> itens, int min, int max, Function<T, String> rotulo,
                               List<CardView> olhadas) {
        final int teto = max < 0 ? itens.size() : Math.min(max, itens.size());
        final int piso = Math.max(0, Math.min(min, teto));
        if (piso == itens.size()) {
            if (!olhadas.isEmpty()) {
                ricas.revelar(texto, olhadas);
            }
            return new ArrayList<>(itens); // todos obrigatorios
        }
        cobertura.traduziu("escolherVarios");
        final List<CartaVisao> foraDaMesa = ricas.cartasForaDaMesa(itens, olhadas);
        final List<T> escolhidos = new ArrayList<>();
        while (!acabou()) {
            if (escolhidos.size() == teto && teto > 0 && piso == teto) {
                return escolhidos;
            }
            final List<Opcao> opcoes = new ArrayList<>();
            for (int i = 0; i < itens.size(); i++) {
                final Opcao base = opcaoDe(i, itens.get(i), rotulo);
                final boolean ja = escolhidos.contains(itens.get(i));
                if (!ja && escolhidos.size() >= teto) {
                    continue;
                }
                opcoes.add(new Opcao(opcoes.size(), (ja ? "Desmarcar " : "") + base.label(), base.objects(), base.players()));
            }
            final List<Integer> mapa = new ArrayList<>();
            for (int i = 0; i < itens.size(); i++) {
                if (escolhidos.contains(itens.get(i)) || escolhidos.size() < teto) {
                    mapa.add(i);
                }
            }
            int concluir = -1;
            if (escolhidos.size() >= piso) {
                concluir = opcoes.size();
                opcoes.add(Opcao.simples(concluir, "Concluir (" + escolhidos.size() + " selecionados)"));
            }
            final boolean[] estourou = {false};
            // A faixa efetiva (piso/teto ja cortados pelo numero de itens): o "de N" da mesa.
            final int i = perguntar(texto, "pickMany", opcoes, concluir >= 0 ? concluir : 0, estourou, piso, teto,
                    foraDaMesa);
            if (estourou[0]) {
                return completar(escolhidos, itens, piso);
            }
            if (i == concluir) {
                return escolhidos;
            }
            final T item = itens.get(mapa.get(i));
            if (!escolhidos.remove(item)) {
                escolhidos.add(item);
            }
        }
        return completar(escolhidos, itens, piso);
    }

    private static <T> List<T> completar(List<T> escolhidos, List<T> itens, int piso) {
        for (T t : itens) {
            if (escolhidos.size() >= piso) {
                break;
            }
            if (!escolhidos.contains(t)) {
                escolhidos.add(t);
            }
        }
        return escolhidos;
    }

    @Override
    public <T> List<T> getChoices(final String message, final int min, final int max, final List<T> choices,
                                  final List<T> selected, final FSerializableFunction<T, String> display) {
        if (choices == null || choices.isEmpty()) {
            return new ArrayList<>();
        }
        if (min == -1 && max == -1) {
            revelar(message, choices);
            return new ArrayList<>();
        }
        if (max == 1) {
            // Fact or Fiction: cabecalhos falsos de pilha no meio das cartas; so a pilha e resposta.
            final int pilha = ricas.pilhas(message, choices);
            if (pilha >= 0) {
                return new ArrayList<>(List.of(choices.get(pilha)));
            }
            final int i = escolherUm(message, choices, display, min == 0, 0);
            return i < 0 ? new ArrayList<>() : new ArrayList<>(List.of(choices.get(i)));
        }
        return escolherVarios(message, choices, min, max, display);
    }

    /**
     * Revelar/olhar (secao 6.3): vira {@code notice}, sem bloquear a partida, com as cartas
     * reveladas inteiras para a mesa mostrar ({@link PerguntasRicas#revelar}).
     */
    private <T> void revelar(String message, List<T> itens) {
        ricas.revelar(message, itens);
    }

    @Override
    public <T> List<T> many(final String title, final String topCaption, final int min, final int max,
                            final List<T> sourceChoices, final List<T> destChoices, final CardView c) {
        // Videncia/vigilancia de 2+ cartas: topo e fundo numa pergunta so (Fase 3).
        final List<T> fundo = ricas.topoOuFundo(title, sourceChoices);
        if (fundo != null) {
            return fundo;
        }
        if (max == 1) {
            return getChoices(title, min, max, sourceChoices);
        }
        return escolherVarios(title, sourceChoices, min, max, null);
    }

    @Override
    public <T> OrderResult<T> order(final String title, final String top, final int remainingObjectsMin,
                                    final int remainingObjectsMax, final List<T> sourceChoices, final List<T> destChoices,
                                    final CardView referenceCard, final boolean sideboardingMode,
                                    final boolean showRememberCheckbox) {
        final List<T> resultado = new ArrayList<>(destChoices == null ? List.of() : destChoices);
        final List<T> restantes = new ArrayList<>(sourceChoices);
        if (remainingObjectsMin > 0 || remainingObjectsMax > 0) {
            // Variante "escolha k" do order: e um escolher varios com faixa invertida.
            final int min = Math.max(0, restantes.size() - Math.max(remainingObjectsMax, 0));
            final int max = Math.max(min, restantes.size() - Math.max(remainingObjectsMin, 0));
            resultado.addAll(escolherVarios(title, restantes, min, max, null));
            return new OrderResult<>(resultado, false);
        }
        // A lista inteira numa pergunta so, com arrastar e teclado na mesa (Fase 3); antes era
        // uma pergunta por posicao ("qual vai em 1º?").
        return new OrderResult<>(ricas.ordenar(title, top, restantes, resultado), false);
    }

    @Override
    public <T> List<T> insertInList(final String title, final T newItem, final List<T> oldItems) {
        final List<String> rotulos = new ArrayList<>();
        rotulos.add("No topo");
        for (T t : oldItems) {
            rotulos.add("Depois de " + rotuloDe(t));
        }
        final int i = escolherUm(title, rotulos, s -> s, false, 0);
        final List<T> out = new ArrayList<>(oldItems);
        out.add(Math.max(0, i), newItem);
        return out;
    }

    @Override
    public Integer getInteger(final String message, final int min, final int max, final boolean sortDesc) {
        if (max <= min) {
            return min;
        }
        if ((long) max - min + 1 > NUMEROS_POR_PERGUNTA) {
            // Faixa grande (X sem teto, X de 30): uma pergunta so, com campo numerico na mesa.
            return ricas.numero(message, min, max);
        }
        cobertura.traduziu("numero");
        final List<Opcao> opcoes = new ArrayList<>();
        for (int v = min; v <= max; v++) {
            opcoes.add(Opcao.simples(opcoes.size(), String.valueOf(v)));
        }
        if (sortDesc) {
            Collections.reverse(opcoes);
            final List<Opcao> renumeradas = new ArrayList<>();
            for (Opcao o : opcoes) {
                renumeradas.add(Opcao.simples(renumeradas.size(), o.label()));
            }
            opcoes.clear();
            opcoes.addAll(renumeradas);
        }
        final int padrao = sortDesc ? opcoes.size() - 1 : 0; // o menor numero
        final int i = perguntar(message, "number", opcoes, padrao, null);
        return Integer.parseInt(opcoes.get(i).label());
    }

    @Override
    public Integer getInteger(final String message, final int min, final int max, final int cutoff) {
        return getInteger(message, min, max, false);
    }

    @Override
    public boolean confirm(final CardView c, final String question, final boolean defaultIsYes, final List<String> options) {
        final List<String> rotulos = options == null || options.size() < 2 ? List.of("Sim", "Não") : options;
        final List<Opcao> opcoes = new ArrayList<>();
        for (String r : rotulos) {
            final String rotulo = Textos.botao(r);
            opcoes.add(c == null ? Opcao.simples(opcoes.size(), rotulo)
                    : new Opcao(opcoes.size(), rotulo, List.of((long) c.getId()), List.of()));
        }
        cobertura.traduziu("confirmar");
        final String texto = Textos.semCabecalhoDaCarta(question, c == null ? null : c.toString());
        return perguntar(texto, "confirm", opcoes, 1, null, null, null, cartasDaConfirmacao(c)) == 0; // opcional = nao
    }

    @Override
    public boolean showConfirmDialog(final String message, final String title, final String yesButtonText,
                                     final String noButtonText, final boolean defaultYes) {
        return confirm(null, message, defaultYes, List.of(yesButtonText, noButtonText));
    }

    @Override
    public int showOptionDialog(final String message, final String title, final FSkinProp icon,
                                final List<String> options, final int defaultOption) {
        if (options == null || options.isEmpty()) {
            return defaultOption;
        }
        final List<Opcao> opcoes = new ArrayList<>();
        for (String o : options) {
            opcoes.add(Opcao.simples(opcoes.size(), Textos.botao(o)));
        }
        cobertura.traduziu("opcao");
        return perguntar(message, "pickOne", opcoes, Math.max(0, Math.min(defaultOption, options.size() - 1)), null);
    }

    @Override
    public String showInputDialog(final String message, final String title, final FSkinProp icon, final String initialInput,
                                  final List<String> inputOptions, final boolean isNumeric) {
        if (inputOptions != null && !inputOptions.isEmpty()) {
            final int i = escolherUm(message, inputOptions, s -> s, false, 0);
            return inputOptions.get(Math.max(0, i));
        }
        if (isNumeric) {
            return String.valueOf(getInteger(message, 0, CORTE_SEM_TETO, false));
        }
        if (cobertura.naoTraduziu("texto livre")) {
            avisar("o Forge pediu texto livre (" + Textos.traduzir(message) + "), que a ponte ainda não traduz; usei o padrão");
        }
        return initialInput;
    }

    @Override
    public SpellAbilityView getAbilityToPlay(final CardView hostCard, final List<SpellAbilityView> abilities,
                                             final ITriggerEvent triggerEvent) {
        // Igual ao CMatchUI do desktop: uma habilidade so nao e escolha (o Forge passa por aqui
        // em todo conjurar, para os custos adicionais alternativos).
        if (abilities == null || abilities.isEmpty()) {
            return null;
        }
        if (abilities.size() == 1) {
            return abilities.get(0);
        }
        // Opcoes SEM a carta em objects: todas seriam a mesma carta (a fonte), e a mesa faz de opcao
        // com carta um clique nela, nao um botao — as duas habilidades do Cascading Cataracts viravam
        // um clique so no terreno, sem como escolher "{5}, {T}: Add five mana..." (02/12/2026).
        final List<String> rotulos = new ArrayList<>();
        for (SpellAbilityView sav : abilities) {
            rotulos.add(rotuloDe(sav));
        }
        final int i = escolherUm("Qual habilidade de " + rotuloDe(hostCard) + "?", rotulos, s -> s, true, 0);
        return i < 0 ? null : abilities.get(i);
    }

    @Override
    public GameEntityView chooseSingleEntityForEffect(final String title, final List<? extends GameEntityView> optionList,
                                                      final DelayedReveal delayedReveal, final boolean isOptional) {
        final List<GameEntityView> itens = new ArrayList<>(optionList);
        final int i = escolherUm(title, itens, null, isOptional, 0, olhadas(delayedReveal));
        return i < 0 ? null : itens.get(i);
    }

    @Override
    public List<GameEntityView> chooseEntitiesForEffect(final String title, final List<? extends GameEntityView> optionList,
                                                        final int min, final int max, final DelayedReveal delayedReveal) {
        return escolherVarios(title, new ArrayList<GameEntityView>(optionList), min, max, null, olhadas(delayedReveal));
    }

    /**
     * As cartas da revelacao adiada. O Forge de mesa as revela antes de escolher
     * ({@code CMatchUI.chooseSingleEntityForEffect}); jogada fora, o Commune with Nature so mostrava
     * as criaturas e as outras cartas olhadas sumiam sem ninguem ver.
     */
    private static List<CardView> olhadas(DelayedReveal revelacao) {
        if (revelacao == null || revelacao.getCards() == null) {
            return List.of();
        }
        return new ArrayList<>(revelacao.getCards());
    }

    /**
     * Dano de combate com varios bloqueadores, ou com atropelar: a pergunta de verdade. O ask
     * {@code divideCombatDamage} leva a criatura, o dano, os bloqueadores na ordem com o letal de
     * cada um e o defensor quando a sobra pode ir a ele ({@link DivisaoDeCombate#montar}); a
     * mesa devolve {@code assignCombatDamage} com a divisao, que a ponte confere pela regra do
     * Forge ({@link DivisaoDeCombate#problema}) — divisao ilegal vira {@code rejected} com o
     * motivo e a pergunta continua aberta. A opcao 0 ("Distribuicao padrao") e o prazo aplicam
     * a padrao: letal em ordem, sobra no ultimo bloqueador ou, com atropelar, no defensor (chave
     * {@code null}, como o Forge le).
     */
    @Override
    public Map<CardView, Integer> assignCombatDamage(final CardView attacker, final List<CardView> blockers, final int damage,
                                                     final GameEntityView defender, final boolean overrideOrder,
                                                     final boolean maySkip) {
        final Map<CardView, Integer> padrao = danoPadrao(attacker, blockers, damage, defender);
        if (blockers == null || blockers.isEmpty() || damage <= 0 || acabou()) {
            return padrao;
        }
        final DivisaoDeDano divisao = DivisaoDeCombate.montar(attacker, blockers, damage, defender, overrideOrder,
                padrao, assentos::de);
        cobertura.traduziu("atribuir dano de combate");
        antesDePerguntar.run();
        final String prompt = "Divida o dano de combate de " + divisao.attackerName() + " (" + damage + ")";
        final Perguntas.Aberta a = perguntas.abrirDivisaoDeDano(assento, prompt,
                List.of(Opcao.simples(0, "Distribuição padrão")), 0, divisao);
        try {
            while (true) {
                final Comando r = a.esperar(this::acabou);
                if (!(r instanceof Comando.DanoDeCombate d)) {
                    return padrao; // "Distribuicao padrao", prazo (com notice) ou fim de jogo
                }
                final String erro = DivisaoDeCombate.problema(divisao, d.pares(), d.defensor());
                if (erro == null) {
                    return DivisaoDeCombate.mapa(blockers, d.pares(), d.defensor());
                }
                a.rejeitar(erro);
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return padrao;
        } finally {
            a.fechar();
        }
    }

    /**
     * A distribuicao padrao do Forge (a que o {@code VAssignCombatDamage} da tela propoe ao
     * abrir): dano letal a cada bloqueador na ordem — 1 basta com toque mortal (CR 702.2c) —, e a
     * sobra vai ao defensor com atropelar (CR 702.19c) ou ao ultimo bloqueador sem ele.
     * Bloqueador ja com dano letal marcado leva 0: o dano dele nao muda nada.
     */
    static Map<CardView, Integer> danoPadrao(CardView attacker, List<CardView> blockers, int damage,
                                             GameEntityView defender) {
        final Map<CardView, Integer> out = new LinkedHashMap<>();
        final CardView.CardStateView estado = attacker == null ? null : attacker.getCurrentState();
        // getKeywords() e null numa view que nunca recebeu palavra-chave (hasDeathtouch daria NPE).
        final boolean comPalavras = estado != null && estado.getKeywords() != null;
        final boolean toqueMortal = comPalavras && estado.hasDeathtouch();
        final boolean atropelar = comPalavras && estado.hasTrample();
        int resta = Math.max(damage, 0);
        for (CardView b : blockers) {
            final int letal = toqueMortal ? 1 : Math.max(0, b.getLethalDamage());
            final int d = Math.min(resta, letal);
            out.put(b, d);
            resta -= d;
        }
        if (resta > 0) {
            if (blockers.isEmpty() || (defender != null && atropelar)) {
                out.put(null, resta);
            } else {
                out.merge(blockers.get(blockers.size() - 1), resta, Integer::sum);
            }
        }
        return out;
    }

    @Override
    public Map<Object, Integer> assignGenericAmount(final CardView effectSource, final Map<Object, Integer> target,
                                                    final int amount, final boolean atLeastOne, final String amountLabel) {
        // Dano dividido, escudos, marcadores, mana em qualquer combinacao: +/- por alvo na mesa (Fase 3).
        return ricas.dividir(effectSource, target, amount, atLeastOne, amountLabel);
    }

    @Override
    public List<CardView> manipulateCardList(final String title, final Iterable<CardView> cards,
                                             final Iterable<CardView> manipulable, final boolean toTop,
                                             final boolean toBottom, final boolean toAnywhere) {
        // Topo/fundo e ordem das cartas mexiveis numa pergunta so (Fase 3).
        return ricas.manipular(title, cards, manipulable, toTop || toAnywhere, toBottom || toAnywhere);
    }

    @Override
    public List<PaperCard> sideboard(final CardPool sideboard, final CardPool main, final String message) {
        return main.toFlatList(); // partida unica: nao ha sideboarding (secao 6.3)
    }

    @Override
    public void message(final String message, final String title) {
        avisar(Textos.traduzir(message));
    }

    @Override
    public void showErrorDialog(final String message, final String title) {
        avisar(Textos.traduzir(message));
    }

    /**
     * Nunca pula a fase pelo Forge: quem decide se uma prioridade vira pergunta e a propria
     * ponte, em {@link #awaitInput} ({@link Cardapio#seguirSozinho} com as {@link Paradas}).
     * Pular aqui calaria tambem o passo em que o jogador TEM o que jogar, que o Forge so
     * descobre depois de montar o Input.
     */
    @Override
    public boolean isUiSetToSkipPhase(final PlayerView playerTurn, final PhaseType phase) {
        return false;
    }

    // -----------------------------------------------------------------------
    // Sem tela: no-op
    // -----------------------------------------------------------------------

    @Override protected void updateCurrentPlayer(final PlayerView player) { }
    @Override public void openView(final TrackableCollection<PlayerView> myPlayers) { }
    @Override public void afterGameEnd() { }
    @Override public void showCombat() { }
    @Override public void flashIncorrectAction() { }
    @Override public void alertUser() { }
    @Override public void finishGame() { }
    @Override public GameState getGamestate() { return null; }
    @Override public void setPanelSelection(final CardView hostCard) { }
    @Override public void setCard(final CardView card) { }
    @Override public void setPlayerAvatar(final LobbyPlayer player, final IHasIcon ihi) { }
    @Override public void awaitNextInput() { }
    @Override public void updateRevealedCards(final TrackableCollection<CardView> collection) { }
    @Override public void setWeaklySelectable(final Iterable<CardView> cards) { }
    @Override public void clearWeaklySelectable() { }
}

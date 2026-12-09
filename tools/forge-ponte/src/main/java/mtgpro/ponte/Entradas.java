package mtgpro.ponte;

import forge.ai.ComputerUtilAbility;
import forge.ai.ComputerUtilMana;
import forge.ai.PlayerControllerAi;
import forge.card.MagicColor;
import forge.card.mana.ManaAtom;
import forge.game.Game;
import forge.game.mana.ManaCostBeingPaid;
import forge.game.mana.ManaPool;
import forge.gui.FThreads;
import mtgpro.ponte.modelo.Pagamento;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.card.CardCollectionView;
import forge.game.card.CardLists;
import forge.game.card.CardView;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.gamemodes.match.input.Input;
import forge.gamemodes.match.input.InputAttack;
import forge.gamemodes.match.input.InputBlock;
import forge.gamemodes.match.input.InputConfirm;
import forge.gamemodes.match.input.InputConfirmMulligan;
import forge.gamemodes.match.input.InputLockUI;
import forge.gamemodes.match.input.InputLondonMulligan;
import forge.gamemodes.match.input.InputPassPriority;
import forge.gamemodes.match.input.InputPayMana;
import forge.gamemodes.match.input.InputPlaybackControl;
import forge.gamemodes.match.input.InputSelectCardsForConvokeOrImprovise;
import forge.gamemodes.match.input.InputSelectEntitiesFromList;
import forge.gamemodes.match.input.InputSelectTargets;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Par;

import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.BooleanSupplier;

/**
 * Traduz o {@code Input} aberto do Forge (o "modo clique", secao 6.1) num {@link Cardapio}:
 * enumera o que e clicavel e guarda o clique de cada opcao. O Forge continua a unica fonte
 * de regra: a ponte so oferece o que o proprio Input mostra, e o clique passa pelo Input.
 *
 * <p>Monta na thread de jogo (que esta parada em {@code awaitInput}); as acoes rodam na
 * {@code ponte-edt}, como os cliques da tela do Forge.
 */
final class Entradas {
    /** Teto da varredura de acoes jogaveis (o mesmo papel do budget do {@code AvailableActions}). */
    private static final int TAMANHO_MAX_ROTULO = 90;
    private static final ZoneType[] ZONAS_DE_ACAO = {
        ZoneType.Hand, ZoneType.Battlefield, ZoneType.Flashback, ZoneType.Command,
    };
    /** Onde mora fonte de mana do pagamento manual: o campo, e a mao (Elvish Spirit Guide). */
    private static final ZoneType[] ZONAS_DE_FONTE = {ZoneType.Battlefield, ZoneType.Hand};
    /** CR 107.4f: cada simbolo phyrexiano pode ser pago com 2 de vida. */
    private static final int VIDA_POR_PHYREXIANO = 2;

    private final Game jogo;
    private final Player humano;
    private final Assentos assentos;
    private final GuiPonte gui;
    private final Cobertura cobertura;
    /**
     * O que o humano ja decidiu sobre a mao nova na pergunta do Londres, a espera da
     * confirmacao que o Forge faz DEPOIS dela. {@code null} = nada decidido; {@code TRUE} =
     * ficar; {@code FALSE} = mulligan de novo. Escrita na {@code ponte-edt} (o clique) e lida
     * na thread de jogo (a montagem do cardapio seguinte).
     */
    private volatile Boolean decisaoDoLondres;
    /** A confirmacao que ja recebeu a decisao do Londres (o mesmo Input pode ser montado de novo). */
    private volatile Input confirmacaoDecidida;
    private volatile boolean ficarNaConfirmacao;

    Entradas(Game jogo, Player humano, Assentos assentos, GuiPonte gui, Cobertura cobertura) {
        this.jogo = jogo;
        this.humano = humano;
        this.assentos = assentos;
        this.gui = gui;
        this.cobertura = cobertura;
    }

    /** {@code null} quando o Input nao pede nada a ninguem (tela travada, playback). */
    Cardapio montar(Input inp) {
        if (inp == null || inp instanceof InputLockUI || inp instanceof InputPlaybackControl) {
            return null;
        }
        final Cardapio c;
        if (inp instanceof InputPassPriority p) {
            c = prioridade(p);
        } else if (inp instanceof InputConfirmMulligan m) {
            c = confirmacaoDoLondres(m);
        } else if (inp instanceof InputLondonMulligan l) {
            c = londres(l);
        } else if (inp instanceof InputAttack a) {
            c = ataque(a);
        } else if (inp instanceof InputBlock b) {
            c = bloqueio(b);
        } else if (inp instanceof InputSelectTargets t) {
            c = alvos(t);
        } else if (inp instanceof InputPayMana pm) {
            c = pagamento(pm);
        } else if (inp instanceof InputSelectEntitiesFromList<?> s) {
            c = selecao(s);
        } else if (inp instanceof InputSelectCardsForConvokeOrImprovise cv) {
            c = convocar(cv);
            if (c == null) {
                return generico(inp);
            }
        } else if (inp instanceof InputConfirm cf) {
            c = confirmacao(cf);
        } else {
            return generico(inp);
        }
        cobertura.traduziu(nomeDoInput(inp));
        return c;
    }

    // -----------------------------------------------------------------------
    // Prioridade
    // -----------------------------------------------------------------------

    private Cardapio prioridade(InputPassPriority inp) {
        final Cardapio c = new Cardapio("Sua vez de agir", "priority");
        c.padrao = c.add("Passar", () -> {
            inp.passPriority();
            return true;
        });
        final Set<String> vistas = new HashSet<>();
        final List<SpellAbility> mana = new ArrayList<>();
        for (SpellAbility sa : jogaveis(mana)) {
            final Card carta = sa.getHostCard();
            final String rotulo = rotuloDeAcao(sa);
            // Quatro Mountains na mao sao uma opcao so, com as quatro em objects (a dobra de
            // human.rs::dobrar_opcoes). No campo cada permanente e a sua opcao: o clique numa
            // criatura tem de ativar ESSA criatura, nao a primeira com o mesmo nome.
            if (carta.isInZone(ZoneType.Hand)) {
                c.addDobrando(rotulo, carta.getId(), () -> inp.selectAbility(sa));
            } else if (vistas.add(rotulo + "#" + carta.getId())) {
                // A MESMA carta com o MESMO rotulo e uma opcao so: o comandante na zona de comando
                // vinha duas vezes ("Conjurar Krenko, Mob Boss" x2, a magica e a permissao de
                // conjurar da zona de comando do "Commander Effect"; jogando em 12/10/2026).
                c.add(rotulo, List.of((long) carta.getId()), List.of(), () -> inp.selectAbility(sa));
            }
        }
        // Gerar mana na prioridade, como clicar no terreno no Forge de mesa: a mana vai ao pool e
        // a prioridade volta. Habilidade de mana com custo de mana ({5}, {T}: do Cascading
        // Cataracts) pede o pagamento como qualquer custo, na thread de jogo.
        for (SpellAbility sa : mana) {
            final Card carta = sa.getHostCard();
            final String rotulo = "Gerar mana com " + nome(carta) + ": " + curto(sa.toString());
            if (vistas.add(rotulo + "#" + carta.getId())) {
                c.soMana.add(c.add(rotulo, List.of((long) carta.getId()), List.of(), () -> inp.selectAbility(sa)));
            }
        }
        return c;
    }

    /**
     * O que o humano pode fazer agora. Mesmo criterio do {@code AvailableActions} do Forge:
     * jogavel, pagavel e com alvo possivel, avaliado sob um controlador de IA para que custo
     * com X nao abra pergunta no meio da varredura. As habilidades de mana ativaveis vao para
     * {@code mana}, fora da lista devolvida (viram "Gerar mana com X", que nao conta para
     * perguntar: {@link Cardapio#soMana}).
     */
    private List<SpellAbility> jogaveis(List<SpellAbility> mana) {
        final List<SpellAbility> out = new ArrayList<>();
        humano.runWithController(() -> {
            final ManaPossivel possivel = manaPossivel();
            for (ZoneType z : ZONAS_DE_ACAO) {
                for (Card carta : humano.getCardsIn(z)) {
                    for (SpellAbility sa : carta.getAllPossibleAbilities(humano, true)) {
                        if (sa.isManaAbility()) {
                            if (manaAtivavel(sa, possivel)) {
                                mana.add(sa);
                            }
                            continue;
                        }
                        // Custo com X fica de fora do filtro: a conta da IA escolhe o X por conta
                        // propria e recusava Blaze com terra de sobra; o pagamento do Forge decide.
                        final boolean pagavel = sa.getPayCosts() == null || !sa.getPayCosts().hasManaCost()
                                || sa.getPayCosts().getTotalMana().countX() > 0
                                || ComputerUtilMana.canPayManaCost(sa, humano, 0, false)
                                || possivel.cabe(sa);
                        if (pagavel && ComputerUtilAbility.isFullyTargetable(sa)) {
                            out.add(sa);
                        }
                    }
                }
            }
        }, new PlayerControllerAi(jogo, humano, humano.getOriginalLobbyPlayer()));
        return out;
    }

    /**
     * Quanta mana o humano ainda faz, por carta, contando o pool. Existe por causa da IA: o
     * {@code ComputerUtilMana} so enxerga habilidade de mana com custo de mana se for um filtro
     * simples ({@code getAIPlayableMana} pula "{5}, {T}: Add five mana in any combination of
     * colors"). Com uma dessas no campo, o "pagavel" da IA escondia a magica que so ela paga
     * (Colossal Dreadmaw sem fonte verde alem do Cascading Cataracts; relato de 02/12/2026).
     *
     * @param porCarta o liquido de cada fonte: o maior "gera menos o que custa" das habilidades
     *                 dela ativaveis agora (no minimo 0)
     * @param ignoradaPelaIa alguma habilidade de mana ativavel tem custo de mana
     */
    private record ManaPossivel(java.util.Map<Card, Integer> porCarta, int pool, boolean ignoradaPelaIa) {
        int total(Card sem) {
            int t = pool;
            for (java.util.Map.Entry<Card, Integer> e : porCarta.entrySet()) {
                if (e.getKey() != sem) {
                    t += e.getValue();
                }
            }
            return t;
        }

        /** So a quantidade (cor e com o Forge): vale quando a IA nao enxerga uma das fontes. */
        boolean cabe(SpellAbility sa) {
            return ignoradaPelaIa && total(null) >= sa.getPayCosts().getTotalMana().getCMC();
        }
    }

    private ManaPossivel manaPossivel() {
        final java.util.Map<Card, Integer> porCarta = new java.util.HashMap<>();
        boolean ignorada = false;
        for (ZoneType z : ZONAS_DE_FONTE) {
            for (Card carta : humano.getCardsIn(z)) {
                int melhor = -1;
                for (SpellAbility ma : carta.getManaAbilities()) {
                    ma.setActivatingPlayer(humano);
                    if (!ma.canPlay()) {
                        continue;
                    }
                    final int custo = ComputerUtilMana.getGenericCostToActivate(ma);
                    ignorada |= custo > 0;
                    melhor = Math.max(melhor, Math.max(0, ma.amountOfManaGenerated(true) - custo));
                }
                if (melhor >= 0) {
                    porCarta.put(carta, melhor);
                }
            }
        }
        return new ManaPossivel(porCarta, humano.getManaPool().totalMana(), ignorada);
    }

    /** Ativavel agora; com custo de mana, as OUTRAS fontes (e o pool) cobrem o custo. */
    private static boolean manaAtivavel(SpellAbility sa, ManaPossivel possivel) {
        final int custo = sa.getPayCosts() == null || !sa.getPayCosts().hasManaCost()
                ? 0 : sa.getPayCosts().getTotalMana().getCMC();
        return custo == 0 || possivel.total(sa.getHostCard()) >= custo;
    }

    private String rotuloDeAcao(SpellAbility sa) {
        final String nome = sa.getHostCard().getName();
        if (sa.isLandAbility()) {
            return "Jogar " + nome;
        }
        if (sa.isSpell()) {
            final boolean variante = sa.getHostCard().getAllPossibleAbilities(humano, false).stream()
                    .filter(SpellAbility::isSpell).count() > 1;
            return variante ? "Conjurar " + nome + ": " + curto(sa.toString()) : "Conjurar " + nome;
        }
        return "Ativar " + nome + ": " + curto(sa.toString());
    }

    // -----------------------------------------------------------------------
    // Mulligan
    // -----------------------------------------------------------------------

    private Cardapio mulligan(InputConfirmMulligan inp) {
        // Serum Powder: o InputConfirmMulligan aceita o clique nela na mao (onCardSelected).
        final Map<Long, Cardapio.Acao> serumPowders = new LinkedHashMap<>();
        for (Card carta : humano.getCardsIn(ZoneType.Hand)) {
            if ("Serum Powder".equals(carta.getName())) {
                serumPowders.put((long) carta.getId(), () -> inp.selectCard(carta, null, null));
            }
        }
        return Cardapio.mulligan(() -> {
            inp.selectButtonOK();
            return true;
        }, () -> {
            inp.selectButtonCancel();
            return true;
        }, serumPowders, () -> trocaDaMaoAssentou(inp));
    }

    /**
     * O {@code onCardSelected} da Serum Powder liga {@code cardSelectLocked} antes de mandar a
     * troca (exilar e comprar) para a thread do jogo, que o desliga no fim; recusada no confirm,
     * ele nem liga. Campo sumido num Forge novo: assenta na hora, como antes.
     */
    private static boolean trocaDaMaoAssentou(InputConfirmMulligan inp) {
        final Boolean travada = Campos.ler(inp, "cardSelectLocked", Boolean.class);
        return travada == null || !travada;
    }

    /**
     * A confirmacao "Ficar com esta mao?" que o Forge faz DEPOIS do Londres. Neste Forge o
     * {@code LondonMulligan.mulliganDraw} compra as 7 e ja pede as N do fundo, e so entao
     * pergunta de novo se fica: a mesa perguntava a mesma coisa duas vezes seguidas (relato do
     * usuario, 12/10/2026). Quando o humano ja decidiu na pergunta do Londres (devolveu as
     * cartas = ficar; "Mulligan de novo" = outra mao), a confirmacao sai com uma opcao so, a
     * decidida, e a ponte responde sozinha ({@link Cardapio#seguirSozinho}). Sem decisao (o
     * primeiro "Ficar?", ou o mulligan gratis da mesa de 3-4, que nao devolve nada) a pergunta e
     * a de sempre.
     */
    private Cardapio confirmacaoDoLondres(InputConfirmMulligan inp) {
        final Boolean decidida = decisaoDoLondres;
        if (decidida != null) {
            decisaoDoLondres = null;
            confirmacaoDecidida = inp;
            ficarNaConfirmacao = decidida;
        }
        if (inp != confirmacaoDecidida) {
            return mulligan(inp);
        }
        cobertura.traduziu("confirmacao do Londres respondida sozinha");
        final Cardapio c = new Cardapio("Ficar com esta mão?", "mulligan");
        if (ficarNaConfirmacao) {
            c.padrao = c.add("Ficar com a mão", () -> {
                inp.selectButtonOK();
                return true;
            });
        } else {
            c.padrao = c.add("Mulligan", () -> {
                inp.selectButtonCancel();
                return true;
            });
        }
        return c;
    }

    /**
     * Londres incremental (secao 6.3): uma opcao por carta da mao; ao chegar em N a ponte
     * aperta OK sozinha. "Escolher automaticamente" e o botao Auto do Forge e o padrao seguro.
     * Devolver as cartas e a decisao de FICAR com a mao nova; "Mulligan de novo" e a de trocar
     * outra vez — a confirmacao que o Forge faz em seguida sai respondida
     * ({@link #confirmacaoDoLondres}), como no Londres de verdade (CR 103.5: ve as 7, decide,
     * e so quem fica poe cartas no fundo).
     */
    private Cardapio londres(InputLondonMulligan inp) {
        final int devolver = Campos.inteiro(inp, "toReturn", -1);
        final CardCollectionView escolhidas = inp.getSelectedCards();
        final int faltam = devolver - escolhidas.size();
        if (devolver > 0) {
            return londresComDecisao(inp, devolver, escolhidas, faltam);
        }
        final Cardapio c = new Cardapio("Devolver " + devolver + " carta(s) ao fundo do deck", "pickMany");
        if (devolver == 0) {
            // Mulligan gratis da mesa de 3-4 (Commander): nada a devolver. Uma opcao so, e a ponte
            // segue sozinha (Cardapio.seguirSozinho) — antes perguntava "Devolver 0 carta(s)" com
            // Concluir e Escolher automaticamente (jogando em 12/10/2026).
            c.padrao = c.add("Concluir", () -> {
                inp.selectButtonOK();
                return true;
            });
            return c;
        }
        final Set<String> vistos = new HashSet<>();
        for (Card carta : humano.getCardsIn(ZoneType.Hand)) {
            final boolean ja = escolhidas.contains(carta);
            final String rotulo = ja ? "Manter " + carta.getName() + " na mão"
                    : "Devolver " + carta.getName() + " ao fundo (" + (escolhidas.size() + 1) + " de " + devolver + ")";
            if ((!ja && faltam <= 0) || !vistos.add(rotulo)) {
                continue;
            }
            c.add(rotulo, List.of((long) carta.getId()), List.of(), () -> {
                final boolean ok = inp.selectCard(carta, null, null);
                if (ok && devolver >= 0 && inp.getSelectedCards().size() == devolver) {
                    inp.selectButtonOK();
                }
                return ok;
            });
        }
        if (faltam <= 0) {
            c.add("Concluir", () -> {
                inp.selectButtonOK();
                return true;
            });
        }
        c.padrao = c.add("Escolher automaticamente", () -> {
            inp.selectButtonCancel();
            return true;
        });
        return c;
    }

    /**
     * O Londres que devolve cartas: a mesma pergunta incremental, e cada saida dela anota a
     * decisao sobre a mao nova para a confirmacao que vem depois. Devolver as N (clicando, por
     * "Concluir" ou "Escolher automaticamente") = ficar; "Mulligan de novo" escolhe as N
     * sozinho (o Forge exige N antes de seguir) e anota trocar de novo. So aparece quando a
     * confirmacao seguinte vai existir: o Forge so pergunta se N ainda cabe na mao maxima.
     */
    private Cardapio londresComDecisao(InputLondonMulligan inp, int devolver, CardCollectionView escolhidas,
                                       int faltam) {
        final String prompt = "Mão nova: devolva " + devolver + (devolver == 1 ? " carta" : " cartas")
                + " ao fundo do deck para ficar com ela";
        final Cardapio c = new Cardapio(prompt, "pickMany");
        // Exatamente N (CR 103.5): a faixa da mesa e N..N.
        c.min = devolver;
        c.max = devolver;
        final Set<String> vistos = new HashSet<>();
        for (Card carta : humano.getCardsIn(ZoneType.Hand)) {
            final boolean ja = escolhidas.contains(carta);
            final String rotulo = ja ? "Manter " + carta.getName() + " na mão"
                    : "Devolver " + carta.getName() + " ao fundo (" + (escolhidas.size() + 1) + " de " + devolver + ")";
            if ((!ja && faltam <= 0) || !vistos.add(rotulo)) {
                continue;
            }
            c.add(rotulo, List.of((long) carta.getId()), List.of(), () -> {
                final boolean ok = inp.selectCard(carta, null, null);
                if (ok && inp.getSelectedCards().size() == devolver) {
                    decisaoDoLondres = Boolean.TRUE;
                    inp.selectButtonOK();
                }
                return ok;
            });
        }
        if (faltam <= 0) {
            c.add("Concluir", () -> {
                decisaoDoLondres = Boolean.TRUE;
                inp.selectButtonOK();
                return true;
            });
        }
        c.padrao = c.add("Escolher automaticamente", () -> {
            decisaoDoLondres = Boolean.TRUE;
            completarLondres(inp, devolver);
            return true;
        });
        if (devolver + 1 <= humano.getMaxHandSize()) {
            c.add("Mulligan de novo (devolverá " + (devolver + 1) + ")", () -> {
                decisaoDoLondres = Boolean.FALSE;
                completarLondres(inp, devolver);
                return true;
            });
        }
        return c;
    }

    /**
     * Fecha o Londres com as N cartas: o botao Auto do Forge completa as que faltam. Com as N ja
     * escolhidas e o OK — o Auto ({@code onCancel}) com zero faltando devolveria a MAO INTEIRA
     * (o laco dele so para quando o contador bate o que falta, e zero nunca bate).
     */
    private static void completarLondres(InputLondonMulligan inp, int devolver) {
        if (inp.getSelectedCards().size() < devolver) {
            inp.selectButtonCancel();
        } else {
            inp.selectButtonOK();
        }
    }

    // -----------------------------------------------------------------------
    // Combate
    // -----------------------------------------------------------------------

    private Cardapio ataque(InputAttack inp) {
        final Combat combate = combateDe(inp);
        final Cardapio c = new Cardapio("Declarar atacantes", "attack");
        c.padrao = c.add("Não atacar", () -> {
            recolherAtacantes(inp, combate);
            inp.selectButtonOK();
            return true;
        });
        if (combate == null) {
            return c;
        }
        final List<GameEntity> defensores = new ArrayList<>(combate.getDefenders());
        final List<Card> aptas = new ArrayList<>();
        for (Card cr : humano.getCreaturesInPlay()) {
            for (GameEntity d : defensores) {
                if (CombatUtil.canAttack(cr, d)) {
                    aptas.add(cr);
                    break;
                }
            }
        }
        if (aptas.isEmpty()) {
            return c;
        }
        // Mesa de 3-4: todo rotulo diz CONTRA QUEM (o achado de human.rs::rotular, "Atacar com X"
        // sem defensor numa mesa de quatro). Duelo: o oponente fica implicito, como antes.
        final List<Player> jogadores = new ArrayList<>();
        for (GameEntity d : defensores) {
            if (d instanceof Player p) {
                jogadores.add(p);
            }
        }
        final boolean variosOponentes = jogadores.size() > 1;
        for (Player alvo : variosOponentes ? jogadores : jogadores.subList(0, Math.min(1, jogadores.size()))) {
            final String rotulo = variosOponentes ? "Atacar " + nomeDe(alvo) + " com tudo" : "Atacar com tudo";
            c.add(rotulo, ids(aptas), List.of(assento(alvo)), () -> {
                recolherAtacantes(inp, combate);
                escolherDefensor(inp, alvo);
                inp.selectButtonCancel(); // sem atacante declarado, o Cancel do Forge e o "Alpha Strike"
                inp.selectButtonOK();
                return true;
            });
        }
        final GameEntity primeiro = defensores.isEmpty() ? null : defensores.get(0);
        for (GameEntity d : defensores) {
            for (Card cr : aptas) {
                if (!CombatUtil.canAttack(cr, d)) {
                    continue;
                }
                final String rotulo = d == primeiro && !variosOponentes ? "Atacar com " + nome(cr)
                        : "Atacar " + nomeDe(d) + " com " + nome(cr);
                // Defensor jogador vai em players (o assento); planeswalker/batalha nao entra em
                // objects, porque a mesa trata a uniao dos objects como "quem pode atacar".
                final List<Integer> quem = d instanceof Player p ? List.of(assento(p)) : List.of();
                c.add(rotulo, List.of((long) cr.getId()), quem, () -> {
                    recolherAtacantes(inp, combate);
                    escolherDefensor(inp, d);
                    final boolean ok = inp.selectCard(cr, null, null);
                    inp.selectButtonOK();
                    return ok;
                });
            }
        }
        c.formaDosPares = Perguntas.Forma.ATAQUE;
        c.pares = cmd -> atacarPorPares(inp, combate, (Comando.Ataque) cmd);
        return c;
    }

    /** Reencena os cliques par a par (secao 6.3): defensor, atacante; confere; OK ou desfaz. */
    private String atacarPorPares(InputAttack inp, Combat combate, Comando.Ataque a) {
        recolherAtacantes(inp, combate);
        for (Par<Long, Defensor> par : a.pares()) {
            final Card cr = jogo.findById(par.primeiro().intValue());
            final GameEntity d = entidade(par.segundo());
            if (cr == null || !cr.getController().equals(humano) || !cr.isInZone(ZoneType.Battlefield)) {
                recolherAtacantes(inp, combate);
                return "objeto " + par.primeiro() + " não é uma criatura sua no campo";
            }
            if (d == null || !combate.getDefenders().contains(d)) {
                recolherAtacantes(inp, combate);
                return "defensor inválido para " + nome(cr);
            }
            escolherDefensor(inp, d);
            inp.selectCard(cr, null, null);
            if (!combate.isAttacking(cr, d)) {
                recolherAtacantes(inp, combate);
                return nome(cr) + " não pode atacar " + nomeDe(d);
            }
        }
        if (!CombatUtil.validateAttackers(combate)) {
            recolherAtacantes(inp, combate);
            return "ataque inválido: algum requisito ou restrição de ataque não foi cumprido";
        }
        inp.selectButtonOK();
        return null;
    }

    private static void recolherAtacantes(InputAttack inp, Combat combate) {
        if (combate != null && !combate.getAttackers().isEmpty()) {
            inp.selectButtonCancel(); // com atacante declarado, o Cancel do Forge e o "Call Back"
        }
    }

    private static void escolherDefensor(InputAttack inp, GameEntity d) {
        if (d instanceof Player p) {
            inp.selectPlayer(p, null);
        } else if (d instanceof Card pw) {
            inp.selectCard(pw, null, null);
        }
    }

    private Cardapio bloqueio(InputBlock inp) {
        final Combat combate = combateDe(inp);
        final Player defensor = Campos.ler(inp, "defender", Player.class) == null
                ? humano : Campos.ler(inp, "defender", Player.class);
        final Cardapio c = new Cardapio("Declarar bloqueadores", "block");
        c.padrao = c.add("Não bloquear", () -> {
            soltarBloqueadores(combate, defensor);
            inp.selectButtonOK();
            return true;
        });
        if (combate == null) {
            return c;
        }
        soltarBloqueadores(combate, defensor);
        for (Card at : combate.getAttackers()) {
            for (Card bl : defensor.getCreaturesInPlay()) {
                if (!CombatUtil.canBlock(at, bl, combate)) {
                    continue;
                }
                c.add("Bloquear " + nome(at) + " com " + nome(bl), List.of((long) bl.getId(), (long) at.getId()),
                        List.of(), () -> {
                            soltarBloqueadores(combate, defensor);
                            inp.selectCard(at, null, null);
                            final boolean ok = inp.selectCard(bl, null, null);
                            inp.selectButtonOK();
                            return ok;
                        });
            }
        }
        c.formaDosPares = Perguntas.Forma.BLOQUEIO;
        c.pares = cmd -> bloquearPorPares(inp, combate, defensor, (Comando.Bloqueio) cmd);
        return c;
    }

    private String bloquearPorPares(InputBlock inp, Combat combate, Player defensor, Comando.Bloqueio b) {
        soltarBloqueadores(combate, defensor);
        for (Par<Long, Long> par : b.pares()) {
            final Card bl = jogo.findById(par.primeiro().intValue());
            final Card at = jogo.findById(par.segundo().intValue());
            if (bl == null || !bl.getController().equals(defensor) || !bl.isInZone(ZoneType.Battlefield)) {
                soltarBloqueadores(combate, defensor);
                return "objeto " + par.primeiro() + " não é uma criatura sua no campo";
            }
            if (at == null || !combate.isAttacking(at)) {
                soltarBloqueadores(combate, defensor);
                return "objeto " + par.segundo() + " não está atacando";
            }
            inp.selectCard(at, null, null);
            inp.selectCard(bl, null, null);
            if (!combate.isBlocking(bl, at)) {
                soltarBloqueadores(combate, defensor);
                return nome(bl) + " não pode bloquear " + nome(at);
            }
        }
        final String erro = CombatUtil.validateBlocks(combate, defensor);
        if (erro != null) {
            soltarBloqueadores(combate, defensor);
            return "bloqueio inválido: " + erro;
        }
        inp.selectButtonOK();
        return null;
    }

    private static void soltarBloqueadores(Combat combate, Player defensor) {
        if (combate == null) {
            return;
        }
        for (Card b : new ArrayList<>(CardLists.filterControlledBy(combate.getAllBlockers(), defensor))) {
            combate.removeFromCombat(b);
        }
    }

    private Combat combateDe(Input inp) {
        final Combat c = Campos.ler(inp, "combat", Combat.class);
        return c != null ? c : jogo.getCombat();
    }

    // -----------------------------------------------------------------------
    // Alvos, pagamento, selecao, confirmacao
    // -----------------------------------------------------------------------

    /**
     * Alvos no formato do motor MTGPRO ({@link Cardapio#addAlvo}): a fonte primeiro em
     * {@code objects}, o alvo de jogador em {@code players}. "Concluir" e "Cancelar" vem por
     * ultimo e sem carta — sao os botoes da mesa durante o modo de alvo, nunca um alvo.
     */
    private Cardapio alvos(InputSelectTargets inp) {
        final SpellAbility sa = Campos.ler(inp, "sa", SpellAbility.class);
        final Card host = sa == null ? null : sa.getHostCard();
        final Long fonte = host == null ? null : (long) host.getId();
        final Cardapio c = new Cardapio(Textos.alvo(host == null ? null : nome(host), gui.ultimoPrompt(inp)), "targets");
        final Set<Card> marcados = new HashSet<>();
        if (sa != null) {
            marcados.addAll(sa.getTargets().getTargetCards());
        }
        for (CardView cv : gui.selecionaveis()) {
            final Card carta = jogo.findByView(cv);
            if (carta == null) {
                continue;
            }
            final String rotulo = (marcados.contains(carta) ? "Remover alvo: " : "Alvo: ") + nome(carta);
            c.addAlvo(fonte, (long) carta.getId(), null, rotulo, () -> {
                inp.selectCard(carta, null, null);
                return true; // alvo recusado fica na mensagem do Forge e a pergunta volta
            });
        }
        if (sa != null) {
            for (Player p : jogo.getPlayers()) {
                if (sa.canTarget(p)) {
                    // Jogador ja marcado (alvo multiplo: Arc Lightning nele e numa criatura): o clique
                    // de novo DESMARCA no Forge, e o rotulo diz isso, como o da carta.
                    final boolean marcado = com.google.common.collect.Iterables.contains(sa.getTargets().getTargetPlayers(), p);
                    c.addAlvo(fonte, null, assento(p), (marcado ? "Remover alvo: " : "Alvo: ") + nomeDe(p), () -> {
                        inp.selectPlayer(p, null);
                        return true;
                    });
                }
            }
        }
        botoes(c, inp, "Concluir", "Cancelar");
        return c;
    }

    /**
     * Pagamento de mana (secao 6.3): "Pagar automaticamente" (o botao Auto do Forge) continua o
     * primeiro e o botao principal da mesa; Fase 3 acrescenta o modo manual — uma opcao por fonte
     * que ainda paga parte do custo (a carta em {@code objects}: o clique nela na mesa paga), uma
     * por cor de mana flutuando, e a vida pelo simbolo phyrexiano. Cada clique abate do custo e a
     * pergunta volta com o que falta ({@link Pagamento#remaining}); "Cancelar" desfaz o que ja foi
     * pago (o Forge devolve a mana e desvira as fontes). O padrao do prazo segue o de antes:
     * cancelar quando da, senao o automatico.
     */
    private Cardapio pagamento(InputPayMana inp) {
        final SpellAbility sa = Campos.ler(inp, "saPaidFor", SpellAbility.class);
        final Card host = sa == null ? null : sa.getHostCard();
        final ManaCostBeingPaid custo = Campos.ler(inp, "manaCost", ManaCostBeingPaid.class);
        final List<Pagamento.Indisponivel> indisponiveis = custo == null ? List.of() : fontesComEnjoo();
        final Cardapio c = new Cardapio(Textos.pagamento(host == null ? null : nome(host), gui.ultimoPrompt(inp))
                + Textos.fontesIndisponiveis(indisponiveis), "payMana");
        final GuiPonte.Botoes b = gui.botoes(inp);
        int cancelar = -1;
        Integer auto = null;
        if (b.habilitado1()) {
            auto = c.add("Pagar automaticamente", () -> {
                inp.selectButtonOK();
                return true;
            });
            c.assincronas.add(auto);
            c.padrao = auto;
        }
        final List<Integer> fontes = custo == null ? List.of() : fontesManuais(c, inp);
        final List<Integer> pool = custo == null ? List.of() : manaFlutuando(c, inp, custo);
        final Integer vida = custo == null ? null : vidaPhyrexiana(c, inp, custo, sa);
        if (b.habilitado2()) {
            cancelar = c.add("Cancelar", () -> {
                inp.selectButtonCancel();
                return true;
            });
            c.padrao = cancelar;
        }
        if (custo != null && !c.vazio()) {
            c.detalhe = new Pagamento(custo.toString(false, humano.getManaPool()), auto,
                    cancelar >= 0 ? cancelar : null, fontes, pool, vida, indisponiveis);
            cobertura.traduziu("pagamento manual de mana");
        }
        if (c.vazio()) {
            // Sem Auto (custo que a IA nao sabe pagar) e sem Cancel: pagamento manual e Fase 3.
            avisarSemTraducao("pagamento manual de mana",
                    "o Forge pediu pagamento manual de mana, que a ponte ainda nao traduz; cancelei");
            c.padrao = c.add("Cancelar", () -> {
                inp.selectButtonCancel();
                return true;
            });
        }
        return c;
    }

    /**
     * As fontes de mana do humano que ainda pagam parte do custo — o mesmo filtro que o Forge usa
     * para acender a carta ({@code getUsefulManaAbilities}: alguma habilidade de mana jogavel agora
     * e que produz uma cor que o custo aceita). Uma opcao por PERMANENTE, sem dobrar por nome: o
     * clique na mesa vira esta carta. O efeito roda na thread do Forge e o pagamento continua
     * aberto, por isso a opcao assenta pela trava do proprio Input ({@code isActivatingManaAbility}),
     * lida na {@code ponte-edt}, onde o Input a escreve.
     */
    @SuppressWarnings("deprecation") // getUsefulManaAbilities: o filtro de "esta fonte paga" do proprio Forge
    private List<Integer> fontesManuais(Cardapio c, InputPayMana inp) {
        final List<Integer> out = new ArrayList<>();
        final BooleanSupplier assentou = () -> {
            final boolean[] livre = {true};
            FThreads.invokeInEdtAndWait(() -> livre[0] = !inp.isActivatingManaAbility());
            return livre[0];
        };
        for (ZoneType z : ZONAS_DE_FONTE) {
            for (Card carta : humano.getCardsIn(z)) {
                if (inp.getUsefulManaAbilities(carta).isEmpty()) {
                    continue;
                }
                final int i = c.add("Pagar com " + nome(carta), List.of((long) carta.getId()), List.of(),
                        () -> inp.selectCard(carta, null, null));
                c.assentaQuando.put(i, assentou);
                out.add(i);
            }
        }
        return out;
    }

    /**
     * Fontes de mana do humano que o Forge tira da lista em silencio por enjoo de invocacao: a
     * criatura que entrou neste turno, desvirada, com habilidade de mana que vira ({T}). O
     * {@code getUsefulManaAbilities} so diz "nao"; sem isto o Myr conjurado no turno sumia do
     * pagamento sem explicacao (relato de 02/12/2026).
     */
    private List<Pagamento.Indisponivel> fontesComEnjoo() {
        final List<Pagamento.Indisponivel> out = new ArrayList<>();
        for (Card carta : humano.getCardsIn(ZoneType.Battlefield)) {
            if (!carta.isUntapped() || !carta.isAbilitySick()) {
                continue;
            }
            for (SpellAbility ma : carta.getManaAbilities()) {
                if (ma.getPayCosts() != null && ma.getPayCosts().hasTapCost()) {
                    out.add(new Pagamento.Indisponivel(nome(carta), List.of((long) carta.getId()),
                            Textos.MOTIVO_ENJOO));
                    break;
                }
            }
        }
        return out;
    }

    /** Mana ja flutuando que paga parte do custo: uma opcao por cor ("Usar {R} do pool"). */
    private List<Integer> manaFlutuando(Cardapio c, InputPayMana inp, ManaCostBeingPaid custo) {
        final List<Integer> out = new ArrayList<>();
        final ManaPool pool = humano.getManaPool();
        for (final byte cor : ManaAtom.MANATYPES) {
            if (pool.getAmountOfColor(cor) <= 0 || !custo.isAnyPartPayableWith(cor, pool)) {
                continue;
            }
            final String simbolo = "{" + MagicColor.Color.fromByte(cor).getShortName() + "}";
            out.add(c.add("Usar " + simbolo + " do pool", () -> {
                inp.useManaFromPool(cor);
                return true;
            }));
        }
        return out;
    }

    /** Simbolo phyrexiano no custo: pagar 2 de vida no lugar (o clique no retrato, no Forge desktop). */
    private Integer vidaPhyrexiana(Cardapio c, InputPayMana inp, ManaCostBeingPaid custo, SpellAbility sa) {
        if (!custo.containsPhyrexianMana() || !humano.canPayLife(VIDA_POR_PHYREXIANO, false, sa)) {
            return null;
        }
        return c.add("Pagar " + VIDA_POR_PHYREXIANO + " de vida no lugar de um símbolo phyrexiano", () -> {
            inp.selectPlayer(humano, null);
            return true;
        });
    }

    private Cardapio selecao(InputSelectEntitiesFromList<?> inp) {
        final Integer maxLido = Campos.ler(inp, "max", Integer.class);
        final int max = maxLido == null ? 1 : maxLido;
        final Collection<?> escolhidas = inp.getSelected();
        final Cardapio c = new Cardapio(Textos.traduzir(gui.ultimoPrompt(inp)), max > 1 ? "pickMany" : "pickOne");
        if (max > 1) {
            // InputSelectManyBase.min/max; o teto corta no numero de itens (Forge usa MAX_VALUE).
            c.faixa(Campos.ler(inp, "min", Integer.class), maxLido, inp.getValidChoices().size());
        }
        for (Object v : inp.getValidChoices()) {
            final boolean ja = escolhidas.contains(v);
            if (v instanceof Card carta) {
                c.add((ja ? "Desmarcar " : "") + nome(carta), List.of((long) carta.getId()), List.of(),
                        () -> inp.selectCard(carta, null, null));
            } else if (v instanceof Player p) {
                c.add((ja ? "Desmarcar " : "") + nomeDe(p), List.of(), List.of(assento(p)), () -> {
                    inp.selectPlayer(p, null);
                    return true;
                });
            }
        }
        botoes(c, inp, "Concluir (" + escolhidas.size() + " selecionados)", "Cancelar");
        return c;
    }

    /**
     * Convocar, Improvisar e Waterbend: o mesmo escolher-varios do {@link #selecao}, com as
     * criaturas/artefatos desvirados em {@code objects}. Este Input nao publica selecionaveis
     * (so o de lista e o de alvo chamam {@code setSelectables}), entao no generico a mesa via
     * so "OK" e o custo caia inteiro na mana (Whir of Invention na mao; achado de 04/12/2026).
     * O clique passa pelo {@code selectCard} do Input, que paga o simbolo e pode recusar a carta.
     * {@code null} quando o campo da lista sumiu do Forge: quem chamou cai no generico.
     */
    private Cardapio convocar(InputSelectCardsForConvokeOrImprovise inp) {
        final CardCollectionView disponiveis = Campos.ler(inp, "availableCards", CardCollectionView.class);
        if (disponiveis == null) {
            return null;
        }
        final Collection<Card> escolhidas = inp.getSelected();
        final Cardapio c = new Cardapio(Textos.traduzir(gui.ultimoPrompt(inp)), "pickMany");
        c.faixa(Campos.ler(inp, "min", Integer.class), Campos.ler(inp, "max", Integer.class), disponiveis.size());
        for (Card carta : disponiveis) {
            c.add((escolhidas.contains(carta) ? "Desmarcar " : "") + nome(carta), List.of((long) carta.getId()),
                    List.of(), () -> inp.selectCard(carta, null, null));
        }
        // Concluir sem nada escolhido e o "OK" de antes: o custo segue inteiro para o pagamento.
        botoes(c, inp, "Concluir (" + escolhidas.size() + " selecionados)", "Cancelar");
        return c;
    }

    /**
     * O sim/nao do Forge sobre uma carta (vigiar, "usar a habilidade de X?"): a carta vai inteira no
     * {@code cards} da pergunta, em qualquer zona, e o prompt perde o cabecalho "Nome (id)" que o
     * {@code InputConfirm} poe em cima.
     */
    private Cardapio confirmacao(InputConfirm inp) {
        final CardView carta = gui.cartaDoPrompt(inp);
        final String texto = Textos.semCabecalhoDaCarta(gui.ultimoPrompt(inp), carta == null ? null : carta.toString());
        final Cardapio c = new Cardapio(Textos.traduzir(texto), "confirm");
        c.cartas = gui.cartasDaConfirmacao(carta);
        final GuiPonte.Botoes b = gui.botoes(inp);
        botoes(c, inp, Textos.botao(b.rotulo1()), Textos.botao(b.rotulo2()));
        // Comandante indo para cemiterio/exilio (CR 903.9a, acao de estado) ou mao/grimorio
        // (903.9b, substituicao): o padrao seguro e DEVOLVER a zona de comando. O "Nao" de sempre
        // perderia o comandante a um prazo estourado — e e o que a IA do Forge escolhe.
        if (Textos.perguntaDeZonaDeComando(gui.ultimoPrompt(inp)) && b.habilitado1()) {
            c.padrao = 0;
        }
        return c;
    }

    /**
     * Input que a ponte ainda nao conhece pelo nome: oferece o que ele publicou (cartas
     * selecionaveis e botoes habilitados) e registra a lacuna na {@link Cobertura}.
     */
    private Cardapio generico(Input inp) {
        final String nomeDoInput = nomeDoInput(inp);
        avisarSemTraducao("Input " + nomeDoInput, "o Forge pediu " + nomeDoInput
                + ", que a ponte traduz so pelo generico (cartas selecionaveis e botoes)");
        final List<CardView> sel = gui.selecionaveis();
        final Cardapio c = new Cardapio(Textos.traduzir(gui.ultimoPrompt(inp)), sel.isEmpty() ? "confirm" : "pickOne");
        for (CardView cv : sel) {
            final Card carta = jogo.findByView(cv);
            if (carta != null) {
                c.add(nome(carta), List.of((long) carta.getId()), List.of(), () -> inp.selectCard(carta, null, null));
            }
        }
        final GuiPonte.Botoes b = gui.botoes(inp);
        botoes(c, inp, Textos.botao(b.rotulo1()), Textos.botao(b.rotulo2()));
        if (c.vazio()) {
            c.padrao = c.add("Continuar", () -> {
                inp.selectButtonOK();
                return true;
            });
        }
        return c;
    }

    /**
     * Os dois botoes do Forge, so os habilitados, com o rotulo dado. Padrao seguro: o
     * segundo (Cancelar/Nao) quando existe; senao o primeiro.
     */
    private void botoes(Cardapio c, Input inp, String rotulo1, String rotulo2) {
        final GuiPonte.Botoes b = gui.botoes(inp);
        int padrao = -1;
        if (b.habilitado1()) {
            padrao = c.add(vazioOu(rotulo1, "OK"), () -> {
                inp.selectButtonOK();
                return true;
            });
        }
        if (b.habilitado2()) {
            padrao = c.add(vazioOu(rotulo2, "Cancelar"), () -> {
                inp.selectButtonCancel();
                return true;
            });
        }
        c.padrao = Math.max(padrao, 0);
    }

    /** O PlayerControllerHuman cria Input anonimo (descarte, por exemplo): vale o nome da classe-mae. */
    private static String nomeDoInput(Input inp) {
        Class<?> c = inp.getClass();
        while (c.getSimpleName().isEmpty() && c.getSuperclass() != null) {
            c = c.getSuperclass();
        }
        return c.getSimpleName();
    }

    private void avisarSemTraducao(String primitiva, String mensagem) {
        if (cobertura.naoTraduziu(primitiva)) {
            gui.avisar(mensagem);
        }
    }

    // -----------------------------------------------------------------------
    // Nomes e ids
    // -----------------------------------------------------------------------

    private String nome(Card c) {
        if (c.isFaceDown() && !humano.equals(c.getController())) {
            return "carta virada para baixo";
        }
        return c.getName();
    }

    private String nomeDe(GameEntity e) {
        if (e instanceof Player p) {
            final int a = assento(p);
            return a >= 0 && a < assentos.nomes().size() ? assentos.nomes().get(a) : p.getName();
        }
        return e instanceof Card c ? nome(c) : String.valueOf(e);
    }

    private int assento(Player p) {
        return assentos.de(p.getView());
    }

    private GameEntity entidade(Defensor d) {
        if (d.tipo() == Defensor.Tipo.Player) {
            for (Player p : jogo.getPlayers()) {
                if (assento(p) == d.id()) {
                    return p;
                }
            }
            return null;
        }
        return jogo.findById((int) d.id());
    }

    private static List<Long> ids(Iterable<Card> cartas) {
        final List<Long> out = new ArrayList<>();
        for (Card c : cartas) {
            out.add((long) c.getId());
        }
        return out;
    }

    private static String vazioOu(String s, String padrao) {
        return s == null || s.isBlank() ? padrao : s;
    }

    static String curto(String s) {
        final String limpo = s == null ? "" : s.replace('\n', ' ').trim();
        return limpo.length() <= TAMANHO_MAX_ROTULO ? limpo : limpo.substring(0, TAMANHO_MAX_ROTULO - 1) + "…";
    }
}

package mtgpro.ponte;

import com.google.common.collect.Multimap;
import com.google.common.collect.Multiset;
import forge.card.CardRarity;
import forge.card.CardStateName;
import forge.card.CardTypeView;
import forge.card.ColorSet;
import forge.card.mana.ManaCost;
import forge.card.mana.ManaCostShard;
import forge.game.Game;
import forge.game.GameEntityView;
import forge.game.GameLogEntry;
import forge.game.GameOutcome;
import forge.game.GameView;
import forge.game.card.Card;
import forge.game.card.CardView;
import forge.game.card.CardView.CardStateView;
import forge.game.card.CounterEnumType;
import forge.game.card.CounterType;
import forge.game.combat.CombatView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventAddLog;
import forge.game.event.GameEventAttackersDeclared;
import forge.game.event.GameEventBlockersDeclared;
import forge.game.event.GameEventCardChangeZone;
import forge.game.event.GameEventCardCounters;
import forge.game.event.GameEventCardDamaged;
import forge.game.event.GameEventCardTapped;
import forge.game.event.GameEventGameOutcome;
import forge.game.event.GameEventMulligan;
import forge.game.event.GameEventPlayerDamaged;
import forge.game.event.GameEventPlayerLivesChanged;
import forge.game.event.GameEventPlayerPoisoned;
import forge.game.event.GameEventPlayerPriority;
import forge.game.event.GameEventScry;
import forge.game.event.GameEventShuffle;
import forge.game.event.GameEventSpellAbilityCast;
import forge.game.event.GameEventSpellRemovedFromStack;
import forge.game.event.GameEventSpellResolved;
import forge.game.event.GameEventSurveil;
import forge.game.event.GameEventTurnBegan;
import forge.game.event.GameEventTurnPhase;
import forge.game.keyword.Keyword;
import forge.game.keyword.KeywordCollectionView;
import forge.game.keyword.KeywordView;
import forge.game.phase.PhaseType;
import forge.game.player.GameLossReason;
import forge.game.player.PlayerOutcome;
import forge.game.player.PlayerStatistics;
import forge.game.player.PlayerView;
import forge.game.player.RegisteredPlayer;
import forge.game.spellability.SpellAbilityView;
import forge.game.spellability.StackItemView;
import forge.game.zone.ZoneType;
import forge.game.zone.ZoneView;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.FaceVisao;
import mtgpro.ponte.modelo.Evento;
import mtgpro.ponte.modelo.ItemPilhaVisao;
import mtgpro.ponte.modelo.JogadorVisao;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Passo;
import mtgpro.ponte.modelo.Resultado;
import mtgpro.ponte.modelo.Visao;
import mtgpro.ponte.modelo.Zona;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.EnumSet;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Map.Entry;
import java.util.Set;
import java.util.TreeMap;
import java.util.function.IntFunction;

/**
 * Traduz o estado e os eventos do Forge para o nosso {@code GameView}/{@code MatchEvent}
 * (secao 5 do plano). Le so os objetos de view do Forge ({@code GameView}, {@code CardView},
 * {@code PlayerView}...), nunca o modelo: e o mesmo contrato que a tela do Forge usa.
 *
 * <p>Tem estado de partida (quem tem prioridade, que magicas ja resolveram), por isso
 * e uma instancia por partida. Chamado da thread de jogo, dentro do {@code EventBus}.
 */
public final class Tradutor {
    /** {@code ObjectId::NONE} do Rust ({@code u32::MAX}): fonte de dano desconhecida. */
    public static final long OBJETO_NENHUM = 4294967295L;
    /**
     * Habilidade na pilha nao tem carta propria; o id dela no nosso {@code StackItemView}
     * fica acima de qualquer id de carta do Forge para nao colidir.
     */
    public static final long BASE_ID_HABILIDADE = 1L << 30;
    /** Igual a {@code LOG_TAIL} de {@code viewgen.rs}. */
    public static final int CAUDA_DO_LOG = 30;
    /** {@code max_lands_per_turn} e u8 do lado Rust: "sem limite" vira o teto. */
    public static final int TETO_U8 = 255;
    /** CR 903.8: {2} generico por vez que o comandante ja foi lancado da zona de comando. */
    public static final int IMPOSTO_POR_LANCAMENTO = 2;

    private static final Set<ZoneType> ZONAS_PUBLICAS = EnumSet.of(ZoneType.Battlefield, ZoneType.Graveyard,
            ZoneType.Exile, ZoneType.Stack, ZoneType.Command, ZoneType.Ante, ZoneType.Flashback, ZoneType.Junkyard);

    private final Assentos assentos;
    private final Observador observador;
    /**
     * Por que o assento perdeu ({@code null} = nao sei). O {@code PlayerView} so diz QUE perdeu;
     * o motivo mora no {@code PlayerOutcome} do modelo, e quem tem o {@code Game} e a {@link Partida}.
     */
    private final IntFunction<GameLossReason> motivoDe;
    /** Assento com prioridade agora, pelo ultimo {@code GameEventPlayerPriority}. */
    private Integer prioridade;
    /** Ids de {@code SpellAbilityView} que resolveram e ainda nao sairam da pilha. */
    private final Set<Integer> resolvidas = new HashSet<>();
    /** Assentos cujo {@code PlayerLost} ja saiu: numa mesa de 3-4 a derrota sai na hora, nao so no fim. */
    private final Set<Integer> eliminados = new HashSet<>();

    public Tradutor(Assentos assentos, Observador observador) {
        this(assentos, observador, a -> null);
    }

    public Tradutor(Assentos assentos, Observador observador, IntFunction<GameLossReason> motivoDe) {
        this.assentos = assentos;
        this.observador = observador;
        this.motivoDe = motivoDe;
    }

    /**
     * A carta do modelo por id, para o P/T de antes dos bonus ({@code basePower}): o
     * {@code CardStateView} so traz o P/T final, e sem a base a mesa nao mostra quanto um
     * equipamento ou aura deu (relato jogando, 01/12/2026). Sem jogo ligado, a base fica nula.
     */
    private IntFunction<int[]> baseDe = id -> null;

    /** Liga o {@link Game} da partida: a partir dai {@code basePower}/{@code baseToughness} saem. */
    public Tradutor comCartasDe(Game jogo) {
        return comBase(id -> {
            final Card carta = jogo.findById(id);
            // getCurrentPower ja respeita "a base vira X/Y" (CR 613.4b): o resto e bonus.
            return carta == null ? null : new int[] {carta.getCurrentPower(), carta.getCurrentToughness()};
        });
    }

    /** {poder, resistencia} de base por id de carta; {@code null} = nao sei. Aberto para o teste. */
    Tradutor comBase(IntFunction<int[]> baseDe) {
        this.baseDe = baseDe;
        return this;
    }

    public Integer prioridade() {
        return prioridade;
    }

    // -----------------------------------------------------------------------
    // Pecas puras (cobertas pelos testes de contrato)
    // -----------------------------------------------------------------------

    /**
     * Custo de mana no formato de {@code viewgen.rs::render_mana_cost}: {@code {X}} primeiro,
     * depois o generico, depois os simbolos na ordem impressa. Terreno (sem custo) vira "".
     */
    public static String custoDeMana(ManaCost custo) {
        if (custo == null || custo.isNoCost()) {
            return "";
        }
        final StringBuilder xis = new StringBuilder();
        final StringBuilder resto = new StringBuilder();
        boolean temSimbolo = false;
        for (ManaCostShard s : custo) {
            temSimbolo = true;
            if (s == ManaCostShard.X) {
                xis.append("{X}");
            } else {
                resto.append(s.toString());
            }
        }
        final int generico = custo.getGenericCost();
        final StringBuilder sb = new StringBuilder(xis);
        if (generico > 0 || !temSimbolo) {
            sb.append('{').append(Math.max(generico, 0)).append('}');
        }
        return sb.append(resto).toString();
    }

    /** {@code ColorSet} do Forge para o nosso bitmask WUBRG (os bits do {@code MagicColor} sao os mesmos). */
    public static int cores(ColorSet cs) {
        return cs == null ? 0 : cs.getColor() & 0x1F;
    }

    /** {@code PhaseType} do Forge para o nosso {@code Step} (13 para 13). */
    public static Passo passo(PhaseType f) {
        if (f == null) {
            return Passo.Untap;
        }
        switch (f) {
            case UNTAP: return Passo.Untap;
            case UPKEEP: return Passo.Upkeep;
            case DRAW: return Passo.Draw;
            case MAIN1: return Passo.PrecombatMain;
            case COMBAT_BEGIN: return Passo.BeginCombat;
            case COMBAT_DECLARE_ATTACKERS: return Passo.DeclareAttackers;
            case COMBAT_DECLARE_BLOCKERS: return Passo.DeclareBlockers;
            case COMBAT_FIRST_STRIKE_DAMAGE: return Passo.FirstStrikeDamage;
            case COMBAT_DAMAGE: return Passo.CombatDamage;
            case COMBAT_END: return Passo.EndCombat;
            case MAIN2: return Passo.PostcombatMain;
            case END_OF_TURN: return Passo.End;
            case CLEANUP: return Passo.Cleanup;
            default: throw new IllegalArgumentException("PhaseType novo no Forge: " + f);
        }
    }

    /** {@code ZoneType} para {@code ZoneKind}; {@code null} para zona que a mesa nao conhece. */
    public static Zona zona(ZoneType z) {
        if (z == null) {
            return null;
        }
        switch (z) {
            case Library: return Zona.Library;
            case Hand: return Zona.Hand;
            case Battlefield: return Zona.Battlefield;
            case Graveyard: return Zona.Graveyard;
            case Stack: return Zona.Stack;
            case Exile: return Zona.Exile;
            case Command: return Zona.Command;
            default: return null;
        }
    }

    /** {@code CardRarity} para o texto de {@code format!("{:?}", Rarity)} do nosso catalogo. */
    public static String raridade(CardRarity r) {
        if (r == null) {
            return null;
        }
        switch (r) {
            case BasicLand:
            case Common: return "Common";
            case Uncommon: return "Uncommon";
            case Rare: return "Rare";
            case MythicRare: return "Mythic";
            case Special: return "Special";
            default: return null;
        }
    }

    /** {@code "Creature - Bear"} do Forge para {@code "Creature — Bear"} do {@code TypeLine::render}. */
    public static String linhaDeTipo(CardTypeView tipo) {
        if (tipo == null) {
            return null;
        }
        return tipo.toString().replaceFirst(" - ", " — ");
    }

    /** Rotulo pt-BR da derrota, o mesmo texto do {@code loss_label} do nosso motor. */
    public static String motivoDaDerrota(GameLossReason r) {
        if (r == null) {
            return "efeito de carta";
        }
        switch (r) {
            case LifeReachedZero: return "vida chegou a zero";
            case Milled: return "comprou de biblioteca vazia";
            case Poisoned: return "dez marcadores de veneno";
            case CommanderDamage: return "21 de dano de um mesmo comandante";
            case Conceded: return "desistiu";
            case OpponentWon: return "um oponente venceu";
            default: return "efeito de carta";
        }
    }

    // -----------------------------------------------------------------------
    // Estado: GameView do Forge -> nosso GameView
    // -----------------------------------------------------------------------

    public Visao visao(GameView gv) {
        final Visao v = new Visao();
        v.abrirZonas(assentos.quantos());
        v.turn = Math.max(gv.getTurn(), 0);
        v.definirPasso(passo(gv.getPhase()));
        v.activePlayer = Math.max(assentos.de(gv.getPlayerTurn()), 0);
        v.priorityPlayer = prioridade;
        v.outcome = resultado(gv);

        final List<PlayerView> jogadores = assentos.ordenar(gv.getPlayers());
        final PlayerView olhador = observador.tipo() == Observador.Tipo.JOGADOR
                ? jogadores.stream().filter(p -> assentos.de(p) == observador.assento()).findFirst().orElse(null)
                : null;
        final Combate combate = Combate.de(gv.getCombat(), assentos);

        final Map<Long, CartaVisao> cartas = new TreeMap<>();
        for (PlayerView p : jogadores) {
            final int a = assentos.de(p);
            v.players.add(jogador(p, gv.getPlayerTurn(), jogadores));
            juntar(p.getCards(ZoneType.Battlefield), v.battlefield.get(a), cartas, olhador, combate);
            juntar(p.getCards(ZoneType.Hand), v.hands.get(a), cartas, olhador, combate);
            juntar(p.getCards(ZoneType.Graveyard), v.graveyards.get(a), cartas, olhador, combate);
            juntar(p.getCards(ZoneType.Exile), v.exiles.get(a), cartas, olhador, combate);
            juntar(p.getCards(ZoneType.Command), v.command.get(a), cartas, olhador, combate);
        }

        final Iterable<StackItemView> pilha = gv.getStack();
        if (pilha != null) {
            for (StackItemView si : pilha) {
                v.stack.add(itemDaPilha(si));
                final CardView fonte = si.getSourceCard();
                if (fonte != null && fonte.getZone() == ZoneType.Stack) {
                    cartas.putIfAbsent((long) fonte.getId(), carta(fonte, visivel(fonte, olhador), combate));
                }
            }
        }
        v.cards.addAll(cartas.values());
        v.logTail.addAll(caudaDoLog(gv));
        return v;
    }

    private void juntar(Iterable<CardView> zona, List<Long> ids, Map<Long, CartaVisao> cartas,
                        PlayerView olhador, Combate combate) {
        if (zona == null) {
            return;
        }
        for (CardView c : zona) {
            ids.add((long) c.getId());
            cartas.put((long) c.getId(), carta(c, visivel(c, olhador), combate));
        }
    }

    /**
     * Regra de redacao: o observador pode ver esta carta? Jogador usa a regra do proprio
     * Forge ({@code canBeShownTo} + {@code canFaceDownBeShownTo}, a mesma do {@code mayView}
     * da tela dele); espectador so ve zona publica com a face para cima; onisciente ve tudo.
     */
    boolean visivel(CardView c, PlayerView olhador) {
        switch (observador.tipo()) {
            case ONISCIENTE:
                return true;
            case JOGADOR:
                return olhador != null && c.canBeShownTo(olhador) && c.canFaceDownBeShownTo(olhador);
            default:
                return c.getZone() != null && ZONAS_PUBLICAS.contains(c.getZone()) && !c.isFaceDown();
        }
    }

    /** Uma carta no formato do {@code card_view} de {@code viewgen.rs}, redigida se oculta. */
    CartaVisao carta(CardView c, boolean visivel, Combate combate) {
        final CartaVisao v = new CartaVisao();
        final CardStateView e = c.getCurrentState();
        final boolean noCampo = c.getZone() == ZoneType.Battlefield;
        // P/T de permanente e publico mesmo de face para baixo (mesma regra do viewgen.rs).
        final boolean mostraNumeros = visivel || noCampo;
        final boolean criatura = e != null && e.isCreature();

        v.id = c.getId();
        v.faceDown = c.isFaceDown();
        v.tapped = c.isTapped();
        v.damage = c.getDamage();
        v.summoningSick = c.isSick();
        v.isToken = c.isToken();
        v.controller = Math.max(assentos.de(c.getController()), 0);
        v.owner = Math.max(assentos.de(c.getOwner()), 0);
        v.zone = zona(c.getZone());
        v.isCommander = c.isCommander();
        v.counters.addAll(marcadores(c.getCounters()));
        // O Forge deixa o permanente em fase na lista do campo (getCards(false)); so a marca diz.
        v.phasedOut = c.isPhasedOut();
        final CardView anexo = c.getAttachedTo();
        v.attachedTo = anexo == null ? null : (long) anexo.getId();
        // Maldicao presa a jogador: getAttachedTo devolve null, o hospedeiro vem por aqui.
        final PlayerView amaldicoado = c.getEnchantedPlayer();
        final int assentoAmaldicoado = amaldicoado == null ? -1 : assentos.de(amaldicoado);
        v.enchantedPlayer = assentoAmaldicoado < 0 ? null : assentoAmaldicoado;
        for (CardView a : c.getAttachedCards()) {
            v.attachments.add((long) a.getId());
        }
        // O Forge so limpa o vinculo quando a carta volta; fora do exilio ele nao diz nada.
        final CardView exilou = c.getZone() == ZoneType.Exile ? c.getExiledWith() : null;
        v.exiledWith = exilou == null ? null : (long) exilou.getId();
        v.attacking = combate.atacando.get((long) c.getId());
        v.blocking.addAll(combate.bloqueando.getOrDefault((long) c.getId(), List.of()));
        v.blockedBy.addAll(combate.bloqueadoPor.getOrDefault((long) c.getId(), List.of()));
        if (c.isCommander() && c.getOwner() != null) {
            // O nosso commanderTax e a MANA a mais (commander::cast_tax: {2} por lancamento
            // anterior, CR 903.8); o Forge guarda quantas vezes foi lancado da zona de comando.
            v.commanderTax = IMPOSTO_POR_LANCAMENTO * c.getOwner().getCommanderCast(c);
        }

        if (e != null && mostraNumeros) {
            if (criatura) {
                v.power = e.getPower();
                v.toughness = e.getToughness();
                // Base = P/T antes de equipamento, aura, marcador e efeito ate o fim do turno.
                // De face para baixo fica nula (o 2/2 do morph nao e "bonus").
                final int[] base = noCampo && !c.isFaceDown() ? baseDe.apply(c.getId()) : null;
                if (base != null) {
                    v.basePower = base[0];
                    v.baseToughness = base[1];
                }
            }
            if (e.isPlaneswalker()) {
                v.loyalty = inteiro(e.getLoyalty());
            }
            v.keywords.addAll(palavrasChave(e.getKeywords()));
        }
        if (e != null && visivel) {
            v.name = c.getName();
            v.manaCost = custoDeMana(e.getManaCost());
            v.manaValue = e.getManaCost() == null || e.getManaCost().isNoCost() ? 0 : e.getManaCost().getCMC();
            v.typeLine = linhaDeTipo(e.getType());
            v.oracleText = textoDeRegras(e.getOracleText());
            v.colors = cores(e.getColors());
            // A arte e buscada pelo nome em ingles (artLookup.ts), nunca pelo traduzido.
            v.artKey = e.getOracleName() != null ? e.getOracleName() : c.getOracleName();
            v.rarity = raridade(e.getRarity());
            v.setCode = e.getSetCode();
            escolhas(c, v);
            // De carta virada o Forge guarda a face real em AlternateState (CardView.updateState);
            // de dupla face, a outra face. Split, aventura e flip ficam de fora: nao sao "verso".
            final CardStateView outra = c.getAlternateState();
            if (outra != null && c.isFaceDown()) {
                v.realFace = face(outra);
            } else if (outra != null && c.isDoubleFacedCard()) {
                v.otherFace = face(outra);
            }
        }
        // Publico como o resto do permanente. Modal jogada pelo verso nao "transformou" (CR 712.3).
        v.transformed = e != null && !c.isFaceDown() && c.isDoubleFacedCard() && !c.isModalCard()
                && e.getState() == CardStateName.Backside;
        return v;
    }

    /** Escolhas feitas ao entrar: tipo, cores, nomes de carta e jogador. Vazio conta como nada. */
    private void escolhas(CardView c, CartaVisao v) {
        final String tipo = c.getChosenType();
        v.chosenType = tipo == null || tipo.isBlank() ? null : tipo;
        if (c.getChosenColors() != null) {
            v.chosenColors.addAll(c.getChosenColors());
        }
        if (c.getNamedCard() != null) {
            v.namedCards.addAll(c.getNamedCard());
        }
        final PlayerView escolhido = c.getChosenPlayer();
        final int assento = escolhido == null ? -1 : assentos.de(escolhido);
        v.chosenPlayer = assento < 0 ? null : assento;
    }

    /** Uma face que nao esta para cima, no formato do {@code FaceView} do Rust. */
    static FaceVisao face(CardStateView e) {
        final FaceVisao f = new FaceVisao();
        f.name = e.getName();
        f.manaCost = custoDeMana(e.getManaCost());
        f.typeLine = linhaDeTipo(e.getType());
        f.oracleText = textoDeRegras(e.getOracleText());
        f.colors = cores(e.getColors());
        if (e.isCreature()) {
            f.power = e.getPower();
            f.toughness = e.getToughness();
        }
        if (e.isPlaneswalker()) {
            f.loyalty = inteiro(e.getLoyalty());
        }
        f.artKey = e.getOracleName() != null ? e.getOracleName() : e.getName();
        return f;
    }

    private static Integer inteiro(String s) {
        if (s == null) {
            return null;
        }
        try {
            return Integer.parseInt(s.trim());
        } catch (NumberFormatException ex) {
            return null;
        }
    }

    private static String textoDeRegras(String s) {
        return s == null ? null : s.replace("\r\n", "\n");
    }

    static List<Par<String, Integer>> marcadores(Multiset<CounterType> m) {
        final List<Par<String, Integer>> lista = new ArrayList<>();
        if (m == null) {
            return lista;
        }
        for (Multiset.Entry<CounterType> e : m.entrySet()) {
            if (e.getCount() != 0) {
                lista.add(Par.de(e.getElement().getName(), e.getCount()));
            }
        }
        lista.sort(Comparator.comparing(Par::primeiro));
        return lista;
    }

    static List<String> palavrasChave(KeywordCollectionView ks) {
        final Set<String> nomes = new LinkedHashSet<>();
        if (ks == null) {
            return new ArrayList<>();
        }
        for (KeywordView k : ks.getValues()) {
            if (k.keyword() == null || k.keyword() == Keyword.UNDEFINED) {
                continue;
            }
            final String t = k.title();
            nomes.add(t == null || t.isBlank() ? k.keyword().toString() : t);
        }
        return new ArrayList<>(nomes);
    }

    /** Um jogador no formato do {@code PlayerView} do Rust; {@code daVez} e o jogador do turno. */
    JogadorVisao jogador(PlayerView p, PlayerView daVez, List<PlayerView> todos) {
        final JogadorVisao j = new JogadorVisao();
        final int a = assentos.de(p);
        j.id = a;
        j.name = a >= 0 && a < assentos.nomes().size() ? assentos.nomes().get(a) : p.getName();
        j.life = p.getLife();
        j.poison = p.getCounters(CounterEnumType.POISON);
        // Energia, experiencia, rad e ticket tambem sao do jogador (Meren, decks Fallout).
        j.counters.addAll(marcadores(p.getCounters()));
        final byte[] wubrg = forge.card.MagicColor.WUBRG;
        for (int i = 0; i < wubrg.length; i++) {
            j.manaPool.colored[i] = mana(p, wubrg[i]);
        }
        j.manaPool.colorless = mana(p, (byte) forge.card.mana.ManaAtom.COLORLESS);
        j.handCount = p.getZoneSize(ZoneType.Hand);
        j.libraryCount = p.getZoneSize(ZoneType.Library);
        j.graveyardCount = p.getZoneSize(ZoneType.Graveyard);
        j.exileCount = p.getZoneSize(ZoneType.Exile);
        j.landsPlayedThisTurn = Math.min(Math.max(p.getNumLandThisTurn(), 0), TETO_U8);
        j.maxLandsPerTurn = p.hasUnlimitedLandPlay() ? TETO_U8 : Math.min(Math.max(p.getMaxLandPlay(), 0), TETO_U8);
        j.hasLost = p.getHasLost();
        j.isActive = daVez != null && daVez.getId() == p.getId();
        j.hasPriority = prioridade != null && prioridade == a;
        for (PlayerView dono : todos) {
            final List<CardView> comandantes = dono.getCommanders();
            if (comandantes == null) {
                continue;
            }
            for (CardView cmd : comandantes) {
                final int dano = p.getCommanderDamage(cmd);
                if (dano > 0) {
                    j.commanderDamage.add(Par.de((long) cmd.getId(), dano));
                }
            }
        }
        return j;
    }

    /**
     * O mapa de mana do {@code PlayerView} so existe depois do primeiro pagamento
     * (o tipo dele nao tem valor padrao) e {@code getMana} da NPE antes disso.
     */
    private static int mana(PlayerView p, byte cor) {
        try {
            return p.getMana(cor);
        } catch (NullPointerException semPoolAinda) {
            return 0;
        }
    }

    ItemPilhaVisao itemDaPilha(StackItemView si) {
        final ItemPilhaVisao it = new ItemPilhaVisao();
        final CardView fonte = si.getSourceCard();
        it.isAbility = si.isAbility();
        it.sourceCard = fonte == null ? OBJETO_NENHUM : fonte.getId();
        it.id = it.isAbility || fonte == null ? BASE_ID_HABILIDADE + si.getId() : fonte.getId();
        it.name = fonte == null ? "?" : fonte.getName();
        it.text = si.getText() == null ? "" : si.getText();
        it.controller = Math.max(assentos.de(si.getActivatingPlayer()), 0);
        it.targets.addAll(alvosDaCadeia(si));
        // Magica modal (Kolaghan's Command): cada modo seguinte e uma subinstancia com os proprios
        // alvos; o TargetingOverlay do Forge percorre a cadeia toda, e a mesa precisa da seta de cada um.
        final Set<Integer> jogadores = new LinkedHashSet<>();
        for (StackItemView modo = si; modo != null; modo = modo.getSubInstance()) {
            if (modo.getTargetPlayers() != null) {
                for (PlayerView alvo : modo.getTargetPlayers()) {
                    jogadores.add(assentos.de(alvo));
                }
            }
        }
        it.targetPlayers.addAll(jogadores);
        it.artKey = fonte == null ? null : fonte.getOracleName();
        return it;
    }

    /** Cartas-alvo do item e das subinstancias (modos seguintes), sem repetir a mesma carta. */
    private static List<Long> alvosDaCadeia(StackItemView si) {
        final Set<Long> alvos = new LinkedHashSet<>();
        for (StackItemView modo = si; modo != null; modo = modo.getSubInstance()) {
            if (modo.getTargetCards() != null) {
                for (CardView alvo : modo.getTargetCards()) {
                    alvos.add((long) alvo.getId());
                }
            }
        }
        return new ArrayList<>(alvos);
    }

    private List<String> caudaDoLog(GameView gv) {
        final List<String> cauda = new ArrayList<>();
        if (gv.getGameLog() == null) {
            return cauda;
        }
        // getLogEntries devolve do mais novo para o mais velho; a cauda vai em ordem cronologica.
        final List<GameLogEntry> entradas = gv.getGameLog().getLogEntries(null);
        final int n = Math.min(entradas.size(), CAUDA_DO_LOG);
        for (int i = n - 1; i >= 0; i--) {
            cauda.add(entradas.get(i).message());
        }
        return cauda;
    }

    Resultado resultado(GameView gv) {
        if (!gv.isGameOver()) {
            return Resultado.EM_ANDAMENTO;
        }
        final GameOutcome o = gv.getOutcome();
        if (o == null || o.isDraw()) {
            return Resultado.EMPATE;
        }
        final int a = assentos.de(o.getWinningPlayer());
        return a < 0 ? Resultado.EMPATE : Resultado.vencedor(a);
    }

    // -----------------------------------------------------------------------
    // Eventos: GameEvent do Forge -> MatchEvent
    // -----------------------------------------------------------------------

    /**
     * Zero ou mais eventos nossos para um evento do Forge. {@code gv} e lido no fim da partida
     * e para achar quem acabou de ser eliminado ({@link #eliminacoes}); pode ser {@code null}.
     */
    public List<Evento> traduzir(GameEvent ev, GameView gv) {
        final List<Evento> saida = traduzirSo(ev, gv);
        if (!(ev instanceof GameEventGameOutcome)) {
            eliminacoes(gv, saida);
        }
        return saida;
    }

    /**
     * {@code PlayerLost} de quem perdeu desde o ultimo evento. O Forge nao tem evento de
     * "jogador saiu": {@code Game.onPlayerLost} marca {@code hasLost} e tira as cartas dele do
     * jogo (CR 800.4a) com eventos comuns de zona. Numa mesa de 3-4 a partida segue, e o nosso
     * motor emite {@code PlayerLost} na hora ({@code turn::lose_game}); a mesa risca o assento
     * por ele. Por isso a ponte olha o {@code hasLost} a cada evento traduzido.
     */
    private void eliminacoes(GameView gv, List<Evento> saida) {
        if (gv != null && gv.getPlayers() != null) {
            saida.addAll(novasEliminacoes(gv.getPlayers()));
        }
    }

    /** Um {@code PlayerLost} por assento que perdeu e ainda nao foi avisado, na ordem dos assentos. */
    List<Evento> novasEliminacoes(Iterable<PlayerView> jogadores) {
        final List<Evento> out = new ArrayList<>();
        for (PlayerView p : assentos.ordenar(jogadores)) {
            final int a = assentos.de(p);
            if (p.getHasLost() && eliminados.add(a)) {
                out.add(new Evento.PlayerLost(a, motivoDaDerrota(motivoDe.apply(a))));
            }
        }
        return out;
    }

    private List<Evento> traduzirSo(GameEvent ev, GameView gv) {
        final List<Evento> saida = new ArrayList<>();
        if (ev instanceof GameEventTurnBegan e) {
            saida.add(new Evento.TurnStart(Math.max(e.turnNumber(), 0), assento(e.turnOwner())));
        } else if (ev instanceof GameEventTurnPhase e) {
            final Passo p = passo(e.phase());
            saida.add(new Evento.StepChange(p, p.rotulo()));
        } else if (ev instanceof GameEventPlayerPriority e) {
            final int a = assentos.de(e.priority());
            prioridade = a < 0 ? null : a;
        } else if (ev instanceof GameEventCardChangeZone e) {
            mudancaDeZona(e, saida);
        } else if (ev instanceof GameEventSpellAbilityCast e) {
            lancamento(e, saida);
        } else if (ev instanceof GameEventSpellResolved e) {
            resolucao(e, saida);
        } else if (ev instanceof GameEventSpellRemovedFromStack e) {
            saidaDaPilha(e, saida);
        } else if (ev instanceof GameEventCardTapped e) {
            if (e.card() != null) {
                saida.add(e.tapped() ? new Evento.Tapped(e.card().getId()) : new Evento.Untapped(e.card().getId()));
            }
        } else if (ev instanceof GameEventAttackersDeclared e) {
            // O Forge dispara todo combate, ate sem atacante; o combat.rs nao emite nesse caso.
            final Evento.AttackersDeclared a = atacantes(e.attackersMap());
            if (!a.attackers().isEmpty()) {
                saida.add(a);
            }
        } else if (ev instanceof GameEventBlockersDeclared e) {
            final Evento b = bloqueios(e.blockers());
            if (b != null) {
                saida.add(b);
            }
        } else if (ev instanceof GameEventCardDamaged e) {
            if (e.card() != null) {
                final boolean letal = e.type() == GameEventCardDamaged.DamageType.Deathtouch
                        || (e.card().getCurrentState() != null && e.card().getCurrentState().isCreature()
                            && e.card().getLethalDamage() <= 0);
                saida.add(new Evento.DamageDealt(idOuNenhum(e.source()), e.card().getId(), e.amount(), letal));
            }
        } else if (ev instanceof GameEventPlayerDamaged e) {
            saida.add(new Evento.DamageToPlayer(idOuNenhum(e.source()), assento(e.target()), e.amount()));
        } else if (ev instanceof GameEventPlayerLivesChanged e) {
            saida.add(new Evento.LifeChanged(assento(e.player()), e.newLives() - e.oldLives(), e.newLives()));
        } else if (ev instanceof GameEventPlayerPoisoned e) {
            saida.add(new Evento.PoisonChanged(assento(e.receiver()), e.amount(), e.oldValue() + e.amount()));
        } else if (ev instanceof GameEventCardCounters e) {
            if (e.card() != null && e.type() != null) {
                saida.add(new Evento.CountersChanged(e.card().getId(), e.type().getName(), e.newValue() - e.oldValue()));
            }
        } else if (ev instanceof GameEventGameOutcome) {
            fimDeJogo(gv, saida);
        } else if (ev instanceof GameEventAddLog e) {
            if (e.message() != null && !e.message().isBlank()) {
                saida.add(new Evento.Log(e.message()));
            }
        } else if (ev instanceof GameEventShuffle e) {
            saida.add(new Evento.Log(nome(e.player()) + " embaralhou o grimório"));
        } else if (ev instanceof GameEventMulligan e) {
            saida.add(new Evento.Log(nome(e.player()) + " fez mulligan"));
        } else if (ev instanceof GameEventScry e) {
            saida.add(new Evento.Log(nome(e.player()) + " fez vidência: " + e.toTop() + " no topo, "
                    + e.toBottom() + " no fundo"));
        } else if (ev instanceof GameEventSurveil e) {
            saida.add(new Evento.Log(nome(e.player()) + " vigiou: " + e.toLibrary() + " no grimório, "
                    + e.toGraveyard() + " no cemitério"));
        }
        return saida;
    }

    private int assento(PlayerView p) {
        return Math.max(assentos.de(p), 0);
    }

    private String nome(PlayerView p) {
        final int a = assentos.de(p);
        if (a >= 0 && a < assentos.nomes().size()) {
            return assentos.nomes().get(a);
        }
        return p == null ? "?" : p.getName();
    }

    private static long idOuNenhum(CardView c) {
        return c == null ? OBJETO_NENHUM : c.getId();
    }

    /**
     * Mesma ordem do {@code turn::move_object}: {@code Died} (campo -> cemiterio, criatura),
     * {@code Exiled} (para o exilio), depois {@code CardMoved}; compra (grimorio -> mao)
     * ganha {@code CardDrawn} depois. Token surgindo (sem origem) vira so {@code TokenCreated}.
     */
    private void mudancaDeZona(GameEventCardChangeZone e, List<Evento> saida) {
        final CardView c = e.card();
        if (c == null) {
            return;
        }
        final Zona de = e.from() == null ? null : zona(e.from().zoneType());
        final Zona para = e.to() == null ? null : zona(e.to().zoneType());
        final int dono = assento(c.getOwner());
        if (e.from() == null || e.from().zoneType() == ZoneType.None) {
            if (para == Zona.Battlefield && c.isToken()) {
                saida.add(new Evento.TokenCreated(c.getId(), assento(c.getController())));
            }
            return;
        }
        if (de == null || para == null) {
            return;
        }
        if (de == Zona.Battlefield && para == Zona.Graveyard
                && c.getCurrentState() != null && c.getCurrentState().isCreature()) {
            saida.add(new Evento.Died(c.getId()));
        }
        if (para == Zona.Exile) {
            saida.add(new Evento.Exiled(c.getId()));
        }
        saida.add(new Evento.CardMoved(c.getId(), de, para, dono, !para.oculta()));
        if (de == Zona.Library && para == Zona.Hand) {
            saida.add(new Evento.CardDrawn(c.getId(), dono));
        }
    }

    private void lancamento(GameEventSpellAbilityCast e, List<Evento> saida) {
        final StackItemView si = e.si();
        if (si == null || si.getSourceCard() == null) {
            return;
        }
        final long fonte = si.getSourceCard().getId();
        if (si.isAbility() || si.isTrigger()) {
            // Ativada ou desencadeada: a mesa so tem AbilityTriggered para "habilidade foi para a pilha".
            saida.add(new Evento.AbilityTriggered(fonte, si.getText() == null ? "" : si.getText()));
            return;
        }
        saida.add(new Evento.SpellCast(fonte, assento(si.getActivatingPlayer()), alvosDaCadeia(si)));
    }

    private void resolucao(GameEventSpellResolved e, List<Evento> saida) {
        final SpellAbilityView sa = e.spell();
        if (sa == null) {
            return;
        }
        resolvidas.add(sa.getId());
        if (!sa.isSpell() || sa.getHostCard() == null) {
            return;
        }
        // Sem alvo legal na resolucao (CR 608.2b) a magica nao resolve: para a mesa, anulada.
        saida.add(e.hasFizzled() ? new Evento.SpellCountered(sa.getHostCard().getId())
                : new Evento.SpellResolved(sa.getHostCard().getId()));
    }

    /** O Forge tira da pilha tanto quem resolveu quanto quem foi anulado; so o segundo vira evento. */
    private void saidaDaPilha(GameEventSpellRemovedFromStack e, List<Evento> saida) {
        final SpellAbilityView sa = e.sa();
        if (sa == null || resolvidas.remove(sa.getId())) {
            return;
        }
        if (sa.isSpell() && sa.getHostCard() != null) {
            saida.add(new Evento.SpellCountered(sa.getHostCard().getId()));
        }
    }

    Evento.AttackersDeclared atacantes(Multimap<GameEntityView, CardView> mapa) {
        final List<Par<Long, Defensor>> lista = new ArrayList<>();
        if (mapa != null) {
            for (Entry<GameEntityView, CardView> par : mapa.entries()) {
                final Defensor alvo = defensor(par.getKey(), assentos);
                if (alvo != null) { // o par do evento nao aceita defensor vazio
                    lista.add(Par.de((long) par.getValue().getId(), alvo));
                }
            }
        }
        lista.sort(Comparator.comparing(Par::primeiro));
        return new Evento.AttackersDeclared(lista);
    }

    /** O Forge poe o proprio atacante como "bloqueador" de quem passou livre; isso nao e bloqueio. */
    Evento bloqueios(Map<GameEntityView, Multimap<CardView, CardView>> mapa) {
        final Map<Long, List<Long>> porAtacante = new TreeMap<>();
        if (mapa != null) {
            for (Multimap<CardView, CardView> m : mapa.values()) {
                for (Entry<CardView, Collection<CardView>> par : m.asMap().entrySet()) {
                    final long atacante = par.getKey().getId();
                    for (CardView b : par.getValue()) {
                        if (b.getId() != atacante) {
                            porAtacante.computeIfAbsent(atacante, k -> new ArrayList<>()).add((long) b.getId());
                        }
                    }
                }
            }
        }
        if (porAtacante.isEmpty()) {
            return null;
        }
        final List<Par<Long, List<Long>>> lista = new ArrayList<>();
        porAtacante.forEach((a, bs) -> lista.add(Par.de(a, bs)));
        return new Evento.BlockersDeclared(lista);
    }

    static Defensor defensor(GameEntityView alvo, Assentos assentos) {
        if (alvo instanceof PlayerView p) {
            return Defensor.jogador(Math.max(assentos.de(p), 0));
        }
        if (alvo instanceof CardView c) {
            if (c.getId() < 0) {
                // O planeswalker (ou a batalha) atacado saiu do campo no meio do combate, p.ex.
                // no dano de iniciativa, e o Forge devolve o defensor com id -1. O Rust le id
                // como u32 e recusaria a linha inteira. Os atacantes seguem atacando (CR 506.4)
                // o jogador que o controlava; sem controlador, ficam sem defensor.
                final PlayerView dono = c.getController();
                return dono == null ? null : Defensor.jogador(Math.max(assentos.de(dono), 0));
            }
            final CardStateView e = c.getCurrentState();
            return e != null && e.isBattle() ? Defensor.batalha(c.getId()) : Defensor.planeswalker(c.getId());
        }
        return Defensor.jogador(0);
    }

    /**
     * {@code PlayerLost} para cada perdedor (na ordem dos assentos) que ainda nao saiu no meio
     * da partida ({@link #eliminacoes}), e {@code GameOver}.
     */
    private void fimDeJogo(GameView gv, List<Evento> saida) {
        if (gv == null) {
            return;
        }
        final GameOutcome o = gv.getOutcome();
        if (o != null) {
            final Map<Integer, String> perdedores = new TreeMap<>();
            for (Entry<RegisteredPlayer, PlayerStatistics> e : o) {
                final PlayerOutcome po = e.getValue() == null ? null : e.getValue().getOutcome();
                final int a = assentos.de(e.getKey());
                if (po != null && a >= 0 && !po.hasWon() && po.lossState != null && !eliminados.contains(a)) {
                    perdedores.put(a, motivoDaDerrota(po.lossState));
                }
            }
            perdedores.forEach((a, motivo) -> {
                eliminados.add(a);
                saida.add(new Evento.PlayerLost(a, motivo));
            });
        }
        saida.add(new Evento.GameOver(resultado(gv)));
    }

    // -----------------------------------------------------------------------
    // Combate
    // -----------------------------------------------------------------------

    /** Quem ataca quem e quem bloqueia quem, por id de carta, lido do {@code CombatView}. */
    static final class Combate {
        final Map<Long, Defensor> atacando = new HashMap<>();
        final Map<Long, List<Long>> bloqueando = new HashMap<>();
        final Map<Long, List<Long>> bloqueadoPor = new HashMap<>();

        static final Combate VAZIO = new Combate();

        static Combate de(CombatView cv, Assentos assentos) {
            if (cv == null) {
                return VAZIO;
            }
            final Combate c = new Combate();
            for (CardView atacante : cv.getAttackers()) {
                final long id = atacante.getId();
                c.atacando.put(id, defensor(cv.getDefender(atacante), assentos));
                final Iterable<CardView> bs = cv.getBlockers(atacante);
                if (bs == null) {
                    continue;
                }
                for (CardView b : bs) {
                    c.bloqueadoPor.computeIfAbsent(id, k -> new ArrayList<>()).add((long) b.getId());
                    c.bloqueando.computeIfAbsent((long) b.getId(), k -> new ArrayList<>()).add(id);
                }
            }
            return c;
        }
    }
}

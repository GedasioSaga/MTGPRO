package mtgpro.ponte;

import com.google.common.eventbus.Subscribe;
import forge.ai.ComputerUtilCard;
import forge.card.CardRules;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CardView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventCardChangeZone;
import forge.game.event.GameEventLandPlayed;
import forge.game.event.GameEventMulligan;
import forge.game.event.GameEventPlayerDamaged;
import forge.game.event.GameEventSpellAbilityCast;
import forge.game.event.GameEventTurnBegan;
import forge.game.event.GameEventTurnEnded;
import forge.game.player.Player;
import forge.game.player.PlayerView;
import forge.game.spellability.StackItemView;
import forge.game.zone.ZoneType;
import mtgpro.ponte.modelo.Resultado;
import mtgpro.ponte.modelo.Resumo;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Assina o {@code EventBus} da partida e alimenta o {@link ResumoDePartida}: traduz jogador para
 * assento e carta para o nome do catalogo. Nao depende de humano (o Laboratorio joga IA x IA).
 *
 * <p>Compra: o Forge nao tem evento de compra; o {@code GameEventCardChangeZone} grimorio -> mao
 * vale tanto para compra quanto para tutor. A ponte guarda o movimento como pendente e so conta
 * se a carta virar o {@code getLastDrawnCard} do jogador (o {@code Player.doDraw} marca logo depois
 * do {@code moveTo}); se outra carta for para a mao antes, era tutor.
 *
 * <p>Roda na thread de jogo (o {@code EventBus} e sincrono). Erro aqui nao derruba a partida:
 * conta em {@link #falhas()} e o resumo sai com o que deu para juntar.
 */
public final class ColetorDeResumo {
    private final Game jogo;
    private final Assentos assentos;
    private final ResumoDePartida resumo;
    /** id da carta -> nome do catalogo; montado no inicio, completado sob demanda (fichas, copias). */
    private final Map<Integer, String> nomes = new HashMap<>();
    /** jogador -> id da carta que foi do grimorio para a mao e ainda nao se sabe se foi compra. */
    private final Map<Player, Integer> compraPendente = new LinkedHashMap<>();
    /** Quem ja teve a derrota passada ao resumo. */
    private final Set<Player> derrotados = new HashSet<>();
    private boolean maoInicialTirada;
    private Player donoDoTurno;
    private long falhas;

    public ColetorDeResumo(Game jogo, Assentos assentos) {
        this.jogo = jogo;
        this.assentos = assentos;
        this.resumo = new ResumoDePartida(assentos.nomes());
        for (Card c : jogo.getCardsInGame()) {
            nomes.put(c.getId(), nomeDoCatalogo(c));
            // A mesma regra do AiController: carta assim nunca entra na lista de jogadas da IA.
            // Terreno fica de fora: a IA baixa terreno por outro caminho (chooseLandsToPlay)
            // e usa a mana dele pelo ComputerUtilMana, que não olha a marca.
            if (ComputerUtilCard.isCardRemAIDeck(c) && !c.isLand() && c.getOwner() != null) {
                resumo.iaNaoJoga(assentos.de(c.getOwner().getView()), nomeDoCatalogo(c));
            }
        }
    }

    @Subscribe
    public synchronized void receber(GameEvent ev) {
        try {
            resolverCompras(false);
            // Antes de tratar o evento: se ele for o TurnBegan seguinte, a derrota ainda e da volta
            // anterior. O Forge nao tem evento de derrota; o hasLost liga no onPlayerLost.
            marcarDerrotas();
            if (ev instanceof GameEventMulligan e) {
                resumo.mulligan(assentos.de(e.player()));
            } else if (ev instanceof GameEventTurnBegan e) {
                resolverCompras(true);
                if (!maoInicialTirada) {
                    tirarMaoInicial();
                }
                resumo.inicioDeTurno(e.turnNumber(), assentos.de(e.turnOwner()));
                donoDoTurno = e.turnOwner() == null ? null : jogo.getPlayer(e.turnOwner());
            } else if (ev instanceof GameEventTurnEnded) {
                resolverCompras(true);
                fecharTurno();
            } else if (ev instanceof GameEventCardChangeZone e) {
                mudouDeZona(e);
            } else if (ev instanceof GameEventLandPlayed e) {
                if (e.land() != null) {
                    resumo.jogouTerreno(assentos.de(e.player()), nome(e.land()));
                }
            } else if (ev instanceof GameEventSpellAbilityCast e) {
                conjurou(e.si());
            } else if (ev instanceof GameEventPlayerDamaged e) {
                if (e.source() != null) {
                    resumo.dano(assentos.de(e.source().getController()), assentos.de(e.target()), e.amount());
                }
            }
        } catch (RuntimeException e) {
            if (falhas++ == 0) {
                System.err.println("[ponte] resumo: falha em " + ev.getClass().getSimpleName() + ": " + e);
            }
        }
    }

    /** O resumo do fim: chame depois do jogo acabar, na thread que manda o {@code done}. */
    public synchronized Resumo fechar(Resultado resultado) {
        resolverCompras(true);
        marcarDerrotas();
        fecharTurno();
        final Integer vencedor = resultado.tipo() == Resultado.Tipo.Winner ? resultado.vencedor() : null;
        final Map<Integer, Integer> vida = new HashMap<>();
        for (Player p : jogo.getRegisteredPlayers()) {
            vida.put(assentos.de(p.getView()), p.getLife());
        }
        return resumo.fechar(vencedor, jogo.getPhaseHandler().getTurn(),
                Partida.motivosDaDerrota(jogo, assentos), a -> vida.getOrDefault(a, 0));
    }

    public synchronized long falhas() {
        return falhas;
    }

    private void tirarMaoInicial() {
        maoInicialTirada = true;
        for (Player p : jogo.getRegisteredPlayers()) {
            final List<String> mao = new ArrayList<>();
            int terrenos = 0;
            for (Card c : p.getCardsIn(ZoneType.Hand)) {
                mao.add(nome(c));
                if (c.isLand()) {
                    terrenos++;
                }
            }
            resumo.maoInicial(assentos.de(p.getView()), mao, terrenos);
        }
    }

    /**
     * Terrenos no campo no fim do turno de quem jogou. O {@code GameEventTurnEnded} sai depois do
     * Forge ja ter passado o turno, por isso o dono vem do {@code GameEventTurnBegan}. Quem saiu da
     * mesa nao ganha entrada (as cartas dele saem do jogo junto e o numero viraria zero).
     */
    private void fecharTurno() {
        final Player p = donoDoTurno;
        donoDoTurno = null;
        if (p != null && !p.hasLost()) {
            resumo.fimDeTurno(assentos.de(p.getView()), p.getLandsInPlay().size());
        }
    }

    /** Quem passou a ter {@code hasLost} desde o ultimo evento ganha a volta de agora no resumo. */
    private void marcarDerrotas() {
        for (Player p : jogo.getRegisteredPlayers()) {
            if (p.hasLost() && derrotados.add(p)) {
                resumo.perdeu(assentos.de(p.getView()));
            }
        }
    }

    private void mudouDeZona(GameEventCardChangeZone e) {
        final CardView c = e.card();
        if (c == null || e.from() == null || e.to() == null
                || e.from().zoneType() != ZoneType.Library || e.to().zoneType() != ZoneType.Hand) {
            return;
        }
        final Player dono = c.getOwner() == null ? null : jogo.getPlayer(c.getOwner());
        if (dono == null) {
            return;
        }
        // Outra carta indo para a mao antes da anterior virar "ultima comprada": a anterior era tutor.
        compraPendente.put(dono, c.getId());
    }

    /** Conta as pendentes que viraram compra; {@code fechar}: descarta as que nao viraram. */
    private void resolverCompras(boolean fechar) {
        if (compraPendente.isEmpty()) {
            return;
        }
        final var it = compraPendente.entrySet().iterator();
        while (it.hasNext()) {
            final Map.Entry<Player, Integer> pend = it.next();
            final Card ultima = pend.getKey().getLastDrawnCard();
            if (ultima != null && ultima.getId() == pend.getValue()) {
                resumo.comprou(assentos.de(pend.getKey().getView()), nomePorId(pend.getValue(), null));
                it.remove();
            } else if (fechar) {
                it.remove();
            }
        }
    }

    private void conjurou(StackItemView si) {
        if (si == null || si.getSourceCard() == null || si.isAbility() || si.isTrigger()) {
            return;
        }
        final CardView fonte = si.getSourceCard();
        if (!nomes.containsKey(fonte.getId())) {
            // Carta que nao existia no inicio: copia de magica (nao foi conjurada) ou ficha.
            final Card c = jogo.findById(fonte.getId());
            if (c != null && c.isCopiedSpell()) {
                return;
            }
        }
        resumo.conjurou(assentos.de(si.getActivatingPlayer()), nome(fonte), fonte.isCommander());
    }

    private String nome(CardView c) {
        return nomePorId(c.getId(), c);
    }

    private String nome(Card c) {
        return nomes.computeIfAbsent(c.getId(), id -> nomeDoCatalogo(c));
    }

    private String nomePorId(int id, CardView v) {
        final String n = nomes.get(id);
        if (n != null) {
            return n;
        }
        final Card c = jogo.findById(id);
        if (c != null) {
            return nome(c);
        }
        return v == null || v.getName() == null ? "?" : v.getName();
    }

    /** O nome que o catalogo do web usa; ficha e carta sem regras: o nome que o Forge mostra. */
    static String nomeDoCatalogo(Card c) {
        final CardRules r = c.getRules();
        if (r == null || c.isToken()) {
            return c.getName();
        }
        return nomeDoCatalogo(r);
    }

    /**
     * O catalogo (Scryfall) escreve toda carta de duas faces como "Frente // Verso"; o Forge so
     * guarda assim as divididas (Fire // Ice) e chama as outras pela frente — o inverso de
     * {@link Partida#nomeNoForge}. Meld fica pela frente: no Scryfall cada metade e uma carta.
     */
    static String nomeDoCatalogo(CardRules r) {
        switch (r.getSplitType()) {
            case Transform:
            case Modal:
            case Flip:
            case Adventure:
            case Omen:
            case Prepare:
                if (r.getOtherPart() != null) {
                    return r.getMainPart().getName() + " // " + r.getOtherPart().getName();
                }
                return r.getName();
            default:
                return r.getName();
        }
    }
}

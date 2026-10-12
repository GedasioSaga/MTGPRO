package mtgpro.ponte;

import forge.game.GameEntityView;
import forge.game.card.CardView;
import forge.game.player.PlayerView;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.DivisaoDeDano;
import mtgpro.ponte.modelo.Par;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.ToIntFunction;

/**
 * A divisao do dano de combate entre varios bloqueadores (e o defensor, com atropelar): o que
 * a mesa recebe ({@link #montar}) e a regra que a resposta tem de cumprir ({@link #problema}).
 * A regra e a da tela do Forge ({@code VAssignCombatDamage}), que e a fonte de verdade aqui:
 *
 * <ul>
 *   <li>tudo dividido: a soma e o dano da criatura;</li>
 *   <li>ao defensor so com atropelar (CR 702.19c) ou "divida como quiser" — e, fora do "divida
 *   como quiser", so depois de todo bloqueador ter dano letal;</li>
 *   <li>letal em ordem quando a mesa usa a ordem de atribuicao antiga
 *   ({@code GameRules.orderCombatants}); sem ela (o padrao), os bloqueadores em qualquer ordem
 *   ({@code overrideOrder} do Forge);</li>
 *   <li>letal = o que falta para a resistencia; 1 com toque mortal (CR 702.2c); a lealdade
 *   num planeswalker.</li>
 * </ul>
 */
final class DivisaoDeCombate {
    private DivisaoDeCombate() { }

    /** O dano letal que falta num bloqueador, como o {@code getDamageToKill} da tela do Forge. */
    static int letal(CardView bloqueador, boolean toqueMortal) {
        final CardView.CardStateView estado = bloqueador.getCurrentState();
        if (estado != null && estado.getType() != null && estado.isPlaneswalker()) {
            try {
                return Math.max(0, Integer.parseInt(estado.getLoyalty()));
            } catch (NumberFormatException e) {
                return 0;
            }
        }
        final int falta = Math.max(0, bloqueador.getLethalDamage());
        return toqueMortal ? Math.min(falta, 1) : falta;
    }

    /**
     * O que vai no {@code combatDamage} do ask. {@code padrao} e a divisao padrao
     * ({@link GuiPonte#danoPadrao}), com a chave {@code null} para o defensor.
     */
    static DivisaoDeDano montar(CardView atacante, List<CardView> bloqueadores, int dano, GameEntityView defensor,
                                boolean qualquerOrdem, Map<CardView, Integer> padrao,
                                ToIntFunction<PlayerView> assento) {
        final CardView.CardStateView estado = atacante == null ? null : atacante.getCurrentState();
        final boolean comPalavras = estado != null && estado.getKeywords() != null;
        final boolean toqueMortal = comPalavras && estado.hasDeathtouch();
        final boolean atropelar = comPalavras && estado.hasTrample();
        final boolean dividirLivre = estado != null && divideComoQuiser(estado) && qualquerOrdem;
        final List<DivisaoDeDano.Bloqueador> lista = new ArrayList<>();
        final List<Par<Long, Integer>> padraoPorBloqueador = new ArrayList<>();
        for (CardView b : bloqueadores) {
            lista.add(new DivisaoDeDano.Bloqueador(b.getId(), nome(b), letal(b, toqueMortal)));
            padraoPorBloqueador.add(Par.de((long) b.getId(), padrao.getOrDefault(b, 0)));
        }
        final boolean aoDefensor = defensor != null && (atropelar || dividirLivre);
        return new DivisaoDeDano(atacante == null ? -1 : atacante.getId(), atacante == null ? null : nome(atacante),
                dano, lista, aoDefensor ? defensor(defensor, assento) : null, atropelar, toqueMortal,
                qualquerOrdem, !dividirLivre, padraoPorBloqueador, padrao.getOrDefault(null, 0));
    }

    /** "Assign combat damage divided as you choose": {@code null} numa view que nunca recebeu a propriedade. */
    private static boolean divideComoQuiser(CardView.CardStateView estado) {
        try {
            return estado.hasDivideDamage();
        } catch (RuntimeException e) {
            return false;
        }
    }

    private static String nome(CardView c) {
        final String n = c.getName();
        return n == null || n.isBlank() ? "carta " + c.getId() : n;
    }

    private static Defensor defensor(GameEntityView d, ToIntFunction<PlayerView> assento) {
        if (d instanceof PlayerView pv) {
            return Defensor.jogador(Math.max(assento.applyAsInt(pv), 0));
        }
        final CardView c = (CardView) d;
        final CardView.CardStateView e = c.getCurrentState();
        return e != null && e.getType() != null && e.isBattle() ? Defensor.batalha(c.getId()) : Defensor.planeswalker(c.getId());
    }

    /**
     * {@code null} se a divisao vale; senao o motivo, em portugues, que vai no {@code rejected}
     * (a pergunta continua aberta).
     */
    static String problema(DivisaoDeDano d, List<Par<Long, Integer>> pares, int aoDefensor) {
        if (aoDefensor < 0) {
            return "dano negativo ao defensor";
        }
        final Map<Long, DivisaoDeDano.Bloqueador> porId = new HashMap<>();
        for (DivisaoDeDano.Bloqueador b : d.blockers()) {
            porId.put(b.id(), b);
        }
        final Map<Long, Integer> dado = new HashMap<>();
        long soma = aoDefensor;
        for (Par<Long, Integer> p : pares) {
            if (p == null || p.primeiro() == null || p.segundo() == null) {
                return "par de dano incompleto";
            }
            final DivisaoDeDano.Bloqueador b = porId.get(p.primeiro());
            if (b == null) {
                return "a carta " + p.primeiro() + " não está nesta divisão de dano";
            }
            if (p.segundo() < 0) {
                return "dano negativo em " + b.name();
            }
            if (dado.put(b.id(), p.segundo()) != null) {
                return b.name() + " aparece duas vezes na divisão";
            }
            soma += p.segundo();
        }
        if (soma != d.damage()) {
            return "a divisão soma " + soma + ", e o dano a dividir é " + d.damage();
        }
        if (aoDefensor > 0 && d.defender() == null) {
            return "sem atropelar, o dano não pode ir ao jogador defensor";
        }
        if (aoDefensor > 0 && d.lethalBeforeDefender()) {
            for (DivisaoDeDano.Bloqueador b : d.blockers()) {
                if (dado.getOrDefault(b.id(), 0) < b.lethal()) {
                    return "antes do jogador, " + b.name() + " precisa de dano letal (" + b.lethal() + ")";
                }
            }
        }
        if (!d.anyOrder()) {
            DivisaoDeDano.Bloqueador semLetal = null;
            for (DivisaoDeDano.Bloqueador b : d.blockers()) {
                final int recebe = dado.getOrDefault(b.id(), 0);
                if (semLetal != null && recebe > 0) {
                    return "em ordem: " + semLetal.name() + " precisa de dano letal (" + semLetal.lethal()
                            + ") antes de " + b.name() + " receber dano";
                }
                if (semLetal == null && recebe < b.lethal()) {
                    semLetal = b;
                }
            }
        }
        return null;
    }

    /** A resposta valida no mapa que o Forge le: um valor por bloqueador e {@code null} = o defensor. */
    static Map<CardView, Integer> mapa(List<CardView> bloqueadores, List<Par<Long, Integer>> pares, int aoDefensor) {
        final Map<Long, Integer> porId = new HashMap<>();
        for (Par<Long, Integer> p : pares) {
            porId.put(p.primeiro(), p.segundo());
        }
        final Map<CardView, Integer> out = new LinkedHashMap<>();
        for (CardView b : bloqueadores) {
            out.put(b, porId.getOrDefault((long) b.getId(), 0));
        }
        if (aoDefensor > 0) {
            out.put(null, aoDefensor);
        }
        return out;
    }
}

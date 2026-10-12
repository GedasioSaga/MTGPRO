package mtgpro.ponte.modelo;

import java.util.List;

/**
 * Espelho de {@code mtg_core::view::MatchEvent}
 * ({@code tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase"}).
 * O nome do record vira o {@code type} em camelCase ({@code TurnStart} -> {@code "turnStart"});
 * o nome de cada componente e a chave do campo. Os 24 records aqui sao as 24 variantes de la.
 */
public sealed interface Evento {

    /** Valor do campo {@code type} no JSON: nome simples do record com a 1a letra minuscula. */
    default String tipo() {
        String n = getClass().getSimpleName();
        return Character.toLowerCase(n.charAt(0)) + n.substring(1);
    }

    record TurnStart(int turn, int player) implements Evento { }
    record StepChange(Passo step, String label) implements Evento { }
    record CardMoved(long card, Zona from, Zona to, int owner, boolean reveal) implements Evento { }
    record CardDrawn(long card, int player) implements Evento { }
    record SpellCast(long card, int player, List<Long> targets) implements Evento { }
    record SpellResolved(long card) implements Evento { }
    record SpellCountered(long card) implements Evento { }
    record AbilityTriggered(long source, String text) implements Evento { }
    record Tapped(long card) implements Evento { }
    record Untapped(long card) implements Evento { }
    record AttackersDeclared(List<Par<Long, Defensor>> attackers) implements Evento { }
    /** Cada par e (atacante, bloqueadores), como {@code combat.rs} monta. */
    record BlockersDeclared(List<Par<Long, List<Long>>> blocks) implements Evento { }
    record DamageDealt(long source, long target, int amount, boolean lethal) implements Evento { }
    record DamageToPlayer(long source, int player, int amount) implements Evento { }
    record LifeChanged(int player, int delta, int total) implements Evento { }
    record PoisonChanged(int player, int delta, int total) implements Evento { }
    record CountersChanged(long card, String kind, int delta) implements Evento { }
    record TokenCreated(long card, int controller) implements Evento { }
    record Died(long card) implements Evento { }
    record Destroyed(long card) implements Evento { }
    record Exiled(long card) implements Evento { }
    record PlayerLost(int player, String reason) implements Evento { }
    record GameOver(Resultado outcome) implements Evento { }
    record Log(String text) implements Evento { }
}

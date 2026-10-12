package mtgpro.ponte.modelo;

/**
 * Espelho de {@code mtg_core::event::Step}. O nome da constante E o valor no JSON
 * (serde serializa enum unitario pelo nome da variante), entao nao renomeie.
 */
public enum Passo {
    Untap("Untap", Fase.Beginning),
    Upkeep("Upkeep", Fase.Beginning),
    Draw("Draw", Fase.Beginning),
    PrecombatMain("Main 1", Fase.PrecombatMain),
    BeginCombat("Begin Combat", Fase.Combat),
    DeclareAttackers("Declare Attackers", Fase.Combat),
    DeclareBlockers("Declare Blockers", Fase.Combat),
    FirstStrikeDamage("First Strike Damage", Fase.Combat),
    CombatDamage("Combat Damage", Fase.Combat),
    EndCombat("End Combat", Fase.Combat),
    PostcombatMain("Main 2", Fase.PostcombatMain),
    End("End Step", Fase.Ending),
    Cleanup("Cleanup", Fase.Ending);

    private final String rotulo;
    private final Fase fase;

    Passo(String rotulo, Fase fase) {
        this.rotulo = rotulo;
        this.fase = fase;
    }

    /** Igual a {@code Step::label} do lado Rust: a mesa compara esse texto. */
    public String rotulo() {
        return rotulo;
    }

    /** Igual a {@code Step::phase}. */
    public Fase fase() {
        return fase;
    }
}

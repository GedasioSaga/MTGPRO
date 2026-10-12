package mtgpro.ponte.modelo;

/**
 * Espelho de {@code mtg_core::event::Defender}, enum "externally tagged" do serde:
 * sai como {@code {"Player":1}}, {@code {"Planeswalker":42}} ou {@code {"Battle":42}}.
 * Quem escreve esse formato e o adaptador em {@link mtgpro.ponte.Json}.
 */
public record Defensor(Tipo tipo, long id) {
    public enum Tipo { Player, Planeswalker, Battle }

    public static Defensor jogador(int assento) {
        return new Defensor(Tipo.Player, assento);
    }

    public static Defensor planeswalker(long objeto) {
        return new Defensor(Tipo.Planeswalker, objeto);
    }

    public static Defensor batalha(long objeto) {
        return new Defensor(Tipo.Battle, objeto);
    }
}

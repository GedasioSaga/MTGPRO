package mtgpro.ponte.modelo;

/**
 * Espelho de {@code mtg_core::state::GameOutcome}: {@code "Ongoing"}, {@code {"Winner":0}}
 * ou {@code "Draw"}. Quem escreve esse formato e o adaptador em {@link mtgpro.ponte.Json}.
 */
public record Resultado(Tipo tipo, int vencedor) {
    public enum Tipo { Ongoing, Winner, Draw }

    public static final Resultado EM_ANDAMENTO = new Resultado(Tipo.Ongoing, -1);
    public static final Resultado EMPATE = new Resultado(Tipo.Draw, -1);

    public static Resultado vencedor(int assento) {
        return new Resultado(Tipo.Winner, assento);
    }
}

package mtgpro.ponte;

/**
 * Quem esta olhando a mesa; espelho de {@code mtg_core::view::Observer}.
 * O padrao e {@link #ESPECTADOR}: default que revela informacao oculta transforma bug
 * de esquecimento em vazamento (mesma regra de {@code protocol.rs::Perspective}).
 */
public record Observador(Tipo tipo, int assento) {
    public enum Tipo { JOGADOR, ESPECTADOR, ONISCIENTE }

    public static final Observador ESPECTADOR = new Observador(Tipo.ESPECTADOR, -1);
    public static final Observador ONISCIENTE = new Observador(Tipo.ONISCIENTE, -1);

    public static Observador jogador(int assento) {
        return new Observador(Tipo.JOGADOR, assento);
    }

    /** {@code espectador}, {@code onisciente} ou o numero do assento. Fora disso: espectador. */
    public static Observador ler(String texto) {
        if (texto == null) {
            return ESPECTADOR;
        }
        switch (texto.trim().toLowerCase(java.util.Locale.ROOT)) {
            case "onisciente":
                return ONISCIENTE;
            case "espectador":
                return ESPECTADOR;
            default:
                try {
                    final int a = Integer.parseInt(texto.trim());
                    return a >= 0 && a <= 3 ? jogador(a) : ESPECTADOR;
                } catch (NumberFormatException e) {
                    return ESPECTADOR;
                }
        }
    }
}

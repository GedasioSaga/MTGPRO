package mtgpro.ponte.modelo;

/**
 * Espelho de {@code mtg_core::view::FaceView} ({@code rename_all = "camelCase"}): uma face da
 * carta que nao e a que esta para cima (verso da transformavel, lado terreno da modal, face real
 * de carta virada para baixo). Mesmas convencoes do {@link CartaVisao}.
 */
public final class FaceVisao {
    public String name;
    public String manaCost;
    public String typeLine;
    public String oracleText;
    /** Bitmask WUBRG, igual a {@link CartaVisao#colors}. */
    public int colors;
    public Integer power;
    public Integer toughness;
    public Integer loyalty;
    /** Nome em ingles da face, para a arte (artLookup.ts). */
    public String artKey;
}

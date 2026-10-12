package mtgpro.ponte.modelo;

/** Espelho de {@code mtg_core::zone::ZoneKind}; o nome da constante e o valor no JSON. */
public enum Zona {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command;

    /** Igual a {@code ZoneKind::is_hidden}: conteudo nao e informacao publica. */
    public boolean oculta() {
        return this == Library || this == Hand;
    }
}

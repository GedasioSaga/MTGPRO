package mtgpro.ponte.modelo;

import java.util.List;

/**
 * Espelho de {@code protocol.rs::ChoiceOption}: uma opcao do cardapio, ja rotulada em
 * portugues. {@code objects} sao ids de carta do Forge (o mesmo id do {@code view});
 * {@code players} sao assentos do lobby, nunca o id do Forge.
 */
public record Opcao(int index, String label, List<Long> objects, List<Integer> players) {
    public Opcao {
        objects = List.copyOf(objects);
        players = List.copyOf(players);
    }

    public static Opcao simples(int index, String label) {
        return new Opcao(index, label, List.of(), List.of());
    }
}

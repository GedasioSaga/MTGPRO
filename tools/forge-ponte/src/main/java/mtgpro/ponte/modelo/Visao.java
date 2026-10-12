package mtgpro.ponte.modelo;

import java.util.ArrayList;
import java.util.List;

/**
 * Espelho de {@code mtg_core::view::GameView}. O nome do campo e a chave no JSON.
 * As listas por zona sao indexadas por assento: {@code battlefield.get(1)} e o campo
 * do assento 1, igual ao {@code viewgen.rs}.
 */
public final class Visao {
    public int turn;
    public Passo step = Passo.Untap;
    public String stepLabel = Passo.Untap.rotulo();
    public Fase phase = Fase.Beginning;
    public int activePlayer;
    public Integer priorityPlayer;
    public Resultado outcome = Resultado.EM_ANDAMENTO;
    public List<JogadorVisao> players = new ArrayList<>();
    public List<CartaVisao> cards = new ArrayList<>();
    public List<List<Long>> battlefield = new ArrayList<>();
    public List<List<Long>> hands = new ArrayList<>();
    public List<List<Long>> graveyards = new ArrayList<>();
    public List<List<Long>> exiles = new ArrayList<>();
    public List<List<Long>> command = new ArrayList<>();
    public List<ItemPilhaVisao> stack = new ArrayList<>();
    public String prompt;
    public List<String> logTail = new ArrayList<>();

    /** Fixa passo, rotulo e fase juntos, como o {@code build_view} faz. */
    public void definirPasso(Passo p) {
        step = p;
        stepLabel = p.rotulo();
        phase = p.fase();
    }

    /** Abre uma lista vazia por assento em cada zona. */
    public void abrirZonas(int assentos) {
        for (int i = 0; i < assentos; i++) {
            battlefield.add(new ArrayList<>());
            hands.add(new ArrayList<>());
            graveyards.add(new ArrayList<>());
            exiles.add(new ArrayList<>());
            command.add(new ArrayList<>());
        }
    }
}

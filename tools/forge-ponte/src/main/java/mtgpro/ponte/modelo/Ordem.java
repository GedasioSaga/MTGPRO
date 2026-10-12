package mtgpro.ponte.modelo;

import java.util.ArrayList;
import java.util.List;

/**
 * O detalhe da pergunta "reordenar" (secao 6.3, Fase 3): {@code order} do Forge (Ponder, Brainstorm
 * de volta ao topo, gatilhos simultaneos, ordem de custos), {@code manipulateCardList} e a
 * videncia/vigilancia de varias cartas, que a ponte junta numa pergunta so. Vai no {@code ask}
 * de {@code kind} {@code order}, campo {@code order}.
 *
 * <p>A resposta e {@code order {seq, top, bottom}}: indices de {@code items}. Em
 * {@link #SEQUENCIA} tudo vai em {@code top}, na ordem final ({@code top[0]} e a posicao 1, a que
 * {@code firstLabel} descreve) e {@code bottom} vem vazio. Em {@link #TOPO_E_FUNDO} cada item vai
 * para um dos dois grupos; os dois sao lidos de cima para baixo ({@code top[0]} fica no topo,
 * o ultimo de {@code bottom} fica no fundo). Cada item aparece exatamente uma vez — a ponte
 * recusa com o motivo, e a pergunta continua aberta.
 *
 * @param mode          {@link #SEQUENCIA} ou {@link #TOPO_E_FUNDO}
 * @param items         na ordem em que o Forge os deu (a ordem padrao)
 * @param firstLabel    o que a posicao 1 significa ("Mais perto do topo", "Resolve primeiro")
 * @param topLabel      nome do grupo de cima em {@link #TOPO_E_FUNDO} ("Topo do grimório"), senao {@code null}
 * @param bottomLabel   nome do outro grupo ("Fundo do grimório", "Cemitério"), senao {@code null}
 * @param bottomOrdered a ordem dentro do outro grupo conta (videncia: sim; cemiterio da vigilancia: nao)
 */
public record Ordem(String mode, List<ItemDaOrdem> items, String firstLabel, String topLabel, String bottomLabel,
                    boolean bottomOrdered) {
    public static final String SEQUENCIA = "sequence";
    public static final String TOPO_E_FUNDO = "topBottom";

    public Ordem {
        items = List.copyOf(items);
    }

    /**
     * Um item a ordenar.
     *
     * @param label   o nome na tela (carta, ou o texto da habilidade/custo)
     * @param objects a carta do item (id do {@code view}); a habilidade leva a carta de onde veio
     * @param card    a carta inteira, para a mesa desenhar a arte — ela pode estar no grimorio,
     *                fora do {@code view}; {@code null} quando o item nao e carta
     */
    public record ItemDaOrdem(String label, List<Long> objects, CartaVisao card) {
        public ItemDaOrdem {
            objects = List.copyOf(objects);
        }
    }

    /** A ordem padrao: os itens como vieram, todos no grupo de cima. */
    public List<Integer> padrao() {
        final List<Integer> out = new ArrayList<>();
        for (int i = 0; i < items.size(); i++) {
            out.add(i);
        }
        return out;
    }
}

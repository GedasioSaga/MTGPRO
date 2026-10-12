package mtgpro.ponte.modelo;

import java.util.List;

/**
 * O detalhe da pergunta de pagamento de mana ({@code InputPayMana}) com o modo manual (secao 6.3,
 * Fase 3). Vai no {@code ask} de {@code kind} {@code payMana}, campo {@code mana}. As opcoes
 * continuam respondidas por indice; isto so diz a mesa qual opcao e qual, sem ela ler rotulo:
 *
 * <ul>
 *   <li>{@code auto}: "Pagar automaticamente" (o botao Auto do Forge) — o botao principal;</li>
 *   <li>{@code cancel}: "Cancelar" — o Forge desfaz o que ja foi pago;</li>
 *   <li>{@code sources}: uma opcao por fonte que ainda paga parte do custo, com a carta em
 *   {@code objects} (clicar nela na mesa e a resposta); fonte de varias cores pergunta a cor
 *   depois, pelo Forge;</li>
 *   <li>{@code pool}: usar mana que ja esta flutuando, uma opcao por cor;</li>
 *   <li>{@code life}: pagar 2 de vida por um simbolo phyrexiano, ou {@code null}.</li>
 * </ul>
 *
 * @param remaining o que ainda falta pagar, em simbolos ("{1}{R}")
 */
public record Pagamento(String remaining, Integer auto, Integer cancel, List<Integer> sources, List<Integer> pool,
                        Integer life) {
    public Pagamento {
        sources = List.copyOf(sources);
        pool = List.copyOf(pool);
    }
}

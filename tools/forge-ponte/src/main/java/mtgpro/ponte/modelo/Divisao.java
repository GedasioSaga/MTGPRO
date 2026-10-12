package mtgpro.ponte.modelo;

import java.util.List;

/**
 * O detalhe da pergunta "dividir quantia" ({@code assignGenericAmount} do Forge, secao 6.3, Fase 3):
 * dano dividido como o jogador quiser (Arc Lightning em dois alvos), escudos de prevencao,
 * marcadores divididos e mana "em qualquer combinacao de cores". Vai no {@code ask} de
 * {@code kind} {@code divide}, campo {@code divide}.
 *
 * <p>A resposta e {@code divide {seq, amounts}}: uma quantia por alvo, na ordem de
 * {@code targets}. A ponte confere a soma (exatamente {@code total}), o minimo e o teto de cada
 * alvo — a mesma regra do {@code VAssignGenericAmount} do Forge desktop — e recusa com o motivo;
 * a pergunta continua aberta.
 *
 * @param total   quanto se divide; a soma das quantias e exatamente isto
 * @param min     minimo por alvo: 1 no dano dividido (CR 601.2d: cada alvo recebe ao menos 1), 0 nos outros
 * @param unit    o que se divide, em portugues ("dano", "marcador(es)", "escudo(s)", "mana")
 * @param source  a carta que divide (id do {@code view}), ou {@code null}
 * @param targets os alvos, na ordem em que o Forge os deu
 */
public record Divisao(int total, int min, String unit, Long source, List<AlvoDaDivisao> targets) {
    public Divisao {
        targets = List.copyOf(targets);
    }

    /**
     * Um alvo da divisao.
     *
     * @param label     o nome na tela (carta, jogador ou cor, com o simbolo de mana)
     * @param objects   a carta, quando o alvo e carta (id do {@code view})
     * @param players   o assento, quando o alvo e jogador
     * @param max       o teto deste alvo (o Forge manda; na divisao de dano e o total)
     * @param suggested a quantia da divisao padrao, a que vale no prazo e no botao "Padrao"
     */
    public record AlvoDaDivisao(String label, List<Long> objects, List<Integer> players, int max, int suggested) {
        public AlvoDaDivisao {
            objects = List.copyOf(objects);
            players = List.copyOf(players);
        }
    }
}

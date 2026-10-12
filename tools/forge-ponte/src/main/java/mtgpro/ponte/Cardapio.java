package mtgpro.ponte;

import mtgpro.ponte.modelo.Opcao;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

/**
 * Uma pergunta montada a partir de um {@code Input} do Forge: o que mostrar (prompt,
 * opcoes) e o que cada opcao faz (o clique correspondente, que roda na {@code ponte-edt}).
 * Opcao e acao andam juntas por indice.
 */
final class Cardapio {
    /** O clique de uma opcao. Devolve {@code false} quando o proprio Input do Forge recusou. */
    interface Acao {
        boolean executar();
    }

    final String prompt;
    final String tipo;
    final List<Opcao> opcoes = new ArrayList<>();
    final List<Acao> acoes = new ArrayList<>();
    /** Indices cujo efeito termina em outra thread (pagamento automatico roda na thread do Forge). */
    final List<Integer> assincronas = new ArrayList<>();
    int padrao;
    /** Ataque/bloqueio par a par: recebe o comando, aplica na ponte-edt e devolve {@code null} ou o motivo da recusa. */
    Function<Comando, String> pares;
    Perguntas.Forma formaDosPares;

    Cardapio(String prompt, String tipo) {
        this.prompt = prompt;
        this.tipo = tipo;
    }

    int add(String rotulo, List<Long> objetos, List<Integer> jogadores, Acao acao) {
        final int i = opcoes.size();
        opcoes.add(new Opcao(i, rotulo, objetos, jogadores));
        acoes.add(acao);
        return i;
    }

    int add(String rotulo, Acao acao) {
        return add(rotulo, List.of(), List.of(), acao);
    }

    int indiceDe(String rotulo) {
        for (Opcao o : opcoes) {
            if (o.label().equals(rotulo)) {
                return o.index();
            }
        }
        return -1;
    }

    boolean vazio() {
        return opcoes.isEmpty();
    }
}

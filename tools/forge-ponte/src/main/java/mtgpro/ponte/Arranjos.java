package mtgpro.ponte;

import java.util.ArrayList;
import java.util.List;

/**
 * As contas das perguntas ricas da Fase 3 (secao 6.3): a divisao padrao, e o que torna uma
 * divisao ou uma ordem vinda da mesa valida. Puro, sem Forge: a {@link GuiPonte} pergunta e
 * aplica; aqui so se decide. A mesa e entrada hostil — toda lista que chega e conferida por
 * inteiro antes de qualquer indexacao.
 */
final class Arranjos {
    private Arranjos() { }

    /**
     * A divisao padrao: o minimo em cada alvo (enquanto houver), depois o resto enchendo os alvos
     * na ordem, cada um ate o seu teto — e a do {@code VAssignGenericAmount} do Forge desktop
     * (1 em cada alvo do dano dividido, a sobra no primeiro). Se nem os tetos somados cabem o
     * total, sobra sem lugar: o proprio Forge nao fecharia essa divisao.
     */
    static int[] divisaoPadrao(int total, int min, int[] tetos) {
        final int[] q = new int[tetos.length];
        int resta = Math.max(total, 0);
        for (int i = 0; i < q.length && resta > 0; i++) {
            q[i] = Math.min(Math.min(Math.max(min, 0), Math.max(tetos[i], 0)), resta);
            resta -= q[i];
        }
        for (int i = 0; i < q.length && resta > 0; i++) {
            final int cabe = Math.min(resta, Math.max(tetos[i], 0) - q[i]);
            if (cabe > 0) {
                q[i] += cabe;
                resta -= cabe;
            }
        }
        return q;
    }

    /**
     * {@code null} quando {@code quantias} e uma divisao valida; senao o motivo, em portugues,
     * pronto para o {@code rejected}. Valida: uma quantia por alvo, cada uma entre o minimo e o
     * teto do alvo, e a soma exatamente {@code total}.
     */
    static String validarDivisao(int total, int min, int[] tetos, List<String> rotulos, List<Integer> quantias) {
        if (quantias == null || quantias.size() != tetos.length) {
            return "a divisão tem " + tetos.length + " alvo(s) e vieram " + (quantias == null ? 0 : quantias.size())
                    + " quantia(s)";
        }
        long soma = 0;
        for (int i = 0; i < tetos.length; i++) {
            final Integer q = quantias.get(i);
            final String nome = i < rotulos.size() ? rotulos.get(i) : "alvo " + (i + 1);
            if (q == null || q < 0) {
                return nome + " não pode receber quantia negativa";
            }
            if (q < min) {
                return "cada alvo recebe pelo menos " + min + " (" + nome + " ficou com " + q + ")";
            }
            if (q > tetos[i]) {
                return nome + " recebe no máximo " + tetos[i] + " (veio " + q + ")";
            }
            soma += q;
        }
        if (soma != total) {
            return "a soma tem de dar " + total + " (deu " + soma + ")";
        }
        return null;
    }

    /**
     * {@code null} quando {@code topo} + {@code fundo} usam cada um dos {@code n} itens
     * exatamente uma vez (e {@code fundo} so quando a pergunta tem fundo); senao o motivo.
     */
    static String validarOrdem(int n, boolean temFundo, List<Integer> topo, List<Integer> fundo) {
        final List<Integer> t = topo == null ? List.of() : topo;
        final List<Integer> f = fundo == null ? List.of() : fundo;
        if (!temFundo && !f.isEmpty()) {
            return "esta ordem não tem fundo: mande tudo em top";
        }
        final boolean[] visto = new boolean[n];
        final List<Integer> todos = new ArrayList<>(t);
        todos.addAll(f);
        for (Integer i : todos) {
            if (i == null || i < 0 || i >= n) {
                return "item " + i + " não existe (são " + n + ")";
            }
            if (visto[i]) {
                return "item " + i + " veio duas vezes";
            }
            visto[i] = true;
        }
        if (todos.size() != n) {
            return "faltou ordenar " + (n - todos.size()) + " de " + n + " item(ns)";
        }
        return null;
    }

    /** Os itens nas posicoes {@code indices} (ja validados por {@link #validarOrdem}). */
    static <T> List<T> pegar(List<T> itens, List<Integer> indices) {
        final List<T> out = new ArrayList<>();
        for (int i : indices) {
            out.add(itens.get(i));
        }
        return out;
    }

    /**
     * O grimorio inteiro de cima para baixo depois de um {@code manipulateCardList}: os do topo na
     * ordem escolhida, os que nao se mexem (fora de {@code mexiveis}) na ordem em que estavam, e os
     * do fundo por ultimo. E a forma que o {@code arrangeForMove} do Forge le: prefixo de mexiveis =
     * topo, sufixo de mexiveis = fundo.
     */
    static <T> List<T> grimorio(List<T> todas, List<T> mexiveis, List<T> topo, List<T> fundo) {
        final List<T> out = new ArrayList<>(topo);
        for (T c : todas) {
            if (!mexiveis.contains(c)) {
                out.add(c);
            }
        }
        out.addAll(fundo);
        return out;
    }
}

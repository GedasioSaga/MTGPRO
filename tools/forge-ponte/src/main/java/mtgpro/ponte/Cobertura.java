package mtgpro.ponte;

import java.util.Map;
import java.util.TreeMap;

/**
 * Contagem das primitivas do Forge que chegaram a ponte (secao 6.3): quais viraram pergunta
 * de verdade e quais a ponte resolveu sozinha porque ainda nao traduz. O buraco fica
 * visivel no stderr e no {@code notice}, nunca silencioso.
 */
final class Cobertura {
    private final Map<String, Integer> traduzidas = new TreeMap<>();
    private final Map<String, Integer> semTraducao = new TreeMap<>();

    synchronized void traduziu(String primitiva) {
        traduzidas.merge(primitiva, 1, Integer::sum);
    }

    /** Devolve {@code true} na primeira vez dessa primitiva (para avisar so uma vez). */
    synchronized boolean naoTraduziu(String primitiva) {
        return semTraducao.merge(primitiva, 1, Integer::sum) == 1;
    }

    synchronized int quantasSemTraducao() {
        return semTraducao.values().stream().mapToInt(Integer::intValue).sum();
    }

    synchronized String resumo() {
        return "traduzidas=" + traduzidas + " semTraducao=" + semTraducao;
    }
}

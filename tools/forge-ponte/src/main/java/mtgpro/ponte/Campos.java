package mtgpro.ponte;

import java.lang.reflect.Field;

/**
 * Leitura de campo privado dos {@code Input} do Forge (o {@code sa} do alvo, o {@code combat}
 * do ataque, o {@code min}/{@code max} da selecao). O Forge nao expoe esses campos e a ponte
 * nao pode mudar o Forge; se o nome mudar num commit novo, a leitura devolve {@code null}
 * e quem chamou cai no caminho generico — nunca derruba a partida.
 */
final class Campos {
    private Campos() { }

    static <T> T ler(Object alvo, String nome, Class<T> tipo) {
        for (Class<?> c = alvo.getClass(); c != null; c = c.getSuperclass()) {
            try {
                final Field f = c.getDeclaredField(nome);
                f.setAccessible(true);
                final Object v = f.get(alvo);
                return tipo.isInstance(v) ? tipo.cast(v) : null;
            } catch (NoSuchFieldException e) {
                // sobe para a superclasse
            } catch (IllegalAccessException | RuntimeException e) {
                System.err.println("[ponte] nao consegui ler " + alvo.getClass().getSimpleName() + "." + nome + ": " + e);
                return null;
            }
        }
        System.err.println("[ponte] campo " + nome + " nao existe em " + alvo.getClass().getName());
        return null;
    }

    static int inteiro(Object alvo, String nome, int padrao) {
        final Integer v = ler(alvo, nome, Integer.class);
        return v == null ? padrao : v;
    }
}

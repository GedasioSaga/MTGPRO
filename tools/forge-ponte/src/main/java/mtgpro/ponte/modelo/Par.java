package mtgpro.ponte.modelo;

/**
 * Tupla de dois do lado Rust ({@code (A, B)}), que o serde escreve como lista de
 * dois elementos: {@code ["+1/+1", 2]}, {@code [12, {"Player":1}]}.
 */
public record Par<A, B>(A primeiro, B segundo) {
    public static <A, B> Par<A, B> de(A a, B b) {
        return new Par<>(a, b);
    }
}

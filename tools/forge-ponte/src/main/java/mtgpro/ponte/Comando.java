package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Par;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Uma linha do stdin (Rust para Java, secao 4.3), ja parseada. Puro: nao toca no Forge.
 *
 * <ul>
 *   <li>{@code start}: {@link PedidoDePartida};</li>
 *   <li>{@code answer} {@code {seq, index}} — {@code choice} e sinonimo (nome do plano);</li>
 *   <li>{@code attack} {@code {seq, assignments:[[objectId, {"Player":1}], ...]}};</li>
 *   <li>{@code block} {@code {seq, assignments:[[bloqueador, atacante], ...]}};</li>
 *   <li>{@code concede}; {@code armStop} {@code {step, armed}} (a ponte pergunta nesse passo mesmo so com "Passar": {@link Paradas}).</li>
 *   <li>Fase 3: {@code divide} {@code {seq, amounts:[2,1]}} e {@code order} {@code {seq, top:[2,0], bottom:[1]}}.</li>
 * </ul>
 */
public sealed interface Comando {

    record Start(PedidoDePartida pedido) implements Comando { }

    record Resposta(long seq, int indice) implements Comando { }

    record Ataque(long seq, List<Par<Long, Defensor>> pares) implements Comando { }

    record Bloqueio(long seq, List<Par<Long, Long>> pares) implements Comando { }

    record Conceder() implements Comando { }

    /**
     * {@code divide {seq, amounts:[...]}}: uma quantia por alvo da pergunta de dividir, na ordem
     * dos {@code targets} dela (Fase 3). Quem confere soma, minimo e teto e a {@code GuiPonte}.
     */
    record Dividir(long seq, List<Integer> quantias) implements Comando { }

    /**
     * {@code order {seq, top:[...], bottom:[...]}}: indices dos itens da pergunta de reordenar,
     * cada grupo de cima para baixo (Fase 3). Quem confere que cada item aparece uma vez e a
     * {@code GuiPonte}.
     */
    record Ordenar(long seq, List<Integer> topo, List<Integer> fundo) implements Comando { }

    record ArmarParada(String passo, boolean armada) implements Comando { }

    /**
     * A divisao do dano de combate montada na mesa ({@code assignCombatDamage}): quanto vai a
     * cada bloqueador e quanto ao defensor. Quem confere a regra e a {@link GuiPonte}
     * ({@link DivisaoDeCombate#problema}); aqui so a forma.
     */
    record DanoDeCombate(long seq, List<Par<Long, Integer>> pares, int defensor) implements Comando { }

    /** Linha que nao e nenhum dos acima: vira {@code error} no fio, nunca derruba a JVM. */
    record Invalido(String motivo) implements Comando { }

    /** Respostas que fecham uma pergunta aberta carregam {@code seq}. */
    static long seqDe(Comando c) {
        if (c instanceof Resposta r) {
            return r.seq();
        }
        if (c instanceof Ataque a) {
            return a.seq();
        }
        if (c instanceof Bloqueio b) {
            return b.seq();
        }
        if (c instanceof DanoDeCombate d) {
            return d.seq();
        }
        if (c instanceof Dividir d) {
            return d.seq();
        }
        if (c instanceof Ordenar o) {
            return o.seq();
        }
        return -1;
    }

    static Comando ler(String linha) {
        final JsonObject o;
        try {
            final JsonElement e = JsonParser.parseString(linha);
            if (!e.isJsonObject()) {
                return new Invalido("linha nao e um objeto JSON");
            }
            o = e.getAsJsonObject();
        } catch (RuntimeException e) {
            return new Invalido("JSON invalido: " + e.getMessage());
        }
        if (!o.has("type")) {
            return new Invalido("linha sem type");
        }
        final String tipo = o.get("type").getAsString();
        try {
            switch (tipo) {
                case "start":
                    return new Start(PedidoDePartida.deJson(o));
                case "answer":
                case "choice":
                    return new Resposta(o.get("seq").getAsLong(), o.get("index").getAsInt());
                case "attack":
                    return new Ataque(o.get("seq").getAsLong(), paresDeAtaque(o.getAsJsonArray("assignments")));
                case "block":
                    return new Bloqueio(o.get("seq").getAsLong(), paresDeBloqueio(o.getAsJsonArray("assignments")));
                case "concede":
                    return new Conceder();
                case "divide":
                    return new Dividir(o.get("seq").getAsLong(), inteiros(o.getAsJsonArray("amounts")));
                case "order":
                    return new Ordenar(o.get("seq").getAsLong(), inteiros(o.getAsJsonArray("top")),
                            inteiros(o.getAsJsonArray("bottom")));
                case "armStop":
                    return new ArmarParada(o.get("step").getAsString(), o.get("armed").getAsBoolean());
                case "assignCombatDamage":
                    return new DanoDeCombate(o.get("seq").getAsLong(), paresDeDano(o.getAsJsonArray("assignments")),
                            o.has("toDefender") ? o.get("toDefender").getAsInt() : 0);
                default:
                    return new Invalido("type desconhecido: " + tipo);
            }
        } catch (RuntimeException e) {
            return new Invalido(tipo + " malformado: " + e.getMessage());
        }
    }

    private static List<Par<Long, Defensor>> paresDeAtaque(JsonArray a) {
        final List<Par<Long, Defensor>> out = new ArrayList<>();
        if (a == null) {
            return out;
        }
        for (JsonElement e : a) {
            final JsonArray par = e.getAsJsonArray();
            out.add(Par.de(par.get(0).getAsLong(), defensor(par.get(1).getAsJsonObject())));
        }
        return out;
    }

    private static List<Par<Long, Long>> paresDeBloqueio(JsonArray a) {
        final List<Par<Long, Long>> out = new ArrayList<>();
        if (a == null) {
            return out;
        }
        for (JsonElement e : a) {
            final JsonArray par = e.getAsJsonArray();
            out.add(Par.de(par.get(0).getAsLong(), par.get(1).getAsLong()));
        }
        return out;
    }

    /** {@code [[bloqueador, dano], ...]}: o dano e inteiro com sinal aqui; quem recusa negativo e a regra. */
    private static List<Par<Long, Integer>> paresDeDano(JsonArray a) {
        final List<Par<Long, Integer>> out = new ArrayList<>();
        if (a == null) {
            return out;
        }
        for (JsonElement e : a) {
            final JsonArray par = e.getAsJsonArray();
            out.add(Par.de(par.get(0).getAsLong(), par.get(1).getAsInt()));
        }
        return out;
    }

    /** Teto de itens numa lista de {@code divide}/{@code order}: lista maior e entrada hostil, nao jogada. */
    int MAX_ITENS = 256;

    /** Lista de inteiros do fio; ausente vale vazia. Mais que {@link #MAX_ITENS} e recusada. */
    private static List<Integer> inteiros(JsonArray a) {
        final List<Integer> out = new ArrayList<>();
        if (a == null) {
            return out;
        }
        if (a.size() > MAX_ITENS) {
            throw new IllegalArgumentException("lista com " + a.size() + " itens (teto " + MAX_ITENS + ")");
        }
        for (JsonElement e : a) {
            out.add(e.getAsInt());
        }
        return out;
    }

    /** {@code {"Player":1}} / {@code {"Planeswalker":42}} / {@code {"Battle":42}} (serde externally tagged). */
    static Defensor defensor(JsonObject o) {
        for (Map.Entry<String, JsonElement> e : o.entrySet()) {
            final Defensor.Tipo t = Defensor.Tipo.valueOf(e.getKey());
            return new Defensor(t, e.getValue().getAsLong());
        }
        throw new IllegalArgumentException("defensor vazio");
    }
}

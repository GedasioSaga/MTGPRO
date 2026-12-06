package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.function.Predicate;

/**
 * O {@code start} do Rust (secao 4.3): assentos, baralhos por NOME de carta, formato,
 * semente e prazos. So dados e validacao pura; quem monta o {@code Deck} do Forge e a
 * {@link Partida}.
 *
 * <pre>
 * {"type":"start","format":"constructed","seed":7,"timeoutMs":600000,"matchTimeoutS":3600,
 *  "observer":"0",
 *  "seats":[{"name":"Voce","human":true,"cards":[{"name":"Mountain","count":24}],
 *            "sideboard":[],"commanders":[]},
 *           {"name":"Forge","human":false,"aiProfile":"Default","cards":[...]}]}
 * </pre>
 *
 * <p>{@code "aiTimeoutS"} (opcional): segundos que a IA tem para escolher cada jogada. Ausente ou 0 =
 * o padrao do Forge (5 s). O Laboratorio manda mais, porque ninguem espera a IA la.
 */
public record PedidoDePartida(String formato, long semente, long prazoRespostaMs, int prazoPartidaS,
                              String observador, List<Assento> assentos, List<String> cenario,
                              int tempoDaIaS) {

    public static final long PRAZO_RESPOSTA_PADRAO_MS = 600_000L;
    public static final int PRAZO_PARTIDA_PADRAO_S = 3_600;
    public static final String CONSTRUIDO = "constructed";
    public static final String COMANDANTE = "commander";
    static final int MIN_ASSENTOS = 2;
    /** Fase 4: mesa de ate 4, em construido ou Commander (o mesmo teto do motor MTGPRO). */
    static final int MAX_ASSENTOS = 4;

    public record Linha(String nome, int quantidade) { }

    public record Assento(String nome, boolean humano, String perfilIa, List<Linha> principal,
                          List<Linha> reserva, List<String> comandantes) {
        public Assento {
            principal = List.copyOf(principal);
            reserva = List.copyOf(reserva);
            comandantes = List.copyOf(comandantes);
        }

        public int tamanhoDoPrincipal() {
            int n = 0;
            for (Linha l : principal) {
                n += l.quantidade();
            }
            return n;
        }
    }

    public PedidoDePartida {
        assentos = List.copyOf(assentos);
        cenario = cenario == null ? List.of() : List.copyOf(cenario);
    }

    /** Sem cenario: a partida de sempre, do embaralhar ao fim. */
    public PedidoDePartida(String formato, long semente, long prazoRespostaMs, int prazoPartidaS,
                           String observador, List<Assento> assentos) {
        this(formato, semente, prazoRespostaMs, prazoPartidaS, observador, assentos, List.of(), 0);
    }

    public boolean comandante() {
        return COMANDANTE.equals(formato);
    }

    /** Indices dos assentos humanos, em ordem. */
    public List<Integer> humanos() {
        final List<Integer> h = new ArrayList<>();
        for (int i = 0; i < assentos.size(); i++) {
            if (assentos.get(i).humano()) {
                h.add(i);
            }
        }
        return h;
    }

    /** Le o objeto JSON do {@code start}. Campo obrigatorio faltando vira {@link IllegalArgumentException}. */
    public static PedidoDePartida deJson(JsonObject o) {
        final String formato = texto(o, "format", CONSTRUIDO).toLowerCase(Locale.ROOT);
        final long semente = o.has("seed") && !o.get("seed").isJsonNull() ? o.get("seed").getAsLong() : 1L;
        final long prazo = o.has("timeoutMs") && !o.get("timeoutMs").isJsonNull()
                ? o.get("timeoutMs").getAsLong() : PRAZO_RESPOSTA_PADRAO_MS;
        final int prazoPartida = o.has("matchTimeoutS") && !o.get("matchTimeoutS").isJsonNull()
                ? o.get("matchTimeoutS").getAsInt() : PRAZO_PARTIDA_PADRAO_S;
        final String observador = o.has("observer") && !o.get("observer").isJsonNull()
                ? o.get("observer").getAsString() : null;
        final int tempoDaIa = o.has("aiTimeoutS") && !o.get("aiTimeoutS").isJsonNull()
                ? o.get("aiTimeoutS").getAsInt() : 0;
        if (!o.has("seats") || !o.get("seats").isJsonArray()) {
            throw new IllegalArgumentException("start sem seats[]");
        }
        final List<Assento> assentos = new ArrayList<>();
        for (JsonElement e : o.getAsJsonArray("seats")) {
            final JsonObject s = e.getAsJsonObject();
            assentos.add(new Assento(
                    texto(s, "name", "Jogador " + (assentos.size() + 1)),
                    s.has("human") && s.get("human").getAsBoolean(),
                    texto(s, "aiProfile", "Default"),
                    linhas(s.get("cards")),
                    linhas(s.get("sideboard")),
                    nomes(s.get("commanders"))));
        }
        // "scenario" (so para teste e roteiro; a mesa nunca manda): linhas do GameState do Forge, o
        // formato dos puzzles e do modo dev ("humanbattlefield=Forest;Iron Myr", "activephase=MAIN1").
        // Aplicado depois do mulligan, antes do 1o turno, como o Puzzle faz (Partida#rodar).
        return new PedidoDePartida(formato, semente, prazo, prazoPartida, observador, assentos, nomes(o.get("scenario")),
                tempoDaIa);
    }

    /** Problemas de forma (nao de carta): lista vazia = pode montar. */
    public List<String> problemas() {
        final List<String> p = new ArrayList<>();
        if (!CONSTRUIDO.equals(formato) && !COMANDANTE.equals(formato)) {
            p.add("format desconhecido: " + formato + " (use constructed ou commander)");
        }
        if (assentos.size() < MIN_ASSENTOS || assentos.size() > MAX_ASSENTOS) {
            p.add("seats precisa ter de " + MIN_ASSENTOS + " a " + MAX_ASSENTOS + " assentos, veio " + assentos.size());
        }
        if (humanos().size() > 1) {
            p.add("no maximo 1 assento humano por partida");
        }
        if (prazoRespostaMs <= 0 || prazoPartidaS <= 0) {
            p.add("timeoutMs e matchTimeoutS precisam ser positivos");
        }
        if (tempoDaIaS < 0) {
            p.add("aiTimeoutS nao pode ser negativo (0 ou ausente = padrao do Forge)");
        }
        for (int i = 0; i < assentos.size(); i++) {
            final Assento a = assentos.get(i);
            if (a.principal().isEmpty()) {
                p.add("assento " + i + " sem cartas");
            }
            for (Linha l : a.principal()) {
                if (l.quantidade() <= 0) {
                    p.add("assento " + i + ": quantidade invalida para " + l.nome());
                }
            }
            if (comandante() && a.comandantes().isEmpty()) {
                p.add("assento " + i + " sem comandante num jogo commander");
            }
        }
        return p;
    }

    /**
     * Nomes que o Forge nao conhece, sem repeticao, na ordem em que aparecem
     * (principal, reserva, comandantes de cada assento).
     */
    public List<String> desconhecidas(Predicate<String> conhece) {
        final Set<String> fora = new LinkedHashSet<>();
        for (Assento a : assentos) {
            for (Linha l : a.principal()) {
                if (!conhece.test(l.nome())) {
                    fora.add(l.nome());
                }
            }
            for (Linha l : a.reserva()) {
                if (!conhece.test(l.nome())) {
                    fora.add(l.nome());
                }
            }
            for (String c : a.comandantes()) {
                if (!conhece.test(c)) {
                    fora.add(c);
                }
            }
        }
        return new ArrayList<>(fora);
    }

    private static String texto(JsonObject o, String chave, String padrao) {
        return o.has(chave) && !o.get(chave).isJsonNull() ? o.get(chave).getAsString() : padrao;
    }

    private static List<Linha> linhas(JsonElement e) {
        final List<Linha> out = new ArrayList<>();
        if (e == null || !e.isJsonArray()) {
            return out;
        }
        for (JsonElement x : (JsonArray) e) {
            final JsonObject l = x.getAsJsonObject();
            out.add(new Linha(l.get("name").getAsString().trim(),
                    l.has("count") ? l.get("count").getAsInt() : 1));
        }
        return out;
    }

    private static List<String> nomes(JsonElement e) {
        final List<String> out = new ArrayList<>();
        if (e == null || !e.isJsonArray()) {
            return out;
        }
        for (JsonElement x : (JsonArray) e) {
            // Aceita "Nome" ou {"name":"Nome"}: o lobby manda os dois jeitos em lugares diferentes.
            out.add((x.isJsonObject() ? x.getAsJsonObject().get("name").getAsString() : x.getAsString()).trim());
        }
        return out;
    }
}

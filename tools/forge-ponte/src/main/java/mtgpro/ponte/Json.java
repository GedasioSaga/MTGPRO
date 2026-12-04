package mtgpro.ponte;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.google.gson.JsonSerializationContext;
import com.google.gson.JsonSerializer;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Evento;
import mtgpro.ponte.modelo.Pagamento;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Quadro;
import mtgpro.ponte.modelo.Resultado;

import java.lang.reflect.RecordComponent;
import java.util.List;
import java.util.function.BiPredicate;

/**
 * O Gson configurado para falar o dialeto do serde do lado Rust.
 *
 * <p>Tres formas que o Gson nao faz sozinho:
 * <ul>
 *   <li>enum "externally tagged" ({@link Defensor}, {@link Resultado}): {@code {"Player":1}}, {@code "Draw"};</li>
 *   <li>tupla ({@link Par}): lista de dois elementos;</li>
 *   <li>enum "internally tagged" ({@link Evento}): {@code {"type":"turnStart", ...campos}}.</li>
 * </ul>
 * {@code serializeNulls}: {@code Option} vazio sai como {@code null} explicito, para o
 * fixture mostrar o campo; {@code disableHtmlEscaping}: {@code '} e {@code <} saem crus.
 */
public final class Json {
    private Json() { }

    private static final Gson GSON = new GsonBuilder()
            .serializeNulls()
            .disableHtmlEscaping()
            .registerTypeHierarchyAdapter(Defensor.class, (JsonSerializer<Defensor>) (d, t, ctx) -> {
                JsonObject o = new JsonObject();
                o.addProperty(d.tipo().name(), d.id());
                return o;
            })
            .registerTypeHierarchyAdapter(Resultado.class, (JsonSerializer<Resultado>) (r, t, ctx) -> {
                if (r.tipo() == Resultado.Tipo.Winner) {
                    JsonObject o = new JsonObject();
                    o.addProperty("Winner", r.vencedor());
                    return o;
                }
                return new JsonPrimitive(r.tipo().name());
            })
            .registerTypeHierarchyAdapter(Par.class, (JsonSerializer<Par<?, ?>>) (p, t, ctx) -> {
                JsonArray a = new JsonArray();
                a.add(ctx.serialize(p.primeiro()));
                a.add(ctx.serialize(p.segundo()));
                return a;
            })
            .registerTypeHierarchyAdapter(Evento.class, (JsonSerializer<Evento>) (e, t, ctx) -> {
                JsonObject o = new JsonObject();
                o.addProperty("type", e.tipo());
                // Campo a campo pelo record: chamar ctx.serialize(e) cairia neste mesmo adaptador.
                for (RecordComponent c : e.getClass().getRecordComponents()) {
                    try {
                        o.add(c.getName(), ctx.serialize(c.getAccessor().invoke(e)));
                    } catch (ReflectiveOperationException ex) {
                        throw new IllegalStateException("evento sem acesso ao campo " + c.getName(), ex);
                    }
                }
                return o;
            })
            // Pagamento: campo a campo, e "unavailable" so quando ha fonte indisponivel — os fixtures
            // de pagamento sem ela continuam iguais (o lado Rust, PedidoDeMana, tambem a omite vazia).
            .registerTypeAdapter(Pagamento.class, (JsonSerializer<Pagamento>) (p, t, ctx) ->
                    campoACampo(p, ctx, (nome, v) -> "unavailable".equals(nome) && ((List<?>) v).isEmpty()))
            // Ask: "min"/"max" so quando a ponte sabe a faixa do pickMany. Com serializeNulls, toda
            // pergunta de sempre ganharia dois null no fio e nos fixtures.
            // "cards" (cartas fora do view) so quando ha alguma, pelo mesmo motivo.
            .registerTypeAdapter(Quadro.Ask.class, (JsonSerializer<Quadro.Ask>) (a, t, ctx) ->
                    campoACampo(a, ctx, (nome, v) -> v == null && ("min".equals(nome) || "max".equals(nome))
                            || "cards".equals(nome) && ((List<?>) v).isEmpty()))
            .registerTypeAdapter(Quadro.Aviso.class, (JsonSerializer<Quadro.Aviso>) (a, t, ctx) ->
                    campoACampo(a, ctx, (nome, v) -> "cards".equals(nome) && ((List<?>) v).isEmpty()))
            // Done: "summary" so quando a partida tem resumo; os done de sempre continuam iguais.
            .registerTypeAdapter(Quadro.Done.class, (JsonSerializer<Quadro.Done>) (d, t, ctx) ->
                    campoACampo(d, ctx, (nome, v) -> v == null && "summary".equals(nome)))
            .create();

    /** O record campo a campo, na ordem dos componentes, sem os que {@code omitir} recusar. */
    private static JsonObject campoACampo(Record r, JsonSerializationContext ctx, BiPredicate<String, Object> omitir) {
        final JsonObject o = new JsonObject();
        for (RecordComponent c : r.getClass().getRecordComponents()) {
            try {
                final Object v = c.getAccessor().invoke(r);
                if (!omitir.test(c.getName(), v)) {
                    o.add(c.getName(), ctx.serialize(v));
                }
            } catch (ReflectiveOperationException ex) {
                throw new IllegalStateException(r.getClass().getSimpleName() + " sem acesso ao campo " + c.getName(), ex);
            }
        }
        return o;
    }

    public static Gson gson() {
        return GSON;
    }

    /** Uma linha JSON (sem quebra de linha) do objeto. */
    public static String linha(Object o) {
        return GSON.toJson(o);
    }
}

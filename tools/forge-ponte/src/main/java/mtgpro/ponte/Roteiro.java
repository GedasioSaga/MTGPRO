package mtgpro.ponte;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import mtgpro.ponte.modelo.DivisaoDeDano;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Quadro;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.LinkedBlockingQueue;

/**
 * {@code --roteiro ARQUIVO}: um humano simulado joga uma partida inteira contra a IA do
 * Forge, sem o Rust. Faz o papel do lado Rust: le cada {@code ask} que sai no fio, decide
 * por regras e devolve a resposta como LINHA JSON pelo mesmo caminho da leitora do stdin
 * ({@link Comando#ler} e {@link Sessao#receber}), numa thread propria.
 *
 * <p>Arquivo (JSONL): a 1a linha e o {@code start}; as outras sao regras, na ordem de
 * preferencia: {@code {"kind":"priority","prefer":["Jogar ","Conjurar ","Passar"],"times":-1}}.
 * {@code prefer} casa por prefixo do rotulo, ou um destes: {@code @primeira} (a primeira que nao
 * e "Desmarcar"), {@code @ultima}, {@code @padrao},
 * {@code @alvoOponente} (opcao cujo {@code players} tem outro assento), {@code @pares}
 * (ataque/bloqueio par a par em vez de indice), {@code @silencio} (nao responde: o prazo da
 * ponte decide), {@code @dividirDano} (a divisao do dano de combate por {@code assignCombatDamage}),
 * {@code @dividirDanoErrado} (a mesma com 1 a mais ao defensor, para exercitar a recusa);
 * Fase 3: {@code @dividir} (divisao valida diferente do padrao),
 * {@code @dividirErrado} (soma errada, para exercitar a recusa), {@code @ordenar} (ordem invertida;
 * com topo e fundo, o 1o item vai ao fundo) e {@code @fonte} (paga com a primeira fonte manual).
 * {@code times} = quantas vezes a regra vale (-1 ou ausente = sempre). Sem
 * regra que case: o padrao seguro da propria pergunta. Uma linha {@code {"require":[...]}}
 * troca o que o roteiro tem de exercitar ({@link #EXIGIDOS}, {@code kind:<tipo>}, ou
 * {@code campo:<Nome>=N}: N copias de Nome no campo de alguem ao mesmo tempo, lido do {@code view}; ou
 * {@code marcador:<Nome>=<tipo>}: um quadro {@code events} trouxe Nome no campo com o marcador, como
 * {@code marcador:Iron Myr=+1/+1}).
 * Extras por regra: {@code "mark":"x"} exercita x quando a regra decide; {@code "delayMs":n} espera
 * n ms antes de responder (humano lento). {@code @dividirEm:<prefixo>} poe o total inteiro no alvo da
 * divisao cujo rotulo comeca com o prefixo ({@code @dividirEm:{G}}: as manas de um combo em verde).
 * O {@code start} pode levar {@code scenario} (o GameState do Forge; ver {@link PedidoDePartida}).
 *
 * <p>Sai 0 se a partida terminou ({@code done} com status ok) E o roteiro exercitou tudo o
 * exigido; 3 se faltou exercitar algo.
 */
final class Roteiro {
    static final int SAIDA_NAO_EXERCITOU = 3;
    /** Roteiro burro pode entrar em laco (conjurar, nao conseguir pagar, cancelar, conjurar...). */
    static final long TETO_DE_PERGUNTAS = 2_000;
    static final List<String> EXIGIDOS = List.of("mulligan", "londres", "terreno", "conjurar", "atacar", "bloquear", "alvo");

    /** {@code marca}: o que a regra exercita quando dispara ({@code "mark"} na linha), ou {@code null}. */
    private record Regra(String kind, List<String> prefer, int[] vezes, String marca, long esperaMs) { }

    /**
     * Quanto a regra que decidiu a ultima pergunta manda esperar antes de responder
     * ({@code "delayMs"}): o humano lento, para a resposta passar do teto que a ponte espera um
     * clique assentar. So a thread do roteiro le e escreve.
     */
    private long esperaDaUltima;

    /** Marca de "nao responder" (comparada por identidade). */
    private static final String SILENCIO = new String("@silencio");

    private final List<Regra> regras = new ArrayList<>();
    private final BlockingQueue<Object> fila = new LinkedBlockingQueue<>();
    private final Map<Long, Quadro.Pergunta> perguntas = new ConcurrentHashMap<>();
    private final Map<String, Integer> asksPorTipo = new TreeMap<>();
    private final Map<String, Integer> exercitado = new LinkedHashMap<>();
    private final Set<Long> jaRecusadas = new HashSet<>();
    /** Nome da carta -> o maior numero de copias dela visto no campo de um mesmo assento. */
    private final Map<String, Integer> noCampo = new ConcurrentHashMap<>();
    /** "Nome=tipo" de cada marcador visto num permanente, lido do {@code view} dos quadros. */
    private final Set<String> marcadores = ConcurrentHashMap.newKeySet();
    private List<String> exigidos = EXIGIDOS;
    private int recusas;
    private int avisos;
    private int silencios;

    private Roteiro() {
        for (String e : EXIGIDOS) {
            exercitado.put(e, 0);
        }
    }

    static int rodar(Fio fio, Path arquivo) {
        final List<String> linhas;
        try {
            linhas = Files.readAllLines(arquivo, StandardCharsets.UTF_8);
        } catch (IOException e) {
            fio.enviar(new Quadro.Erro("nao consegui ler o roteiro " + arquivo + ": " + e.getMessage()));
            return 2;
        }
        final List<String> uteis = new ArrayList<>();
        for (String l : linhas) {
            if (!l.isBlank() && !l.trim().startsWith("//")) {
                uteis.add(l);
            }
        }
        if (uteis.isEmpty()) {
            fio.enviar(new Quadro.Erro("roteiro vazio: a 1a linha tem de ser o start"));
            return 2;
        }
        final Roteiro r = new Roteiro();
        for (String l : uteis.subList(1, uteis.size())) {
            final JsonObject o = JsonParser.parseString(l).getAsJsonObject();
            if (o.has("require")) {
                final List<String> ex = new ArrayList<>();
                o.getAsJsonArray("require").forEach(e -> ex.add(e.getAsString()));
                r.exigidos = ex;
            } else {
                r.regras.add(regra(o));
            }
        }
        final int[] codigo = {1};
        final CountDownLatch fim = new CountDownLatch(1);
        final Sessao sessao = new Sessao(fio, c -> {
            codigo[0] = c;
            fim.countDown();
        });
        fio.aoEnviar(q -> {
            if (q instanceof Quadro.Events ev) {
                r.contarNoCampo(ev.view());
                r.marcadores.addAll(marcadoresNoCampo(ev.view()));
            }
            if (q instanceof Quadro.Pergunta || q instanceof Quadro.Rejeitada || q instanceof Quadro.Aviso
                    || q instanceof Quadro.Done || q instanceof Quadro.Erro || q instanceof Quadro.ErroDeBaralho) {
                r.fila.offer(q);
            }
        });
        final Thread humano = new Thread(() -> r.responder(sessao), "roteiro");
        humano.setDaemon(true);
        humano.start();
        sessao.receber(Comando.ler(uteis.get(0)));
        if (sessao.partida() == null) {
            return 2; // start recusado: o error ja saiu no fio
        }
        try {
            fim.await();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        fio.aoEnviar(null);
        System.err.println("[roteiro] asks por tipo: " + r.asksPorTipo + " recusas=" + r.recusas
                + " avisos=" + r.avisos + " silencios=" + r.silencios);
        System.err.println("[roteiro] exercitado: " + r.exercitado);
        System.err.println("[roteiro] no campo (maximo visto): " + r.noCampo);
        System.err.println("[roteiro] marcadores vistos: " + r.marcadores);
        final List<String> faltou = new ArrayList<>();
        for (String e : r.exigidos) {
            final boolean ok = e.startsWith("kind:")
                    ? r.asksPorTipo.containsKey(e.substring("kind:".length()))
                    : e.startsWith("campo:") ? r.viuNoCampo(e.substring("campo:".length()))
                    : e.startsWith("marcador:") ? r.marcadores.contains(e.substring("marcador:".length()).trim())
                    : r.exercitado.getOrDefault(e, 0) > 0;
            if (!ok) {
                faltou.add(e);
            }
        }
        if (!faltou.isEmpty()) {
            System.err.println("[roteiro] NAO exercitou: " + faltou);
            return codigo[0] == 0 ? SAIDA_NAO_EXERCITOU : codigo[0];
        }
        return codigo[0];
    }

    private static Regra regra(JsonObject o) {
        final List<String> prefer = new ArrayList<>();
        final JsonElement p = o.get("prefer");
        if (p != null && p.isJsonArray()) {
            for (JsonElement e : (JsonArray) p) {
                prefer.add(e.getAsString());
            }
        } else if (p != null) {
            prefer.add(p.getAsString());
        }
        final int vezes = o.has("times") ? o.get("times").getAsInt() : -1;
        return new Regra(o.has("kind") ? o.get("kind").getAsString() : "*", prefer, new int[] {vezes},
                o.has("mark") ? o.get("mark").getAsString() : null,
                o.has("delayMs") ? o.get("delayMs").getAsLong() : 0L);
    }

    /** O "lado Rust": uma thread que le o fio e responde por linha JSON. */
    private void responder(Sessao sessao) {
        try {
            while (true) {
                final Object q = fila.take();
                if (q instanceof Quadro.Done || q instanceof Quadro.Erro || q instanceof Quadro.ErroDeBaralho) {
                    return;
                }
                if (q instanceof Quadro.Aviso) {
                    avisos++;
                    continue;
                }
                if (q instanceof Quadro.Rejeitada rj) {
                    recusas++;
                    final Quadro.Pergunta a = perguntas.get(rj.seq());
                    System.err.println("[roteiro] recusada seq " + rj.seq() + ": " + rj.message());
                    if (a != null && jaRecusadas.add(rj.seq())) {
                        // Divisao recusada (@dividirErrado): tenta de novo com uma valida, como a mesa
                        // faria depois de ler o motivo; o resto volta ao padrao.
                        final String depois = a instanceof Quadro.AskDividir ? dividir(a, false) : null;
                        sessao.receber(Comando.ler(depois != null ? depois : resposta(a.seq(), a.defaultIndex())));
                    }
                    continue;
                }
                final Quadro.Pergunta a = (Quadro.Pergunta) q;
                perguntas.put(a.seq(), a);
                if (a instanceof Quadro.AskPagar p && !p.mana().unavailable().isEmpty()) {
                    exercitar("motivoIndisponivel");
                }
                asksPorTipo.merge(a.kind(), 1, Integer::sum);
                esperaDaUltima = 0;
                final String linha = decidir(a);
                if (linha == null) {
                    silencios++;
                } else {
                    if (esperaDaUltima > 0) {
                        Thread.sleep(esperaDaUltima);
                    }
                    sessao.receber(Comando.ler(linha));
                }
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    /** A linha JSON da resposta, como o Rust escreveria; {@code null} = ficar em silencio. */
    String decidir(Quadro.Pergunta a) {
        if (a.seq() == TETO_DE_PERGUNTAS) {
            System.err.println("[roteiro] " + TETO_DE_PERGUNTAS + " perguntas: o roteiro parece em laco; daqui em diante so o padrao");
        }
        for (Regra r : a.seq() >= TETO_DE_PERGUNTAS ? List.<Regra>of() : regras) {
            if (!("*".equals(r.kind()) || r.kind().equals(a.kind())) || r.vezes()[0] == 0) {
                continue;
            }
            for (String p : r.prefer()) {
                final String linha = aplicar(p, a);
                if (linha != null) {
                    if (r.vezes()[0] > 0) {
                        r.vezes()[0]--;
                    }
                    if (r.marca() != null) {
                        exercitar(r.marca());
                    }
                    esperaDaUltima = r.esperaMs();
                    return linha == SILENCIO ? null : linha;
                }
            }
        }
        anotar(a, a.options().get(Math.max(0, Math.min(a.defaultIndex(), a.options().size() - 1))));
        return resposta(a.seq(), a.defaultIndex());
    }

    private String aplicar(String p, Quadro.Pergunta a) {
        if (p.startsWith("@dividirEm:")) {
            return dividirEm(a, p.substring("@dividirEm:".length()));
        }
        switch (p) {
            case "@primeira":
                // A primeira que nao desfaz: "Desmarcar X" voltaria a selecao incremental para tras.
                for (Opcao o : a.options()) {
                    if (!o.label().startsWith("Desmarcar ") && !o.label().startsWith("Remover alvo")) {
                        anotar(a, o);
                        return resposta(a.seq(), o.index());
                    }
                }
                return null;
            case "@ultima":
                final Opcao ultima = a.options().get(a.options().size() - 1);
                anotar(a, ultima);
                return resposta(a.seq(), ultima.index());
            case "@padrao":
                anotar(a, a.options().get(a.defaultIndex()));
                return resposta(a.seq(), a.defaultIndex());
            case "@alvoOponente":
                for (Opcao o : a.options()) {
                    // "Remover alvo: <oponente>" desmarcaria o alvo ja escolhido (alvo multiplo).
                    if (o.players().stream().anyMatch(s -> s != a.player()) && !o.label().startsWith("Remover alvo")) {
                        anotar(a, o);
                        return resposta(a.seq(), o.index());
                    }
                }
                return null;
            case "@pares":
                return pares(a);
            case "@dividirDano":
                return dividirDano(a, false);
            case "@dividirDanoErrado":
                return dividirDano(a, true);
            case "@silencio":
                return SILENCIO;
            case "@conceder":
                // Desiste no meio, com a pergunta aberta (ela fica sem resposta: a ponte encerra).
                exercitar("conceder");
                return "{\"type\":\"concede\"}";
            case "@dividir":
                return dividir(a, false);
            case "@dividirErrado":
                return dividir(a, true);
            case "@ordenar":
                return ordenar(a);
            case "@fonte":
                return fonte(a);
            default:
                for (Opcao o : a.options()) {
                    if (o.label().startsWith(p)) {
                        anotar(a, o);
                        return resposta(a.seq(), o.index());
                    }
                }
                return null;
        }
    }

    /**
     * Ataque: toda criatura que o cardapio oferece contra um jogador, espalhadas pelos oponentes
     * em rodizio (mesa de 3-4: cada criatura num defensor diferente, o caso que so o par a par
     * expressa). Bloqueio: um par por bloqueador.
     */
    private String pares(Quadro.Pergunta a) {
        final JsonArray pares = new JsonArray();
        if ("attack".equals(a.kind())) {
            // criatura -> oponentes que ela pode atacar, na ordem do cardapio
            final Map<Long, List<Integer>> alvos = new LinkedHashMap<>();
            final Set<Integer> oponentes = new java.util.TreeSet<>();
            for (Opcao o : a.options()) {
                if (o.label().startsWith("Atacar ") && !o.label().endsWith(" com tudo") && o.objects().size() == 1
                        && o.players().size() == 1) {
                    alvos.computeIfAbsent(o.objects().get(0), k -> new ArrayList<>()).add(o.players().get(0));
                    oponentes.add(o.players().get(0));
                }
            }
            final List<Integer> rodizio = new ArrayList<>(oponentes);
            int i = 0;
            for (Map.Entry<Long, List<Integer>> e : alvos.entrySet()) {
                final int preferido = rodizio.get(i++ % rodizio.size());
                final int defensor = e.getValue().contains(preferido) ? preferido : e.getValue().get(0);
                final JsonArray par = new JsonArray();
                par.add(e.getKey());
                final JsonObject d = new JsonObject();
                d.addProperty("Player", defensor);
                par.add(d);
                pares.add(par);
            }
            if (pares.isEmpty()) {
                return null;
            }
            exercitar("atacar");
            if (oponentes.size() > 1 && alvos.size() > 1) {
                exercitar("atacarVarios");
            }
            return "{\"type\":\"attack\",\"seq\":" + a.seq() + ",\"assignments\":" + pares + "}";
        }
        if ("block".equals(a.kind())) {
            final Set<Long> usados = new HashSet<>();
            for (Opcao o : a.options()) {
                if (o.label().startsWith("Bloquear ") && o.objects().size() == 2 && usados.add(o.objects().get(0))) {
                    final JsonArray par = new JsonArray();
                    par.add(o.objects().get(0));
                    par.add(o.objects().get(1));
                    pares.add(par);
                }
            }
            if (pares.isEmpty()) {
                return null;
            }
            exercitar("bloquear");
            return "{\"type\":\"block\",\"seq\":" + a.seq() + ",\"assignments\":" + pares + "}";
        }
        return null;
    }

    /**
     * {@code assignCombatDamage} montado pelo "humano": a divisao padrao, mandada por fora do
     * indice (exercita o par a par e a regra). {@code errada} soma 1 a mais, para a ponte
     * recusar com o motivo; a recusa cai no padrao da pergunta, como toda recusa do roteiro.
     */
    private String dividirDano(Quadro.Pergunta a, boolean errada) {
        if (!(a instanceof Quadro.AskDano ad)) {
            return null;
        }
        final DivisaoDeDano d = ad.combatDamage();
        final JsonArray pares = new JsonArray();
        for (Par<Long, Integer> p : d.defaultAssignment()) {
            final JsonArray par = new JsonArray();
            par.add(p.primeiro());
            par.add(p.segundo());
            pares.add(par);
        }
        exercitar(errada ? "dividirDanoErrado" : "dividirDano");
        final int aoDefensor = d.defaultToDefender() + (errada ? 1 : 0);
        return "{\"type\":\"assignCombatDamage\",\"seq\":" + a.seq() + ",\"assignments\":" + pares
                + ",\"toDefender\":" + aoDefensor + "}";
    }

    /**
     * Fase 3, dividir: uma divisao valida DIFERENTE do padrao — o minimo em todos e a sobra no
     * ULTIMO alvo (o padrao enche o primeiro). {@code errada}: soma um a mais, para a ponte recusar
     * (a recusa volta e o roteiro responde o padrao, ver {@link #responder}).
     */
    private String dividir(Quadro.Pergunta a, boolean errada) {
        if (!(a instanceof Quadro.AskDividir d)) {
            return null;
        }
        final List<mtgpro.ponte.modelo.Divisao.AlvoDaDivisao> alvos = d.divide().targets();
        final int[] q = new int[alvos.size()];
        int resta = d.divide().total();
        for (int i = 0; i < q.length; i++) {
            q[i] = Math.min(d.divide().min(), resta);
            resta -= q[i];
        }
        for (int i = q.length - 1; i >= 0 && resta > 0; i--) {
            final int cabe = Math.min(resta, alvos.get(i).max() - q[i]);
            q[i] += Math.max(cabe, 0);
            resta -= Math.max(cabe, 0);
        }
        if (errada) {
            q[0]++;
        }
        final JsonArray quantias = new JsonArray();
        for (int v : q) {
            quantias.add(v);
        }
        exercitar(errada ? "dividirErrado" : "dividir");
        return "{\"type\":\"divide\",\"seq\":" + a.seq() + ",\"amounts\":" + quantias + "}";
    }

    /**
     * Tudo no alvo cujo rotulo comeca com {@code prefixo} ({@code @dividirEm:{G}}: as 5 manas do
     * Cascading Cataracts em verde). {@code null} se nenhum alvo casa ou o teto dele nao cabe.
     */
    private String dividirEm(Quadro.Pergunta a, String prefixo) {
        if (!(a instanceof Quadro.AskDividir d)) {
            return null;
        }
        final List<mtgpro.ponte.modelo.Divisao.AlvoDaDivisao> alvos = d.divide().targets();
        final JsonArray quantias = new JsonArray();
        boolean casou = false;
        for (mtgpro.ponte.modelo.Divisao.AlvoDaDivisao alvo : alvos) {
            final boolean este = !casou && alvo.label().startsWith(prefixo) && alvo.max() >= d.divide().total();
            casou |= este;
            quantias.add(este ? d.divide().total() : 0);
        }
        if (!casou) {
            return null;
        }
        exercitar("dividirEm");
        return "{\"type\":\"divide\",\"seq\":" + a.seq() + ",\"amounts\":" + quantias + "}";
    }

    /**
     * Fase 3, reordenar: a ordem invertida (o padrao e a do Forge). Com topo e fundo, o primeiro
     * item vai para o fundo e o resto fica no topo, invertido.
     */
    private String ordenar(Quadro.Pergunta a) {
        if (!(a instanceof Quadro.AskOrdenar o)) {
            return null;
        }
        final int n = o.order().items().size();
        final JsonArray topo = new JsonArray();
        final JsonArray fundo = new JsonArray();
        final boolean comFundo = mtgpro.ponte.modelo.Ordem.TOPO_E_FUNDO.equals(o.order().mode());
        for (int i = n - 1; i >= 0; i--) {
            if (comFundo && i == 0) {
                fundo.add(i);
            } else {
                topo.add(i);
            }
        }
        exercitar(comFundo ? "videncia" : "ordenar");
        return "{\"type\":\"order\",\"seq\":" + a.seq() + ",\"top\":" + topo + ",\"bottom\":" + fundo + "}";
    }

    /** Fase 3, pagamento manual: a primeira fonte da lista (um terreno), por indice como na mesa. */
    private String fonte(Quadro.Pergunta a) {
        if (!(a instanceof Quadro.AskPagar p) || p.mana().sources().isEmpty()) {
            return null;
        }
        final int i = p.mana().sources().get(0);
        exercitar("pagarManual");
        return resposta(a.seq(), i);
    }

    private void anotar(Quadro.Pergunta a, Opcao o) {
        final String l = o.label();
        switch (a.kind()) {
            case "mulligan" -> {
                if (l.equals("Mulligan")) {
                    exercitar("mulligan");
                }
            }
            case "pickMany" -> {
                if (l.startsWith("Devolver ")) {
                    exercitar("londres");
                }
            }
            case "priority" -> {
                if (l.startsWith("Jogar ")) {
                    exercitar("terreno");
                } else if (l.startsWith("Conjurar ")) {
                    exercitar("conjurar");
                } else if (l.startsWith("Gerar mana com ")) {
                    exercitar("gerarMana");
                }
            }
            case "attack" -> {
                if (l.startsWith("Atacar")) {
                    exercitar("atacar");
                }
            }
            case "block" -> {
                if (l.startsWith("Bloquear")) {
                    exercitar("bloquear");
                }
            }
            case "targets" -> {
                if (l.startsWith("Alvo:")) {
                    exercitar("alvo");
                }
            }
            default -> { }
        }
    }

    /** Conta as copias de cada carta no campo de cada assento, pelo {@code view} do {@code events}. */
    private void contarNoCampo(mtgpro.ponte.modelo.Visao v) {
        if (v == null) {
            return;
        }
        final Map<Long, String> nomes = new java.util.HashMap<>();
        for (mtgpro.ponte.modelo.CartaVisao c : v.cards) {
            nomes.put(c.id, c.name);
        }
        for (List<Long> campo : v.battlefield) {
            final Map<String, Integer> conta = new java.util.HashMap<>();
            for (Long id : campo) {
                final String n = nomes.get(id);
                if (n != null) {
                    conta.merge(n, 1, Integer::sum);
                }
            }
            conta.forEach((n, q) -> noCampo.merge(n, q, Math::max));
        }
    }

    /** "Nome=tipo" de cada marcador (quantidade maior que 0) num permanente do campo. */
    static Set<String> marcadoresNoCampo(mtgpro.ponte.modelo.Visao v) {
        final Set<String> out = new HashSet<>();
        if (v == null) {
            return out;
        }
        final Set<Long> campo = new HashSet<>();
        v.battlefield.forEach(campo::addAll);
        for (mtgpro.ponte.modelo.CartaVisao c : v.cards) {
            if (!campo.contains(c.id)) {
                continue;
            }
            for (Par<String, Integer> m : c.counters) {
                if (m.segundo() != null && m.segundo() > 0) {
                    out.add(c.name + "=" + m.primeiro());
                }
            }
        }
        return out;
    }

    /** {@code require} "campo:Nome=N": alguem teve N copias de Nome no campo ao mesmo tempo. */
    private boolean viuNoCampo(String exigencia) {
        final int igual = exigencia.lastIndexOf('=');
        final String nome = igual < 0 ? exigencia : exigencia.substring(0, igual);
        final int quantas = igual < 0 ? 1 : Integer.parseInt(exigencia.substring(igual + 1).trim());
        return noCampo.getOrDefault(nome.trim(), 0) >= quantas;
    }

    private void exercitar(String o) {
        exercitado.merge(o, 1, Integer::sum);
    }

    static String resposta(long seq, int indice) {
        return "{\"type\":\"answer\",\"seq\":" + seq + ",\"index\":" + indice + "}";
    }
}

package mtgpro.ponte;

import forge.card.MagicColor;
import forge.game.card.CardView;
import forge.game.player.PlayerView;
import forge.game.replacement.ReplacementEffectView;
import forge.game.spellability.SpellAbilityView;
import forge.game.zone.ZoneType;
import forge.util.Localizer;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Divisao;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Ordem;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.BooleanSupplier;
import java.util.function.Supplier;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * As perguntas de dialogo da Fase 3 que tem forma propria na mesa (secao 6.3): dividir quantia
 * ({@code assignGenericAmount}), reordenar ({@code order}, {@code manipulateCardList}) e a
 * videncia/vigilancia de varias cartas, que o Forge pergunta em dois passos ({@code many} e depois
 * {@code order}) e a mesa responde num so. Antes cada uma ia no padrao automatico com
 * {@code notice} (dividir, reorganizar) ou virava uma pergunta por posicao ("qual vai em 1º?").
 *
 * <p>Cada pergunta e UM {@code ask} com o detalhe ({@link Divisao}/{@link Ordem}) e uma opcao so,
 * o padrao — o indice continua valendo (prazo, cliente antigo, roteiro). A resposta rica
 * ({@code divide}/{@code order}) passa por {@link Arranjos}; invalida vira {@code rejected} com o
 * motivo e a pergunta continua aberta, no mesmo prazo.
 *
 * <p>Separado da {@link GuiPonte} para ela so delegar: as perguntas de combate e de mulligan
 * mudam la por outro caminho, e as duas coisas nao se cruzam no mesmo trecho de codigo.
 */
final class PerguntasRicas {
    /** O padrao de toda pergunta rica e a primeira (e unica) opcao. */
    private static final int PADRAO = 0;

    /**
     * Teto do X quando o Forge nao da maximo ({@code Integer.MAX_VALUE}). Era 99 e em duas
     * perguntas (faixa, depois o valor); 999 cobre qualquer mana real de Commander.
     */
    static final int TETO_SEM_MAXIMO = 999;

    /** Ids dos cabecalhos falsos de pilha do {@code chooseCardsPile} do Forge. */
    private static final int ID_PILHA_1 = Integer.MIN_VALUE;
    private static final int ID_PILHA_2 = Integer.MIN_VALUE + 1;
    private static final Pattern CARTAS_DO_CABECALHO = Pattern.compile("\\((\\d+)");

    /** Resultado de uma pergunta de ordem: indices do grupo de cima e do de baixo. */
    record Escolha(List<Integer> topo, List<Integer> fundo) { }

    /** O topo escolhido na videncia/vigilancia, esperando o {@code order} que o Forge faz depois. */
    private record Pendente(Set<Integer> ids, List<Integer> ordemDosIds) { }

    private final Perguntas perguntas;
    private final int assento;
    private final Assentos assentos;
    private final Runnable antesDePerguntar;
    private final BooleanSupplier acabou;
    private final Cobertura cobertura;
    private final Tradutor tradutor;
    private final Supplier<PlayerView> humano;
    private Pendente pendente;

    PerguntasRicas(Perguntas perguntas, int assento, Assentos assentos, Runnable antesDePerguntar,
                   BooleanSupplier acabou, Cobertura cobertura, Supplier<PlayerView> humano) {
        this.perguntas = perguntas;
        this.assento = assento;
        this.assentos = assentos;
        this.antesDePerguntar = antesDePerguntar;
        this.acabou = acabou;
        this.cobertura = cobertura;
        this.humano = humano;
        // So para montar a carta inteira do painel (a do grimorio nao esta no view); o mesmo
        // Tradutor do fio e da thread do ouvinte, e este nao guarda estado entre chamadas.
        this.tradutor = new Tradutor(assentos, Observador.jogador(assento));
    }

    // -----------------------------------------------------------------------
    // Dividir quantia
    // -----------------------------------------------------------------------

    /**
     * {@code assignGenericAmount}: o Forge manda os alvos (carta, jogador ou cor de mana) com o
     * teto de cada um, o total e se cada alvo recebe ao menos 1. Um alvo so, ou total zero, nao e
     * escolha: sai a divisao padrao sem perguntar.
     */
    Map<Object, Integer> dividir(CardView fonte, Map<Object, Integer> alvos, int total, boolean peloMenosUm,
                                 String rotuloDaQuantia) {
        final List<Object> chaves = new ArrayList<>(alvos.keySet());
        final Map<Object, Integer> out = new LinkedHashMap<>();
        if (chaves.isEmpty()) {
            return out;
        }
        final int min = peloMenosUm ? 1 : 0;
        final int[] tetos = new int[chaves.size()];
        for (int i = 0; i < chaves.size(); i++) {
            final Integer teto = alvos.get(chaves.get(i));
            tetos[i] = teto == null ? total : Math.max(0, teto);
        }
        final int[] padrao = Arranjos.divisaoPadrao(total, min, tetos);
        int[] escolha = padrao;
        if (chaves.size() > 1 && total > 0) {
            final List<Divisao.AlvoDaDivisao> lista = new ArrayList<>();
            final List<String> rotulos = new ArrayList<>();
            for (int i = 0; i < chaves.size(); i++) {
                final Object k = chaves.get(i);
                final String rotulo = rotuloDe(k);
                rotulos.add(rotulo);
                lista.add(new Divisao.AlvoDaDivisao(rotulo, objetosDe(k), jogadoresDe(k), tetos[i], padrao[i]));
            }
            final String unidade = Textos.unidade(rotuloDaQuantia);
            final Divisao d = new Divisao(total, min, unidade, fonte == null ? null : (long) fonte.getId(), lista);
            cobertura.traduziu("dividir quantia");
            escolha = perguntarDivisao(Textos.fraseDaDivisao(total, unidade, fonte == null ? null : rotuloDe(fonte)),
                    d, tetos, rotulos, padrao);
        }
        for (int i = 0; i < chaves.size(); i++) {
            out.put(chaves.get(i), escolha[i]);
        }
        return out;
    }

    private int[] perguntarDivisao(String prompt, Divisao d, int[] tetos, List<String> rotulos, int[] padrao) {
        antesDePerguntar.run();
        final Perguntas.Aberta a = perguntas.abrirDetalhada(assento, prompt, "divide",
                List.of(Opcao.simples(PADRAO, "Divisão padrão")), PADRAO, d, Perguntas.Forma.DIVISAO);
        try {
            while (true) {
                final Comando r = a.esperar(acabou);
                if (r instanceof Comando.Dividir div) {
                    final String erro = Arranjos.validarDivisao(d.total(), d.min(), tetos, rotulos, div.quantias());
                    if (erro == null) {
                        final int[] q = new int[tetos.length];
                        for (int i = 0; i < q.length; i++) {
                            q[i] = div.quantias().get(i);
                        }
                        return q;
                    }
                    a.rejeitar(erro);
                    continue;
                }
                // Indice (o unico e o padrao), prazo estourado ou partida no fim: a divisao padrao.
                return padrao;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return padrao;
        } finally {
            a.fechar();
        }
    }

    // -----------------------------------------------------------------------
    // Reordenar
    // -----------------------------------------------------------------------

    /**
     * {@code getInteger} de faixa maior que uma pergunta de botoes (o X de Stroke of Genius, de
     * Hydroid Krasis): UMA pergunta {@code number} com a faixa real em {@code min}/{@code max}. As
     * opcoes sao os primeiros valores, em ordem, e o indice vale {@code min + indice} tambem alem
     * delas ({@link Perguntas.Forma#NUMERO}): a mesa manda o numero digitado sem segunda pergunta.
     */
    int numero(String texto, int min, int max) {
        final int teto = max == Integer.MAX_VALUE ? (int) Math.min((long) min + TETO_SEM_MAXIMO, Integer.MAX_VALUE) : max;
        cobertura.traduziu("numero");
        if (min < 0) {
            return numeroEmBlocos(Textos.traduzir(texto), min, teto);
        }
        final List<Opcao> opcoes = new ArrayList<>();
        for (long v = min; v <= teto && opcoes.size() < GuiPonte.NUMEROS_POR_PERGUNTA; v++) {
            opcoes.add(Opcao.simples(opcoes.size(), String.valueOf(v)));
        }
        antesDePerguntar.run();
        final Perguntas.Aberta a = perguntas.abrirComFaixa(assento, Textos.traduzir(texto), "number", opcoes, PADRAO,
                min, teto, Perguntas.Forma.NUMERO);
        try {
            final Comando r = a.esperar(acabou);
            return r instanceof Comando.Resposta resp ? min + resp.indice() : min;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return min;
        } finally {
            a.fechar();
        }
    }

    /**
     * Faixa com negativo: o min/max do ask e u32 no servidor (negativo vira "sem faixa"), entao a
     * mesa nao abre o campo numerico e so os botoes valem. Estreita em blocos ate caber numa
     * pergunta de botoes (secao 6.3), para todo valor da faixa continuar alcancavel.
     */
    private int numeroEmBlocos(String titulo, int min, int max) {
        final int n = GuiPonte.NUMEROS_POR_PERGUNTA;
        long lo = min;
        long hi = max;
        while (hi - lo + 1 > n && !acabou.getAsBoolean()) {
            final long bloco = (hi - lo + 1 + n - 2) / (n - 1);
            final List<long[]> faixas = new ArrayList<>();
            final List<Opcao> opcoes = new ArrayList<>();
            for (long a = lo; a <= hi; a += bloco) {
                final long b = Math.min(hi, a + bloco - 1);
                faixas.add(new long[] {a, b});
                opcoes.add(Opcao.simples(opcoes.size(), a + " a " + b));
            }
            final long[] escolhida = faixas.get(perguntarBotoes(titulo + " (faixa)", opcoes));
            lo = escolhida[0];
            hi = escolhida[1];
        }
        final List<Opcao> opcoes = new ArrayList<>();
        for (long v = lo; v <= hi && opcoes.size() < n; v++) {
            opcoes.add(Opcao.simples(opcoes.size(), String.valueOf(v)));
        }
        return (int) (lo + perguntarBotoes(titulo, opcoes));
    }

    /** Uma pergunta {@code number} so de botoes; o padrao (prazo, partida no fim) e a primeira. */
    private int perguntarBotoes(String titulo, List<Opcao> opcoes) {
        antesDePerguntar.run();
        final Perguntas.Aberta a = perguntas.abrir(assento, titulo, "number", opcoes, PADRAO);
        try {
            final Comando r = a.esperar(acabou);
            return r instanceof Comando.Resposta resp ? resp.indice() : PADRAO;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return PADRAO;
        } finally {
            a.fechar();
        }
    }

    /**
     * {@code chooseCardsPile} (Fact or Fiction): o Forge manda numa lista so um cabecalho falso
     * (CardView de id MIN_VALUE), as cartas da pilha 1, outro cabecalho (MIN_VALUE+1) e as da pilha
     * 2, e repete a pergunta ate o clique cair num cabecalho. Vira UMA pergunta {@code piles} com
     * duas opcoes, cada uma com as cartas da pilha em {@code objects}. Devolve o indice em
     * {@code itens} do cabecalho escolhido, ou -1 quando a lista nao e de pilhas.
     */
    <T> int pilhas(String titulo, List<T> itens) {
        int cabecalho1 = -1;
        int cabecalho2 = -1;
        for (int i = 0; i < itens.size(); i++) {
            if (itens.get(i) instanceof CardView cv) {
                if (cv.getId() == ID_PILHA_1) {
                    cabecalho1 = i;
                } else if (cv.getId() == ID_PILHA_2) {
                    cabecalho2 = i;
                }
            }
        }
        if (cabecalho1 < 0 || cabecalho2 <= cabecalho1) {
            return -1;
        }
        final int[] cabecalhos = {cabecalho1, cabecalho2};
        final List<Opcao> opcoes = List.of(
                opcaoDaPilha(0, itens, cabecalho1, cabecalho2),
                opcaoDaPilha(1, itens, cabecalho2, itens.size()));
        cobertura.traduziu("pilhas");
        antesDePerguntar.run();
        final Perguntas.Aberta a = perguntas.abrirComFaixa(assento, Textos.traduzir(titulo), "piles", opcoes, PADRAO,
                null, null, cartasForaDaMesa(itens, null));
        try {
            final Comando r = a.esperar(acabou);
            final int i = r instanceof Comando.Resposta resp ? resp.indice() : PADRAO;
            return cabecalhos[i == 1 ? 1 : 0];
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return cabecalhos[PADRAO];
        } finally {
            a.fechar();
        }
    }

    /**
     * Uma pilha: as cartas entre o cabecalho e o proximo. Pilha virada para baixo vem sem as cartas
     * (o Forge so lista as abertas); o tamanho sai entao do texto do cabecalho ("-- Pile 1 (2 cards) --").
     */
    private static <T> Opcao opcaoDaPilha(int indice, List<T> itens, int cabecalho, int fim) {
        final List<Long> ids = new ArrayList<>();
        for (int i = cabecalho + 1; i < fim; i++) {
            if (itens.get(i) instanceof CardView cv) {
                ids.add((long) cv.getId());
            }
        }
        int n = ids.size();
        final Matcher m =CARTAS_DO_CABECALHO.matcher(String.valueOf(((CardView) itens.get(cabecalho)).getName()));
        if (ids.isEmpty() && m.find()) {
            n = Integer.parseInt(m.group(1));
        }
        final String tamanho = n == 0 ? "vazia" : n == 1 ? "1 carta" : n + " cartas";
        return new Opcao(indice, "Pilha " + (indice + 1) + " (" + tamanho + ")", ids, List.of());
    }

    /**
     * {@code order} sem faixa de escolha: o Forge quer a lista inteira numa ordem. {@code destino}
     * ja vem ordenado (a "reordenar de novo" dos gatilhos simultaneos manda tudo nele) e fica na
     * frente. Se esta e a segunda metade de uma videncia/vigilancia ja respondida, a ordem sai do
     * que a mesa escolheu, sem perguntar de novo.
     */
    <T> List<T> ordenar(String titulo, String legenda, List<T> fonte, List<T> destino) {
        final List<T> itens = new ArrayList<>(destino == null ? List.of() : destino);
        itens.addAll(fonte == null ? List.of() : fonte);
        final List<T> jaEscolhida = consumirPendente(itens);
        if (jaEscolhida != null) {
            return jaEscolhida;
        }
        if (itens.size() <= 1) {
            return itens;
        }
        final Ordem o = new Ordem(Ordem.SEQUENCIA, itensDaOrdem(itens), Textos.legenda(legenda), null, null, false);
        cobertura.traduziu("ordenar");
        final Escolha e = perguntarOrdem(Textos.traduzir(titulo), o);
        return Arranjos.pegar(itens, e.topo());
    }

    /**
     * A videncia ({@code arrangeForScry}) e a vigilancia ({@code arrangeForSurveil}) de 2+ cartas: o
     * Forge pergunta primeiro {@code many} (quais vao para o fundo/cemitério) e depois {@code order}
     * (a ordem das que ficam no topo). Aqui as duas viram UMA pergunta de topo e fundo: devolve o
     * fundo ao {@code many} e guarda a ordem do topo para o {@code order} seguinte
     * ({@link #ordenar}). {@code null} quando este {@code many} nao e um desses.
     */
    <T> List<T> topoOuFundo(String titulo, List<T> itens) {
        if (titulo == null || itens == null || itens.size() < 2) {
            return null;
        }
        final Localizer l = Localizer.getInstance();
        final boolean videncia = titulo.equals(l.getMessage("lblSelectCardsToBeOutOnTheBottomOfYourLibrary"));
        final boolean vigiar = titulo.equals(l.getMessage("lblSelectCardsToBePutIntoTheGraveyard"));
        if (!videncia && !vigiar) {
            return null;
        }
        for (T t : itens) {
            if (!(t instanceof CardView)) {
                return null;
            }
        }
        final int n = itens.size();
        final Ordem o = new Ordem(Ordem.TOPO_E_FUNDO, itensDaOrdem(itens), "Topo", "Topo do grimório",
                videncia ? "Fundo do grimório" : "Cemitério", videncia);
        cobertura.traduziu(videncia ? "videncia" : "vigiar");
        final Escolha e = perguntarOrdem(videncia
                ? "Vidência " + n + ": ordene o topo e mande para o fundo o que não quiser"
                : "Vigiar " + n + ": ordene o topo e mande para o cemitério o que não quiser", o);
        final List<T> topo = Arranjos.pegar(itens, e.topo());
        pendente = topo.size() >= 2 ? new Pendente(idsDe(topo), new ArrayList<>(listaDeIds(topo))) : null;
        return Arranjos.pegar(itens, e.fundo());
    }

    /**
     * {@code manipulateCardList}: {@code cartas} e o grimorio inteiro (de cima para baixo) e
     * {@code mexiveis} as que o jogador pode mandar ao topo/fundo. Devolve o grimorio inteiro na
     * ordem nova ({@link Arranjos#grimorio}).
     */
    List<CardView> manipular(String titulo, Iterable<CardView> cartas, Iterable<CardView> mexiveis,
                             boolean topo, boolean fundo) {
        final List<CardView> todas = new ArrayList<>();
        cartas.forEach(todas::add);
        final List<CardView> moveis = new ArrayList<>();
        mexiveis.forEach(moveis::add);
        if (moveis.isEmpty() || (!topo && !fundo)) {
            return todas;
        }
        final boolean dois = topo && fundo;
        final Ordem o = new Ordem(dois ? Ordem.TOPO_E_FUNDO : Ordem.SEQUENCIA, itensDaOrdem(moveis), "Topo",
                dois ? "Topo do grimório" : null, dois ? "Fundo do grimório" : null, true);
        cobertura.traduziu("manipular cartas");
        final Escolha e = perguntarOrdem(Textos.traduzir(titulo), o);
        List<CardView> cima = Arranjos.pegar(moveis, e.topo());
        List<CardView> baixo = Arranjos.pegar(moveis, e.fundo());
        if (!dois && !topo) {
            baixo = cima; // so o fundo e permitido: a sequencia inteira vai para baixo
            cima = List.of();
        }
        return Arranjos.grimorio(todas, moveis, cima, baixo);
    }

    private Escolha perguntarOrdem(String prompt, Ordem o) {
        antesDePerguntar.run();
        final Perguntas.Aberta a = perguntas.abrirDetalhada(assento, prompt, "order",
                List.of(Opcao.simples(PADRAO, "Manter esta ordem")), PADRAO, o, Perguntas.Forma.ORDEM);
        final Escolha padrao = new Escolha(o.padrao(), List.of());
        try {
            while (true) {
                final Comando r = a.esperar(acabou);
                if (r instanceof Comando.Ordenar ord) {
                    final String erro = Arranjos.validarOrdem(o.items().size(), Ordem.TOPO_E_FUNDO.equals(o.mode()),
                            ord.topo(), ord.fundo());
                    if (erro == null) {
                        return new Escolha(ord.topo(), ord.fundo());
                    }
                    a.rejeitar(erro);
                    continue;
                }
                return padrao;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return padrao;
        } finally {
            a.fechar();
        }
    }

    /** A ordem guardada pela videncia, se {@code itens} sao exatamente as cartas dela (por id). */
    private <T> List<T> consumirPendente(List<T> itens) {
        final Pendente p = pendente;
        pendente = null;
        if (p == null || !p.ids().equals(idsDe(itens))) {
            return null;
        }
        final List<T> out = new ArrayList<>();
        for (int id : p.ordemDosIds()) {
            for (T t : itens) {
                if (t instanceof CardView cv && cv.getId() == id) {
                    out.add(t);
                    break;
                }
            }
        }
        return out.size() == itens.size() ? out : null;
    }

    private static <T> Set<Integer> idsDe(List<T> itens) {
        return new HashSet<>(listaDeIds(itens));
    }

    private static <T> List<Integer> listaDeIds(List<T> itens) {
        final List<Integer> ids = new ArrayList<>();
        for (T t : itens) {
            ids.add(t instanceof CardView cv ? cv.getId() : System.identityHashCode(t));
        }
        return ids;
    }

    // -----------------------------------------------------------------------
    // Rotulos e cartas
    // -----------------------------------------------------------------------

    private <T> List<Ordem.ItemDaOrdem> itensDaOrdem(List<T> itens) {
        final List<Ordem.ItemDaOrdem> out = new ArrayList<>();
        for (T t : itens) {
            final CardView carta = cartaDe(t);
            out.add(new Ordem.ItemDaOrdem(rotuloDe(t), carta == null ? List.of() : List.of((long) carta.getId()),
                    carta == null ? null : visao(carta)));
        }
        return out;
    }

    /**
     * A carta inteira para a mesa desenhar; oculta (de outro jogador, virada) sai redigida. Carta
     * numa zona que o {@code ZoneKind} do Rust nao tem (sideboard, "nenhuma") vai sem a carta, so
     * com o rotulo: {@code zone} nulo derrubaria a pergunta inteira no {@code serde} do servidor.
     */
    private CartaVisao visao(CardView c) {
        if (Tradutor.zona(c.getZone()) == null) {
            return null;
        }
        final PlayerView eu = humano.get();
        final boolean visivel = eu != null && c.canBeShownTo(eu) && c.canFaceDownBeShownTo(eu);
        return tradutor.carta(c, visivel, Tradutor.Combate.VAZIO);
    }

    /**
     * A carta de uma confirmacao do Forge ({@code InputConfirm}: vigiar, "usar a habilidade de X?"),
     * inteira e em QUALQUER zona, para o {@code cards} do {@code ask}: diferente de
     * {@link #cartasForaDaMesa}, a pergunta e sobre ela, e a mesa a mostra mesmo que esteja no
     * campo. Sem carta, ou numa zona que o fio nao tem ({@link #visao}), a lista vem vazia.
     */
    List<CartaVisao> cartasDaConfirmacao(CardView c) {
        final CartaVisao v = c == null ? null : visao(c);
        return v == null ? List.of() : List.of(v);
    }

    // -----------------------------------------------------------------------
    // Cartas fora da mesa: tutor, revelacao, revelacao adiada
    // -----------------------------------------------------------------------

    /**
     * As cartas que uma escolha mostra e o {@code view} nao desenha para o humano: grimorio
     * (Demonic Tutor), mao de outro jogador (no {@code view} ela vai redigida), exilio virado.
     * Inteiras, para a mesa mostrar a carta e nao um botao com o nome. As olhadas da revelacao
     * adiada ({@code extras}: Commune with Nature mostra as cinco, so as criaturas sao opcao)
     * entram depois das opcoes, sem repetir.
     */
    List<CartaVisao> cartasForaDaMesa(List<?> itens, Iterable<? extends CardView> extras) {
        final Map<Integer, CartaVisao> out = new LinkedHashMap<>();
        for (Object o : itens) {
            if (o instanceof CardView cv) {
                juntarSeFora(cv, out);
            }
        }
        if (extras != null) {
            for (CardView cv : extras) {
                juntarSeFora(cv, out);
            }
        }
        return new ArrayList<>(out.values());
    }

    private void juntarSeFora(CardView c, Map<Integer, CartaVisao> out) {
        if (c == null || out.containsKey(c.getId()) || !foraDaMesa(c)) {
            return;
        }
        final CartaVisao v = visao(c);
        if (v != null) {
            out.put(c.getId(), v);
        }
    }

    private boolean foraDaMesa(CardView c) {
        final ZoneType z = c.getZone();
        if (z == null) {
            return false;
        }
        switch (z) {
            case Library:
                return true;
            case Hand:
                final PlayerView eu = humano.get();
                return eu == null || !eu.equals(c.getController());
            case Exile:
                return c.isFaceDown();
            default:
                return false;
        }
    }

    /**
     * Revelar/olhar ({@code getChoices} com faixa -1/-1): vira {@code notice}, sem bloquear a
     * partida, com os nomes no texto e as cartas inteiras em {@code cards} para a mesa mostrar.
     * O Forge ja deu a vista ao humano ({@code tempShowCards}), entao elas saem abertas.
     */
    <T> void revelar(String message, List<T> itens) {
        final List<String> nomes = new ArrayList<>();
        final List<CartaVisao> cartas = new ArrayList<>();
        for (T t : itens) {
            final String rotulo = rotuloDe(t);
            // Cabecalho de secao do baralho ("=== Main Deck ===") nao e carta: no aviso da IA
            // sobre o baralho de um bot ele vinha no meio dos nomes.
            if (!rotulo.startsWith("===")) {
                nomes.add(rotulo);
            }
            if (t instanceof CardView cv) {
                final CartaVisao v = visao(cv);
                if (v != null) {
                    cartas.add(v);
                }
            }
        }
        cobertura.traduziu("revelar->notice");
        perguntas.avisar(assento, Textos.traduzir(message).replace('\n', ' ') + ": " + String.join(", ", nomes), cartas);
    }

    private static CardView cartaDe(Object o) {
        if (o instanceof CardView cv) {
            return cv;
        }
        if (o instanceof SpellAbilityView sav) {
            return sav.getHostCard();
        }
        if (o instanceof ReplacementEffectView rev) {
            return rev.getHostCard();
        }
        return null;
    }

    private static List<Long> objetosDe(Object o) {
        return o instanceof CardView cv ? List.of((long) cv.getId()) : List.of();
    }

    private List<Integer> jogadoresDe(Object o) {
        if (o instanceof PlayerView pv) {
            final int a = assentos.de(pv);
            return a >= 0 ? List.of(a) : List.of();
        }
        return List.of();
    }

    private String rotuloDe(Object o) {
        if (o instanceof CardView cv) {
            final PlayerView eu = humano.get();
            final boolean visivel = eu == null || (cv.canBeShownTo(eu) && cv.canFaceDownBeShownTo(eu));
            final String n = cv.getName();
            if (!visivel) {
                return "carta oculta";
            }
            return n == null || n.isBlank() ? "carta " + cv.getId() : n;
        }
        if (o instanceof PlayerView pv) {
            final int a = assentos.de(pv);
            return a >= 0 && a < assentos.nomes().size() ? assentos.nomes().get(a) : pv.getName();
        }
        if (o instanceof MagicColor.Color cor) {
            return Textos.cor(cor.getShortName());
        }
        if (o instanceof SpellAbilityView sav) {
            final CardView h = sav.getHostCard();
            final String texto = Entradas.curto(sav.toString());
            return h == null || texto.startsWith(String.valueOf(h.getName())) ? texto : h.getName() + ": " + texto;
        }
        if (o instanceof ReplacementEffectView rev) {
            return Entradas.curto(rev.getDescription());
        }
        return Entradas.curto(String.valueOf(o));
    }
}

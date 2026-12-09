package mtgpro.ponte;

import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Opcao;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.BooleanSupplier;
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
    /**
     * Detalhe do {@code ask} (Fase 3; hoje o {@link mtgpro.ponte.modelo.Pagamento} do pagamento
     * manual), ou {@code null} para o {@code ask} de sempre. Ver {@link Perguntas#abrirDetalhada}.
     */
    Object detalhe;
    /**
     * A faixa do escolher-varios ({@code pickMany}): quantos itens a resposta pode ter, no
     * {@code min}/{@code max} do {@code ask}. {@code null} quando nao se sabe (e nos outros tipos).
     */
    Integer min;
    Integer max;
    /**
     * As cartas inteiras sobre as quais e a pergunta (o {@code cards} do {@code ask}): a carta da
     * confirmacao do Forge, em qualquer zona, para a mesa mostrar a carta e nao so o nome no texto.
     * Vazia = o campo nao sai no fio.
     */
    List<CartaVisao> cartas = List.of();
    /**
     * Opcoes cujo efeito termina em outra thread SEM fechar o Input — ativar uma fonte de mana no
     * pagamento manual: o custo baixa e o pagamento continua aberto. Esperar o teto assincrono
     * inteiro ali seria parar 10 s a cada terreno; a ponte espera ate a condicao valer.
     */
    final Map<Integer, BooleanSupplier> assentaQuando = new HashMap<>();
    /**
     * Opcoes "Gerar mana com X" da prioridade. Nao contam para {@link #seguirSozinho}: so mana
     * nao e motivo para perguntar (a decisao de {@code human.rs::cardapio_so_mana}), mas quando a
     * pergunta sai elas estao la, como clicar no terreno no Forge de mesa.
     */
    final Set<Integer> soMana = new HashSet<>();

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

    /**
     * A faixa do escolher-varios cortada como a de {@code GuiPonte.escolherVarios}: o teto nao passa
     * do numero de itens (o Forge usa {@code Integer.MAX_VALUE} para "quantos quiser"; negativo e
     * "todos") e o piso fica entre 0 e o teto. Lado lido {@code null} (campo do Forge que sumiu)
     * fica {@code null}: sem faixa daquele lado, em vez de um numero inventado.
     */
    void faixa(Integer minimo, Integer maximo, int itens) {
        max = maximo == null ? null : maximo < 0 ? itens : Math.min(maximo, itens);
        min = minimo == null ? null : Math.max(0, max == null ? minimo : Math.min(minimo, max));
    }

    /**
     * Uma opcao por ROTULO, com todas as cartas que a fazem em {@code objects} — a dobra de
     * {@code human.rs::dobrar_opcoes}. Quatro Mountains na mao sao "Jogar Mountain" uma vez so,
     * e as quatro acendem na mao: com so a primeira em {@code objects}, a mesa deixava as
     * outras tres mortas (medido jogando em 12/10/2026). O clique em qualquer uma joga a
     * primeira — as cartas sao iguais, a escolha nao muda o jogo.
     */
    int addDobrando(String rotulo, long objeto, Acao acao) {
        final int i = indiceDe(rotulo);
        if (i < 0) {
            return add(rotulo, List.of(objeto), List.of(), acao);
        }
        final Opcao o = opcoes.get(i);
        if (!o.objects().contains(objeto)) {
            final List<Long> unidos = new ArrayList<>(o.objects());
            unidos.add(objeto);
            opcoes.set(i, new Opcao(o.index(), o.label(), unidos, o.players()));
        }
        return i;
    }

    /**
     * Uma opcao de alvo como o motor MTGPRO manda a mesma escolha: {@code objects} comeca pela
     * FONTE (a magica ou o permanente que ativa) e segue com a carta alvo; alvo de jogador vai
     * em {@code players}, com a fonte em {@code objects}. E o formato que a mesa
     * ({@code modoAlvo.ts}) le para acender o alvo e responder com o clique nele — sem a
     * fonte, o alvo de jogador vinha com {@code objects} vazio, a web o tratava como botao, e
     * o botao grande (e o Enter) virava "Alvo: voce mesmo".
     *
     * @param fonte {@code null} quando o Forge nao disse qual e a magica (sem a fonte o alvo
     *              continua clicavel, so nao abre o modo de alvo sozinho)
     * @param carta a carta alvo, ou {@code null} para alvo de jogador
     * @param jogador o assento alvo, ou {@code null} para alvo de carta
     */
    int addAlvo(Long fonte, Long carta, Integer jogador, String rotulo, Acao acao) {
        final List<Long> objetos = new ArrayList<>();
        if (fonte != null) {
            objetos.add(fonte);
        }
        if (carta != null && !carta.equals(fonte)) {
            objetos.add(carta);
        }
        return add(rotulo, objetos, jogador == null ? List.of() : List.of(jogador), acao);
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

    /**
     * O mulligan como o motor MTGPRO pergunta: duas opcoes sem carta. "Ficar com a mao" levava
     * as sete cartas em {@code objects}, e a mesa tira dos botoes toda opcao que toca carta (o
     * gesto dela e o clique na carta) — o botao grande e o Enter viravam MULLIGAN.
     */
    static Cardapio mulligan(Acao ficar, Acao novaMao) {
        return mulligan(ficar, novaMao, Map.of(), () -> true);
    }

    /**
     * Como o de cima, com uma opcao por Serum Powder na mao (id da carta -> clique nela), que o
     * {@code InputConfirmMulligan} do Forge aceita: exila a mao e compra o mesmo tanto. Ela toca a
     * carta, entao o gesto e o clique na carta da mao; os dois botoes continuam sem carta. A troca
     * da mao roda na thread do jogo depois do clique voltar: a opcao so assenta com
     * {@code trocaAssentou}, senao o mulligan seguinte mostraria a mao no meio da troca.
     */
    static Cardapio mulligan(Acao ficar, Acao novaMao, Map<Long, Acao> serumPowders, BooleanSupplier trocaAssentou) {
        final Cardapio c = new Cardapio("Ficar com esta mão?", "mulligan");
        c.padrao = c.add("Ficar com a mão", ficar);
        c.add("Mulligan", novaMao);
        for (Map.Entry<Long, Acao> po : serumPowders.entrySet()) {
            final int i = c.add("Usar Serum Powder (exila a mão e compra outra)", List.of(po.getKey()), List.of(),
                    po.getValue());
            c.assentaQuando.put(i, trocaAssentou);
        }
        return c;
    }

    /**
     * A ponte responde sozinha, sem perguntar: o que {@code human.rs::vale_perguntar} faz no
     * motor MTGPRO. Uma opcao so (passar a prioridade sem nada para jogar, "Nao atacar" sem
     * criatura apta) nao e escolha — perguntar transformava cada passo dos dois turnos num OK
     * (dez por turno, medido jogando em 12/10/2026). A parada armada vence: o jogador pediu
     * para parar naquele passo, e ve a pergunta mesmo sendo so "Passar".
     */
    static boolean seguirSozinho(Cardapio c, boolean paradaArmada) {
        return c.opcoes.size() - c.soMana.size() <= 1 && !paradaArmada;
    }

    /**
     * A "cena" de uma prioridade, como a {@code Cena} do {@code human.rs}: turno, passo, tamanho
     * da pilha e os rotulos do cardapio. Se o humano ja passou nesta cena exata, perguntar de
     * novo e pedir a mesma decisao duas vezes sem nada ter mudado no meio.
     */
    static String cena(int turno, Object passo, int pilha, Cardapio c) {
        final StringBuilder sb = new StringBuilder().append(turno).append('|').append(passo).append('|').append(pilha);
        for (Opcao o : c.opcoes) {
            sb.append('|').append(o.label());
        }
        return sb.toString();
    }
}

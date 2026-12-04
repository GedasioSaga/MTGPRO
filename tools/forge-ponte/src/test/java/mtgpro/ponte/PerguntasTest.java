package mtgpro.ponte;

import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Quadro;
import org.testng.annotations.Test;

import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.TimeUnit;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * As regras da secao 4.4 sem o Forge: seq velho ignorado, indice fora da faixa recusado com
 * a pergunta aberta, prazo estourado aplica o padrao com aviso, e a resposta e completada
 * por OUTRA thread (a leitora do stdin) enquanto quem perguntou espera.
 */
public class PerguntasTest {
    private static final long PRAZO_LONGO = 30_000;
    private static final long PRAZO_CURTO = 150;
    private static final List<Opcao> DUAS = List.of(Opcao.simples(0, "Passar"), Opcao.simples(1, "Jogar Mountain"));

    private final List<Object> saida = new CopyOnWriteArrayList<>();

    private Perguntas nova(long prazo) {
        saida.clear();
        return new Perguntas(saida::add, prazo);
    }

    @Test
    public void abrirEmiteAskComSeqCrescente() {
        final Perguntas p = nova(PRAZO_LONGO);
        final Perguntas.Aberta a = p.abrir(0, "Sua vez de agir", "priority", DUAS, 0);
        final Perguntas.Aberta b = p.abrir(0, "Sua vez de agir", "priority", DUAS, 0);
        assertEquals(a.seq(), 1);
        assertEquals(b.seq(), 2);
        final Quadro.Ask ask = (Quadro.Ask) saida.get(0);
        assertEquals(ask.type(), "ask");
        assertEquals(ask.kind(), "priority");
        assertEquals(ask.timeoutMs(), PRAZO_LONGO);
        assertEquals(ask.defaultIndex(), 0);
        assertEquals(p.quantasAbertas(), 2);
        a.fechar();
        b.fechar();
        assertEquals(p.quantasAbertas(), 0);
    }

    /** {@code abrir} sai sem faixa; {@code abrirComFaixa} leva min/max ao ask, com os extras de sempre. */
    @Test
    public void abrirComFaixaLevaMinEMaxAoAsk() {
        final Perguntas p = nova(PRAZO_LONGO);
        p.abrir(0, "x", "priority", DUAS, 0).fechar();
        final Quadro.Ask sem = (Quadro.Ask) saida.get(0);
        assertNull(sem.min());
        assertNull(sem.max());
        final Perguntas.Aberta a = p.abrirComFaixa(0, "Escolha", "pickMany", DUAS, 1, 1, 2, Perguntas.Forma.ATAQUE);
        final Quadro.Ask com = (Quadro.Ask) saida.get(1);
        assertEquals(com.kind(), "pickMany");
        assertEquals(com.min(), Integer.valueOf(1));
        assertEquals(com.max(), Integer.valueOf(2));
        assertEquals(com.seq(), 2);
        assertTrue(a.aceita(Perguntas.Forma.ATAQUE), "os extras continuam valendo");
        a.fechar();
    }

    @Test
    public void respostaChegaPorOutraThread() throws Exception {
        final Perguntas p = nova(PRAZO_LONGO);
        final Perguntas.Aberta a = p.abrir(0, "x", "priority", DUAS, 0);
        final CompletableFuture<Comando> esperando = CompletableFuture.supplyAsync(() -> {
            try {
                return a.esperar(() -> false);
            } catch (InterruptedException e) {
                throw new IllegalStateException(e);
            }
        });
        Thread.sleep(50);
        assertFalse(esperando.isDone(), "quem pergunta bloqueia ate a resposta");
        p.entregar(Comando.ler("{\"type\":\"answer\",\"seq\":1,\"index\":1}"));
        final Comando r = esperando.get(5, TimeUnit.SECONDS);
        assertEquals(r, new Comando.Resposta(1, 1));
        assertFalse(a.estourou());
    }

    @Test
    public void seqVelhoEIgnoradoEIndiceForaDaFaixaERecusado() throws Exception {
        final Perguntas p = nova(PRAZO_LONGO);
        final Perguntas.Aberta a = p.abrir(0, "x", "priority", DUAS, 0);
        p.entregar(new Comando.Resposta(99, 0));
        p.entregar(new Comando.Resposta(1, 5));
        p.entregar(new Comando.Resposta(1, -1));
        assertEquals(saida.size(), 3, "ask + 2 rejected; o seq 99 nao gera nada");
        final Quadro.Rejeitada r = (Quadro.Rejeitada) saida.get(1);
        assertEquals(r.type(), "rejected");
        assertEquals(r.seq(), 1);
        assertTrue(r.message().contains("fora da faixa"));
        // A pergunta continua aberta: a resposta valida ainda fecha.
        p.entregar(new Comando.Resposta(1, 0));
        assertEquals(a.esperar(() -> false), new Comando.Resposta(1, 0));
    }

    @Test
    public void formaErradaERecusada() throws Exception {
        final Perguntas p = nova(PRAZO_LONGO);
        final Perguntas.Aberta prioridade = p.abrir(0, "x", "priority", DUAS, 0);
        p.entregar(Comando.ler("{\"type\":\"attack\",\"seq\":1,\"assignments\":[[5,{\"Player\":1}]]}"));
        assertEquals(((Quadro.Rejeitada) saida.get(1)).message(), "esta pergunta nao e de ataque");
        prioridade.fechar();

        final Perguntas.Aberta ataque = p.abrir(0, "Declarar atacantes", "attack", DUAS, 0, Perguntas.Forma.ATAQUE);
        p.entregar(Comando.ler("{\"type\":\"attack\",\"seq\":2,\"assignments\":[[5,{\"Player\":1}]]}"));
        final Comando c = ataque.esperar(() -> false);
        assertTrue(c instanceof Comando.Ataque);
        assertEquals(((Comando.Ataque) c).pares().get(0).segundo(), Defensor.jogador(1));
    }

    @Test
    public void prazoEstouradoAplicaPadraoComAviso() throws Exception {
        final Perguntas p = nova(PRAZO_CURTO);
        final Perguntas.Aberta a = p.abrir(0, "Declarar bloqueadores", "block",
                List.of(Opcao.simples(0, "Não bloquear"), Opcao.simples(1, "Bloquear X com Y")), 0);
        final long t0 = System.currentTimeMillis();
        final Comando r = a.esperar(() -> false);
        assertTrue(System.currentTimeMillis() - t0 >= PRAZO_CURTO);
        assertEquals(r, new Comando.Resposta(1, 0));
        assertTrue(a.estourou());
        final Quadro.Aviso aviso = (Quadro.Aviso) saida.get(saida.size() - 1);
        assertEquals(aviso.type(), "notice");
        assertTrue(aviso.message().contains("Não bloquear"), aviso.message());
    }

    @Test
    public void rejeitarMantemOMesmoSeqAberto() throws Exception {
        final Perguntas p = nova(PRAZO_LONGO);
        final Perguntas.Aberta a = p.abrir(0, "x", "block", DUAS, 0, Perguntas.Forma.BLOQUEIO);
        p.entregar(Comando.ler("{\"type\":\"block\",\"seq\":1,\"assignments\":[[7,3]]}"));
        assertTrue(a.esperar(() -> false) instanceof Comando.Bloqueio);
        a.rejeitar("bloqueio inválido");
        assertEquals(((Quadro.Rejeitada) saida.get(1)).seq(), 1);
        p.entregar(new Comando.Resposta(1, 0));
        assertEquals(a.esperar(() -> false), new Comando.Resposta(1, 0));
    }

    /**
     * A segunda resposta chega entre a thread de jogo ler a primeira e recusa-la: ela nao pode
     * se perder, senao a pergunta fica aberta sem ninguem na mesa ate o prazo estourar.
     */
    @Test
    public void respostaQueChegaAntesDeRejeitarNaoSePerde() throws Exception {
        final Perguntas p = nova(1_000);
        final Perguntas.Aberta a = p.abrir(0, "Declarar atacantes", "attack", DUAS, 0, Perguntas.Forma.ATAQUE);
        p.entregar(Comando.ler("{\"type\":\"attack\",\"seq\":1,\"assignments\":[[5,{\"Player\":1}]]}"));
        assertTrue(a.esperar(() -> false) instanceof Comando.Ataque);
        p.entregar(new Comando.Resposta(1, 1));
        a.rejeitar("ataque inválido");
        assertEquals(a.esperar(() -> false), new Comando.Resposta(1, 1));
        assertFalse(a.estourou(), "a segunda resposta fecha a pergunta sem esperar o prazo");
    }

    @Test
    public void desistirEEncerrarLiberamQuemEspera() throws Exception {
        final Perguntas p = nova(PRAZO_LONGO);
        final Perguntas.Aberta a = p.abrir(0, "x", "priority", DUAS, 0);
        assertNull(a.esperar(() -> true), "a pergunta perdeu o sentido (fim de jogo)");

        final Perguntas.Aberta b = p.abrir(0, "x", "priority", DUAS, 0);
        final CompletableFuture<Comando> esperando = CompletableFuture.supplyAsync(() -> {
            try {
                return b.esperar(() -> false);
            } catch (InterruptedException e) {
                throw new IllegalStateException(e);
            }
        });
        p.encerrar();
        assertNull(esperando.get(5, TimeUnit.SECONDS));
        final int antes = saida.size();
        final Perguntas.Aberta c = p.abrir(0, "x", "priority", DUAS, 0);
        assertEquals(saida.size(), antes, "depois de encerrar nao sai mais ask");
        assertNull(c.esperar(() -> false));
    }
}

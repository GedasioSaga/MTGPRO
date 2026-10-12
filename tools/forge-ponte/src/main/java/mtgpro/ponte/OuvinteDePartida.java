package mtgpro.ponte;

import com.google.common.eventbus.Subscribe;
import forge.game.GameView;
import forge.game.event.GameEvent;
import forge.game.event.GameEventGameFinished;
import forge.game.event.GameEventGameOutcome;
import forge.game.event.GameEventPlayerPriority;
import mtgpro.ponte.modelo.Evento;
import mtgpro.ponte.modelo.Quadro;

import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * Assina o {@code EventBus} da partida, traduz cada evento e agrupa a saida em quadros
 * {@code events} (secao 5.3 do plano): o buffer sai quando a prioridade muda de dono ou
 * quando a partida termina, e cada quadro leva o {@code view} inteiro daquele momento —
 * o mesmo agrupamento que o {@code GameEventForwarder} do Forge faz para a rede.
 *
 * <p>Roda na thread de jogo (o {@code EventBus} e sincrono). Erro de traducao nao derruba
 * a partida, mas e contado e vai para o {@code status} do {@code done}: falha fica visivel.
 */
public final class OuvinteDePartida {
    private final Tradutor tradutor;
    private final Fio fio;
    private final GameView jogo;
    private final List<String> nomes;
    private final List<Evento> buffer = new ArrayList<>();
    private boolean initEnviado;
    private long eventosDoForge;
    private long eventosNossos;
    private long quadros;
    private long falhas;
    private String primeiraFalha;

    public OuvinteDePartida(Tradutor tradutor, Fio fio, GameView jogo, List<String> nomes) {
        this.tradutor = tradutor;
        this.fio = fio;
        this.jogo = jogo;
        this.nomes = List.copyOf(nomes);
    }

    @Subscribe
    public synchronized void receber(GameEvent ev) {
        eventosDoForge++;
        try {
            if (!initEnviado) {
                fio.enviar(new Quadro.Init(nomes, tradutor.visao(jogo)));
                initEnviado = true;
            }
            final Integer antes = tradutor.prioridade();
            final List<Evento> traduzidos = tradutor.traduzir(ev, jogo);
            buffer.addAll(traduzidos);
            eventosNossos += traduzidos.size();
            final boolean trocouPrioridade = ev instanceof GameEventPlayerPriority
                    && !Objects.equals(antes, tradutor.prioridade());
            if (trocouPrioridade || ev instanceof GameEventGameOutcome || ev instanceof GameEventGameFinished) {
                descarregar();
            }
        } catch (RuntimeException e) {
            falhas++;
            if (primeiraFalha == null) {
                primeiraFalha = ev.getClass().getSimpleName() + ": " + e;
            }
            System.err.println("[ponte] falha ao traduzir " + ev.getClass().getSimpleName());
            e.printStackTrace(System.err);
        }
    }

    /**
     * Antes de cada {@code ask}: garante o {@code init} e despeja o buffer, para o humano
     * ver a mesa do momento da pergunta (o mesmo flush que o {@code GameEventForwarder} do
     * Forge faz antes de bloquear num Input).
     */
    public synchronized void prepararPergunta() {
        if (!initEnviado) {
            fio.enviar(new Quadro.Init(nomes, tradutor.visao(jogo)));
            initEnviado = true;
        }
        descarregar();
    }

    /** Manda o que estiver no buffer como um quadro {@code events}. */
    public synchronized void descarregar() {
        if (buffer.isEmpty()) {
            return;
        }
        fio.enviar(new Quadro.Events(new ArrayList<>(buffer), tradutor.visao(jogo)));
        buffer.clear();
        quadros++;
    }

    public synchronized long eventosDoForge() {
        return eventosDoForge;
    }

    public synchronized long eventosNossos() {
        return eventosNossos;
    }

    public synchronized long quadros() {
        return quadros;
    }

    public synchronized long falhas() {
        return falhas;
    }

    public synchronized String primeiraFalha() {
        return primeiraFalha;
    }
}

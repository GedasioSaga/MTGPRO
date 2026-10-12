package mtgpro.ponte;

import forge.game.phase.PhaseType;
import mtgpro.ponte.modelo.Passo;

import java.util.EnumSet;
import java.util.Set;

/**
 * As paradas por passo que a mesa armou ({@code armStop}), o mesmo papel de
 * {@code HumanAgent::paradas_armadas} no motor MTGPRO ({@code human.rs}, defeito 11).
 *
 * <p>Sem parada armada o padrao e o do MTGPRO: a ponte so pergunta quando ha algo a fazer
 * alem de passar ({@link Cardapio#seguirSozinho}). Com o passo armado ela pergunta ali mesmo
 * quando a unica coisa a fazer e passar, porque foi o jogador quem pediu. Um conjunto so, por
 * passo e nao por turno: armar "Upkeep" para no upkeep de qualquer jogador, como no MTGPRO.
 *
 * <p>Quem escreve e a leitora do stdin; quem le e a thread de jogo. Sincronizado no proprio
 * objeto: e um punhado de passos e uma leitura por pergunta.
 */
final class Paradas {
    private final Set<Passo> armadas = EnumSet.noneOf(Passo.class);

    /**
     * Arma ou desarma pelo nome do {@code Step} do fio ({@code "Upkeep"}, {@code "End"}...).
     * Devolve {@code false} para nome que nao e passo: entrada do cliente e hostil, e um nome
     * errado nao pode derrubar a leitora do stdin.
     */
    synchronized boolean aplicar(String passo, boolean armar) {
        final Passo p;
        try {
            p = Passo.valueOf(passo);
        } catch (IllegalArgumentException | NullPointerException e) {
            return false;
        }
        if (armar) {
            armadas.add(p);
        } else {
            armadas.remove(p);
        }
        return true;
    }

    /** O passo esta armado. {@code null} (antes do primeiro passo, no mulligan) nunca esta. */
    synchronized boolean armada(Passo p) {
        return p != null && armadas.contains(p);
    }

    /**
     * O valor do {@code YIELD_AUTO_PASS_NO_ACTIONS} do humano nesta fase do Forge.
     *
     * <p>O Forge ja passa sozinho a prioridade de quem nao tem acao nenhuma (o "auto-pass sem
     * acoes" que o perfil liga) — antes mesmo de abrir o Input, entao a ponte nem fica sabendo.
     * Isso e o padrao do MTGPRO, mas engolia a parada armada: medido em 12/10/2026, armar o
     * End Step nao fazia pergunta nenhuma. No passo armado o auto-pass do Forge desliga e a
     * pergunta chega a ponte, que a mostra mesmo sendo so "Passar" ({@link Cardapio#seguirSozinho}).
     */
    String autoPasseDoForge(PhaseType fase) {
        return fase != null && armada(Tradutor.passo(fase)) ? "false" : "true";
    }
}

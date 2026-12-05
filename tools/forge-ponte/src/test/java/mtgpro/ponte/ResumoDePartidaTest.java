package mtgpro.ponte;

import forge.card.CardRules;
import forge.game.player.GameLossReason;
import mtgpro.ponte.modelo.Resumo;
import org.testng.annotations.Test;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * A agregacao do resumo da partida ({@link ResumoDePartida}) com eventos sinteticos, sem Forge
 * rodando: o que conta, o que nao conta e o que sai no fim.
 */
public class ResumoDePartidaTest {
    private static final List<String> MESA = List.of("Você", "Forge", "Forge", "Forge 4");

    private static Resumo fechar(ResumoDePartida r, Integer vencedor, Map<Integer, GameLossReason> motivos) {
        return r.fechar(vencedor, r.turno(), motivos::get, a -> 40 - a);
    }

    /** Uma partida curta de 4: mulligan, mao, compras, magicas, terrenos, dano, fim. */
    @Test
    public void partidaDeQuatroAgregaPorAssento() {
        final ResumoDePartida r = new ResumoDePartida(MESA);
        r.mulligan(2);
        r.mulligan(2);
        r.comprou(0, "Forest"); // ainda no mulligan: nao conta
        r.maoInicial(0, List.of("Forest", "Sol Ring", "Forest"), 2);
        r.maoInicial(2, List.of("Island"), 1);

        r.inicioDeTurno(1, 1); // o assento 1 joga primeiro
        r.jogouTerreno(1, "Swamp");
        r.fimDeTurno(1, 1);
        r.inicioDeTurno(2, 2);
        r.comprou(2, "Delver of Secrets // Insectile Aberration");
        r.fimDeTurno(2, 0);
        r.inicioDeTurno(3, 3);
        r.fimDeTurno(3, 0);
        r.inicioDeTurno(4, 0);
        r.comprou(0, "Forest");
        r.comprou(0, "Forest");
        r.jogouTerreno(0, "Forest");
        r.conjurou(0, "Sol Ring", false);
        r.conjurou(0, "Adeliz, the Cinder Wind", true);
        r.dano(0, 1, 3);
        r.dano(0, 0, 2);  // dano em si mesmo nao conta
        r.dano(-1, 1, 5); // fonte sem dono na mesa: ignora
        r.fimDeTurno(0, 1);
        r.inicioDeTurno(5, 1); // 2a rodada
        r.fimDeTurno(1, 2);
        r.inicioDeTurno(6, 2);
        r.inicioDeTurno(7, 3);
        r.inicioDeTurno(8, 0);
        r.conjurou(0, "Adeliz, the Cinder Wind", true);

        final Map<Integer, GameLossReason> motivos = new HashMap<>();
        motivos.put(1, GameLossReason.CommanderDamage);
        motivos.put(2, GameLossReason.Milled);
        motivos.put(3, GameLossReason.Conceded);
        final Resumo s = fechar(r, 0, motivos);

        assertEquals(s.winnerSeat(), Integer.valueOf(0));
        assertEquals(s.turns(), 8);
        assertEquals(s.rounds(), 2);
        assertEquals(s.seats().size(), 4);

        final Resumo.Assento v = s.seats().get(0);
        assertEquals(v.seat(), 0);
        assertEquals(v.name(), "Você");
        assertTrue(v.won());
        assertNull(v.lossReason());
        assertEquals(v.finalLife(), 40);
        assertEquals(v.openingHand(), List.of("Forest", "Sol Ring", "Forest"));
        assertEquals(v.landsInOpeningHand(), 2);
        assertEquals(v.drawn(), Map.of("Forest", 2));
        assertEquals(v.cast(), Map.of("Sol Ring", 1, "Adeliz, the Cinder Wind", 2));
        assertEquals(v.landsPlayed(), Map.of("Forest", 1));
        assertEquals(v.commanderCastTurns(), List.of(4, 8));
        assertEquals(v.landsByTurn(), List.of(1));
        assertEquals(v.damageDealt(), 3);

        assertEquals(s.seats().get(1).lossReason(), "commanderDamage");
        assertEquals(s.seats().get(1).landsByTurn(), List.of(1, 2));
        assertEquals(s.seats().get(1).landsPlayed(), Map.of("Swamp", 1));
        assertEquals(s.seats().get(1).finalLife(), 39);
        assertEquals(s.seats().get(2).mulligans(), 2);
        assertEquals(s.seats().get(2).lossReason(), "emptyLibrary");
        assertEquals(s.seats().get(2).drawn(), Map.of("Delver of Secrets // Insectile Aberration", 1));
        assertEquals(s.seats().get(3).lossReason(), "conceded");
        assertEquals(s.seats().get(3).openingHand(), List.of());
        // Assentos com o mesmo nome continuam separados pelo indice.
        assertEquals(s.seats().get(1).name(), s.seats().get(2).name());
        assertEquals(s.seats().stream().filter(Resumo.Assento::won).count(), 1);
        // Mao inicial e turno 0; comprar de novo uma carta que ja estava na mao nao muda o turno.
        assertEquals(v.firstSeen(), Map.of("Forest", 0, "Sol Ring", 0));
        // A compra no 1o turno proprio do assento 2 e o turno 1.
        assertEquals(s.seats().get(2).firstSeen(), Map.of("Island", 0, "Delver of Secrets // Insectile Aberration", 1));
        assertTrue(s.seats().get(3).firstSeen().isEmpty());
    }

    @Test
    public void cartasQueAIANaoJogaFicamComODonoSemRepetir() {
        final ResumoDePartida r = new ResumoDePartida(MESA);
        r.iaNaoJoga(1, "Windfall");
        r.iaNaoJoga(1, "Beast Within");
        r.iaNaoJoga(1, "Windfall");
        r.iaNaoJoga(7, "Fora da mesa"); // assento que nao existe: ignora
        final Resumo s = fechar(r, null, new HashMap<>());
        assertEquals(s.seats().get(1).aiUnplayable(), List.of("Beast Within", "Windfall"));
        assertTrue(s.seats().get(0).aiUnplayable().isEmpty());
    }

    /**
     * O assento que comecou e eliminado na volta 2 e a partida vai ate a volta 5: as voltas seguem
     * contando pelos que ficaram, sem congelar em 2.
     */
    @Test
    public void primeiroEliminadoNaoCongelaAsVoltas() {
        final ResumoDePartida r = new ResumoDePartida(MESA);
        int turno = 0;
        for (int volta = 1; volta <= 2; volta++) {
            for (int assento : new int[] {1, 2, 3, 0}) {
                r.inicioDeTurno(++turno, assento);
            }
        }
        for (int volta = 3; volta <= 5; volta++) { // o assento 1 saiu da mesa
            for (int assento : new int[] {2, 3, 0}) {
                r.inicioDeTurno(++turno, assento);
            }
        }
        final Resumo s = fechar(r, 0, Map.of(1, GameLossReason.LifeReachedZero));
        assertEquals(s.turns(), 17);
        assertEquals(s.rounds(), 5);
    }

    /**
     * A volta da derrota e a da mesa quando o jogador perdeu, e nao os turnos que ele fechou: o
     * assento 2 morre na volta 3 no turno do assento 1, antes do proprio, e fica com 2 entradas em
     * {@code landsByTurn} mas {@code lossRound} 3. Quem nao perdeu (ou venceu) sai com {@code null}.
     */
    @Test
    public void voltaDaDerrotaContaAVoltaEmQueOJogadorSaiu() {
        final ResumoDePartida r = new ResumoDePartida(MESA);
        int turno = 0;
        for (int volta = 1; volta <= 2; volta++) {
            for (int assento : new int[] {1, 2, 3, 0}) {
                r.inicioDeTurno(++turno, assento);
                r.fimDeTurno(assento, volta);
            }
        }
        r.inicioDeTurno(++turno, 1); // volta 3, turno do assento 1
        r.perdeu(2);
        r.perdeu(2); // repetido: vale a primeira
        r.fimDeTurno(1, 3);
        r.inicioDeTurno(++turno, 3);
        r.perdeu(3); // no proprio turno, antes de fechar
        r.inicioDeTurno(++turno, 0);
        r.perdeu(1);
        r.perdeu(7); // fora da mesa: ignora
        final Resumo s = fechar(r, 0, Map.of(1, GameLossReason.LifeReachedZero,
                2, GameLossReason.CommanderDamage, 3, GameLossReason.Poisoned));

        assertEquals(s.rounds(), 3);
        assertNull(s.seats().get(0).lossRound(), "quem venceu nao tem volta de derrota");
        assertEquals(s.seats().get(1).lossRound(), Integer.valueOf(3));
        assertEquals(s.seats().get(2).landsByTurn().size(), 2);
        assertEquals(s.seats().get(2).lossRound(), Integer.valueOf(3));
        assertEquals(s.seats().get(3).lossRound(), Integer.valueOf(3));

        final ResumoDePartida empate = new ResumoDePartida(List.of("A", "B"));
        empate.inicioDeTurno(1, 0);
        assertNull(fechar(empate, null, Map.of()).seats().get(1).lossRound(), "sem derrota: null");
    }

    /** Empate (ou prazo): ninguem venceu, e quem nao perdeu fica sem motivo. */
    @Test
    public void empateNaoTemVencedorNemMotivoDeQuemFicou() {
        final ResumoDePartida r = new ResumoDePartida(List.of("A", "B"));
        r.inicioDeTurno(1, 0);
        final Resumo s = fechar(r, null, Map.of());
        assertNull(s.winnerSeat());
        assertEquals(s.rounds(), 1);
        for (Resumo.Assento a : s.seats()) {
            assertFalse(a.won());
            assertNull(a.lossReason());
            assertTrue(a.drawn().isEmpty() && a.cast().isEmpty() && a.landsByTurn().isEmpty());
        }
    }

    /** Assento fora da mesa nunca derruba a partida: o fato e ignorado. */
    @Test
    public void assentoForaDaMesaEIgnorado() {
        final ResumoDePartida r = new ResumoDePartida(List.of("A", "B"));
        r.inicioDeTurno(1, 0);
        r.comprou(-1, "X");
        r.comprou(7, "X");
        r.conjurou(-1, "X", true);
        r.jogouTerreno(5, "X");
        r.fimDeTurno(-1, 3);
        r.mulligan(9);
        r.dano(0, -1, 4); // alvo sem assento (nao deveria acontecer): conta para quem causou
        final Resumo s = fechar(r, 1, Map.of(0, GameLossReason.LifeReachedZero));
        assertEquals(s.seats().get(0).damageDealt(), 4);
        assertEquals(s.seats().get(0).lossReason(), "life");
        assertTrue(s.seats().get(1).won());
        assertTrue(s.seats().get(1).drawn().isEmpty());
    }

    /** Partida que nao acabou pelas regras sai sem vencedor no resumo, mesmo que o Forge aponte um. */
    @Test
    public void soPartidaQueTerminouSozinhaTemVencedor() {
        assertTrue(Partida.terminouSozinha("ok"));
        assertTrue(Partida.terminouSozinha("falhas de traducao: 1 (1a: x)"));
        assertFalse(Partida.terminouSozinha("prazo"));
        assertFalse(Partida.terminouSozinha("interrompido"));
        assertFalse(Partida.terminouSozinha("erro: java.lang.IllegalStateException"));
    }

    @Test
    public void codigoDoMotivoDaDerrota() {
        assertNull(ResumoDePartida.codigo(null));
        assertEquals(ResumoDePartida.codigo(GameLossReason.LifeReachedZero), "life");
        assertEquals(ResumoDePartida.codigo(GameLossReason.Poisoned), "poison");
        assertEquals(ResumoDePartida.codigo(GameLossReason.CommanderDamage), "commanderDamage");
        assertEquals(ResumoDePartida.codigo(GameLossReason.Milled), "emptyLibrary");
        assertEquals(ResumoDePartida.codigo(GameLossReason.Conceded), "conceded");
        assertEquals(ResumoDePartida.codigo(GameLossReason.SpellEffect), "other");
        assertEquals(ResumoDePartida.codigo(GameLossReason.OpponentWon), "other");
    }

    /** O nome do catalogo: "Frente // Verso" para as de duas faces; dividida como o Forge ja escreve. */
    @Test
    public void nomeDoCatalogoJuntaAsDuasFaces() {
        assertEquals(ColetorDeResumo.nomeDoCatalogo(regras(
                "Name:Bonecrusher Giant", "ManaCost:2 R", "Types:Creature Giant", "PT:4/3", "AlternateMode:Adventure",
                "ALTERNATE", "Name:Stomp", "ManaCost:1 R", "Types:Instant Adventure")),
                "Bonecrusher Giant // Stomp");
        assertEquals(ColetorDeResumo.nomeDoCatalogo(regras(
                "Name:Delver of Secrets", "ManaCost:U", "Types:Creature Human Wizard", "PT:1/1", "AlternateMode:DoubleFaced",
                "ALTERNATE", "Name:Insectile Aberration", "ManaCost:no cost", "Types:Creature Human Insect", "PT:3/2")),
                "Delver of Secrets // Insectile Aberration");
        assertEquals(ColetorDeResumo.nomeDoCatalogo(regras(
                "Name:Valakut Awakening", "ManaCost:2 R", "Types:Instant", "AlternateMode:Modal",
                "ALTERNATE", "Name:Valakut Stoneforge", "ManaCost:no cost", "Types:Land")),
                "Valakut Awakening // Valakut Stoneforge");
        assertEquals(ColetorDeResumo.nomeDoCatalogo(regras(
                "Name:Fire", "ManaCost:1 R", "Types:Instant", "AlternateMode:Split",
                "ALTERNATE", "Name:Ice", "ManaCost:1 U", "Types:Instant")),
                "Fire // Ice");
        assertEquals(ColetorDeResumo.nomeDoCatalogo(regras(
                "Name:Sol Ring", "ManaCost:1", "Types:Artifact")), "Sol Ring");
    }

    private static CardRules regras(String... linhas) {
        return CardRules.fromScript(List.of(linhas));
    }
}

package mtgpro.ponte;

import forge.game.card.CardView;
import forge.game.player.GameLossReason;
import forge.game.player.PlayerView;
import forge.game.zone.ZoneType;
import forge.trackable.TrackableProperty;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Evento;
import org.testng.annotations.BeforeMethod;
import org.testng.annotations.Test;

import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * Fase 4: Commander e mesa de 4, nas pecas puras — quem saiu da mesa no meio da partida, o
 * imposto do comandante, o padrao seguro do dano de combate e os textos de Commander.
 */
public class MesaDeQuatroTest {
    private Fabrica f;
    private PlayerView p2;
    private PlayerView p3;
    private List<PlayerView> mesa;

    /** Mesa nova a cada teste: o TestNG usa uma instancia so, e {@code setHasLost} vazaria. */
    @BeforeMethod
    public void novaMesa() {
        f = new Fabrica();
        p2 = f.jogador(103, "Forge 3");
        p3 = f.jogador(104, "Forge 4");
        mesa = List.of(f.p0, f.p1, p2, p3);
    }

    private Assentos assentos() {
        return Assentos.dePares(Map.of(Fabrica.ID_P0, 0, Fabrica.ID_P1, 1, 103, 2, 104, 3),
                List.of("Você", "Forge 2", "Forge 3", "Forge 4"));
    }

    /**
     * O Forge nao tem evento de "jogador saiu": a ponte ve o {@code hasLost} virar e emite
     * {@code PlayerLost} uma vez so, com o motivo do modelo — o mesmo que o motor MTGPRO emite
     * na hora numa mesa de 4 ({@code turn::lose_game}).
     */
    @Test
    public void eliminadoNoMeioDaPartidaSaiUmaVezComOMotivo() {
        final Map<Integer, GameLossReason> motivos = new HashMap<>();
        final Tradutor t = new Tradutor(assentos(), Observador.jogador(0), motivos::get);
        assertTrue(t.novasEliminacoes(mesa).isEmpty(), "ninguem perdeu ainda");

        p2.setHasLost(true);
        motivos.put(2, GameLossReason.CommanderDamage);
        assertEquals(t.novasEliminacoes(mesa), List.of(new Evento.PlayerLost(2, "21 de dano de um mesmo comandante")));
        assertTrue(t.novasEliminacoes(mesa).isEmpty(), "o mesmo assento nao sai duas vezes");

        // Dois no mesmo evento saem na ordem dos assentos; sem motivo conhecido, "efeito de carta".
        p3.setHasLost(true);
        f.p1.setHasLost(true);
        motivos.put(3, GameLossReason.LifeReachedZero);
        assertEquals(t.novasEliminacoes(mesa), List.of(
                new Evento.PlayerLost(1, "efeito de carta"),
                new Evento.PlayerLost(3, "vida chegou a zero")));
    }

    /** O construtor antigo (sem o modelo) continua valendo: motivo desconhecido, nunca NPE. */
    @Test
    public void semFonteDeMotivoOEliminadoSaiAssimMesmo() {
        final Tradutor t = new Tradutor(assentos(), Observador.ESPECTADOR);
        p3.setHasLost(true);
        assertEquals(t.novasEliminacoes(mesa), List.of(new Evento.PlayerLost(3, "efeito de carta")));
    }

    /**
     * {@code commanderTax} e a MANA a mais, como no {@code commander::cast_tax} do motor MTGPRO
     * ({2} por lancamento anterior); o Forge guarda quantas vezes o comandante foi lancado.
     */
    @Test
    public void impostoDoComandanteEmMana() {
        final Tradutor t = new Tradutor(assentos(), Observador.jogador(0));
        final CardView cmd = f.carta(300, "Adeliz, the Cinder Wind", p2, ZoneType.Command, "1 U R", "Legendary Creature Wizard",
                10, 2, 2);
        cmd.set(TrackableProperty.IsCommander, true);
        final CartaVisao nunca = t.carta(cmd, true, Tradutor.Combate.VAZIO);
        assertEquals(nunca.commanderTax, Integer.valueOf(0), "comandante que nunca foi lancado: Some(0)");
        assertTrue(nunca.isCommander);

        final Map<Integer, Integer> lancamentos = new HashMap<>();
        lancamentos.put(300, 3);
        p2.set(TrackableProperty.CommanderCast, lancamentos);
        assertEquals(t.carta(cmd, true, Tradutor.Combate.VAZIO).commanderTax, Integer.valueOf(6));

        final CardView comum = f.urso(301, p2, ZoneType.Battlefield);
        assertNull(t.carta(comum, true, Tradutor.Combate.VAZIO).commanderTax, "nao e comandante: None");
    }

    private CardView bloqueador(int id, int letal) {
        final CardView b = f.urso(id, f.p1, ZoneType.Battlefield);
        b.set(TrackableProperty.LethalDamage, letal);
        return b;
    }

    /**
     * O padrao do dano de combate com varios bloqueadores (a primitiva {@code assignCombatDamage}
     * que a ponte ainda nao pergunta): letal em ordem, sobra no ultimo sem atropelar, nada a quem
     * ja tem dano letal marcado, e sem bloqueador tudo ao defensor (chave {@code null}).
     */
    @Test
    public void danoPadraoLetalEmOrdem() {
        final CardView atacante = f.carta(400, "Craw Wurm", f.p0, ZoneType.Battlefield, "4 G G", "Creature Wurm", 16, 6, 4);
        final CardView a = bloqueador(401, 2);
        final CardView b = bloqueador(402, 3);
        assertEquals(GuiPonte.danoPadrao(atacante, List.of(a, b), 4, f.p1), mapa(a, 2, b, 2));
        assertEquals(GuiPonte.danoPadrao(atacante, List.of(a, b), 6, f.p1), mapa(a, 2, b, 4));
        final CardView morto = bloqueador(403, 0);
        assertEquals(GuiPonte.danoPadrao(atacante, List.of(morto, b), 6, f.p1), mapa(morto, 0, b, 6));
        final Map<CardView, Integer> semBloqueador = GuiPonte.danoPadrao(atacante, List.of(), 6, f.p1);
        assertEquals(semBloqueador.get(null), Integer.valueOf(6));
        // Borda: dano zero (criatura 0/x) nao inventa dano.
        assertEquals(GuiPonte.danoPadrao(atacante, List.of(a, b), 0, f.p1), mapa(a, 0, b, 0));
    }

    private static Map<CardView, Integer> mapa(CardView a, int da, CardView b, int db) {
        final Map<CardView, Integer> m = new LinkedHashMap<>();
        m.put(a, da);
        m.put(b, db);
        return m;
    }

    /** Os textos de Commander do Forge (en-US) saem em portugues, e a pergunta e reconhecida. */
    @Test
    public void textosDeCommander() {
        final String acaoDeEstado = "Adeliz, the Cinder Wind: If a commander is in a graveyard or in exile and that card "
                + "was put into that zone since the last time state-based actions were checked, its owner may put it into "
                + "the command zone.";
        assertEquals(Textos.traduzir(acaoDeEstado), "Adeliz, the Cinder Wind foi para o cemitério ou o exílio: devolver à zona de comando?");
        assertTrue(Textos.perguntaDeZonaDeComando(acaoDeEstado));

        final String substituicao = "Apply replacement effect of Commander Effect to Adeliz, the Cinder Wind?\r\n"
                + "If a commander would be put into its owner's hand or library from anywhere, its owner may put it into "
                + "the command zone instead.";
        assertEquals(Textos.traduzir(substituicao), "Mandar Adeliz, the Cinder Wind para a zona de comando?\n"
                + "Um comandante que iria para a mão ou o grimório do dono pode ir para a zona de comando no lugar.");
        assertTrue(Textos.perguntaDeZonaDeComando(substituicao));

        assertEquals(Textos.traduzir("Who would you like to start this game?"), "Quem começa a partida?");
        // Como chega de verdade numa mesa de 4 (12/10/2026): com a dica do retrato.
        assertEquals(Textos.traduzir("Você, você ganhou no cara ou coroa.\nWho would you like to start this game? (Click on the portrait.)"),
                "Você, você ganhou no cara ou coroa.\nQuem começa a partida?");
        // Vistos no roteiro de Commander de 4 (12/10/2026), saindo em ingles.
        assertEquals(Textos.traduzir("AI can't play these cards well from Forge 1's  Deck: === Main Deck ==="),
                "A IA do Forge não joga bem estas cartas do baralho de Forge 1");
        // Como chega pelo "revelar" (01/12/2026): sem o ":" — a ponte junta ": " e os nomes depois.
        assertEquals(Textos.traduzir("AI can't play these cards well from Conclave of Emmara's  Deck"),
                "A IA do Forge não joga bem estas cartas do baralho de Conclave of Emmara");
        assertEquals(Textos.traduzir("Goblin Grenade (94)\nSelect Goblin to sacrifice (1 left)"),
                "Goblin Grenade (94)\nEscolha Goblin para sacrificar (falta(m) 1)");
        assertEquals(Textos.alvo("Oblivion Ring", "Oblivion Ring (55) - When this enters...\n\nChoose another target nonland permanent"),
                "Escolha outra permanente alvo que não seja terreno para Oblivion Ring");
        assertFalse(Textos.perguntaDeZonaDeComando("Use triggered ability of Soul Warden?"));
        assertFalse(Textos.perguntaDeZonaDeComando(null));
    }
}

package mtgpro.ponte;

import mtgpro.ponte.modelo.Opcao;
import mtgpro.ponte.modelo.Passo;
import org.testng.annotations.Test;

import java.util.List;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;
import static org.testng.Assert.assertNull;
import static org.testng.Assert.assertTrue;

/**
 * As regras do cardapio que a mesa le, sem o Forge: o formato do mulligan, a dobra de cartas
 * iguais, o alvo com a fonte e quando a ponte segue sozinha. Cada uma de um defeito achado
 * jogando contra a IA do Forge em 12/10/2026.
 */
public class CardapioTest {
    private static final Cardapio.Acao NADA = () -> true;

    /** A faixa do pickMany da selecao do Forge, cortada como a do escolherVarios. */
    @Test
    public void faixaDaSelecaoCortaNoNumeroDeItens() {
        final Cardapio c = new Cardapio("p", "pickMany");
        assertNull(c.min, "sem faixa ate alguem por");
        c.faixa(1, 3, 5);
        assertEquals(c.min, Integer.valueOf(1));
        assertEquals(c.max, Integer.valueOf(3));
        c.faixa(0, Integer.MAX_VALUE, 4); // "quantos quiser" do Forge: N = os itens que ha
        assertEquals(c.max, Integer.valueOf(4));
        assertEquals(c.min, Integer.valueOf(0));
        c.faixa(6, 9, 4); // piso maior que os itens: cai para o teto
        assertEquals(c.min, Integer.valueOf(4));
        assertEquals(c.max, Integer.valueOf(4));
        c.faixa(-2, -1, 3); // teto negativo = todos (como escolherVarios); piso negativo = 0
        assertEquals(c.max, Integer.valueOf(3));
        assertEquals(c.min, Integer.valueOf(0));
        c.faixa(null, null, 3); // campo do Forge ilegivel: sem faixa, sem numero inventado
        assertNull(c.min);
        assertNull(c.max);
        c.faixa(2, null, 0); // so o piso lido
        assertEquals(c.min, Integer.valueOf(2));
        assertNull(c.max);
    }

    /**
     * Defeito 1: "Ficar com a mao" levava as sete cartas em objects; a mesa tira dos botoes
     * toda opcao que toca carta, e o botao grande (e o Enter) faziam MULLIGAN.
     */
    @Test
    public void mulliganVemSemCartaNasDuasOpcoes() {
        final Cardapio c = Cardapio.mulligan(NADA, NADA);
        assertEquals(c.tipo, "mulligan");
        assertEquals(c.opcoes.size(), 2);
        for (Opcao o : c.opcoes) {
            assertTrue(o.objects().isEmpty(), o.label() + " toca carta: " + o.objects());
            assertTrue(o.players().isEmpty(), o.label() + " toca jogador");
        }
        assertEquals(c.opcoes.get(c.padrao).label(), "Ficar com a mão", "o padrao seguro e ficar");
        assertEquals(c.opcoes.get(1).label(), "Mulligan");
    }

    /**
     * Serum Powder na mao: o Forge oferece clicar nela durante o mulligan (exila a mao e compra
     * outra); a mesa so tinha Ficar/Mulligan. A opcao toca a carta, para o clique na mao responder.
     */
    @Test
    public void mulliganComSerumPowderOfereceUsarACarta() {
        final Cardapio c = Cardapio.mulligan(NADA, NADA, java.util.Map.of(77L, NADA), () -> true);
        assertEquals(c.opcoes.size(), 3);
        assertEquals(c.opcoes.get(c.padrao).label(), "Ficar com a mão", "o padrao seguro continua ficar");
        assertEquals(c.opcoes.get(2).label(), "Usar Serum Powder (exila a mão e compra outra)");
        assertEquals(c.opcoes.get(2).objects(), List.of(77L));
    }

    /**
     * A troca da Serum Powder (exilar a mao e comprar outra) roda na thread do jogo, depois do
     * clique voltar. Sem esperar por ela, o laco remontava o mulligan com a mao no meio da troca.
     */
    @Test
    public void serumPowderSoAssentaQuandoATrocaDaMaoTermina() {
        final java.util.function.BooleanSupplier trocou = () -> false;
        final Cardapio c = Cardapio.mulligan(NADA, NADA, java.util.Map.of(77L, NADA, 78L, NADA), trocou);
        assertEquals(c.assentaQuando.get(2), trocou);
        assertEquals(c.assentaQuando.get(3), trocou);
        assertNull(c.assentaQuando.get(0), "ficar e sincrono");
        assertNull(c.assentaQuando.get(1), "mulligan e sincrono");
    }

    /** Defeito 4: "Jogar Mountain" acendia uma Mountain so; a dobra une as cartas em objects. */
    @Test
    public void cartasIguaisDobramNumaOpcaoComTodosOsObjetos() {
        final Cardapio c = new Cardapio("Sua vez de agir", "priority");
        c.add("Passar", NADA);
        assertEquals(c.addDobrando("Jogar Mountain", 48, NADA), 1);
        assertEquals(c.addDobrando("Conjurar Shock", 24, NADA), 2);
        assertEquals(c.addDobrando("Jogar Mountain", 49, NADA), 1, "a segunda Mountain dobra na primeira");
        assertEquals(c.addDobrando("Jogar Mountain", 50, NADA), 1);
        assertEquals(c.addDobrando("Jogar Mountain", 48, NADA), 1, "id repetido nao duplica");
        assertEquals(c.opcoes.size(), 3);
        assertEquals(c.opcoes.get(1).objects(), List.of(48L, 49L, 50L));
        assertEquals(c.opcoes.get(1).index(), 1, "o indice e o da primeira: a resposta joga ela");
        assertEquals(c.opcoes.get(2).objects(), List.of(24L));
        assertEquals(c.acoes.size(), c.opcoes.size(), "opcao e acao andam juntas por indice");
    }

    /**
     * Defeito 2: alvo de jogador vinha com objects vazio e virava o botao grande ("Alvo: voce").
     * No formato do MTGPRO a fonte vai primeiro em objects e o jogador em players.
     */
    @Test
    public void alvoLevaAFontePrimeiroComoNoMtgpro() {
        final Cardapio c = new Cardapio("Escolha qualquer alvo para Shock", "targets");
        c.addAlvo(24L, null, 0, "Alvo: Você", NADA);
        c.addAlvo(24L, null, 1, "Alvo: Forge IA", NADA);
        c.addAlvo(24L, 81L, null, "Alvo: Llanowar Elves", NADA);
        c.add("Cancelar", NADA);
        assertEquals(c.opcoes.get(0).objects(), List.of(24L));
        assertEquals(c.opcoes.get(0).players(), List.of(0));
        assertEquals(c.opcoes.get(1).players(), List.of(1));
        assertEquals(c.opcoes.get(2).objects(), List.of(24L, 81L));
        assertTrue(c.opcoes.get(2).players().isEmpty());
        // So o Cancelar fica sem carta e sem jogador: e o unico candidato a botao da mesa.
        final long semAlvo = c.opcoes.stream().filter(o -> o.objects().isEmpty() && o.players().isEmpty()).count();
        assertEquals(semAlvo, 1);
    }

    /** Bordas do alvo: sem fonte conhecida e a fonte mirando ela mesma. */
    @Test
    public void alvoSemFonteOuNaPropriaFonte() {
        final Cardapio c = new Cardapio("p", "targets");
        c.addAlvo(null, 81L, null, "Alvo: Llanowar Elves", NADA);
        c.addAlvo(null, null, 1, "Alvo: Forge IA", NADA);
        c.addAlvo(70L, 70L, null, "Alvo: Prodigal Pyromancer", NADA);
        assertEquals(c.opcoes.get(0).objects(), List.of(81L));
        assertTrue(c.opcoes.get(1).objects().isEmpty());
        assertEquals(c.opcoes.get(1).players(), List.of(1));
        assertEquals(c.opcoes.get(2).objects(), List.of(70L), "fonte e alvo iguais: um id so");
    }

    /** Defeito 3: com uma opcao so a ponte segue sozinha, menos no passo com parada armada. */
    @Test
    public void umaOpcaoSoSegueSozinhaMenosComParadaArmada() {
        final Cardapio passar = new Cardapio("Sua vez de agir", "priority");
        passar.add("Passar", NADA);
        assertTrue(Cardapio.seguirSozinho(passar, false));
        assertFalse(Cardapio.seguirSozinho(passar, true), "parada armada: pergunta mesmo so com Passar");

        final Cardapio jogar = new Cardapio("Sua vez de agir", "priority");
        jogar.add("Passar", NADA);
        jogar.addDobrando("Jogar Mountain", 48, NADA);
        assertFalse(Cardapio.seguirSozinho(jogar, false), "ha o que fazer alem de passar");

        // Borda: cardapio vazio nao e pergunta (a GuiPonte espera o Input mudar).
        assertTrue(Cardapio.seguirSozinho(new Cardapio("p", "confirm"), false));
    }

    /**
     * A cena da prioridade (a {@code Cena} do human.rs): igual so com o mesmo turno, passo,
     * pilha e cardapio. Jogando, o Forge devolvia a prioridade duas vezes no mesmo passo de
     * dano com um Shock na mao, e a mesa perguntava duas vezes a mesma coisa.
     */
    @Test
    public void cenaSoRepeteComTudoIgual() {
        final Cardapio c = new Cardapio("Sua vez de agir", "priority");
        c.add("Passar", NADA);
        c.addDobrando("Conjurar Shock", 24, NADA);
        final String base = Cardapio.cena(17, Passo.CombatDamage, 0, c);
        assertEquals(Cardapio.cena(17, Passo.CombatDamage, 0, c), base);
        assertFalse(base.equals(Cardapio.cena(17, Passo.CombatDamage, 1, c)), "a pilha mudou: alguem conjurou");
        assertFalse(base.equals(Cardapio.cena(17, Passo.EndCombat, 0, c)), "outro passo");
        assertFalse(base.equals(Cardapio.cena(19, Passo.CombatDamage, 0, c)), "outro turno");
        final Cardapio maisUma = new Cardapio("Sua vez de agir", "priority");
        maisUma.add("Passar", NADA);
        maisUma.addDobrando("Conjurar Shock", 24, NADA);
        maisUma.addDobrando("Conjurar Lightning Bolt", 3, NADA);
        assertFalse(base.equals(Cardapio.cena(17, Passo.CombatDamage, 0, maisUma)), "opcao nova");
        // Borda: passo nulo (antes do primeiro passo) nao quebra.
        assertTrue(Cardapio.cena(0, null, 0, c).startsWith("0|null|0|"));
    }

    @Test
    public void paradasArmamDesarmamERecusamPassoInventado() {
        final Paradas p = new Paradas();
        assertFalse(p.armada(Passo.Upkeep));
        assertTrue(p.aplicar("Upkeep", true));
        assertTrue(p.armada(Passo.Upkeep));
        assertFalse(p.armada(Passo.End), "so o passo armado");
        assertTrue(p.aplicar("Upkeep", false));
        assertFalse(p.armada(Passo.Upkeep));
        // Entrada hostil: nome que nao e passo, vazio e nulo nao derrubam e nao armam nada.
        assertFalse(p.aplicar("Manutencao", true));
        assertFalse(p.aplicar("", true));
        assertFalse(p.aplicar(null, true));
        assertFalse(p.armada(null), "antes do primeiro passo (mulligan) nada esta armado");
    }

    /**
     * Medido jogando em 12/10/2026: o End Step armado nao fazia pergunta nenhuma, porque o
     * auto-pass do Forge (sem acao nenhuma) passava antes de a ponte ver o Input. No passo
     * armado ele desliga; nos outros fica ligado (o padrao do MTGPRO).
     */
    @Test
    public void paradaArmadaDesligaOAutoPasseDoForgeSoNaquelePasso() {
        Fabrica.prepararIdioma(); // PhaseType le o rotulo no Localizer ao carregar
        final Paradas p = new Paradas();
        assertEquals(p.autoPasseDoForge(forge.game.phase.PhaseType.END_OF_TURN), "true");
        p.aplicar("End", true);
        assertEquals(p.autoPasseDoForge(forge.game.phase.PhaseType.END_OF_TURN), "false");
        assertEquals(p.autoPasseDoForge(forge.game.phase.PhaseType.UPKEEP), "true", "so o passo armado");
        assertEquals(p.autoPasseDoForge(null), "true", "sem fase (mulligan): o padrao");
        p.aplicar("End", false);
        assertEquals(p.autoPasseDoForge(forge.game.phase.PhaseType.END_OF_TURN), "true");
    }
}

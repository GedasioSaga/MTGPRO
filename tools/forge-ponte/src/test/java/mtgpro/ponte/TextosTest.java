package mtgpro.ponte;

import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertFalse;

/**
 * Defeito 5: a pergunta misturava portugues e ingles ("Mogg Fanatico ... Select any target").
 * Com o Forge em en-US, o portugues e da ponte; linha desconhecida sai em ingles, inteira.
 */
public class TextosTest {

    @Test
    public void linhasConhecidasViramPortugues() {
        assertEquals(Textos.traduzir("Você (Vermelho), you have won the coin toss.\n\nWould you like to play or draw?"),
                "Você (Vermelho), você ganhou no cara ou coroa.\nVocê quer jogar primeiro ou comprar?");
        assertEquals(Textos.traduzir("Careful Study (15)\n\nDiscard 2 card(s)"), "Careful Study (15)\nDescartar 2 carta(s)");
        assertEquals(Textos.traduzir("Choose X for Blaze"), "Escolha X para Blaze");
        assertEquals(Textos.traduzir("Você (Izzet) activated Izzet Charm - Choose a mode"),
                "Você (Izzet) ativou Izzet Charm — escolha um modo");
        assertEquals(Textos.traduzir("Put Mountain on the top or bottom of your library?"),
                "Colocar Mountain no topo ou no fundo do grimório?");
        assertEquals(Textos.traduzir("Do you want to shuffle the library?"), "Quer embaralhar o grimório?");
        assertEquals(Textos.traduzir("Choose order of cards to put into the library"),
                "Escolha a ordem das cartas que vão para o grimório");
    }

    @Test
    public void alvoNoCemiterioViraPortugues() {
        // Reanimate, jogando em 01/12/2026: o corpo da pergunta saiu em ingles.
        assertEquals(Textos.traduzir("Choose target creature card in a graveyard"),
                "Escolha a carta de criatura alvo num cemitério");
        assertEquals(Textos.traduzir("Select target creature card in your graveyard"),
                "Escolha a carta de criatura alvo no seu cemitério");
        assertEquals(Textos.traduzir("Choose target creature card in an opponent's graveyard"),
                "Escolha a carta de criatura alvo no cemitério de um oponente");
        assertEquals(Textos.traduzir("Select target card in a graveyard"), "Escolha a carta alvo num cemitério");
    }

    @Test
    public void convocarEImprovisarViramPortugues() {
        // InputSelectCardsForConvokeOrImprovise.getMessage (achado CONVOCAR, 04/12/2026).
        assertEquals(Textos.traduzir("Choose artifact to tap for Improvise.\nRemaining mana cost is {3}{U}{R}"),
                "Escolha os artefatos a virar para Improvisar.\nCusto de mana que falta: {3}{U}{R}");
        assertEquals(Textos.traduzir("Choose creature to tap for Convoke.\nRemaining mana cost is {4}{W}"),
                "Escolha as criaturas a virar para Convocar.\nCusto de mana que falta: {4}{W}");
    }

    @Test
    public void linhaDesconhecidaSaiEmInglesInteira() {
        assertEquals(Textos.traduzir("Exile target nonland permanent until Banisher Priest leaves."),
                "Exile target nonland permanent until Banisher Priest leaves.");
        // Bordas: nulo, vazio e so espaco viram "", e \r do Windows some.
        assertEquals(Textos.traduzir(null), "");
        assertEquals(Textos.traduzir("   \n  "), "");
        assertEquals(Textos.traduzir("Choose card order\r\n"), "Escolha a ordem das cartas");
    }

    @Test
    public void alvoTraduzAInstrucaoESoltaODescritivoDaCarta() {
        final String doForge = "Shock (24) - Shock deals 2 damage to any target.\n\nSelect any target";
        assertEquals(Textos.alvo("Shock", doForge), "Escolha qualquer alvo para Shock");
        assertFalse(Textos.alvo("Shock", doForge).contains("deals"), "o texto da carta em ingles fica de fora");
        assertEquals(Textos.alvo("Lava Axe", "Lava Axe (11) - x\n\nSelect target player or planeswalker"),
                "Escolha o jogador ou planeswalker alvo para Lava Axe");
        // Instrucao desconhecida: em ingles, inteira, sem portugues pendurado.
        assertEquals(Textos.alvo("Naturalize", "Naturalize (3) - x\n\nSelect target artifact or enchantment"),
                "Select target artifact or enchantment");
        // Segunda parte da Rabid Bite: depois da instrucao vem "Parent Targeted:[...]" — a
        // ultima linha nao e a instrucao (achado no roteiro de 12/10/2026).
        assertEquals(Textos.alvo("Rabid Bite", "Rabid Bite (40) - Rabid Bite deals damage.\n\n"
                + "Select target creature you don't control\nParent Targeted:[Runeclaw Bear (67)]"),
                "Escolha a criatura alvo que você não controla para Rabid Bite");
        // Alvo multiplo: os ja marcados e quantos ainda cabem.
        assertEquals(Textos.alvo("Arc Lightning", "Arc Lightning (9) - x\n\nSelect any target\nTargeted: \nGrizzly Bears (5)\n"
                + "(2 more can be targeted)"), "Escolha qualquer alvo para Arc Lightning (cabem mais 2)");
        // Sem o detalhe da carta: "Carta - Select ..." numa linha so.
        assertEquals(Textos.alvo("Shock", "Shock (24) - Select any target"), "Escolha qualquer alvo para Shock");
        // Instrucao propria do script (TgtPrompt sem "Select"): a linha depois do texto da carta.
        assertEquals(Textos.alvo("X", "X (1) - texto\n\nChoose a creature to sacrifice\nParent Targeted:[Y (2)]"),
                "Choose a creature to sacrifice");
        // Bordas: sem prompt, sem carta.
        assertEquals(Textos.alvo("Shock", null), "Escolha o alvo de Shock");
        assertEquals(Textos.alvo(null, ""), "Escolha o alvo");
        assertEquals(Textos.alvo(null, "Select any target"), "Escolha qualquer alvo");
    }

    @Test
    public void pagamentoDizOCustoEACarta() {
        assertEquals(Textos.pagamento("Shock", "Shock (24) - Shock (24) deals 2 damage to Forge IA (Verde).\n\nPay Mana Cost: {R}"),
                "Pagar {R} para Shock");
        assertEquals(Textos.pagamento(null, "Pay Mana Cost: {3}{R}{R}"), "Pagar {3}{R}{R}");
        // Sem "Pay Mana Cost": o texto do Forge, traduzido no que der.
        assertEquals(Textos.pagamento("Shock", "Choose card order"), "Escolha a ordem das cartas");
        assertEquals(Textos.pagamento("Shock", null), "");
    }

    @Test
    public void vigilanciaDeUmaCartaViraPortugues() {
        // lblPutCardsOnTheTopLibraryOrGraveyard (PlayerControllerHuman.arrangeForSurveil, 1 carta).
        assertEquals(Textos.traduzir("Put Mountain on the top of library or graveyard?"),
                "Colocar Mountain no topo do grimório ou no cemitério?");
    }

    @Test
    public void confirmacaoPerdeOCabecalhoDaCarta() {
        // InputConfirm.showMessage: "Nome (id)" + "\n\n" + pergunta; a carta vai inteira no cards.
        assertEquals(Textos.semCabecalhoDaCarta("Opt (12)\n\nPut Mountain on the top of library or graveyard?", "Opt (12)"),
                "Put Mountain on the top of library or graveyard?");
        // Com a habilidade: "Nome (id) - habilidade" fica so com a habilidade.
        assertEquals(Textos.semCabecalhoDaCarta("Opt (12) - Surveil 1.\n\nDo you want to shuffle the library?", "Opt (12)"),
                "Surveil 1.\n\nDo you want to shuffle the library?");
        // Bordas: a primeira linha e outra coisa, outra carta com id que comeca igual, sem cabecalho, sem prompt.
        assertEquals(Textos.semCabecalhoDaCarta("Do you want to shuffle the library?", "Opt (12)"),
                "Do you want to shuffle the library?");
        assertEquals(Textos.semCabecalhoDaCarta("Opt (123)\n\nPergunta?", "Opt (12)"), "Opt (123)\n\nPergunta?");
        assertEquals(Textos.semCabecalhoDaCarta("Opt (12)\n\nPergunta?", null), "Opt (12)\n\nPergunta?");
        assertEquals(Textos.semCabecalhoDaCarta("Opt (12)\n\nPergunta?", "  "), "Opt (12)\n\nPergunta?");
        assertEquals(Textos.semCabecalhoDaCarta(null, "Opt (12)"), null);
    }

    @Test
    public void botoesDoForgeEmPortugues() {
        assertEquals(Textos.botao("Play"), "Jogar");
        assertEquals(Textos.botao("Draw"), "Comprar");
        assertEquals(Textos.botao("Yes"), "Sim");
        assertEquals(Textos.botao("Cancel"), "Cancelar");
        assertEquals(Textos.botao("Sim"), "Sim", "o que ja e nosso passa igual");
        assertEquals(Textos.botao("Cycle"), "Cycle", "desconhecido sai em ingles");
        assertEquals(Textos.botao(null), null);
    }
}

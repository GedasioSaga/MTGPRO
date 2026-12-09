package mtgpro.ponte;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Os textos que o Forge escreve na pergunta, do ingles para o portugues, do NOSSO lado.
 *
 * <p>Por que aqui e nao no Forge: com o perfil em pt-BR o Forge traduz tambem o NOME das
 * cartas ("Mogg Fanatico"), e o {@code view} da mesa e a arte vem em ingles ("Mogg Fanatic")
 * — a pergunta saia misturando as duas linguas ("Mogg Fanatico ... Select any target").
 * Com o Forge em en-US o nome bate com a mesa, e a frase em volta e traduzida aqui, como o
 * motor MTGPRO faz em {@code human.rs::perguntar}: cada tipo de pergunta conhecido tem a sua
 * frase em portugues, e linha que nao esta na tabela sai em ingles, nunca inventada.
 *
 * <p>Puro: nao toca no Forge, para dar para testar sem subir o {@code FModel}.
 */
final class Textos {
    private Textos() { }

    /** Uma linha conhecida do Forge (en-US): o padrao e a troca, com {@code $1} etc. */
    private record Regra(Pattern padrao, String troca) { }

    private static Regra regra(String padrao, String troca) {
        return new Regra(Pattern.compile(padrao), troca);
    }

    /**
     * As linhas do Forge que aparecem num duelo comum, do {@code res/languages/en-US.properties}
     * (chave ao lado) ou da instrucao de alvo do script da carta ({@code TgtPrompt}). A ordem
     * importa: a primeira que casa vence.
     */
    private static final List<Regra> LINHAS = List.of(
            // lblYouHaveWonTheCoinToss / lblYouLostTheCoinToss / lblWouldYouLiketoPlayorDraw
            regra("^(.+), you have won the coin toss\\.$", "$1, você ganhou no cara ou coroa."),
            regra("^(.+), you have lost the coin toss\\.$", "$1, você perdeu no cara ou coroa."),
            regra("^Would you like to play or draw\\?$", "Você quer jogar primeiro ou comprar?"),
            // lblWhoWouldYouLiketoStartthisGame (mesa de 3-4: quem ganhou o sorteio escolhe quem comeca)
            regra("^Who would you like to start this game\\?( \\(Click on the portrait\\.\\))?$", "Quem começa a partida?"),
            // Commander: CR 903.9a (acao de estado, GameAction.stateBasedAction_Commander) e 903.9b
            // (substituicao do "Commander Effect", Player.createCommanderEffect)
            regra("^(.+): If a commander is in a graveyard or in exile and that card was put into that zone "
                    + "since the last time state-based actions were checked, its owner may put it into the command zone\\.$",
                    "$1 foi para o cemitério ou o exílio: devolver à zona de comando?"),
            regra("^If a commander would be put into its owner's hand or library from anywhere, its owner may put it "
                    + "into the command zone instead\\.$",
                    "Um comandante que iria para a mão ou o grimório do dono pode ir para a zona de comando no lugar."),
            // lblApplyCardReplacementEffectToCardConfirm / lblApplyReplacementEffectOfCardConfirm
            regra("^Apply replacement effect of Commander Effect to (.+)\\?$", "Mandar $1 para a zona de comando?"),
            regra("^Apply replacement effect of (.+) to (.+)\\?$", "Aplicar o efeito de substituição de $1 a $2?"),
            regra("^Apply replacement effect of (.+)\\?$", "Aplicar o efeito de substituição de $1?"),
            // Aviso do Forge sobre o baralho de um bot (Match: cartas marcadas RemAIDeck), que chega
            // ao humano como "revelar"; numa mesa de 4 saia tres vezes em ingles. Pelo "revelar" a
            // frase chega SEM o ":" (a ponte poe ": " e os nomes depois), por isso o ":" e opcional.
            regra("^AI can't play these cards well from (.+?)'s\\s+Deck(?::.*)?$", "A IA do Forge não joga bem estas cartas do baralho de $1"),
            // lblDoyouWantShuffleTheLibrary / lblPutCardOnTopOrBottomLibrary
            regra("^Do you want to shuffle the library\\?$", "Quer embaralhar o grimório?"),
            regra("^Put (.+) on the top or bottom of your library\\?$", "Colocar $1 no topo ou no fundo do grimório?"),
            // lblPutCardsOnTheTopLibraryOrGraveyard (vigiar uma carta: PlayerControllerHuman.arrangeForSurveil)
            regra("^Put (.+) on the top of library or graveyard\\?$", "Colocar $1 no topo do grimório ou no cemitério?"),
            // lblDiscardNCards / lblSelectCardsToDiscardHandDownMaximum
            regra("^Discard (\\d+) card\\(s\\)$", "Descartar $1 carta(s)"),
            regra("^Select (\\d+) card\\(s\\) to discard to bring your hand down to the maximum of (\\d+) cards\\.$",
                    "Descarte $1 carta(s) para ficar com no máximo $2 na mão"),
            // lblSelectUpToNumCardFromPlayerZone ("Select up to 2 cards from your hand")
            regra("^Select up to (\\d+) cards from your hand$", "Escolha até $1 carta(s) da sua mão"),
            // Custo de sacrificar (CostSacrifice; Goblin Grenade: "Select Goblin to sacrifice (1 left)")
            regra("^Select (.+) to sacrifice \\((\\d+) left\\)$", "Escolha $1 para sacrificar (falta(m) $2)"),
            // InputSelectCardsForConvokeOrImprovise.getMessage (Convocar e Improvisar)
            regra("^Choose artifact to tap for Improvise\\.$", "Escolha os artefatos a virar para Improvisar."),
            regra("^Choose creature to tap for Convoke\\.$", "Escolha as criaturas a virar para Convocar."),
            regra("^Remaining mana cost is ([^.]+)$", "Custo de mana que falta: $1"),
            // lblPlayerActivatedCardChooseMode / lblChooseXValueForCard / lblChooseAnnounceForCard / lblHowMany
            regra("^(.+) activated (.+) - Choose a mode$", "$1 ativou $2 — escolha um modo"),
            regra("^Choose a mode$", "Escolha um modo"),
            regra("^(.+) - Choose a Value for X$", "$1 — escolha o valor de X"),
            regra("^Choose (\\S+) for (.+)$", "Escolha $1 para $2"),
            regra("^How many\\?$", "Quantos?"),
            // lblChooseOrderCardsPutIntoLibrary / lblChooseOrderCards
            regra("^Choose order of cards to put into the library$", "Escolha a ordem das cartas que vão para o grimório"),
            regra("^Choose card order$", "Escolha a ordem das cartas"),
            // Fase 3, reordenar: lblChooseOrderCardsPut*, lblSelectOrderForSimultaneousAbilities,
            // lblReorderSimultaneousAbilities, lblChooseDamageOrderFor, lblOrderCosts,
            // lblChooseOrderCopiesCast, lblArrangeCardsToBePutOnTopOfYourLibrary, lblMoveCardstoToporBbottomofLibrary
            regra("^Choose order of cards to put onto the battlefield$", "Escolha a ordem das cartas que entram no campo"),
            regra("^Choose order of cards to put into the graveyard$", "Escolha a ordem das cartas que vão para o cemitério"),
            regra("^Choose order of cards to put into the exile zone$", "Escolha a ordem das cartas que vão para o exílio"),
            regra("^Choose order of copies to cast$", "Escolha a ordem de conjurar as cópias"),
            regra("^Select order for simultaneous abilities$", "Escolha a ordem das habilidades simultâneas"),
            regra("^Reorder simultaneous abilities$", "Reordene as habilidades simultâneas"),
            regra("^Choose Damage Order for (.+)$", "Escolha a ordem de dano de $1"),
            regra("^Order costs$", "Escolha a ordem de pagar os custos"),
            regra("^Arrange cards to be put on top of your library$", "Ordene as cartas que vão para o topo do grimório"),
            regra("^Move cards to top or bottom of library$", "Mande as cartas para o topo ou o fundo do grimório"),
            // Fase 3, pagamento manual: a cor de uma fonte de varias cores (lblChooseManaAbility,
            // lblChooseAColor)
            regra("^Choose a mana ability:?$", "Escolha a habilidade de mana"),
            regra("^Choose a color$", "Escolha uma cor"),
            // lblUseTriggeredAbilityOf / lblWouldYouLikeProceedWithOptionalAbility / lblDoYouWantPlayCard
            regra("^Use triggered ability of (.+)\\?$", "Usar a habilidade desencadeada de $1?"),
            regra("^Would you like to proceed with the optional ability for (.+)\\?$", "Usar a habilidade opcional de $1?"),
            regra("^Do you want to play (.+)\\?$", "Quer jogar $1?"),
            regra("^Do you want to reveal your hand\\?$", "Quer revelar a sua mão?"),
            regra("^Reveal cards to other players\\?$", "Revelar as cartas aos outros jogadores?"),
            // Instrucao de alvo (TgtPrompt do script, "Select " + o que mira)
            regra("^Select any target$", "Escolha qualquer alvo"),
            regra("^Select target creature$", "Escolha a criatura alvo"),
            regra("^Select target player$", "Escolha o jogador alvo"),
            regra("^Select target opponent$", "Escolha o oponente alvo"),
            regra("^Select target player or planeswalker$", "Escolha o jogador ou planeswalker alvo"),
            regra("^Select target creature or planeswalker$", "Escolha a criatura ou planeswalker alvo"),
            regra("^Select target creature or player$", "Escolha a criatura ou jogador alvo"),
            regra("^Select target creature you control$", "Escolha a criatura alvo que você controla"),
            regra("^Select target creature an opponent controls$", "Escolha a criatura alvo de um oponente"),
            regra("^Select target creature you don't control$", "Escolha a criatura alvo que você não controla"),
            regra("^Select target attacking creature$", "Escolha a criatura atacante alvo"),
            regra("^Select target attacking or blocking creature$", "Escolha a criatura atacante ou bloqueadora alvo"),
            regra("^Select target creature with flying$", "Escolha a criatura alvo com voar"),
            regra("^Select target artifact$", "Escolha o artefato alvo"),
            regra("^Select target enchantment$", "Escolha o encantamento alvo"),
            regra("^Select target land$", "Escolha o terreno alvo"),
            regra("^Select target permanent$", "Escolha a permanente alvo"),
            regra("^Select target spell$", "Escolha a mágica alvo"),
            regra("^(?:Select|Choose) target card in (?:a|any) graveyard$", "Escolha a carta alvo num cemitério"),
            regra("^(?:Select|Choose) target card in your graveyard$", "Escolha a carta alvo no seu cemitério"),
            // Reanimate e parentes (relato jogando, 01/12/2026: saiu em ingles).
            regra("^(?:Select|Choose) target creature card in (?:a|any) graveyard$", "Escolha a carta de criatura alvo num cemitério"),
            regra("^(?:Select|Choose) target creature card in your graveyard$", "Escolha a carta de criatura alvo no seu cemitério"),
            regra("^(?:Select|Choose) target creature card in an opponent's graveyard$",
                    "Escolha a carta de criatura alvo no cemitério de um oponente"),
            regra("^Select target artifact, enchantment, or land$", "Escolha o artefato, encantamento ou terreno alvo"),
            regra("^Choose another target nonland permanent$", "Escolha outra permanente alvo que não seja terreno"));

    /** Rotulos dos botoes do Forge (lblOK, lblCancel, lblYes...). */
    private static final Map<String, String> BOTOES = Map.ofEntries(
            Map.entry("OK", "OK"),
            Map.entry("Cancel", "Cancelar"),
            Map.entry("Yes", "Sim"),
            Map.entry("No", "Não"),
            Map.entry("Play", "Jogar"),
            Map.entry("Draw", "Comprar"),
            Map.entry("Top", "Topo"),
            Map.entry("Bottom", "Fundo"),
            // Cor de mana de uma fonte de duas cores (InputConfirm com MagicColor.Color::getTranslatedName)
            Map.entry("White", "Branco"),
            Map.entry("Blue", "Azul"),
            Map.entry("Black", "Preto"),
            Map.entry("Red", "Vermelho"),
            Map.entry("Green", "Verde"),
            Map.entry("Colorless", "Incolor"),
            Map.entry("Library", "Grimório"),
            Map.entry("Graveyard", "Cemitério"),
            Map.entry("Done", "Concluir"),
            Map.entry("Auto", "Automático"),
            Map.entry("Keep", "Ficar"),
            Map.entry("Mulligan", "Mulligan"),
            Map.entry("Accept", "Aceitar"),
            Map.entry("Decline", "Recusar"),
            Map.entry("Continue", "Continuar"));

    // -----------------------------------------------------------------------
    // Fase 3: dividir, reordenar, pagar com o modo manual
    // -----------------------------------------------------------------------

    /** O que a posicao 1 de uma ordem significa ({@code top} do {@code order} do Forge, en-US). */
    private static final Map<String, String> LEGENDAS = Map.ofEntries(
            Map.entry("Closest to top", "Mais perto do topo"),
            Map.entry("Closest to bottom", "Mais perto do fundo"),
            Map.entry("Resolve first", "Resolve primeiro"),
            Map.entry("Put first", "Vai primeiro"),
            Map.entry("Damaged First", "Recebe dano primeiro"),
            Map.entry("Pay first", "Paga primeiro"),
            Map.entry("Top of Library", "Topo do grimório"));

    /** O que se divide no {@code assignGenericAmount} (lblDamage, lblCounters, lblShield, lblMana em minusculas). */
    private static final Map<String, String> UNIDADES = Map.ofEntries(
            Map.entry("damage", "dano"),
            Map.entry("counters", "marcadores"),
            Map.entry("shield", "prevenção"),
            Map.entry("mana", "mana"));

    /** Nome da cor pela letra do simbolo (W, U, B, R, G, C). */
    private static final Map<String, String> CORES = Map.ofEntries(
            Map.entry("W", "Branco"),
            Map.entry("U", "Azul"),
            Map.entry("B", "Preto"),
            Map.entry("R", "Vermelho"),
            Map.entry("G", "Verde"),
            Map.entry("C", "Incolor"));

    /** Legenda da posicao 1 em portugues; desconhecida volta igual, nula vira "Primeiro". */
    static String legenda(String topDoForge) {
        if (topDoForge == null || topDoForge.isBlank()) {
            return "Primeiro";
        }
        return LEGENDAS.getOrDefault(topDoForge.trim(), topDoForge.trim());
    }

    /** A unidade da divisao em portugues; desconhecida volta igual (minuscula). */
    static String unidade(String rotuloDoForge) {
        if (rotuloDoForge == null || rotuloDoForge.isBlank()) {
            return "quantia";
        }
        final String r = rotuloDoForge.trim().toLowerCase(java.util.Locale.ROOT);
        return UNIDADES.getOrDefault(r, r);
    }

    /**
     * A pergunta de dividir: "Divida 3 de dano de Arc Lightning entre os alvos". Dano e prevencao
     * levam "de"; marcadores e mana nao ("Divida 2 marcadores").
     */
    static String fraseDaDivisao(int total, String unidade, String fonte) {
        final boolean comDe = "dano".equals(unidade) || "prevenção".equals(unidade) || "quantia".equals(unidade);
        final String deFonte = fonte == null || fonte.isBlank() ? "" : " de " + fonte;
        return "Divida " + total + (comDe ? " de " : " ") + unidade + deFonte + " entre os alvos";
    }

    /** Uma cor de mana na tela: o simbolo e o nome ("{R} Vermelho"). Letra desconhecida: so o simbolo. */
    static String cor(String letra) {
        final String l = letra == null ? "" : letra.trim().toUpperCase(java.util.Locale.ROOT);
        final String nome = CORES.get(l);
        return nome == null ? "{" + l + "}" : "{" + l + "} " + nome;
    }

    /** "Pay Mana Cost: {R}" (lblPayManaCost), a ultima linha do prompt de pagamento. */
    private static final Pattern CUSTO = Pattern.compile("Pay Mana Cost:\\s*(\\S.*)$");

    /**
     * Cada linha do texto do Forge traduzida quando a tabela a conhece; as outras ficam como
     * vieram. Linhas em branco somem e o resultado vem aparado: a tela nao precisa do
     * espacamento que o dialogo do Forge desenhava.
     */
    static String traduzir(String texto) {
        if (texto == null || texto.isBlank()) {
            return "";
        }
        final List<String> saida = new ArrayList<>();
        for (String linha : texto.replace("\r", "").split("\n")) {
            final String l = linha.trim();
            if (!l.isEmpty()) {
                saida.add(linha(l));
            }
        }
        return String.join("\n", saida);
    }

    /**
     * O prompt do {@code InputConfirm} sem a linha "Nome (id)" que o Forge poe em cima
     * ({@code CardView.toString()}): a carta ja vai inteira no {@code cards} do {@code ask}, e o
     * cabecalho repetia o nome com o id interno. "Nome (id) - habilidade" fica so com a habilidade.
     * {@code cabecalho} nulo/vazio ou primeira linha que nao e ele: o prompt volta igual.
     */
    static String semCabecalhoDaCarta(String prompt, String cabecalho) {
        if (prompt == null || cabecalho == null || cabecalho.isBlank()) {
            return prompt;
        }
        final List<String> linhas = new ArrayList<>(List.of(prompt.split("\n", -1)));
        for (int i = 0; i < linhas.size(); i++) {
            final String l = linhas.get(i).trim();
            if (l.isEmpty()) {
                continue;
            }
            final String resto = l.startsWith(cabecalho) ? l.substring(cabecalho.length()) : null;
            if (resto == null || !(resto.isEmpty() || resto.startsWith(" - "))) {
                return prompt;
            }
            if (resto.isEmpty()) {
                linhas.remove(i);
            } else {
                linhas.set(i, resto.substring(" - ".length()).trim());
            }
            return String.join("\n", linhas).strip();
        }
        return prompt;
    }

    /** Uma linha so; desconhecida volta igual. */
    static String linha(String l) {
        for (Regra r : LINHAS) {
            final Matcher m = r.padrao().matcher(l);
            if (m.matches()) {
                return m.replaceFirst(r.troca());
            }
        }
        return l;
    }

    /**
     * A pergunta e "mandar o comandante para a zona de comando?" (CR 903.9a/b), no texto original
     * do Forge (en-US). Nela o padrao seguro e o Sim: o Nao perde o comandante.
     */
    static boolean perguntaDeZonaDeComando(String promptDoForge) {
        if (promptDoForge == null) {
            return false;
        }
        return promptDoForge.contains("may put it into the command zone")
                || promptDoForge.contains("Apply replacement effect of Commander Effect");
    }

    /** Rotulo de botao do Forge; desconhecido volta igual. */
    static String botao(String rotulo) {
        if (rotulo == null) {
            return null;
        }
        return BOTOES.getOrDefault(rotulo.trim(), rotulo);
    }

    /**
     * A pergunta de alvo: a instrucao do Forge (a ultima linha, "Select any target") traduzida,
     * com o nome da carta. A primeira parte do prompt do Forge ("Shock (24) - Shock deals 2
     * damage to any target.") e o texto da carta, que a mesa ja mostra — fica de fora.
     */
    static String alvo(String nomeDaCarta, String promptDoForge) {
        final String instrucao = instrucaoDeAlvo(promptDoForge);
        final String traduzida = linha(instrucao);
        final String nome = nomeDaCarta == null || nomeDaCarta.isBlank() ? null : nomeDaCarta;
        final String mais = maisAlvos(promptDoForge);
        if (instrucao.isEmpty()) {
            return (nome == null ? "Escolha o alvo" : "Escolha o alvo de " + nome) + mais;
        }
        if (traduzida.equals(instrucao)) {
            return instrucao; // desconhecida: sai em ingles, inteira
        }
        return (nome == null ? traduzida : traduzida + " para " + nome) + mais;
    }

    /** "(2 more can be targeted)": a mesa de alvo multiplo diz quantos ainda cabem. */
    private static final Pattern MAIS_ALVOS = Pattern.compile("^\\((\\d+) more can be targeted\\)$");

    /**
     * A instrucao de alvo dentro do texto do {@code InputSelectTargets}: "Carta (id) - texto da
     * carta", linha em branco, a instrucao ({@code getVTSelection}, quase sempre "Select ..."),
     * e depois os acompanhamentos — "Targeted:" com os alvos ja marcados, "Parent Targeted:[...]"
     * (o alvo da parte anterior da magica, como o da Rabid Bite) e "(N more can be targeted)".
     * Pegar a ULTIMA linha trazia "Parent Targeted:[Runeclaw Bear (67)]" para a tela.
     */
    static String instrucaoDeAlvo(String promptDoForge) {
        final List<String> linhas = new ArrayList<>();
        if (promptDoForge != null) {
            for (String l : promptDoForge.replace("\r", "").split("\n")) {
                if (!l.isBlank()) {
                    linhas.add(l.trim());
                }
            }
        }
        for (String l : linhas) {
            final int i = l.indexOf("Select ");
            if (i == 0 || (i > 0 && l.startsWith(" - ", i - 3))) {
                return l.substring(i); // "Select ..." sozinha, ou "Carta - Select ..." sem o detalhe
            }
        }
        if (linhas.size() >= 2) {
            return linhas.get(1); // instrucao propria do script (TgtPrompt), depois do texto da carta
        }
        return linhas.isEmpty() ? "" : linhas.get(0);
    }

    private static String maisAlvos(String promptDoForge) {
        if (promptDoForge == null) {
            return "";
        }
        for (String l : promptDoForge.replace("\r", "").split("\n")) {
            final Matcher m = MAIS_ALVOS.matcher(l.trim());
            if (m.matches()) {
                return " (cabem mais " + m.group(1) + ")";
            }
        }
        return "";
    }

    /** A pergunta de pagamento: "Pagar {R} para Shock". Sem o custo no texto, o texto do Forge. */
    static String pagamento(String nomeDaCarta, String promptDoForge) {
        final Matcher m = CUSTO.matcher(ultimaLinha(promptDoForge));
        if (!m.find()) {
            return traduzir(promptDoForge);
        }
        final String custo = m.group(1).trim();
        return nomeDaCarta == null || nomeDaCarta.isBlank() ? "Pagar " + custo : "Pagar " + custo + " para " + nomeDaCarta;
    }

    /** Por que uma criatura com habilidade de mana nao paga agora (CR 302.6). */
    static final String MOTIVO_ENJOO = "entrou neste turno (enjoo de invocação) e ainda não pode virar";

    /**
     * O que vai no fim da pergunta de pagamento quando ha fonte que nao paga agora: a mesa de hoje
     * mostra o prompt, e o campo {@code unavailable} do detalhe ainda nao chega a ela. Vazio sem
     * fonte indisponivel ("Pagar {R} para Shock" continua igual).
     */
    static String fontesIndisponiveis(List<mtgpro.ponte.modelo.Pagamento.Indisponivel> fontes) {
        if (fontes.isEmpty()) {
            return "";
        }
        final List<String> partes = new ArrayList<>();
        for (mtgpro.ponte.modelo.Pagamento.Indisponivel f : fontes) {
            partes.add(f.label() + " " + f.reason());
        }
        return " (não paga: " + String.join("; ", partes) + ")";
    }

    private static String ultimaLinha(String texto) {
        if (texto == null) {
            return "";
        }
        final String[] linhas = texto.replace("\r", "").split("\n");
        for (int i = linhas.length - 1; i >= 0; i--) {
            if (!linhas[i].isBlank()) {
                return linhas[i].trim();
            }
        }
        return "";
    }
}

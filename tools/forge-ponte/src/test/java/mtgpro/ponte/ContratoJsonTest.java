package mtgpro.ponte;

import com.google.gson.Gson;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import forge.game.player.GameLossReason;
import mtgpro.ponte.modelo.CartaVisao;
import mtgpro.ponte.modelo.Defensor;
import mtgpro.ponte.modelo.Evento;
import mtgpro.ponte.modelo.FaceVisao;
import mtgpro.ponte.modelo.ItemPilhaVisao;
import mtgpro.ponte.modelo.JogadorVisao;
import mtgpro.ponte.modelo.Par;
import mtgpro.ponte.modelo.Passo;
import mtgpro.ponte.modelo.Quadro;
import mtgpro.ponte.modelo.Resultado;
import mtgpro.ponte.modelo.Resumo;
import mtgpro.ponte.modelo.Visao;
import mtgpro.ponte.modelo.Zona;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;
import java.util.stream.Collectors;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertTrue;

/**
 * Fixtures de contrato em {@code src/test/resources/contrato/}: o JSON exato que a ponte
 * escreve para cada tipo de linha. O lado Rust reusa esses arquivos num teste que
 * desserializa cada um nos tipos de {@code mtg_core::view} — se um dos dois lados mudar
 * nome de campo ou formato de enum, um dos testes quebra.
 *
 * <p>Regravar depois de mudanca intencional:
 * {@code mvn test -Dtest=ContratoJsonTest -Dcontrato.regravar=true}.
 */
public class ContratoJsonTest {
    private static final Path PASTA = Path.of("src", "test", "resources", "contrato");
    private static final boolean REGRAVAR = Boolean.getBoolean("contrato.regravar");
    private static final Gson BONITO = Json.gson().newBuilder().setPrettyPrinting().create();

    @DataProvider
    public Object[][] quadros() {
        return new Object[][] {
            {"quadro-ready.json", new Quadro.Ready("3a025afacf8f1c522ea528ff9bdeaf6e8324abfe",
                    "3a025afacf8f1c522ea528ff9bdeaf6e8324abfe", 33563, 5235, "17.0.12", 768, "0.1.0")},
            {"quadro-init.json", new Quadro.Init(List.of("Vermelho Ágil", "Verde Robusto"), visaoDeExemplo())},
            {"quadro-events.json", new Quadro.Events(todosOsEventos(), visaoDeExemplo())},
            {"quadro-done-vitoria.json", new Quadro.Done(Resultado.vencedor(1), 32, 7016, 1, "Verde Robusto", "ok")},
            {"quadro-done-empate.json", new Quadro.Done(Resultado.EMPATE, 40, 600000, 7, null, "prazo")},
            {"quadro-done-resumo.json", new Quadro.Done(Resultado.vencedor(2), 27, 41250, 5, "Forge", "ok", resumoDeExemplo())},
            {"quadro-error.json", new Quadro.Erro("falta --assets <pasta forge-gui do clone do Forge>")},
        };
    }

    @Test(dataProvider = "quadros")
    public void quadroBateComOFixture(String arquivo, Object quadro) throws IOException {
        final JsonElement gerado = BONITO.toJsonTree(quadro);
        final Path alvo = PASTA.resolve(arquivo);
        if (REGRAVAR) {
            Files.createDirectories(PASTA);
            Files.writeString(alvo, BONITO.toJson(gerado) + "\n", StandardCharsets.UTF_8);
        }
        final JsonElement fixture = JsonParser.parseString(Files.readString(alvo, StandardCharsets.UTF_8));
        assertEquals(gerado, fixture, "o JSON de " + arquivo + " mudou; se foi de proposito, regrave");
        // A linha do fio e a forma compacta do mesmo JSON, sem quebra de linha dentro.
        assertTrue(!Json.linha(quadro).contains("\n"));
        assertEquals(JsonParser.parseString(Json.linha(quadro)), fixture);
    }

    @Test(dependsOnMethods = "quadroBateComOFixture")
    public void fixtureDeEventosCobreAsVinteEQuatroVariantes() throws IOException {
        final Set<String> variantes = Arrays.stream(Evento.class.getPermittedSubclasses())
                .map(c -> Character.toLowerCase(c.getSimpleName().charAt(0)) + c.getSimpleName().substring(1))
                .collect(Collectors.toCollection(TreeSet::new));
        assertEquals(variantes.size(), 24);
        final JsonObject q = JsonParser.parseString(
                Files.readString(PASTA.resolve("quadro-events.json"), StandardCharsets.UTF_8)).getAsJsonObject();
        final Set<String> noFixture = new HashSet<>();
        q.getAsJsonArray("events").forEach(e -> noFixture.add(e.getAsJsonObject().get("type").getAsString()));
        assertEquals(new TreeSet<>(noFixture), variantes);
    }

    /**
     * Trechos reais do {@code --selftest} (ready, init, alguns events, done), recortados de
     * {@code --seed 1 --observador espectador} e {@code --seed 3 --observador 0}. Regerar: ver README.
     */
    @Test
    public void trechosReaisDoAutotesteSaoLinhasValidas() throws IOException {
        final Set<String> variantes = Arrays.stream(Evento.class.getPermittedSubclasses())
                .map(c -> Character.toLowerCase(c.getSimpleName().charAt(0)) + c.getSimpleName().substring(1))
                .collect(Collectors.toSet());
        for (String arquivo : List.of("autoteste-seed1-espectador.jsonl", "autoteste-seed3-assento0.jsonl",
                "commander-mesa4-trecho.jsonl")) {
            final List<String> linhas = Files.readAllLines(PASTA.resolve(arquivo), StandardCharsets.UTF_8);
            assertEquals(JsonParser.parseString(linhas.get(0)).getAsJsonObject().get("type").getAsString(), "ready");
            assertEquals(JsonParser.parseString(linhas.get(linhas.size() - 1)).getAsJsonObject().get("type").getAsString(), "done");
            for (String l : linhas) {
                final JsonObject q = JsonParser.parseString(l).getAsJsonObject();
                if (q.has("events")) {
                    q.getAsJsonArray("events").forEach(e ->
                            assertTrue(variantes.contains(e.getAsJsonObject().get("type").getAsString()), arquivo + ": " + e));
                }
                if (q.has("view") && arquivo.contains("espectador")) {
                    q.getAsJsonObject("view").getAsJsonArray("cards").forEach(c -> {
                        final JsonObject carta = c.getAsJsonObject();
                        if ("Hand".equals(carta.get("zone").getAsString())) {
                            assertTrue(carta.get("name").isJsonNull(), "espectador viu carta na mao: " + carta);
                        }
                    });
                }
            }
        }
    }

    /**
     * Trecho real de Commander de 4 (Fase 4; humano no assento 1, roteiro
     * {@code roteiros/commander-humano-x-3-ia.jsonl}): 4 jogadores no view do inicio ao fim, vida
     * 40, o comandante de cada um na zona de comando, imposto em mana (par), {@code PlayerLost} no
     * meio da partida com o assento riscado ({@code hasLost}) e redacao da mao alheia.
     */
    @Test
    public void trechoRealDeCommanderDeQuatro() throws IOException {
        final List<String> linhas = Files.readAllLines(PASTA.resolve("commander-mesa4-trecho.jsonl"), StandardCharsets.UTF_8);
        boolean viuEliminado = false;
        boolean viuImposto = false;
        boolean viuVolta = false;
        for (String l : linhas) {
            final JsonObject q = JsonParser.parseString(l).getAsJsonObject();
            if (!q.has("view")) {
                continue;
            }
            final JsonObject v = q.getAsJsonObject("view");
            assertEquals(v.getAsJsonArray("players").size(), 4, l.substring(0, 40));
            assertEquals(v.getAsJsonArray("command").size(), 4);
            for (var c : v.getAsJsonArray("cards")) {
                final JsonObject carta = c.getAsJsonObject();
                if ("Hand".equals(carta.get("zone").getAsString()) && carta.get("owner").getAsInt() != 1) {
                    assertTrue(carta.get("name").isJsonNull(), "o humano (assento 1) viu a mao de outro: " + carta);
                }
                if (carta.get("isCommander").getAsBoolean()) {
                    final int imposto = carta.get("commanderTax").getAsInt();
                    assertEquals(imposto % 2, 0, "imposto e mana, {2} por lancamento: " + carta);
                    viuImposto |= imposto > 0;
                }
            }
            if (q.has("events")) {
                for (var e : q.getAsJsonArray("events")) {
                    final JsonObject ev = e.getAsJsonObject();
                    viuVolta |= "cardMoved".equals(ev.get("type").getAsString()) && "Command".equals(ev.get("to").getAsString());
                    if ("playerLost".equals(ev.get("type").getAsString())) {
                        final int a = ev.get("player").getAsInt();
                        assertTrue(v.getAsJsonArray("players").get(a).getAsJsonObject().get("hasLost").getAsBoolean());
                        viuEliminado |= v.get("outcome").isJsonPrimitive(); // "InProgress": a partida segue
                    }
                }
            }
        }
        final JsonObject init = JsonParser.parseString(linhas.get(1)).getAsJsonObject();
        init.getAsJsonObject("view").getAsJsonArray("players")
                .forEach(p -> assertEquals(p.getAsJsonObject().get("life").getAsInt(), 40));
        assertTrue(viuEliminado, "sem PlayerLost no meio da partida");
        assertTrue(viuImposto, "sem comandante com imposto");
        assertTrue(viuVolta, "sem comandante voltando a zona de comando");
    }

    @Test
    public void formasDoSerde() {
        assertEquals(Json.linha(Defensor.jogador(1)), "{\"Player\":1}");
        assertEquals(Json.linha(Defensor.planeswalker(40)), "{\"Planeswalker\":40}");
        assertEquals(Json.linha(Defensor.batalha(41)), "{\"Battle\":41}");
        assertEquals(Json.linha(Resultado.EM_ANDAMENTO), "\"Ongoing\"");
        assertEquals(Json.linha(Resultado.EMPATE), "\"Draw\"");
        assertEquals(Json.linha(Resultado.vencedor(0)), "{\"Winner\":0}");
        assertEquals(Json.linha(Par.de("+1/+1", 2)), "[\"+1/+1\",2]");
        assertEquals(Json.linha(new Evento.TurnStart(3, 1)), "{\"type\":\"turnStart\",\"turn\":3,\"player\":1}");
        assertEquals(Json.linha(new Evento.DamageToPlayer(Tradutor.OBJETO_NENHUM, 1, 4)),
                "{\"type\":\"damageToPlayer\",\"source\":4294967295,\"player\":1,\"amount\":4}");
        assertEquals(Json.linha(new Evento.Log("Não — ação")), "{\"type\":\"log\",\"text\":\"Não — ação\"}");
    }

    // -----------------------------------------------------------------------

    /** Um evento de cada variante, com valores que exercitam cada forma de campo. */
    static List<Evento> todosOsEventos() {
        return List.of(
                new Evento.TurnStart(3, 1),
                new Evento.StepChange(Passo.DeclareAttackers, Passo.DeclareAttackers.rotulo()),
                new Evento.CardMoved(12, Zona.Library, Zona.Hand, 0, false),
                new Evento.CardDrawn(12, 0),
                new Evento.SpellCast(20, 0, List.of(31L)),
                new Evento.SpellResolved(20),
                new Evento.SpellCountered(21),
                new Evento.AbilityTriggered(30, "Quando Kitchen Finks entra no campo de batalha, você ganha 2 de vida."),
                new Evento.Tapped(30),
                new Evento.Untapped(30),
                new Evento.AttackersDeclared(List.of(Par.de(30L, Defensor.jogador(1)), Par.de(32L, Defensor.planeswalker(40)))),
                new Evento.BlockersDeclared(List.of(Par.de(30L, List.of(31L, 33L)))),
                new Evento.DamageDealt(31, 30, 2, true),
                new Evento.DamageToPlayer(Tradutor.OBJETO_NENHUM, 1, 3),
                new Evento.LifeChanged(1, -3, 17),
                new Evento.PoisonChanged(1, 2, 4),
                new Evento.CountersChanged(30, "+1/+1", 1),
                new Evento.TokenCreated(50, 0),
                new Evento.Died(31),
                new Evento.Destroyed(33),
                new Evento.Exiled(21),
                new Evento.PlayerLost(1, "vida chegou a zero"),
                new Evento.GameOver(Resultado.vencedor(0)),
                new Evento.Log("Verde Robusto embaralhou o grimório"));
    }

    /**
     * Uma mesa de duelo do ponto de vista do assento 0, com uma carta de cada situacao:
     * atacante, bloqueador, planeswalker, face para baixo, mao propria, mao alheia (oculta),
     * cemiterio, exilio, comandante na zona de comando, magica e habilidade na pilha.
     */
    static Visao visaoDeExemplo() {
        final Visao v = new Visao();
        v.abrirZonas(2);
        v.turn = 7;
        v.definirPasso(Passo.DeclareBlockers);
        v.activePlayer = 0;
        v.priorityPlayer = 1;
        v.outcome = Resultado.EM_ANDAMENTO;
        v.players.add(jogador(0, "Vermelho Ágil", 14, 0, true, false));
        v.players.add(jogador(1, "Verde Robusto", 9, 3, false, true));
        v.players.get(0).manaPool.colored[3] = 2;
        v.players.get(0).manaPool.colorless = 1;
        v.players.get(1).commanderDamage.add(Par.de(60L, 6));
        // Marcadores do jogador: veneno repete o campo antigo, energia so existe aqui.
        v.players.get(1).counters.add(Par.de("Energy", 2));
        v.players.get(1).counters.add(Par.de("Poison", 3));

        final CartaVisao atacante = carta(30, "Kitchen Finks", "{1}{G/W}{G/W}", 3, "Creature — Ouphe", 17, 0, Zona.Battlefield);
        atacante.power = 4;
        atacante.toughness = 3;
        atacante.basePower = null;
        atacante.tapped = true;
        atacante.attacking = Defensor.jogador(1);
        atacante.blockedBy.add(31L);
        atacante.counters.add(Par.de("+1/+1", 1));
        atacante.keywords.add("Persist");
        v.battlefield.get(0).add(30L);

        final CartaVisao bloqueador = carta(31, "Grizzly Bears", "{1}{G}", 2, "Creature — Bear", 16, 1, Zona.Battlefield);
        bloqueador.power = 2;
        bloqueador.toughness = 2;
        bloqueador.damage = 1;
        bloqueador.blocking.add(30L);
        v.battlefield.get(1).add(31L);

        final CartaVisao pw = carta(40, "Chandra Nalaar", "{3}{R}{R}", 5, "Legendary Planeswalker — Chandra", 8, 1, Zona.Battlefield);
        pw.loyalty = 6;
        pw.counters.add(Par.de("Loyalty", 6));
        pw.rarity = "Mythic";
        // Em fase (Teferi's Protection): segue na lista do campo, so a marca muda.
        pw.phasedOut = true;
        v.battlefield.get(1).add(40L);

        final CartaVisao virada = oculta(41, 1, Zona.Battlefield);
        virada.faceDown = true;
        virada.power = 2;
        virada.toughness = 2;
        virada.summoningSick = true;
        v.battlefield.get(1).add(41L);

        // Maldicao do assento 0 presa ao assento 1: sem carta hospedeira, so o jogador.
        final CartaVisao maldicao = carta(42, "Curse of Opulence", "{R}", 1, "Enchantment — Aura Curse", 8, 0, Zona.Battlefield);
        maldicao.enchantedPlayer = 1;
        v.battlefield.get(0).add(42L);

        // Delver transformado: o verso esta para cima, a frente vai em otherFace.
        final CartaVisao transformada = carta(43, "Insectile Aberration", "", 0, "Creature — Human Insect", 2, 0, Zona.Battlefield);
        transformada.power = 3;
        transformada.toughness = 2;
        transformada.keywords.add("Flying");
        transformada.transformed = true;
        transformada.otherFace = face("Delver of Secrets", "{U}", "Creature — Human Wizard", 2, 1, 1);
        v.battlefield.get(0).add(43L);

        // Morph do proprio observador: virado para todos, mas o dono recebe a face real.
        final CartaVisao morph = carta(44, "", "", 0, "Creature", 0, 0, Zona.Battlefield);
        morph.faceDown = true;
        morph.power = 2;
        morph.toughness = 2;
        morph.artKey = null;
        morph.realFace = face("Den Protector", "{1}{G}", "Creature — Human Warrior", 16, 2, 1);
        v.battlefield.get(0).add(44L);

        // Oblivion Ring do assento 1 com o Shock do assento 0 preso embaixo.
        final CartaVisao anel = carta(45, "Oblivion Ring", "{2}{W}", 3, "Enchantment", 1, 1, Zona.Battlefield);
        v.battlefield.get(1).add(45L);
        // Escolhas ao entrar: tipo (Vanquisher's Banner), jogador (Stuffy Doll), nome (Pithing Needle).
        final CartaVisao estandarte = carta(46, "Vanquisher's Banner", "{5}", 5, "Artifact", 0, 0, Zona.Battlefield);
        estandarte.chosenType = "Ogre";
        v.battlefield.get(0).add(46L);
        final CartaVisao boneco = carta(47, "Stuffy Doll", "{5}", 5, "Artifact Creature — Construct", 0, 0, Zona.Battlefield);
        boneco.power = 0;
        boneco.toughness = 1;
        boneco.chosenPlayer = 1;
        v.battlefield.get(0).add(47L);
        final CartaVisao agulha = carta(48, "Pithing Needle", "{1}", 1, "Artifact", 0, 1, Zona.Battlefield);
        agulha.namedCards.add("Sol Ring");
        agulha.chosenColors.add("green");
        v.battlefield.get(1).add(48L);

        final CartaVisao naMao = carta(12, "Lightning Bolt", "{R}", 1, "Instant", 8, 0, Zona.Hand);
        naMao.isActionable = true;
        v.hands.get(0).add(12L);
        final CartaVisao maoAlheia = oculta(13, 1, Zona.Hand);
        v.hands.get(1).add(13L);

        final CartaVisao morta = carta(33, "Runeclaw Bear", "{1}{G}", 2, "Creature — Bear", 16, 1, Zona.Graveyard);
        v.graveyards.get(1).add(33L);
        final CartaVisao exilada = carta(21, "Shock", "{R}", 1, "Instant", 8, 0, Zona.Exile);
        v.exiles.get(0).add(21L);
        exilada.exiledWith = 45L;

        final CartaVisao comandante = carta(60, "Ruric Thar, the Unbowed", "{4}{R}{G}", 6,
                "Legendary Creature — Ogre Warrior", 24, 0, Zona.Command);
        comandante.power = 6;
        comandante.toughness = 6;
        comandante.isCommander = true;
        comandante.commanderTax = 1;
        v.command.get(0).add(60L);

        final CartaVisao naPilha = carta(20, "Lava Axe", "{4}{R}", 5, "Sorcery", 8, 0, Zona.Stack);
        naPilha.isLegalTarget = false;

        // Ordem de v.cards: crescente por id, como o viewgen.rs (sort_by_key + dedup).
        v.cards.addAll(List.of(naMao, maoAlheia, naPilha, exilada, atacante, bloqueador, morta, pw, virada, maldicao, transformada, morph,
                anel, estandarte, boneco, agulha, comandante));

        final ItemPilhaVisao habilidade = new ItemPilhaVisao();
        habilidade.id = Tradutor.BASE_ID_HABILIDADE + 7;
        habilidade.name = "Kitchen Finks";
        habilidade.text = "Quando Kitchen Finks entra no campo de batalha, você ganha 2 de vida.";
        habilidade.controller = 0;
        habilidade.isAbility = true;
        habilidade.sourceCard = 30;
        habilidade.artKey = "Kitchen Finks";
        final ItemPilhaVisao magica = new ItemPilhaVisao();
        magica.id = 20;
        magica.name = "Lava Axe";
        magica.text = "Lava Axe deals 5 damage to target player or planeswalker.";
        magica.controller = 0;
        magica.targetPlayers.add(1);
        magica.sourceCard = 20;
        magica.artKey = "Lava Axe";
        v.stack.add(habilidade);
        v.stack.add(magica);

        v.prompt = null;
        v.logTail.addAll(List.of("Vermelho Ágil lança Lava Axe", "Verde Robusto bloqueia Kitchen Finks com Grizzly Bears"));
        return v;
    }

    /**
     * O {@code summary} do {@code done} (Laboratorio): mesa de 4 com dois assentos de mesmo nome,
     * vencedor pelo indice, dupla face pelo nome do catalogo. Mapas em ordem alfabetica.
     */
    private static Resumo resumoDeExemplo() {
        final ResumoDePartida r = new ResumoDePartida(List.of("Você", "Forge", "Forge", "Forge 4"));
        r.mulligan(1);
        r.maoInicial(0, List.of("Command Tower", "Sol Ring", "Forest", "Llanowar Elves", "Cultivate", "Swamp", "Duress"), 3);
        r.maoInicial(1, List.of("Island", "Island", "Counterspell", "Brainstorm", "Ponder", "Delver of Secrets // Insectile Aberration"), 2);
        r.maoInicial(2, List.of("Mountain", "Lightning Bolt", "Mountain", "Shock", "Valakut Awakening // Valakut Stoneforge", "Plains", "Swords to Plowshares"), 3);
        r.maoInicial(3, List.of("Forest", "Forest", "Forest", "Forest", "Grizzly Bears", "Giant Growth", "Rampant Growth"), 4);
        r.iaNaoJoga(2, "Faithless Looting");
        r.inicioDeTurno(1, 2);
        r.jogouTerreno(2, "Mountain");
        r.conjurou(2, "Lightning Bolt", false);
        r.dano(2, 0, 3);
        r.fimDeTurno(2, 1);
        r.inicioDeTurno(2, 3);
        r.comprou(3, "Forest");
        r.jogouTerreno(3, "Forest");
        r.fimDeTurno(3, 1);
        r.perdeu(3);
        r.inicioDeTurno(3, 0);
        r.comprou(0, "Bonecrusher Giant // Stomp");
        r.jogouTerreno(0, "Command Tower");
        r.conjurou(0, "Sol Ring", false);
        r.fimDeTurno(0, 1);
        r.inicioDeTurno(4, 1);
        r.comprou(1, "Island");
        r.jogouTerreno(1, "Island");
        r.conjurou(1, "Delver of Secrets // Insectile Aberration", false);
        r.fimDeTurno(1, 1);
        r.inicioDeTurno(5, 2);
        r.comprou(2, "Valakut Awakening // Valakut Stoneforge");
        r.jogouTerreno(2, "Valakut Awakening // Valakut Stoneforge");
        r.conjurou(2, "Krenko, Mob Boss", true);
        r.fimDeTurno(2, 2);
        // Os assentos 0 e 1 saem na volta 2 sem ter fechado o proprio turno dela.
        r.perdeu(0);
        r.perdeu(1);
        final Map<Integer, GameLossReason> motivos = Map.of(0, GameLossReason.LifeReachedZero,
                1, GameLossReason.CommanderDamage, 3, GameLossReason.Conceded);
        final Map<Integer, Integer> vidas = Map.of(0, -2, 1, 19, 2, 23, 3, 40);
        return r.fechar(2, 27, motivos::get, vidas::get);
    }

    private static JogadorVisao jogador(int id, String nome, int vida, int veneno, boolean ativo, boolean prioridade) {
        final JogadorVisao j = new JogadorVisao();
        j.id = id;
        j.name = nome;
        j.life = vida;
        j.poison = veneno;
        j.handCount = 1;
        j.libraryCount = 40;
        j.graveyardCount = id;
        j.exileCount = 1 - id;
        j.landsPlayedThisTurn = ativo ? 1 : 0;
        j.maxLandsPerTurn = 1;
        j.isActive = ativo;
        j.hasPriority = prioridade;
        return j;
    }

    private static CartaVisao carta(long id, String nome, String custo, int vm, String tipo, int cores, int dono, Zona zona) {
        final CartaVisao c = new CartaVisao();
        c.id = id;
        c.name = nome;
        c.manaCost = custo;
        c.manaValue = vm;
        c.typeLine = tipo;
        c.oracleText = "Texto de " + nome;
        c.colors = cores;
        c.controller = dono;
        c.owner = dono;
        c.zone = zona;
        c.artKey = nome;
        c.rarity = "Common";
        c.setCode = "M10";
        return c;
    }

    private static CartaVisao oculta(long id, int dono, Zona zona) {
        final CartaVisao c = new CartaVisao();
        c.id = id;
        c.controller = dono;
        c.owner = dono;
        c.zone = zona;
        return c;
    }

    private static FaceVisao face(String nome, String custo, String tipo, int cores, Integer poder, Integer resistencia) {
        final FaceVisao f = new FaceVisao();
        f.name = nome;
        f.manaCost = custo;
        f.typeLine = tipo;
        f.oracleText = "Texto de " + nome;
        f.colors = cores;
        f.power = poder;
        f.toughness = resistencia;
        f.artKey = nome;
        return f;
    }
}

package mtgpro.ponte;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import forge.StaticData;
import forge.card.CardEdition;
import forge.card.CardRules;
import forge.card.CardStateName;
import forge.card.ICardFace;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CardFactory;
import forge.game.card.CardState;
import forge.game.keyword.Keyword;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.trigger.Trigger;
import forge.item.PaperCard;
import forge.item.PaperToken;
import forge.model.FModel;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * {@code --validar --novas LISTA --saida JSON [--fumaca SEGUNDOS] [--seed N]}: sobe o Forge no
 * ambiente de staging ({@code --assets}, com os scripts novos ja soltos na {@code res}) e diz
 * quais cartas novas ficam e quais esperam atualizacao do app. Quem consome e o
 * {@code atualiza_cartas::validar} do servidor Rust; o contrato esta em
 * {@code data/ponte-forge/validar.md}.
 *
 * <p>LISTA: um caminho por linha, relativo a {@code res} e com barra normal
 * ({@code cardsfolder/m/x.txt}, {@code tokenscripts/y.txt}, {@code editions/Z.txt}); linha em
 * branco e {@code #} sao ignoradas.
 *
 * <p>Saida (UTF-8, gravada em {@code .tmp} e trocada por rename), {@code v} = 1:
 * <pre>
 * {"v":1, "ok":true, "lote":null, "forge":"&lt;commit&gt;", "cartasNaBase":33563,
 *  "aceitas":[{"arquivo","nome","set","tipo"}],
 *  "recusadas":[{"arquivo","nome","set","tipo","motivo"}],
 *  "edicoes":[{"arquivo","codigo","nome"}],
 *  "fumaca":null | {"segundos","semente","partidas","turnos","ms","excecoes","jogadas":[nome],"status"}}
 * </pre>
 * {@code tipo} e {@code carta} ou {@code token} ({@code edicao} na edicao recusada); {@code nome} e {@code set}
 * podem ser null.
 * Codigo de saida: 0 = validou (mesmo com recusadas); 2 = erro de uso, sem JSON;
 * 3 = lote recusado ({@code ok=false}, {@code lote} diz por que, nenhuma aceita; as
 * {@code recusadas}, se houver, sao os scripts que o Forge nem conseguiu ler).
 */
final class Validar {
    static final int VERSAO_CONTRATO = 1;
    static final int SAIDA_OK = 0;
    static final int SAIDA_ERRO_DE_USO = 2;
    static final int SAIDA_LOTE_RECUSADO = 3;
    static final String TIPO_CARTA = "carta";
    static final String TIPO_TOKEN = "token";
    static final String TIPO_EDICAO = "edicao";
    private static final String CARTAS = "cardsfolder";
    private static final String TOKENS = "tokenscripts";
    private static final String EDICOES = "editions";
    private static final String ZIP = "cardsfolder.zip";
    private static final int MOTIVO_MAX = 400;
    private static final Pattern TOKEN_SCRIPT = Pattern.compile("TokenScript\\$\\s*([^|]+)");

    record Aceita(String arquivo, String nome, String set, String tipo) { }
    record Recusada(String arquivo, String nome, String set, String tipo, String motivo) { }
    record Edicao(String arquivo, String codigo, String nome) { }
    record Relatorio(int v, boolean ok, String lote, String forge, Integer cartasNaBase, List<Aceita> aceitas,
            List<Recusada> recusadas, List<Edicao> edicoes, Fumaca.Resumo fumaca) { }

    /** Um script da lista, com o que da para saber dele sem o Forge. */
    record Script(String arquivo, String tipo, Path caminho, List<String> linhas, String nome) { }

    private static final Gson GSON = new GsonBuilder().serializeNulls().disableHtmlEscaping().setPrettyPrinting()
            .create();

    private Validar() { }

    static int rodar(String assets, Map<String, String> args, long semente) {
        final String novas = args.get("novas");
        final String saida = args.get("saida");
        if (novas == null || saida == null || "true".equals(novas) || "true".equals(saida)) {
            System.err.println("[ponte] --validar precisa de --novas <lista> e --saida <json>");
            return SAIDA_ERRO_DE_USO;
        }
        final int fumacaS;
        try {
            fumacaS = args.containsKey("fumaca") ? Integer.parseInt(args.get("fumaca")) : 0;
        } catch (NumberFormatException e) {
            System.err.println("[ponte] --fumaca precisa de segundos: " + args.get("fumaca"));
            return SAIDA_ERRO_DE_USO;
        }
        final Path res = Path.of(assets, "res").toAbsolutePath().normalize();
        final List<String> lista;
        try {
            lista = Files.readAllLines(Path.of(novas), StandardCharsets.UTF_8);
        } catch (IOException e) {
            System.err.println("[ponte] nao consegui ler a lista " + novas + ": " + e);
            return SAIDA_ERRO_DE_USO;
        }

        final List<Recusada> recusadas = new ArrayList<>();
        final List<Script> scripts = new ArrayList<>();
        final List<Script> edicoes = new ArrayList<>();
        ler(res, lista, scripts, edicoes, recusadas);
        // Antes do initialize: depois dele a edicao nova com codigo repetido ja tomou (ou trocou) a chave.
        final Set<String> codigosDaBase = codigosDaBase(res, edicoes);

        try {
            Principal.iniciarForge(assets);
        } catch (Throwable e) {
            Falha.relatar("o Forge nao subiu no --validar", e);
            recusadas.addAll(ilegiveis(scripts));
            final Relatorio r = new Relatorio(VERSAO_CONTRATO, false, "o Forge nao subiu: " + causa(e),
                    Principal.VersaoForge.doClone(assets), null, List.of(), recusadas, List.of(), null);
            return gravar(Path.of(saida), r) ? SAIDA_LOTE_RECUSADO : SAIDA_ERRO_DE_USO;
        }

        final Map<Path, PaperCard> carregadas = carregadas();
        // Com mais de um nucleo o CardStorageReader engole a excecao do leitor e descarta a parte inteira
        // (ate 200 arquivos soltos sao uma parte so): o initialize sobe e as cartas boas somem junto.
        final List<Recusada> naoLidas = ilegiveis(naoCarregados(scripts, carregadas));
        if (!naoLidas.isEmpty()) {
            recusadas.addAll(naoLidas);
            final Relatorio r = new Relatorio(VERSAO_CONTRATO, false, "o Forge nao leu o lote: " + naoLidas.size()
                    + " script(s) ilegivel(is)", Principal.VersaoForge.doClone(assets), null, List.of(), recusadas,
                    List.of(), null);
            System.err.println("[ponte] validar: lote recusado, ilegiveis=" + naoLidas.size());
            return gravar(Path.of(saida), r) ? SAIDA_LOTE_RECUSADO : SAIDA_ERRO_DE_USO;
        }

        final Map<String, String> setDaCarta = new HashMap<>();
        final List<Edicao> edicoesLidas = edicoes(edicoes, codigosDaBase, setDaCarta, recusadas);
        final Base base = Base.ler(res, scripts);
        final Game jogo = Fumaca.jogoDeMentira();
        final Player dono = jogo.getPlayers().get(0);

        final Map<String, Script> porArquivo = new HashMap<>();
        scripts.forEach(s -> porArquivo.putIfAbsent(s.arquivo, s));
        final List<Aceita> aceitas = new ArrayList<>();
        final Map<String, PaperCard> paraFumaca = new LinkedHashMap<>();
        for (Script s : scripts) {
            final PaperCard pc = TIPO_CARTA.equals(s.tipo) ? carregadas.get(s.caminho) : null;
            final String nome = pc != null ? pc.getName() : s.nome;
            final String set = TIPO_TOKEN.equals(s.tipo) ? null
                    : setDaCarta.getOrDefault(chave(nome), setConhecido(pc));
            final String motivo = motivo(s, pc, base, jogo, dono);
            if (motivo == null) {
                aceitas.add(new Aceita(s.arquivo, nome, set, s.tipo));
                if (pc != null) {
                    paraFumaca.put(s.arquivo, pc);
                }
            } else {
                recusadas.add(new Recusada(s.arquivo, nome, set, s.tipo, motivo));
            }
        }
        // Antes da fumaca: a fumaca so recusa carta, e carta nunca e citada por TokenScript$.
        recusarQuemCitaTokenRecusado(aceitas, recusadas, porArquivo, paraFumaca);

        Fumaca.Resumo resumo = null;
        if (fumacaS > 0) {
            final Fumaca.Saida f = Fumaca.rodar(new ArrayList<>(paraFumaca.values()), semente, fumacaS);
            resumo = f.resumo();
            for (Map.Entry<String, PaperCard> e : paraFumaca.entrySet()) {
                final String culpa = f.culpadas().get(e.getValue().getName());
                if (culpa == null) {
                    continue;
                }
                final Aceita a = aceitas.stream().filter(x -> x.arquivo.equals(e.getKey())).findFirst().orElseThrow();
                aceitas.remove(a);
                recusadas.add(new Recusada(a.arquivo, a.nome, a.set, a.tipo, curto(culpa)));
            }
        }

        final Relatorio r = new Relatorio(VERSAO_CONTRATO, true, null, Principal.VersaoForge.doClone(assets),
                FModel.getMagicDb().getCommonCards().getUniqueCards().size(), aceitas, recusadas, edicoesLidas, resumo);
        System.err.println("[ponte] validar: aceitas=" + aceitas.size() + " recusadas=" + recusadas.size()
                + " edicoes=" + edicoesLidas.size());
        return gravar(Path.of(saida), r) ? SAIDA_OK : SAIDA_ERRO_DE_USO;
    }

    // ------------------------------------------------------------------ lista

    private static void ler(Path res, List<String> lista, List<Script> scripts, List<Script> edicoes,
            List<Recusada> recusadas) {
        for (String bruta : lista) {
            final String arquivo = bruta.strip().replace('\\', '/');
            if (arquivo.isEmpty() || arquivo.startsWith("#")) {
                continue;
            }
            // A lista vem de fora (o GitHub, via Rust): nada fora da res nem fora das tres pastas. O tipo
            // sai do caminho ja resolvido, nao do prefixo: "editions/../cardsfolder/x.txt" e carta disfarcada.
            final Path caminho = dentroDaRes(res, arquivo);
            final String tipo = caminho == null ? null : tipoDaPasta(res, caminho);
            if (tipo == null || !arquivo.endsWith(".txt")) {
                recusadas.add(new Recusada(arquivo, null, null, tipo, "caminho fora de cardsfolder, editions e "
                        + "tokenscripts"));
                continue;
            }
            final List<String> linhas;
            try {
                linhas = Files.readAllLines(caminho, StandardCharsets.UTF_8);
            } catch (IOException e) {
                recusadas.add(new Recusada(arquivo, null, null, tipo, "arquivo ilegivel: " + e.getMessage()));
                continue;
            }
            final Script s = new Script(arquivo, tipo, caminho, linhas, valor(linhas, "Name:"));
            (TIPO_EDICAO.equals(tipo) ? edicoes : scripts).add(s);
        }
    }

    /** O caminho absoluto dentro da res, ou null: absoluto, com {@code ..} ou que o sistema nem aceita. */
    private static Path dentroDaRes(Path res, String arquivo) {
        if (arquivo.startsWith("/") || List.of(arquivo.split("/")).contains("..")) {
            return null;
        }
        try {
            final Path relativo = Path.of(arquivo);
            if (relativo.isAbsolute() || relativo.getRoot() != null) {
                return null;
            }
            final Path caminho = res.resolve(relativo).toAbsolutePath().normalize();
            return caminho.startsWith(res) ? caminho : null;
        } catch (InvalidPathException e) {
            return null;
        }
    }

    private static String tipoDaPasta(Path res, Path caminho) {
        return caminho.startsWith(res.resolve(CARTAS)) ? TIPO_CARTA
                : caminho.startsWith(res.resolve(TOKENS)) ? TIPO_TOKEN
                : caminho.startsWith(res.resolve(EDICOES)) ? TIPO_EDICAO : null;
    }

    /** Os scripts da lista que nao entraram no banco do Forge. */
    private static List<Script> naoCarregados(List<Script> scripts, Map<Path, PaperCard> carregadas) {
        final StaticData db = FModel.getMagicDb();
        final List<Script> r = new ArrayList<>();
        for (Script s : scripts) {
            final boolean entrou = TIPO_TOKEN.equals(s.tipo)
                    ? db.getAllTokens().containsRule(nomeSemExtensao(s.caminho)) : carregadas.containsKey(s.caminho);
            if (!entrou) {
                r.add(s);
            }
        }
        return r;
    }

    /** Lote recusado: quais scripts o leitor de cartas do Forge nem consegue ler (a causa mais comum). */
    private static List<Recusada> ilegiveis(List<Script> scripts) {
        final List<Recusada> r = new ArrayList<>();
        for (Script s : scripts) {
            try {
                final CardRules.Reader leitor = new CardRules.Reader();
                leitor.reset();
                leitor.readCard(s.linhas, nomeSemExtensao(s.caminho));
            } catch (Throwable e) {
                r.add(new Recusada(s.arquivo, s.nome, null, s.tipo, "o Forge nao leu o script: " + causa(e)));
            }
        }
        return r;
    }

    /** Os {@code Code=} das edicoes da base (as de {@code res/editions} fora da lista), em minusculas. */
    private static Set<String> codigosDaBase(Path res, List<Script> novas) {
        final Set<Path> deFora = new HashSet<>();
        novas.forEach(s -> deFora.add(s.caminho));
        final Set<String> r = new HashSet<>();
        // So o primeiro nivel: o CardEdition.Reader do Forge nao desce em subpasta.
        try (Stream<Path> s = Files.list(res.resolve(EDICOES))) {
            for (Path p : (Iterable<Path>) s::iterator) {
                if (!Files.isRegularFile(p) || !p.toString().endsWith(".txt")
                        || deFora.contains(p.toAbsolutePath().normalize())) {
                    continue;
                }
                try (InputStream in = Files.newInputStream(p)) {
                    final String codigo = valor(new String(in.readAllBytes(), StandardCharsets.UTF_8).lines()
                            .toList(), "Code=");
                    if (codigo != null) {
                        r.add(chave(codigo));
                    }
                }
            }
        } catch (IOException | UncheckedIOException e) {
            System.err.println("[ponte] validar: nao li " + res.resolve(EDICOES) + ": " + e);
        }
        return r;
    }

    /**
     * Edicao nova com codigo da base (ou repetido no lote) e recusada: o StorageReaderFolder do Forge so troca a
     * chave da repetida e segue, e a edicao antiga ou a nova some em silencio do codigo.
     */
    private static List<Edicao> edicoes(List<Script> edicoes, Set<String> codigosDaBase,
            Map<String, String> setDaCarta, List<Recusada> recusadas) {
        final Set<String> usados = new HashSet<>(codigosDaBase);
        final List<Edicao> r = new ArrayList<>();
        for (Script s : edicoes) {
            final String codigo = valor(s.linhas, "Code=");
            final String nome = valor(s.linhas, "Name=");
            if (codigo == null) {
                recusadas.add(new Recusada(s.arquivo, nome, null, TIPO_EDICAO,
                        "o Forge nao carregou a edicao: sem Code="));
                continue;
            }
            if (!usados.add(chave(codigo))) {
                recusadas.add(new Recusada(s.arquivo, nome, codigo, TIPO_EDICAO, "codigo de edicao ja existe: "
                        + codigo));
                continue;
            }
            final CardEdition e = FModel.getMagicDb().getEditions().get(codigo);
            if (e == null || !Objects.equals(chave(e.getName()), chave(nome))) {
                recusadas.add(new Recusada(s.arquivo, nome, codigo, TIPO_EDICAO, "o Forge nao carregou a edicao"));
                continue;
            }
            r.add(new Edicao(s.arquivo, e.getCode(), e.getName()));
            for (CardEdition.EditionEntry c : e.getAllCardsInSet()) {
                setDaCarta.putIfAbsent(chave(c.name()), e.getCode());
            }
        }
        return r;
    }

    /** A carta fora de toda edicao cai no set {@code ???} do Forge; no JSON isso e null. */
    private static String setConhecido(PaperCard pc) {
        return pc == null || CardEdition.UNKNOWN.getCode().equals(pc.getEdition()) ? null : pc.getEdition();
    }

    /** As cartas que o Forge carregou de arquivo solto, pelo caminho: o nome do script pode mentir (DFC, split). */
    private static Map<Path, PaperCard> carregadas() {
        final Map<Path, PaperCard> r = new HashMap<>();
        final StaticData db = FModel.getMagicDb();
        for (Iterable<PaperCard> cartas : List.of(db.getCommonCards().getUniqueCards(),
                db.getVariantCards().getUniqueCards())) {
            for (PaperCard pc : cartas) {
                final String p = pc.getRules().getPath();
                if (p != null && p.endsWith(".txt")) {
                    r.putIfAbsent(Path.of(p).toAbsolutePath().normalize(), pc);
                }
            }
        }
        return r;
    }

    // ------------------------------------------------------------------ regras de recusa

    /**
     * O Forge carregou o token recusado (ele esta solto na res), entao {@code containsRule} deixou passar quem o
     * cita; o orquestrador tira o recusado do ambiente e a carta quebraria ao resolver. Ponto fixo: token aceito
     * que cria token recusado tambem cai.
     */
    private static void recusarQuemCitaTokenRecusado(List<Aceita> aceitas, List<Recusada> recusadas,
            Map<String, Script> porArquivo, Map<String, PaperCard> paraFumaca) {
        final Set<String> tokensRecusados = new HashSet<>();
        for (Recusada r : recusadas) {
            if (TIPO_TOKEN.equals(r.tipo)) {
                tokensRecusados.add(chave(nomeSemExtensao(Path.of(r.arquivo))));
            }
        }
        boolean mudou = !tokensRecusados.isEmpty();
        while (mudou) {
            mudou = false;
            for (Aceita a : new ArrayList<>(aceitas)) {
                final Script s = porArquivo.get(a.arquivo);
                final String citado = tokensCitados(s.linhas).stream()
                        .filter(t -> tokensRecusados.contains(chave(t))).sorted().findFirst().orElse(null);
                if (citado == null) {
                    continue;
                }
                aceitas.remove(a);
                paraFumaca.remove(a.arquivo);
                recusadas.add(new Recusada(a.arquivo, a.nome, a.set, a.tipo, "token inexistente: " + citado
                        + " (recusado neste lote)"));
                if (TIPO_TOKEN.equals(a.tipo)) {
                    tokensRecusados.add(chave(nomeSemExtensao(s.caminho)));
                    mudou = true;
                }
            }
        }
    }

    /** null = aceita. As checagens baratas primeiro; o primeiro motivo vale. */
    private static String motivo(Script s, PaperCard pc, Base base, Game jogo, Player dono) {
        if (TIPO_CARTA.equals(s.tipo)) {
            if (s.nome == null) {
                return "script sem Name";
            }
            if (base.nomes.contains(chave(s.nome))) {
                return "nome ja existe na base: " + s.nome;
            }
            if (base.arquivos.contains(chave(nomeSemExtensao(s.caminho)))) {
                return "arquivo ja existe na base: " + s.caminho.getFileName();
            }
        }
        for (String k : valores(s.linhas, "K:")) {
            if (Keyword.getInstance(k).getKeyword() == Keyword.UNDEFINED && !base.palavrasSemEnum.contains(cabeca(k))) {
                return "palavra-chave desconhecida: " + k;
            }
        }
        final StaticData db = FModel.getMagicDb();
        for (String t : tokensCitados(s.linhas)) {
            if (!db.getAllTokens().containsRule(t) && !base.tokensSemScript.contains(t)) {
                return "token inexistente: " + t;
            }
        }
        final Object item;
        if (TIPO_TOKEN.equals(s.tipo)) {
            final PaperToken t = db.getAllTokens().containsRule(nomeSemExtensao(s.caminho))
                    ? db.getAllTokens().getToken(nomeSemExtensao(s.caminho)) : null;
            if (t == null) {
                return "o Forge nao carregou o token";
            }
            item = t;
        } else {
            if (pc == null) {
                return "o Forge nao carregou a carta";
            }
            item = pc;
        }
        return criar(item, jogo, dono);
    }

    /**
     * Cria a carta numa partida que nao comeca: o Forge so monta habilidades, gatilhos, estaticas
     * e substituicoes aqui ({@code ApiType}, {@code TriggerType} e {@code StaticAbilityMode}
     * lancam excecao com nome desconhecido). Qualquer linha no stdout/stderr nesse intervalo e o
     * Forge reclamando do script em silencio (SVar faltando, por exemplo).
     */
    private static String criar(Object item, Game jogo, Player dono) {
        final ByteArrayOutputStream capturado = new ByteArrayOutputStream();
        final PrintStream out = System.out;
        final PrintStream err = System.err;
        final PrintStream tee = new PrintStream(new Tee(err, capturado), true, StandardCharsets.UTF_8);
        System.setOut(tee);
        System.setErr(tee);
        try {
            final Card c = item instanceof PaperToken t ? CardFactory.getCard(t, dono, jogo)
                    : CardFactory.getCard((PaperCard) item, dono, jogo);
            final CardStateName original = c.getCurrentStateName();
            for (CardStateName nome : new ArrayList<>(c.getStates())) {
                c.setState(nome, false);
                final CardState estado = c.getState(nome);
                for (Trigger t : estado.getTriggers()) {
                    t.ensureAbility(estado);
                }
                for (ReplacementEffect re : estado.getReplacementEffects()) {
                    re.ensureAbility();
                }
            }
            c.setState(original, false);
        } catch (Throwable e) {
            return "habilidade invalida: " + causa(e);
        } finally {
            tee.flush();
            System.setOut(out);
            System.setErr(err);
        }
        final String reclamacao = new String(capturado.toByteArray(), StandardCharsets.UTF_8).strip();
        if (!reclamacao.isEmpty()) {
            return curto("o Forge reclamou do script: " + reclamacao.lines().findFirst().orElse(""));
        }
        return null;
    }

    /** O que da base fica de referencia: nomes e arquivos ja usados, e o que o Forge aceita fora do enum. */
    static final class Base {
        final Set<String> nomes = new HashSet<>();
        final Set<String> arquivos = new HashSet<>();
        /** Palavras-chave que caem em {@code UNDEFINED} mas existem em carta da base (as "escondidas"). */
        final Set<String> palavrasSemEnum = new HashSet<>();
        /** Valores de {@code TokenScript$} que nao sao arquivo ({@code Chosen}, por exemplo). */
        final Set<String> tokensSemScript = new HashSet<>();

        static Base ler(Path res, List<Script> novos) {
            final Base b = new Base();
            final Set<Path> deFora = new HashSet<>();
            final Set<String> nomesNovos = new HashSet<>();
            for (Script s : novos) {
                deFora.add(s.caminho);
                if (s.nome != null) {
                    nomesNovos.add(chave(s.nome));
                }
            }
            final Path pasta = res.resolve("cardsfolder");
            final Path zip = pasta.resolve(ZIP);
            if (Files.isRegularFile(zip)) {
                try (ZipFile z = new ZipFile(zip.toFile(), StandardCharsets.UTF_8)) {
                    final Enumeration<? extends ZipEntry> it = z.entries();
                    while (it.hasMoreElements()) {
                        final ZipEntry e = it.nextElement();
                        if (e.isDirectory() || !e.getName().endsWith(".txt")) {
                            continue;
                        }
                        try (InputStream in = z.getInputStream(e)) {
                            b.anotar(nomeSemExtensao(Path.of(e.getName())), primeiroNome(in));
                        }
                    }
                } catch (IOException e) {
                    System.err.println("[ponte] validar: nao li " + zip + ": " + e);
                }
            }
            try (Stream<Path> s = Files.walk(pasta)) {
                for (Path p : (Iterable<Path>) s::iterator) {
                    final Path abs = p.toAbsolutePath().normalize();
                    if (!Files.isRegularFile(p) || !p.toString().endsWith(".txt") || deFora.contains(abs)) {
                        continue;
                    }
                    try (InputStream in = Files.newInputStream(p)) {
                        b.anotar(nomeSemExtensao(p), primeiroNome(in));
                    }
                }
            } catch (IOException e) {
                System.err.println("[ponte] validar: nao li " + pasta + ": " + e);
            }
            b.referencias(nomesNovos);
            return b;
        }

        private void anotar(String arquivo, String nome) {
            arquivos.add(chave(arquivo));
            if (nome != null) {
                nomes.add(chave(nome));
            }
        }

        private void referencias(Set<String> nomesNovos) {
            final StaticData db = FModel.getMagicDb();
            final Set<CardRules> vistas = Collections.newSetFromMap(new IdentityHashMap<>());
            for (Iterable<PaperCard> cartas : List.of(db.getCommonCards().getUniqueCards(),
                    db.getVariantCards().getUniqueCards())) {
                for (PaperCard pc : cartas) {
                    final CardRules r = pc.getRules();
                    if (!vistas.add(r) || nomesNovos.contains(chave(r.getName()))
                            || nomesNovos.contains(chave(r.getMainPart().getName()))) {
                        continue;
                    }
                    for (ICardFace f : r.getAllFaces()) {
                        if (f != null) {
                            anotarFace(f, db);
                        }
                    }
                }
            }
        }

        private void anotarFace(ICardFace f, StaticData db) {
            for (String k : f.getKeywords()) {
                if (Keyword.getInstance(k).getKeyword() == Keyword.UNDEFINED) {
                    palavrasSemEnum.add(cabeca(k));
                }
            }
            final List<String> textos = new ArrayList<>();
            f.getAbilities().forEach(textos::add);
            f.getTriggers().forEach(textos::add);
            f.getStaticAbilities().forEach(textos::add);
            f.getReplacements().forEach(textos::add);
            f.getVariables().forEach(v -> textos.add(v.getValue()));
            for (String t : tokensCitados(textos)) {
                if (!db.getAllTokens().containsRule(t)) {
                    tokensSemScript.add(t);
                }
            }
        }
    }

    // ------------------------------------------------------------------ texto

    private static Set<String> tokensCitados(List<String> linhas) {
        final Set<String> r = new HashSet<>();
        for (String l : linhas) {
            final Matcher m = TOKEN_SCRIPT.matcher(l);
            while (m.find()) {
                for (String t : m.group(1).split(",")) {
                    if (!t.isBlank()) {
                        r.add(t.strip());
                    }
                }
            }
        }
        return r;
    }

    /** {@code Ward:2} e {@code Ward:Discard} sao a mesma palavra-chave; o texto inteiro, quando nao ha {@code :}. */
    private static String cabeca(String k) {
        final int i = k.indexOf(':');
        return (i < 0 ? k : k.substring(0, i)).strip().toLowerCase(Locale.ROOT);
    }

    private static String primeiroNome(InputStream in) throws IOException {
        final String texto = new String(in.readAllBytes(), StandardCharsets.UTF_8);
        return valor(texto.lines().toList(), "Name:");
    }

    private static String valor(List<String> linhas, String prefixo) {
        for (String l : linhas) {
            final String s = l.strip();
            if (s.startsWith(prefixo)) {
                return s.substring(prefixo.length()).strip();
            }
        }
        return null;
    }

    private static List<String> valores(List<String> linhas, String prefixo) {
        final List<String> r = new ArrayList<>();
        for (String l : linhas) {
            final String s = l.strip();
            if (s.startsWith(prefixo)) {
                r.add(s.substring(prefixo.length()).strip());
            }
        }
        return r;
    }

    static String chave(String nome) {
        return nome == null ? null : nome.strip().toLowerCase(Locale.ROOT);
    }

    private static String nomeSemExtensao(Path p) {
        final String n = p.getFileName().toString();
        return n.endsWith(".txt") ? n.substring(0, n.length() - ".txt".length()) : n;
    }

    /** As mensagens da cadeia de causas, sem repetir: o Forge embrulha a original (com o nome) em outras. */
    static String causa(Throwable e) {
        final StringBuilder b = new StringBuilder();
        final Set<Throwable> vistos = Collections.newSetFromMap(new IdentityHashMap<>());
        for (Throwable t = e; t != null && vistos.add(t); t = t.getCause()) {
            final String m = t.getMessage() == null ? t.getClass().getSimpleName()
                    : t.getClass().getSimpleName() + ": " + t.getMessage();
            if (b.indexOf(t.getMessage() == null ? m : t.getMessage()) < 0) {
                b.append(b.length() == 0 ? "" : " <- ").append(m);
            }
        }
        return curto(b.toString());
    }

    static String curto(String s) {
        final String uma = s.replace('\r', ' ').replace('\n', ' ');
        return uma.length() <= MOTIVO_MAX ? uma : uma.substring(0, MOTIVO_MAX) + "...";
    }

    private static boolean gravar(Path saida, Relatorio r) {
        try {
            final Path pai = saida.toAbsolutePath().getParent();
            if (pai != null) {
                Files.createDirectories(pai);
            }
            final Path tmp = saida.resolveSibling(saida.getFileName() + ".tmp");
            Files.writeString(tmp, GSON.toJson(r), StandardCharsets.UTF_8);
            Files.move(tmp, saida, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
            return true;
        } catch (IOException e) {
            System.err.println("[ponte] validar: nao gravei " + saida + ": " + e);
            return false;
        }
    }

    /** Escreve nos dois: o stderr de sempre e a captura de uma carta. */
    private static final class Tee extends OutputStream {
        private final OutputStream a;
        private final OutputStream b;

        Tee(OutputStream a, OutputStream b) {
            this.a = a;
            this.b = b;
        }

        @Override public void write(int c) throws IOException {
            a.write(c);
            b.write(c);
        }

        @Override public void write(byte[] buf, int off, int len) throws IOException {
            a.write(buf, off, len);
            b.write(buf, off, len);
        }

        @Override public void flush() throws IOException {
            a.flush();
            b.flush();
        }
    }
}

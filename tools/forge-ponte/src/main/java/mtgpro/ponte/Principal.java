package mtgpro.ponte;

import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import forge.gui.GuiBase;
import forge.localinstance.properties.ForgePreferences.FPref;
import forge.model.FModel;
import mtgpro.ponte.modelo.Quadro;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;

/**
 * Entrada da ponte. Uso:
 * <pre>
 *   java -Xmx768m -Djava.awt.headless=true -Dsun.stderr.encoding=UTF-8 -jar forge-ponte.jar \
 *        --assets C:/.../forge/forge-gui [--selftest] [--seed 1] [--observador espectador|onisciente|N] [--prazo 600]
 *        [--roteiro tools/forge-ponte/roteiros/humano-vermelho-x-ia-verde.jsonl]
 *        [--validar --novas LISTA --saida JSON [--fumaca SEGUNDOS]]
 * </pre>
 * stdout = o fio (JSON por linha, UTF-8, {@code '\n'}); stderr = tudo o mais, inclusive o que o
 * Forge imprime em {@code System.out}. Sobe o {@code FModel} em modo eager (a Fase 0 mediu: o
 * lazy e mais lento), emite {@code ready} e entao: com {@code --selftest}, joga IA x IA ate
 * {@code done}; com {@code --roteiro ARQUIVO}, joga humano simulado x IA ({@link Roteiro}); sem
 * os dois, le comandos do stdin ({@code start}, respostas) ate EOF. Com {@code --validar}, nao
 * emite nada no fio: diz quais scripts novos o Forge aceita e sai ({@link Validar}).
 */
public final class Principal {
    private static final int PRAZO_PADRAO_S = 600;
    private static final long SEMENTE_PADRAO = 1L;
    private static final String VERSAO_PONTE = "0.1.0";
    private static final int SAIDA_ERRO_DE_USO = 2;

    private Principal() { }

    public static void main(String[] args) {
        // O Forge escreve em System.out; o fio da ponte nao pode receber isso.
        final PrintStream erro = new PrintStream(new FileOutputStream(FileDescriptor.err), true, StandardCharsets.UTF_8);
        System.setErr(erro);
        System.setOut(erro);
        Falha.instalar();
        final Fio fio = new Fio(new FileOutputStream(FileDescriptor.out));
        // O Forge desktop liga isso: alguns comparadores dele violam o contrato do TimSort.
        System.setProperty("java.util.Arrays.useLegacyMergeSort", "true");

        final Map<String, String> a = lerArgs(args);
        final String assets = a.get("assets");
        final String problema = validarAssets(assets);
        if (problema != null) {
            fio.enviar(new Quadro.Erro(problema));
            System.exit(SAIDA_ERRO_DE_USO);
            return;
        }

        final long semente;
        final int prazoS;
        try {
            semente = Long.parseLong(a.getOrDefault("seed", String.valueOf(SEMENTE_PADRAO)));
            prazoS = Integer.parseInt(a.getOrDefault("prazo", String.valueOf(PRAZO_PADRAO_S)));
        } catch (NumberFormatException e) {
            fio.enviar(new Quadro.Erro("--seed e --prazo precisam ser numeros: " + e.getMessage()));
            System.exit(SAIDA_ERRO_DE_USO);
            return;
        }
        final Observador observador = Observador.ler(a.get("observador"));

        if (a.containsKey("validar")) {
            System.exit(Validar.rodar(assets, a, semente));
            return;
        }

        final long tInit = System.currentTimeMillis();
        iniciarForge(assets);
        final long initMs = System.currentTimeMillis() - tInit;
        final int cartas = FModel.getMagicDb().getCommonCards().getUniqueCards().size();

        fio.enviar(new Quadro.Ready(VersaoForge.daPonte(), VersaoForge.doClone(assets), cartas, initMs,
                System.getProperty("java.version"), Runtime.getRuntime().maxMemory() >> 20, VERSAO_PONTE));

        if (a.containsKey("selftest")) {
            final int codigo = AutoTeste.rodar(fio, semente, observador, prazoS);
            System.exit(codigo);
            return;
        }
        if (a.containsKey("roteiro")) {
            System.exit(Roteiro.rodar(fio, Path.of(a.get("roteiro"))));
            return;
        }
        esperarComandos(fio, System.in);
        System.exit(0);
    }

    /** Sobe o {@code FModel} com as preferencias fixas do perfil isolado (eager, en-US). */
    static void iniciarForge(String assets) {
        GuiBase.setInterface(new GuiBasePonte(assets));
        FModel.initialize(null, prefs -> {
            // Secao 4.5 do plano: preferencias fixadas no perfil isolado.
            // en-US, e nao pt-BR: em pt-BR o Forge traduz o NOME das cartas nas perguntas
            // ("Mogg Fanatico") e a mesa mostra o nome do view, em ingles ("Mogg Fanatic") —
            // a pergunta saia misturando as duas linguas. O portugues das perguntas e da
            // ponte (Textos), com o nome da carta em ingles, como o motor MTGPRO faz.
            prefs.setPref(FPref.UI_LANGUAGE, "en-US");
            prefs.setPref(FPref.LOAD_CARD_SCRIPTS_LAZILY, false);
            prefs.setPref(FPref.DECKGEN_CARDBASED, false);
            prefs.setPref(FPref.YIELD_AUTO_PASS_NO_ACTIONS, true);
            prefs.setPref(FPref.UI_SHOW_ACTIONABLE_HIGHLIGHTS, true);
            prefs.setPref(FPref.YIELD_SKIP_PHASE_DELAY, true);
            prefs.setPref(FPref.YIELD_SKIP_RESOLVE_DELAY, true);
            prefs.setPref(FPref.UI_MANA_LOST_PROMPT, false);
            // Fase 2: sem "escolher pela exibicao das cartas", o Forge pergunta vidente/topo/fundo
            // pelos dialogos (confirm/many/order) que a GuiPonte traduz, nao pelo
            // manipulateCardList (Fase 3). So afeta o humano; o --selftest IA x IA nao le isto.
            prefs.setPref(FPref.UI_SELECT_FROM_CARD_DISPLAYS, false);
            return null;
        });
    }

    /**
     * Sem {@code --selftest}: a leitora do stdin (secao 4.4). Uma thread so le e despacha por
     * {@code seq}; {@code start} sobe a partida em outra thread, que chama {@code System.exit}
     * depois do {@code done}. EOF (o Rust fechou o pipe: aba fechada ou servidor morto)
     * encerra a JVM, derrubando a thread de jogo junto (secao 4.3).
     */
    private static void esperarComandos(Fio fio, InputStream entrada) {
        final Sessao sessao = new Sessao(fio, System::exit);
        try (BufferedReader r = new BufferedReader(new InputStreamReader(entrada, StandardCharsets.UTF_8))) {
            String linha;
            while ((linha = r.readLine()) != null) {
                if (!linha.isBlank()) {
                    sessao.receber(Comando.ler(linha));
                }
            }
        } catch (IOException e) {
            System.err.println("[ponte] stdin fechou com erro: " + e);
        }
        sessao.encerrar();
    }

    /**
     * Recusa subir sem o perfil isolado: sem {@code forge.profile.properties} o Forge cai no
     * {@code %APPDATA%\Forge} do Forge desktop do usuario, que a ponte nunca pode tocar.
     */
    static String validarAssets(String assets) {
        if (assets == null || assets.isBlank()) {
            return "falta --assets <pasta forge-gui do clone do Forge>";
        }
        final File dir = new File(assets);
        if (!new File(dir, "res/cardsfolder").isDirectory()) {
            return "--assets nao parece a pasta forge-gui (sem res/cardsfolder): " + assets;
        }
        final File perfil = new File(dir, "forge.profile.properties");
        if (!perfil.isFile()) {
            return "falta " + perfil + " apontando userDir/cacheDir para fora do %APPDATA%\\Forge (ver README)";
        }
        final Properties p = new Properties();
        try (FileInputStream in = new FileInputStream(perfil)) {
            p.load(in);
        } catch (IOException e) {
            return "nao consegui ler " + perfil + ": " + e.getMessage();
        }
        for (String chave : new String[] {"userDir", "cacheDir"}) {
            final String v = p.getProperty(chave, "").replace('\\', '/').toLowerCase(Locale.ROOT);
            if (v.isBlank()) {
                return perfil + " sem " + chave + ": o Forge usaria o %APPDATA%\\Forge";
            }
            if (v.contains("/appdata/roaming/forge")) {
                return perfil + " aponta " + chave + " para o %APPDATA%\\Forge do Forge desktop";
            }
        }
        return null;
    }

    static Map<String, String> lerArgs(String[] args) {
        final Map<String, String> m = new HashMap<>();
        for (int i = 0; i < args.length; i++) {
            if (!args[i].startsWith("--")) {
                continue;
            }
            final String chave = args[i].substring(2);
            final boolean temValor = i + 1 < args.length && !args[i + 1].startsWith("--");
            m.put(chave, temValor ? args[++i] : "true");
        }
        return m;
    }

    /** O commit do Forge: o que a ponte foi compilada contra e o que o clone tem agora. */
    static final class VersaoForge {
        private VersaoForge() { }

        static String daPonte() {
            try (InputStream in = Principal.class.getResourceAsStream("/FORGE_VERSION")) {
                return in == null ? null : new String(in.readAllBytes(), StandardCharsets.UTF_8).trim();
            } catch (IOException e) {
                return null;
            }
        }

        /**
         * Le o HEAD do clone (pasta-mae de {@code --assets}) sem chamar o git. Sem {@code .git} (o
         * app instalado, que roda num ambiente copiado do instalador), vale o {@code forgeCodigo}
         * do {@code MARCA.json} do ambiente.
         */
        static String doClone(String assets) {
            final Path dir = new File(assets).getAbsoluteFile().toPath();
            final Path git = dir.getParent() == null ? null : dir.getParent().resolve(".git");
            if (git == null || !Files.isDirectory(git)) {
                return daMarca(dir);
            }
            return doHead(git);
        }

        private static String doHead(Path git) {
            try {
                final String head = Files.readString(git.resolve("HEAD"), StandardCharsets.UTF_8).trim();
                if (!head.startsWith("ref: ")) {
                    return head;
                }
                final String ref = head.substring("ref: ".length());
                final Path solto = git.resolve(ref);
                if (Files.isRegularFile(solto)) {
                    return Files.readString(solto, StandardCharsets.UTF_8).trim();
                }
                for (String l : Files.readAllLines(git.resolve("packed-refs"), StandardCharsets.UTF_8)) {
                    if (l.endsWith(" " + ref)) {
                        return l.substring(0, l.indexOf(' '));
                    }
                }
                return null;
            } catch (IOException | RuntimeException e) {
                return null;
            }
        }

        /** O ambiente tem a marca na raiz; o res-base do instalador leva a sua dentro de res. */
        private static String daMarca(Path assets) {
            for (Path marca : new Path[] {assets.resolve("MARCA.json"), assets.resolve("res/MARCA.json")}) {
                if (!Files.isRegularFile(marca)) {
                    continue;
                }
                try {
                    final JsonElement codigo = JsonParser.parseString(Files.readString(marca, StandardCharsets.UTF_8))
                            .getAsJsonObject().get("forgeCodigo");
                    return codigo == null || codigo.isJsonNull() ? null : codigo.getAsString();
                } catch (IOException | RuntimeException e) {
                    return null;
                }
            }
            return null;
        }
    }
}

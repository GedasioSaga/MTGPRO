package mtgpro.ponte;

import org.testng.annotations.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;

/**
 * O commit do Forge no {@code ready}. No clone de desenvolvimento ele sai do {@code .git}; no app
 * instalado nao ha {@code .git}: o ambiente ({@code ambientes\<appVer>-<forge7>\}) traz o
 * {@code MARCA.json} gravado pelo publicar ({@code forgeCodigo}), na raiz do ambiente ou dentro de
 * {@code res\} (o {@code res-base} do instalador leva o dele).
 */
public class VersaoForgeTest {
    private static final String SHA_GIT = "3a025afacf8f1c522ea528ff9bdeaf6e8324abfe";
    private static final String SHA_MARCA = "0123456789abcdef0123456789abcdef01234567";
    private static final String MARCA = "{\"v\":1,\"appVersao\":\"0.2.5\",\"forgeCodigo\":\"" + SHA_MARCA
            + "\",\"scriptsAte\":null,\"patches\":{},\"aceitas\":[],\"recusadas\":[]}";

    @Test
    public void ambienteSemGitLeOMarcaJsonDaRaiz() throws IOException {
        final Path ambiente = ambiente();
        Files.writeString(ambiente.resolve("MARCA.json"), MARCA, StandardCharsets.UTF_8);
        assertEquals(Principal.VersaoForge.doClone(ambiente.toString()), SHA_MARCA);
    }

    @Test
    public void ambienteSemGitLeOMarcaJsonDoRes() throws IOException {
        final Path ambiente = ambiente();
        Files.writeString(ambiente.resolve("res/MARCA.json"), MARCA, StandardCharsets.UTF_8);
        assertEquals(Principal.VersaoForge.doClone(ambiente.toString()), SHA_MARCA);
    }

    @Test
    public void cloneComGitContinuaLendoOHead() throws IOException {
        final Path raiz = Files.createTempDirectory("versao-forge");
        final Path assets = Files.createDirectories(raiz.resolve("forge-gui/res/cardsfolder"))
                .getParent().getParent();
        Files.createDirectories(raiz.resolve(".git/refs/heads"));
        Files.writeString(raiz.resolve(".git/HEAD"), "ref: refs/heads/master\n", StandardCharsets.UTF_8);
        Files.writeString(raiz.resolve(".git/refs/heads/master"), SHA_GIT + "\n", StandardCharsets.UTF_8);
        // O .git manda: um MARCA.json esquecido no clone nao troca o commit real.
        Files.writeString(assets.resolve("MARCA.json"), MARCA, StandardCharsets.UTF_8);
        assertEquals(Principal.VersaoForge.doClone(assets.toString()), SHA_GIT);
    }

    @Test
    public void semGitEMarcaQuebradaDevolveNulo() throws IOException {
        final Path ambiente = ambiente();
        Files.writeString(ambiente.resolve("MARCA.json"), "{nao e json", StandardCharsets.UTF_8);
        assertNull(Principal.VersaoForge.doClone(ambiente.toString()));
        Files.writeString(ambiente.resolve("MARCA.json"), "{\"v\":1}", StandardCharsets.UTF_8);
        assertNull(Principal.VersaoForge.doClone(ambiente.toString()));
    }

    @Test
    public void semGitESemMarcaDevolveNulo() throws IOException {
        assertNull(Principal.VersaoForge.doClone(ambiente().toString()));
    }

    /** Pasta no molde de {@code ambientes\<appVer>-<forge7>\}: res\ e nenhum .git acima. */
    private static Path ambiente() throws IOException {
        final Path a = Files.createTempDirectory("ambiente").resolve("0.2.5-3a025af");
        Files.createDirectories(a.resolve("res/cardsfolder"));
        return a;
    }
}

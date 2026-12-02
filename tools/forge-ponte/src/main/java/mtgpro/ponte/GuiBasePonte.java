package mtgpro.ponte;

import forge.gamemodes.match.HostedMatch;
import forge.gui.download.GuiDownloadService;
import forge.gui.interfaces.IGuiBase;
import forge.gui.interfaces.IGuiGame;
import forge.item.PaperCard;
import forge.localinstance.skin.FSkinProp;
import forge.localinstance.skin.ISkinImage;
import forge.sound.IAudioClip;
import forge.sound.IAudioMusic;
import forge.util.FSerializableFunction;
import forge.util.ImageFetcher;
import org.jupnp.UpnpServiceConfiguration;

import java.io.File;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

/**
 * {@code IGuiBase} sem tela (secao 4.1 do plano). O "EDT" do Forge vira uma thread unica
 * {@code ponte-edt} ({@code isGuiThread()} e ela); imagem, som e arquivo sao no-op.
 *
 * <p>Dialogo global ({@code GuiBase.getInterface().showOptionDialog}, {@code getChoices}...) vai
 * para a {@link GuiPonte} da partida com humano, quando ha uma (Fase 2). Sem ela (IA x IA do
 * {@code --selftest}) fica registrado no stderr e devolve o padrao do proprio Forge.
 */
final class GuiBasePonte implements IGuiBase {
    private final String assetsDir;
    private volatile Thread edtThread;
    private final ExecutorService edt = Executors.newSingleThreadExecutor(r -> {
        final Thread t = new Thread(r, "ponte-edt");
        t.setDaemon(true);
        edtThread = t;
        return t;
    });

    GuiBasePonte(String assetsDir) {
        this.assetsDir = assetsDir.endsWith(File.separator) || assetsDir.endsWith("/")
                ? assetsDir : assetsDir + File.separator;
    }

    private static void avisar(String oque) {
        System.err.println("[ponte] dialogo global sem pergunta aberta: " + oque);
    }

    // isRunningOnDesktop() = false faz o Forge tratar como mobile (perfil dentro dos assets).
    @Override public boolean isRunningOnDesktop() { return true; }
    @Override public boolean isLibgdxPort() { return false; }
    @Override public String getCurrentVersion() { return "mtgpro-ponte"; }

    @Override public void invokeInEdtNow(Runnable r) { r.run(); }
    /**
     * Ninguem le o {@code Future} do {@code submit}: sem o relato, o que quebrasse aqui (o
     * {@code concede}, um clique do humano) sumia sem uma linha no stderr. Relata e relanca; a
     * {@code ponte-edt} segue viva para o proximo.
     */
    @Override public void invokeInEdtLater(Runnable r) {
        edt.submit(() -> {
            try {
                r.run();
            } catch (RuntimeException | Error e) {
                Falha.relatar("a tarefa da ponte-edt morreu", e);
                throw e;
            }
        });
    }
    @Override public void invokeInEdtAndWait(Runnable r) {
        if (isGuiThread()) {
            r.run();
            return;
        }
        try {
            edt.submit(r).get();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new IllegalStateException("ponte-edt interrompida", e);
        } catch (Exception e) {
            throw new IllegalStateException("falha na ponte-edt", e);
        }
    }
    @Override public void runBackgroundTask(String message, Runnable task) {
        final Thread t = new Thread(task, "ponte-bg");
        t.setDaemon(true);
        t.start();
    }
    @Override public boolean isGuiThread() { return Thread.currentThread() == edtThread; }

    @Override public String getAssetsDir() { return assetsDir; }
    @Override public ImageFetcher getImageFetcher() { return null; }
    @Override public ISkinImage getSkinIcon(FSkinProp skinProp) { return null; }
    @Override public ISkinImage getUnskinnedIcon(String path) { return null; }
    @Override public ISkinImage getCardArt(PaperCard card, boolean backFace) { return null; }
    @Override public ISkinImage createLayeredImage(PaperCard card, FSkinProp bg, String overlay, float opacity) { return null; }
    @Override public void clearImageCache() { }
    @Override public String encodeSymbols(String str, boolean formatReminderText) { return str; }
    @Override public int getAvatarCount() { return 0; }
    @Override public int getSleevesCount() { return 0; }
    @Override public float getScreenScale() { return 1f; }
    @Override public void preventSystemSleep(boolean preventSleep) { }
    @Override public void download(GuiDownloadService service, Consumer<Boolean> callback) {
        if (callback != null) {
            callback.accept(false);
        }
    }
    @Override public void copyToClipboard(String text) { }
    @Override public void browseToUrl(String url) { }

    @Override public void showCardList(String title, String message, List<PaperCard> list) { avisar("showCardList " + title); }
    @Override public boolean showBoxedProduct(String title, String message, List<PaperCard> list) {
        avisar("showBoxedProduct");
        return false;
    }
    @Override public void showBugReportDialog(String title, String text, boolean showExitAppBtn) {
        System.err.println("[ponte] relatorio de erro do Forge: " + title + "\n" + text);
    }
    @Override public void showImageDialog(ISkinImage image, String message, String title) { avisar("showImageDialog"); }
    @Override public int showOptionDialog(String message, String title, FSkinProp icon, List<String> options, int defaultOption) {
        final GuiPonte g = GuiPonte.ativa();
        if (g != null) {
            return g.showOptionDialog(message, title, icon, options, defaultOption);
        }
        avisar("showOptionDialog " + title + ": " + message);
        return defaultOption;
    }
    @Override public String showInputDialog(String message, String title, FSkinProp icon, String initialInput,
                                            List<String> inputOptions, boolean isNumeric) {
        final GuiPonte g = GuiPonte.ativa();
        if (g != null) {
            return g.showInputDialog(message, title, icon, initialInput, inputOptions, isNumeric);
        }
        avisar("showInputDialog " + title);
        return initialInput;
    }
    @Override public String showFileDialog(String title, String defaultDir) { return null; }
    @Override public File getSaveFile(File defaultFile) { return defaultFile; }
    @Override public <T> List<T> order(String title, String top, int min, int max, List<T> source, List<T> dest) {
        final GuiPonte g = GuiPonte.ativa();
        if (g != null) {
            return g.order(title, top, min, max, source, dest, null, false, false).ordered();
        }
        avisar("order " + title);
        return source;
    }
    @Override public <T> List<T> getChoices(String message, int min, int max, Collection<T> choices,
                                            Collection<T> selected, FSerializableFunction<T, String> display) {
        final GuiPonte g = GuiPonte.ativa();
        if (g != null) {
            return g.getChoices(message, min, max, new ArrayList<>(choices),
                    selected == null ? null : new ArrayList<>(selected), display);
        }
        avisar("getChoices " + message);
        final List<T> out = new ArrayList<>();
        for (T c : choices) {
            if (out.size() >= min) {
                break;
            }
            out.add(c);
        }
        return out;
    }
    @Override public PaperCard chooseCard(String title, String message, List<PaperCard> list) {
        final GuiPonte g = GuiPonte.ativa();
        if (g != null) {
            final int i = g.escolherUm(message, list, PaperCard::getName, false, 0);
            return i < 0 ? null : list.get(i);
        }
        avisar("chooseCard " + title);
        return list.isEmpty() ? null : list.get(0);
    }

    @Override public boolean isSupportedAudioFormat(File file) { return false; }
    @Override public IAudioClip createAudioClip(String filename) { return null; }
    @Override public IAudioMusic createAudioMusic(String filename) { return null; }
    @Override public void startAltSoundSystem(String filename, boolean isSynchronized) { }
    @Override public void showSpellShop() { }
    @Override public void showBazaar() { }
    @Override public IGuiGame getNewGuiGame() { return null; }
    @Override public HostedMatch hostMatch() { return new HostedMatch(); }
    @Override public UpnpServiceConfiguration getUpnpPlatformService() { return null; }
    @Override public boolean hasNetGame() { return false; }
}

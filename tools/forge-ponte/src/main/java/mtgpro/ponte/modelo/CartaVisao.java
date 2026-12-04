package mtgpro.ponte.modelo;

import java.util.ArrayList;
import java.util.List;

/**
 * Espelho de {@code mtg_core::view::CardView} ({@code rename_all = "camelCase"}).
 * O nome de cada campo E a chave no JSON: renomear aqui quebra o contrato com o Rust.
 * Campo {@code Option<T>} do lado de la e objeto anulavel aqui; {@code null} sai
 * explicito no JSON ({@code serializeNulls}).
 */
public final class CartaVisao {
    public long id;
    /** {@code null} quando a carta esta oculta para o observador. */
    public String name;
    public String manaCost;
    public int manaValue;
    public String typeLine;
    public String oracleText;
    public String flavorText;
    /** Bitmask WUBRG, bit 0 = branco (igual a {@code ColorSet} e ao {@code MagicColor} do Forge). */
    public int colors;
    public Integer power;
    public Integer toughness;
    public Integer basePower;
    public Integer baseToughness;
    public Integer loyalty;
    public int damage;
    public boolean tapped;
    public boolean faceDown;
    public boolean summoningSick;
    public Defensor attacking;
    public List<Long> blocking = new ArrayList<>();
    public List<Long> blockedBy = new ArrayList<>();
    public List<Par<String, Integer>> counters = new ArrayList<>();
    public List<String> keywords = new ArrayList<>();
    public Long attachedTo;
    public List<Long> attachments = new ArrayList<>();
    public boolean isToken;
    public int controller;
    public int owner;
    public Zona zone;
    public String artKey;
    public String rarity;
    public String setCode;
    public boolean isLegalTarget;
    public boolean isActionable;
    public boolean isCommander;
    public Integer commanderTax;
    /** CR 702.26: em fase o permanente segue na lista do campo, mas conta como inexistente. */
    public boolean phasedOut;
    /** Assento do jogador a que esta aura (maldicao) esta presa; {@code null} se nenhum. */
    public Integer enchantedPlayer;
    /**
     * A outra face de carta de duas faces (transformavel, modal, meld), quando o observador ve a
     * carta; {@code null} se nao ha ou esta oculta.
     */
    public FaceVisao otherFace;
    /** Transformavel com o verso para cima (Delver virado). Modal jogada pelo verso nao conta. */
    public boolean transformed;
    /** Face real de carta virada para baixo que o observador pode olhar (o dono do morph). */
    public FaceVisao realFace;
}

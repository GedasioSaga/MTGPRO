package mtgpro.ponte.modelo;

import java.util.ArrayList;
import java.util.List;

/** Espelho de {@code mtg_core::view::PlayerView}. O nome do campo e a chave no JSON. */
public final class JogadorVisao {
    /** Assento do lobby (0..3), nunca a ordem interna do Forge. */
    public int id;
    public String name;
    public int life;
    public int poison;
    /** Todos os marcadores do jogador (veneno, energia, experiencia, rad, ticket), por nome. */
    public List<Par<String, Integer>> counters = new ArrayList<>();
    public PoolMana manaPool = new PoolMana();
    public int handCount;
    public int libraryCount;
    public int graveyardCount;
    public int exileCount;
    /** u8 do lado Rust: 0..255. */
    public int landsPlayedThisTurn;
    /** u8 do lado Rust: "sem limite" vira 255. */
    public int maxLandsPerTurn;
    public boolean hasLost;
    public boolean isActive;
    public boolean hasPriority;
    public List<Par<Long, Integer>> commanderDamage = new ArrayList<>();

    /** Espelho de {@code mtg_core::mana::ManaPool}: {@code colored} em WUBRG. */
    public static final class PoolMana {
        public int[] colored = new int[5];
        public int colorless;
    }
}

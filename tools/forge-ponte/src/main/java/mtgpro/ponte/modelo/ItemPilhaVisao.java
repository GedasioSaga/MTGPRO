package mtgpro.ponte.modelo;

import java.util.ArrayList;
import java.util.List;

/** Espelho de {@code mtg_core::view::StackItemView}. O nome do campo e a chave no JSON. */
public final class ItemPilhaVisao {
    public long id;
    public String name;
    public String text;
    public int controller;
    public List<Long> targets = new ArrayList<>();
    public List<Integer> targetPlayers = new ArrayList<>();
    public boolean isAbility;
    public long sourceCard;
    public String artKey;
}

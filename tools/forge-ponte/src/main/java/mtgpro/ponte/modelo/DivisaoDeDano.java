package mtgpro.ponte.modelo;

import java.util.List;

/**
 * O que a mesa precisa para o jogador dividir o dano de combate de uma criatura entre os
 * bloqueadores (e o jogador defensor, com atropelar): o campo {@code combatDamage} do
 * {@code ask} de tipo {@code divideCombatDamage}. Espelho de
 * {@code protocol.rs::DivisaoDeDanoDeCombate}.
 *
 * <p>Os bloqueadores vem NA ORDEM de atribuicao do Forge, cada um com o dano letal que falta
 * nele (1 com toque mortal, CR 702.2c). {@code defender} so vem quando a sobra pode ir ao
 * defensor (atropelar, CR 702.19c, ou "divida como quiser"); {@code anyOrder} = bloqueadores
 * em qualquer ordem (sem o letal em ordem); {@code lethalBeforeDefender} = o defensor so
 * recebe depois de todo bloqueador ter dano letal. {@code defaultAssignment}/
 * {@code defaultToDefender} sao a divisao padrao (a do botao "Padrao" da mesa, a mesma que a
 * ponte usa no prazo).
 */
public record DivisaoDeDano(long attacker, String attackerName, int damage, List<Bloqueador> blockers,
                            Defensor defender, boolean trample, boolean deathtouch, boolean anyOrder,
                            boolean lethalBeforeDefender, List<Par<Long, Integer>> defaultAssignment,
                            int defaultToDefender) {
    public DivisaoDeDano {
        blockers = List.copyOf(blockers);
        defaultAssignment = List.copyOf(defaultAssignment);
    }

    /** Um bloqueador: id do {@code view}, nome e o dano letal que falta nele. */
    public record Bloqueador(long id, String name, int lethal) { }
}

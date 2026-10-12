package mtgpro.ponte;

import forge.card.CardRarity;
import forge.card.CardType;
import forge.card.ColorSet;
import forge.card.MagicColor;
import forge.card.mana.ManaCost;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;
import mtgpro.ponte.modelo.Fase;
import mtgpro.ponte.modelo.Passo;
import mtgpro.ponte.modelo.Zona;
import org.testng.annotations.BeforeClass;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

import static org.testng.Assert.assertEquals;
import static org.testng.Assert.assertNull;

/**
 * Contrato das pecas puras do Tradutor contra as classes reais do Forge:
 * custo de mana igual ao {@code viewgen.rs::render_mana_cost}, bit de cor igual ao
 * {@code ColorSet} do Rust, {@code PhaseType} -> {@code Step} 13 para 13.
 */
public class ContratoManaCorPassoTest {

    /** Custos copiados dos scripts reais do Forge (linha ManaCost:) -> como o nosso motor escreve. */
    @DataProvider
    public Object[][] custosReais() {
        return new Object[][] {
            {"R", "{R}"},                                   // Lightning Bolt
            {"X R", "{X}{R}"},                              // Fireball
            {"RW RW", "{R/W}{R/W}"},                        // Boros Guildmage
            {"1 GW GW", "{1}{G/W}{G/W}"},                   // Kitchen Finks
            {"2W 2W 2W", "{2/W}{2/W}{2/W}"},                // Spectral Procession
            {"UP", "{U/P}"},                                // Gitaxian Probe
            {"GP", "{G/P}"},                                // Mutagenic Growth
            {"X C C", "{X}{C}{C}"},                         // Kozilek's Command
            {"0", "{0}"},                                   // Ornithopter
            {"1 BP BP", "{1}{B/P}{B/P}"},                   // Dismember
            {"15", "{15}"},                                 // Emrakul, the Aeons Torn
            {"10 G G G W W", "{10}{G}{G}{G}{W}{W}"},        // Autochthon Wurm
            {"1 B R", "{1}{B}{R}"},                         // Blightning
            {"1 UR UR", "{1}{U/R}{U/R}"},                   // Crackleburr
            {"3 GP", "{3}{G/P}"},                           // Birthing Pod
            {"2W 2U 2B 2R 2G", "{2/W}{2/U}{2/B}{2/R}{2/G}"}, // Reaper King
            {"X X", "{X}{X}"},                              // Hangarback Walker
            {"1 U U U", "{1}{U}{U}{U}"},                    // Cryptic Command
            {"B B B", "{B}{B}{B}"},                         // Necropotence
            {"S", "{S}"},                                   // Icehide Golem
        };
    }

    @Test(dataProvider = "custosReais")
    public void custoDeManaSaiNoFormatoDoViewgen(String script, String esperado) {
        assertEquals(Tradutor.custoDeMana(new ManaCost(script)), esperado, "ManaCost:" + script);
    }

    @Test
    public void terrenoSemCustoViraVazio() {
        // "ManaCost:no cost" (Scrying Sheets, Snow-Covered Forest) vira ManaCost.NO_COST no
        // CardRules do Forge; o nosso motor escreve "" para terreno.
        assertEquals(Tradutor.custoDeMana(ManaCost.NO_COST), "");
        assertEquals(Tradutor.custoDeMana(null), "");
    }

    @BeforeClass
    public void idioma() {
        Fabrica.prepararIdioma();
    }

    @Test
    public void bitDeCorEIndiceWubrgDoRust() {
        // Color::ALL do Rust: White=0, Blue=1, Black=2, Red=3, Green=4.
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.WHITE)), 1);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.BLUE)), 1 << 1);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.BLACK)), 1 << 2);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.RED)), 1 << 3);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.GREEN)), 1 << 4);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.WHITE | MagicColor.GREEN)), 17);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.ALL_COLORS)), 31);
        assertEquals(Tradutor.cores(ColorSet.fromMask(MagicColor.COLORLESS)), 0);
        assertEquals(Tradutor.cores(null), 0);
    }

    @DataProvider
    public Object[][] passos() {
        return new Object[][] {
            {PhaseType.UNTAP, Passo.Untap, "Untap", Fase.Beginning},
            {PhaseType.UPKEEP, Passo.Upkeep, "Upkeep", Fase.Beginning},
            {PhaseType.DRAW, Passo.Draw, "Draw", Fase.Beginning},
            {PhaseType.MAIN1, Passo.PrecombatMain, "Main 1", Fase.PrecombatMain},
            {PhaseType.COMBAT_BEGIN, Passo.BeginCombat, "Begin Combat", Fase.Combat},
            {PhaseType.COMBAT_DECLARE_ATTACKERS, Passo.DeclareAttackers, "Declare Attackers", Fase.Combat},
            {PhaseType.COMBAT_DECLARE_BLOCKERS, Passo.DeclareBlockers, "Declare Blockers", Fase.Combat},
            {PhaseType.COMBAT_FIRST_STRIKE_DAMAGE, Passo.FirstStrikeDamage, "First Strike Damage", Fase.Combat},
            {PhaseType.COMBAT_DAMAGE, Passo.CombatDamage, "Combat Damage", Fase.Combat},
            {PhaseType.COMBAT_END, Passo.EndCombat, "End Combat", Fase.Combat},
            {PhaseType.MAIN2, Passo.PostcombatMain, "Main 2", Fase.PostcombatMain},
            {PhaseType.END_OF_TURN, Passo.End, "End Step", Fase.Ending},
            {PhaseType.CLEANUP, Passo.Cleanup, "Cleanup", Fase.Ending},
        };
    }

    @Test(dataProvider = "passos")
    public void phaseTypeViraStepComRotuloEFaseDoRust(PhaseType forge, Passo passo, String rotulo, Fase fase) {
        assertEquals(Tradutor.passo(forge), passo);
        assertEquals(passo.rotulo(), rotulo);
        assertEquals(passo.fase(), fase);
    }

    @Test
    public void todoPhaseTypeDoForgeTemTraducao() {
        // Se o Forge ganhar um passo novo, este teste quebra antes da mesa.
        assertEquals(PhaseType.values().length, Passo.values().length);
        for (PhaseType f : PhaseType.values()) {
            Tradutor.passo(f);
        }
    }

    @Test
    public void zonasConhecidasEDesconhecidas() {
        assertEquals(Tradutor.zona(ZoneType.Library), Zona.Library);
        assertEquals(Tradutor.zona(ZoneType.Hand), Zona.Hand);
        assertEquals(Tradutor.zona(ZoneType.Battlefield), Zona.Battlefield);
        assertEquals(Tradutor.zona(ZoneType.Graveyard), Zona.Graveyard);
        assertEquals(Tradutor.zona(ZoneType.Stack), Zona.Stack);
        assertEquals(Tradutor.zona(ZoneType.Exile), Zona.Exile);
        assertEquals(Tradutor.zona(ZoneType.Command), Zona.Command);
        assertNull(Tradutor.zona(ZoneType.Sideboard));
        assertNull(Tradutor.zona(null));
    }

    @Test
    public void raridadeNoTextoDoNossoCatalogo() {
        assertEquals(Tradutor.raridade(CardRarity.Common), "Common");
        assertEquals(Tradutor.raridade(CardRarity.BasicLand), "Common");
        assertEquals(Tradutor.raridade(CardRarity.MythicRare), "Mythic");
        assertNull(Tradutor.raridade(CardRarity.Token));
    }

    @Test
    public void linhaDeTipoComTravessao() {
        // Entrada no formato do script ("Types:Creature Bear"); o Forge poe o " - " ao imprimir.
        assertEquals(Tradutor.linhaDeTipo(CardType.parse("Creature Bear", false)), "Creature — Bear");
        assertEquals(Tradutor.linhaDeTipo(CardType.parse("Instant", false)), "Instant");
        assertEquals(Tradutor.linhaDeTipo(CardType.parse("Legendary Creature Elf Druid", false)),
                "Legendary Creature — Elf Druid");
    }
}

//! Coletor de alvos.
//!
//! O IR guarda os alvos numa lista por habilidade, e o efeito se refere a eles
//! por índice. Quem reconhece uma frase com alvo empurra o `TargetSpec` aqui e
//! recebe de volta o `ObjRef::Target(i)` já com o índice certo — é o único
//! lugar que sabe contar, e por isso a ordem dos alvos é sempre a ordem em que
//! aparecem no texto.

use mtg_core::ir::{
    target_slot_count, Filter, ObjRef, PlayerRef, Selector, TargetKind, TargetSpec,
};
use mtg_core::types::CardType;

use crate::parse::{Parsed, Unsupported};

/// Um grupo só pode ser retomado por anáfora ("they", "them", "those X") se o
/// seletor que o descreve ainda casar o MESMO conjunto ao ser reavaliado na
/// frase seguinte — o antecedente guardado é o seletor, não a lista de objetos.
///
/// `owner_scope` é onde isso quebra. `matches_selector`
/// (`mtg-core/src/engine/query.rs`) filtra pelo controlador **atual** do
/// objeto, então um grupo definido pelo controlador desaparece inteiro depois
/// de um efeito que muda controle — e "ganhar controle e então mexer no grupo"
/// é justamente a forma em que essas frases aparecem:
///
/// - **Broadcast Takeover**, "Gain control of all artifacts your opponents
///   control until end of turn. Untap them. They gain haste until end of
///   turn." — compilava jogável e as duas frases seguintes resolviam contra
///   conjunto VAZIO, porque depois da primeira quem controla os artefatos é
///   você, não os oponentes. Defeito real fechado aqui, não hipótese.
/// - **Call for Aid**, "all creatures target opponent controls", igual.
///
/// `You` é estável no sentido que importa: ganhar controle move objeto PARA
/// você, então o grupo só cresce e nunca perde membro que já estava nele
/// (Felidar Retreat, War Flare). `None` não olha controlador nenhum — Mob Rule
/// ("all creatures with power 4 or greater") é segura por isso, e continua
/// jogável.
///
/// Falha fechado: sem certeza, a carta continua não-jogável. (29/08/2026)
fn grupo_sobrevive_a_frase_seguinte(selector: &Selector) -> bool {
    matches!(selector.owner_scope, None | Some(PlayerRef::You))
}

/// Os permanentes que "any target" alcança além dos jogadores: criatura,
/// planeswalker e batalha (CR 115.4). Faltava a batalha, e o tradutor do Forge
/// copiava a omissão de propósito — as duas fontes mudam juntas, senão o
/// portão de fidelidade deixa de enxergar a diferença. (12/10/2026)
fn any_target_objects() -> Selector {
    Selector::battlefield(Filter::Or(vec![
        Filter::HasType(CardType::Creature),
        Filter::HasType(CardType::Planeswalker),
        Filter::HasType(CardType::Battle),
    ]))
}

/// Acumula os alvos exigidos por uma habilidade, na ordem em que aparecem no
/// texto. O índice devolvido é o que o IR usa em `ObjRef::Target`.
#[derive(Debug, Default)]
pub(super) struct Targets {
    pub(super) specs: Vec<TargetSpec>,
    /// Quantos alvos já existiam quando a FONTE ("~"/"itself") foi mencionada
    /// como objeto pela última vez — "Put a +1/+1 counter on this creature.
    /// It gains menace." não escolhe alvo nenhum na primeira frase, então sem
    /// este marcador "it" não teria antecedente algum. Guarda a posição, não
    /// um booleano, porque a segunda frase pode citar um alvo de verdade
    /// depois da fonte ("... this creature. Destroy target artifact. It..."),
    /// e aí é o alvo que "it" retoma — quem apareceu escrito por último no
    /// texto, não uma prioridade fixa entre os dois. (28/08/2026)
    self_mention_at: Option<usize>,
    /// Último grupo (`ObjRef::All`) devolvido como objeto, com a frase que o
    /// descreveu, para "they"/"them" e "those X" retomarem o MESMO conjunto na
    /// frase seguinte — "Untap all creatures you control. They gain
    /// hexproof..." (Join Shields, Flying Crane Technique), "Put a +1/+1
    /// counter on each creature you control. Those creatures gain
    /// vigilance..." (Felidar Retreat). Diferente de `self_mention_at`, um
    /// grupo não ocupa posição em `specs` (não é escolha nem alvo), então não
    /// há índice para guardar — só o seletor (para reconstruir o mesmo
    /// `ObjRef::All`) e a frase (para o demonstrativo com substantivo checar
    /// que o tipo bate — "those creatures" não pode retomar um grupo de
    /// artefatos). (29/08/2026)
    last_all: Option<(Selector, String)>,
    /// Estamos compilando o CORPO de uma habilidade disparada? Sinal para
    /// "that player"/"that mana"-like pronomes de jogador sem alvo escolhido
    /// nesta habilidade retomarem `PlayerRef::TriggerPlayer` — o jogador que
    /// o evento do gatilho carrega (`TriggerContext::trigger_player`:
    /// controlador de quem conjurou, dono do upkeep, etc. —
    /// `engine/triggers.rs::match_condition`).
    ///
    /// Só existe porque `parse_player_phrase` é chamado tanto do corpo de
    /// gatilho quanto do corpo de mágica/habilidade ativada, e as duas
    /// leituras de "that player" são diferentes: sem gatilho, "that player"
    /// SÓ pode retomar um alvo de jogador já escolhido nesta habilidade —
    /// completar com o jogador do disparo faria uma mágica solta como "That
    /// player discards a card." compilar como jogável sem fazer nada em
    /// partida (motivo já revertido uma vez, ver comentário em
    /// `parse_player_phrase`). Quem liga é `trigger.rs::parse_triggered`, com
    /// [`Self::mark_trigger_body`], logo antes de `parse_effect_block` — no
    /// mesmo ponto em que o antecedente de objeto é empurrado. (29/08/2026)
    in_trigger_body: bool,
}

impl Targets {
    fn push(&mut self, kind: TargetKind, description: &str) -> Parsed<u8> {
        self.push_spec(TargetSpec::single(kind, description))
    }

    /// Empurra o spec e devolve a **posição** dele em `ctx.targets`, que é o
    /// que `ObjRef::Target` indexa.
    ///
    /// Enquanto todo alvo é `1..=1` a posição é igual ao índice do spec, e foi
    /// por isso que nada precisou mudar de valor. Com "up to two" ela deixa de
    /// ser: quem contar `specs.len()` a partir daqui aponta para o alvo do
    /// vizinho, e nenhum tipo pega esse erro.
    /// Aberto ao resto do compilador para o caso que `objects_*` não cobre —
    /// faixa em alvo de jogador ou de "any target". As posições do spec são
    /// `base..base + spec.slots()`.
    pub(super) fn push_spec(&mut self, spec: TargetSpec) -> Parsed<u8> {
        let base = u8::try_from(target_slot_count(&self.specs))
            .map_err(|_| Unsupported::new("habilidade com alvos demais"))?;
        self.specs.push(spec);
        Ok(base)
    }

    /// "up to N target ..." — CR 601.2c: a mágica pode ser lançada escolhendo
    /// menos, inclusive nenhum.
    ///
    /// `allow(dead_code)` porque continua sem chamador: quem emite "up to N"
    /// (`effect_object::counted_battlefield` e `counted_graveyard`, 21/08/2026)
    /// chama `objects_count(0, N, ..)` direto, para que "up to" e "one or two"
    /// tenham UM caminho só. Este atalho fica como vocabulário; tirar o allow
    /// no primeiro que o chamar de fato.
    ///
    /// Devolve **uma referência por posição**, na ordem. Efeito que age em
    /// cada um dos alvos precisa referenciar todas as posições (uma
    /// `Effect::Sequence` com um ramo por `ObjRef`): posição não escolhida
    /// guarda o sentinela vazio e o efeito ali não acha objeto nenhum, que é
    /// exatamente o que "up to" quer dizer.
    #[allow(dead_code)]
    pub(super) fn objects_up_to(
        &mut self,
        max: u8,
        selector: Selector,
        description: &str,
    ) -> Parsed<Vec<ObjRef>> {
        self.objects_count(0, max, selector, description)
    }

    /// Faixa qualquer de alvos de objeto — "one or two target creatures" é
    /// `objects_count(1, 2, ..)`, e "up to two target creatures" é
    /// `objects_count(0, 2, ..)`.
    ///
    /// O `allow(dead_code)` saiu em 21/08/2026: `effect_object` passou a emitir
    /// alvo contado, então o compilador tem de voltar a vigiar esta função —
    /// com o allow, o dia em que o último produtor sumisse passaria calado.
    pub(super) fn objects_count(
        &mut self,
        min: u8,
        max: u8,
        selector: Selector,
        description: &str,
    ) -> Parsed<Vec<ObjRef>> {
        let spec = TargetSpec::count(min, max, TargetKind::Object(selector), description);
        let slots = spec.slots();
        let base = self.push_spec(spec)?;
        (0..slots)
            .map(|k| {
                u8::try_from(base as usize + k)
                    .map(ObjRef::Target)
                    .map_err(|_| Unsupported::new("habilidade com alvos demais"))
            })
            .collect()
    }
    pub(super) fn object(&mut self, selector: Selector, description: &str) -> Parsed<ObjRef> {
        let i = self.push(TargetKind::Object(selector), description)?;
        Ok(ObjRef::Target(i))
    }
    /// Igual a [`Self::objects_count`], mas para "target" SEM substantivo
    /// depois — "deals 2 damage to each of two targets" (CR 115.1: qualquer
    /// alvo legal, o mesmo cardápio de [`Self::any_target`], só que contado).
    /// `objects_count` não serve aqui porque não há sintagma nenhum para
    /// `parse_filter_phrase` ler; o "filtro" é fixo, não vem do texto.
    pub(super) fn any_targets_count(
        &mut self,
        min: u8,
        max: u8,
        description: &str,
    ) -> Parsed<Vec<ObjRef>> {
        let spec = TargetSpec::count(
            min,
            max,
            TargetKind::ObjectOrPlayer(any_target_objects(), PlayerRef::Each),
            description,
        );
        let slots = spec.slots();
        let base = self.push_spec(spec)?;
        (0..slots)
            .map(|k| {
                u8::try_from(base as usize + k)
                    .map(ObjRef::Target)
                    .map_err(|_| Unsupported::new("habilidade com alvos demais"))
            })
            .collect()
    }
    pub(super) fn player(&mut self, who: PlayerRef, description: &str) -> Parsed<PlayerRef> {
        let i = self.push(TargetKind::Player(who), description)?;
        Ok(PlayerRef::Target(i))
    }
    pub(super) fn any_target(&mut self, description: &str) -> Parsed<ObjRef> {
        let i = self.push(TargetKind::ObjectOrPlayer(any_target_objects(), PlayerRef::Each), description)?;
        Ok(ObjRef::Target(i))
    }
    /// "target player or planeswalker" — a mesma escolha de "any target" sem a
    /// criatura. `who` restringe só o lado jogador: "target opponent or
    /// planeswalker" tira você da lista de jogadores, mas o texto não diz nada
    /// sobre quem controla o planeswalker.
    pub(super) fn planeswalker_or_player(
        &mut self,
        who: PlayerRef,
        description: &str,
    ) -> Parsed<ObjRef> {
        let objects = Selector::battlefield(Filter::HasType(CardType::Planeswalker));
        let i = self.push(TargetKind::ObjectOrPlayer(objects, who), description)?;
        Ok(ObjRef::Target(i))
    }
    pub(super) fn spell(&mut self, filter: Filter, description: &str) -> Parsed<ObjRef> {
        let i = self.push(TargetKind::SpellOnStack(filter), description)?;
        Ok(ObjRef::Target(i))
    }
}

impl Targets {
    /// Índice e descrição do último alvo de objeto já coletado.
    ///
    /// É o que resolve a anáfora do oráculo (CR 601.2c): em "destrua a criatura
    /// alvo. Ela não pode ser regenerada", "ela" é o alvo que a frase anterior
    /// escolheu. Olhar só para trás não é limitação, é a regra — a lista é
    /// preenchida na ordem do texto, então pronome que aparece antes do
    /// primeiro alvo não tem antecedente e a frase tem de continuar reprovando.
    pub(super) fn last_object(&self) -> Option<(u8, &str)> {
        let bases = mtg_core::ir::target_slot_bases(&self.specs);
        self.specs.iter().enumerate().rev().find_map(|(i, spec)| {
            if !matches!(spec.kind, TargetKind::Object(_) | TargetKind::ObjectOrPlayer(..)) {
                return None;
            }
            // Primeira posição do spec: "ela" retoma o primeiro alvo daquela
            // frase, e num "up to two" as demais posições são as companheiras.
            Some((u8::try_from(*bases.get(i)?).ok()?, spec.description.as_str()))
        })
    }

    /// Índice do último alvo de jogador já coletado, para "that player".
    pub(super) fn last_player(&self) -> Option<u8> {
        let bases = mtg_core::ir::target_slot_bases(&self.specs);
        self.specs.iter().enumerate().rev().find_map(|(i, spec)| {
            matches!(spec.kind, TargetKind::Player(_))
                .then(|| u8::try_from(*bases.get(i)?).ok())?
        })
    }

    /// Marca que a FONTE ("~"/"itself") acaba de ser lida como objeto — ponto
    /// de referência para ["Self::last_it_antecedent"] disputar recência com o
    /// último alvo.
    pub(super) fn note_self_object(&mut self) {
        self.self_mention_at = Some(self.specs.len());
    }

    /// Antecedente de "it": o último alvo de objeto OU a última menção da
    /// própria fonte, o que tiver sido escrito depois no texto.
    ///
    /// Ao contrário de [`Self::last_object`] (usado por "that X"), este não
    /// tem preferência fixa por alvo — a fonte não empurra `TargetSpec`
    /// nenhum, então sem comparar as duas posições "it" nunca resolveria para
    /// ela mesmo quando é claramente quem o texto acabou de citar.
    pub(super) fn last_it_antecedent(&self) -> Option<ObjRef> {
        let bases = mtg_core::ir::target_slot_bases(&self.specs);
        let target = self.specs.iter().enumerate().rev().find_map(|(i, spec)| {
            if !matches!(spec.kind, TargetKind::Object(_) | TargetKind::ObjectOrPlayer(..)) {
                return None;
            }
            Some((i, u8::try_from(*bases.get(i)?).ok()?))
        });
        match (target, self.self_mention_at) {
            // A fonte só vence quando foi mencionada DEPOIS deste alvo — se
            // `self_mention_at` for menor ou igual ao índice do alvo, o alvo
            // já existia (ou foi criado) depois dela.
            (Some((i, idx)), Some(seq)) => {
                Some(if seq > i { ObjRef::SelfObject } else { ObjRef::Target(idx) })
            }
            (Some((_, idx)), None) => Some(ObjRef::Target(idx)),
            (None, Some(_)) => Some(ObjRef::SelfObject),
            (None, None) => None,
        }
    }

    /// Marca que `selector` acaba de ser devolvido como um GRUPO de objetos
    /// (`ObjRef::All`), descrito por `description` (a frase do oráculo que o
    /// gerou) — ponto de referência para [`Self::last_all_antecedent`] e
    /// [`Self::last_all_matching`] retomarem o mesmo conjunto.
    pub(super) fn note_all(&mut self, selector: Selector, description: &str) {
        self.last_all = Some((selector, description.to_string()));
    }

    /// Antecedente de "they"/"them": o último GRUPO de objetos devolvido,
    /// reconstruído como um novo `ObjRef::All` sobre o MESMO seletor —
    /// "Untap all creatures you control. They gain hexproof..." fala das
    /// mesmas criaturas, não de uma escolhida entre elas. `None` quando
    /// nenhuma frase anterior devolveu um grupo assim (alvo único, "it",
    /// "that X" continuam noutro caminho — este é só para o plural).
    pub(super) fn last_all_antecedent(&self) -> Option<ObjRef> {
        let (selector, _) = self.last_all.as_ref()?;
        grupo_sobrevive_a_frase_seguinte(selector).then(|| ObjRef::All(selector.clone()))
    }

    /// Antecedente de "those X" — o demonstrativo plural COM substantivo:
    /// "Put a +1/+1 counter on each creature you control. Those creatures
    /// gain vigilance..." (Felidar Retreat, Spider-Man). Ao contrário de
    /// [`Self::last_all_antecedent`] ("they"/"them", sem substantivo para
    /// checar), aqui `noun` (já singular — "creatures" chega como
    /// "creature") precisa aparecer na frase que gerou o grupo, para que
    /// "those artifacts" não retome um grupo de criaturas só porque as duas
    /// frases vieram na mesma habilidade — a mesma disciplina de
    /// [`super::selector::matches_antecedent`] para o singular, aplicada ao
    /// plural. (29/08/2026)
    pub(super) fn last_all_matching(&self, noun: &str) -> Option<ObjRef> {
        let (selector, description) = self.last_all.as_ref()?;
        (description.contains(noun) && grupo_sobrevive_a_frase_seguinte(selector))
            .then(|| ObjRef::All(selector.clone()))
    }

    /// Liga [`Self::in_trigger_body`] para o resto da vida desta `Targets` —
    /// chamar antes de compilar o corpo de uma habilidade disparada. Nunca
    /// precisa desligar: cada habilidade ganha sua própria `Targets` nova
    /// (`Targets::default()`), então o sinal nunca vaza para a próxima.
    /// Ligado por `trigger.rs::parse_triggered` antes de
    /// `parse_effect_block`, no mesmo ponto do antecedente de objeto.
    pub(super) fn mark_trigger_body(&mut self) {
        self.in_trigger_body = true;
    }

    /// Estamos dentro do corpo de uma habilidade disparada? Ver o comentário
    /// do campo `in_trigger_body` para o porquê.
    pub(super) fn in_trigger_body(&self) -> bool {
        self.in_trigger_body
    }
}

#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Contrato da Fase 3 da ponte do Forge (dividir, reordenar, pagar com o modo
//! manual), com as MESMAS fixtures que o lado Java grava e confere
//! (`ContratoFase3Test`). Mudança de formato num lado quebra o teste do outro.

use mtg_server::forge::fio::{ComandoPonte, QuadroPonte};
use mtg_server::human::Resposta;
use mtg_server::protocol::{ClientMessage, FonteIndisponivel, ModoDaOrdem, ServerFrame};

macro_rules! contrato {
    ($arquivo:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/forge-ponte/src/test/resources/contrato/",
            $arquivo
        ))
    };
}

const RICAS: [(&str, &str); 4] = [
    ("dividir", contrato!("quadro-ask-dividir.json")),
    ("reordenar", contrato!("quadro-ask-reordenar.json")),
    ("videncia", contrato!("quadro-ask-videncia.json")),
    ("pagar-manual", contrato!("quadro-ask-pagar-manual.json")),
];

/// O `ask` rico vira o `Choice` da mesa SEM reinterpretar: o JSON que vai ao
/// cliente é o da ponte, com `type` trocado e sem o `defaultIndex` (que fica
/// no servidor). O detalhe (`divide`/`order`/`mana`) passa inteiro, inclusive
/// os `null` e a carta do item da ordem.
#[test]
fn as_perguntas_ricas_viram_choice_sem_reinterpretar() {
    for (nome, texto) in RICAS {
        let mut esperado: serde_json::Value = serde_json::from_str(texto).unwrap();
        let frame = QuadroPonte::ler(texto).unwrap_or_else(|e| panic!("{nome}: {e}")).para_frame(0);
        let Some(frame @ ServerFrame::Choice { .. }) = frame else {
            panic!("{nome}: não virou Choice");
        };
        let obj = esperado.as_object_mut().unwrap();
        obj.insert("type".into(), "choice".into());
        obj.remove("defaultIndex");
        assert_eq!(serde_json::to_value(&frame).unwrap(), esperado, "{nome}");
    }
}

#[test]
fn dividir_traz_alvos_tetos_e_o_padrao_que_fecha() {
    let Some(ServerFrame::Choice { kind, options, detalhe, .. }) =
        QuadroPonte::ler(contrato!("quadro-ask-dividir.json")).unwrap().para_frame(0)
    else {
        panic!("não virou Choice");
    };
    assert_eq!(kind.as_deref(), Some("divide"));
    assert_eq!(options.len(), 1, "o índice que sobra é a divisão padrão");
    let d = detalhe.divide.expect("divide");
    assert!(detalhe.order.is_none() && detalhe.mana.is_none());
    assert_eq!((d.total, d.min, d.unit.as_str(), d.source), (3, 1, "dano", Some(9)));
    assert_eq!(d.targets.iter().map(|a| a.suggested).sum::<i32>(), d.total);
    assert_eq!(d.targets[0].objects, vec![30]);
    assert_eq!(d.targets[1].players, vec![1]);
}

#[test]
fn reordenar_e_videncia_trazem_a_carta_inteira() {
    let Some(ServerFrame::Choice { detalhe, .. }) =
        QuadroPonte::ler(contrato!("quadro-ask-reordenar.json")).unwrap().para_frame(0)
    else {
        panic!("não virou Choice");
    };
    let o = detalhe.order.expect("order");
    assert_eq!(o.mode, ModoDaOrdem::Sequence);
    assert_eq!(o.first_label, "Mais perto do topo");
    assert!(o.top_label.is_none() && o.bottom_label.is_none());
    let carta = o.items[2].card.as_ref().expect("a carta do item");
    assert_eq!(carta.name.as_deref(), Some("Ponder"));
    assert_eq!(carta.art_key.as_deref(), Some("Ponder"));

    let Some(ServerFrame::Choice { detalhe, .. }) =
        QuadroPonte::ler(contrato!("quadro-ask-videncia.json")).unwrap().para_frame(0)
    else {
        panic!("não virou Choice");
    };
    let v = detalhe.order.expect("order");
    assert_eq!(v.mode, ModoDaOrdem::TopBottom);
    assert_eq!(v.bottom_label.as_deref(), Some("Fundo do grimório"));
    assert!(v.bottom_ordered);
}

#[test]
fn pagar_manual_aponta_cada_indice_para_a_opcao_certa() {
    let Some(ServerFrame::Choice { kind, options, detalhe, .. }) =
        QuadroPonte::ler(contrato!("quadro-ask-pagar-manual.json")).unwrap().para_frame(0)
    else {
        panic!("não virou Choice");
    };
    assert_eq!(kind.as_deref(), Some("payMana"));
    let m = detalhe.mana.expect("mana");
    assert_eq!(m.remaining, "{2}{R}");
    assert_eq!(options[m.auto.unwrap()].label, "Pagar automaticamente");
    assert_eq!(options[m.cancel.unwrap()].label, "Cancelar");
    for &i in &m.sources {
        assert!(options[i].label.starts_with("Pagar com "), "{:?}", options[i]);
        assert_eq!(options[i].objects.len(), 1, "a fonte é a carta");
    }
    assert!(options[m.pool[0]].objects.is_empty());
    assert!(m.life.is_none());
    assert!(m.unavailable.is_empty(), "o fixture não tem fonte indisponível");
}

/// Fonte de mana que não paga agora (`unavailable`), no pagamento REAL da
/// partida da Cascading Cataracts (Leaden Myr com enjoo de invocação): chega
/// ao `Choice` da mesa exatamente como a ponte escreveu. Antes o serde a
/// descartava em silêncio.
#[test]
fn fonte_indisponivel_vai_a_mesa_como_a_ponte_mandou() {
    let linha = contrato!("roteiro-cataracts-asks.jsonl")
        .split('\n')
        .find(|l| l.contains("\"unavailable\""))
        .expect("a partida da Cataracts tem um pagamento com fonte indisponível");
    let mut esperado: serde_json::Value = serde_json::from_str(linha).unwrap();
    let frame = QuadroPonte::ler(linha).unwrap().para_frame(0).unwrap();
    let ServerFrame::Choice { kind, detalhe, .. } = &frame else {
        panic!("o pagamento não virou Choice");
    };
    assert_eq!(kind.as_deref(), Some("payMana"));
    let m = detalhe.mana.as_ref().expect("mana");
    assert_eq!(m.unavailable.len(), 1, "{:?}", m.unavailable);
    let FonteIndisponivel { label, objects, reason } = &m.unavailable[0];
    assert_eq!((label.as_str(), objects.as_slice()), ("Leaden Myr", &[102u32][..]));
    assert!(reason.contains("enjoo"), "{reason}");

    let obj = esperado.as_object_mut().unwrap();
    obj.insert("type".into(), "choice".into());
    obj.remove("defaultIndex");
    assert_eq!(serde_json::to_value(&frame).unwrap(), esperado, "ida e volta sem perder campo");
}

/// Sem fonte indisponível o campo não sai, nem como `[]` — o frame das
/// perguntas de sempre fica idêntico ao de antes. `[]` explícito e item sem
/// `objects` também desserializam (a ponte nunca manda, o tipo deixa).
#[test]
fn sem_fonte_indisponivel_o_campo_nao_sai() {
    let frame = QuadroPonte::ler(contrato!("quadro-ask-pagar-manual.json")).unwrap().para_frame(0).unwrap();
    let saiu = serde_json::to_value(&frame).unwrap();
    assert!(saiu["mana"].is_object() && saiu["mana"].get("unavailable").is_none(), "{saiu}");

    let mut bruto: serde_json::Value = serde_json::from_str(contrato!("quadro-ask-pagar-manual.json")).unwrap();
    bruto["mana"]["unavailable"] = serde_json::json!([]);
    let frame = QuadroPonte::ler(&bruto.to_string()).unwrap().para_frame(0).unwrap();
    assert!(serde_json::to_value(&frame).unwrap()["mana"].get("unavailable").is_none(), "[] some na volta");

    bruto["mana"]["unavailable"] = serde_json::json!([{"label": "Llanowar Elves", "reason": "x"}]);
    let Some(ServerFrame::Choice { detalhe, .. }) = QuadroPonte::ler(&bruto.to_string()).unwrap().para_frame(0) else {
        panic!("não virou Choice");
    };
    let m = detalhe.mana.expect("mana");
    assert_eq!(m.unavailable, vec![FonteIndisponivel { label: "Llanowar Elves".into(), objects: vec![], reason: "x".into() }]);
}

/// O que o servidor escreve no stdin é o MESMO JSON das fixtures que o Java lê.
#[test]
fn respostas_saem_como_as_fixtures() {
    let casos = [
        (Resposta::Divisao { seq: 31, quantias: vec![1, 2] }, contrato!("quadro-answer-dividir.json")),
        (Resposta::Ordem { seq: 32, topo: vec![2, 0, 1], fundo: vec![] }, contrato!("quadro-answer-ordenar.json")),
        (Resposta::Ordem { seq: 34, topo: vec![1], fundo: vec![0] }, contrato!("quadro-answer-videncia.json")),
    ];
    for (resposta, fixture) in casos {
        let linha = ComandoPonte::from(resposta).linha().unwrap();
        assert!(!linha.contains('\n'));
        let escrito: serde_json::Value = serde_json::from_str(&linha).unwrap();
        let esperado: serde_json::Value = serde_json::from_str(fixture).unwrap();
        assert_eq!(escrito, esperado);
    }
}

/// O cliente manda `divide`/`order` no `/ws/match`; `bottom` ausente vale
/// vazio. Quantia negativa ou índice negativo nem desserializa (tipos sem
/// sinal): entrada hostil não chega ao motor.
#[test]
fn mensagens_do_cliente() {
    let m: ClientMessage = serde_json::from_str(r#"{"type":"divide","seq":3,"amounts":[1,2]}"#).unwrap();
    assert!(matches!(m, ClientMessage::Divide { seq: 3, ref amounts } if amounts == &vec![1, 2]));
    let m: ClientMessage = serde_json::from_str(r#"{"type":"order","seq":4,"top":[1,0]}"#).unwrap();
    assert!(matches!(m, ClientMessage::Order { seq: 4, ref top, ref bottom } if top == &vec![1, 0] && bottom.is_empty()));
    assert!(serde_json::from_str::<ClientMessage>(r#"{"type":"divide","seq":3,"amounts":[-1,4]}"#).is_err());
    assert!(serde_json::from_str::<ClientMessage>(r#"{"type":"order","seq":3,"top":[-1]}"#).is_err());
    assert!(serde_json::from_str::<ClientMessage>(r#"{"type":"divide","seq":3}"#).is_err(), "sem amounts");
}

/// A partida real do roteiro da Fase 3 (Forge de verdade): toda linha
/// desserializa, as perguntas ricas chegam com o detalhe, e o arquivo fecha
/// com o `done`.
#[test]
fn trecho_real_da_fase3() {
    let quadros: Vec<QuadroPonte> = contrato!("roteiro-fase3-asks.jsonl")
        .split('\n')
        .filter(|l| !l.trim().is_empty())
        .map(|l| QuadroPonte::ler(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect();
    let (mut dividir, mut ordem, mut pagar, mut recusa) = (0, 0, 0, false);
    for q in &quadros {
        match q {
            QuadroPonte::Ask(p) => match p.kind.as_deref() {
                Some("divide") => dividir += usize::from(p.detalhe.divide.is_some()),
                Some("order") => ordem += usize::from(p.detalhe.order.is_some()),
                Some("payMana") => pagar += usize::from(p.detalhe.mana.is_some()),
                _ => assert!(p.detalhe.e_vazio(), "pergunta de sempre com detalhe: {p:?}"),
            },
            QuadroPonte::Rejected { message, .. } => recusa |= message.starts_with("a soma tem de dar"),
            _ => {}
        }
    }
    assert!(dividir >= 1 && ordem >= 1 && pagar >= 5, "dividir={dividir} ordem={ordem} pagar={pagar}");
    assert!(recusa, "a divisão errada voltou recusada");
    assert!(matches!(quadros.last(), Some(QuadroPonte::Done(_))));
}

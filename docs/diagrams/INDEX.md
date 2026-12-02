# Índice de diagramas

Uma linha por diagrama: o que mostra e de quais fontes ele depende. Fonte
editada → atualize o diagrama e esta linha na mesma tarefa.

Os diagramas anteriores a 12/10/2026 ainda não têm linha aqui
(arquitetura-mtgpro, camada-visual, caminho-do-baralho-ate-a-mesa,
ciclo-de-vida-da-partida, coleta-de-decisao-forge-vs-mtgpro,
mesa-de-duelo-forge, onde-as-cartas-travam).

- [fontes-de-carta-com-forge](fontes-de-carta-com-forge.html) — ordem das fontes de comportamento de carta (Lua → compilador de oráculo → tradutor de scripts do Forge → não jogável) até o IR e o motor; Fase 1 implementada em 12/10/2026 (crate mtg-forge-ir, terceira passada em compile/forge.rs, índice único em forge_fonte.rs, liberação por regra no forge-portao); Fase 2 em 12/10/2026 (N2 na bancada, triagem, barreiras bloqueadas.txt e quarentena-java.txt no sync); Fase 4 em 12/10/2026 (liberadas.txt medido pelo portão no banco real: 93 regras, 98,60% global, 22 cartas jogam via Forge) — fontes: crates/mtg-import/src/compile/, crates/mtg-import/src/forge_fonte.rs, crates/mtg-import/src/portao.rs, crates/mtg-import/src/bancada.rs, crates/mtg-forge-ir/, data/ponte-forge/plano-tradutor.md
- [estrategia-cartas-por-deck](estrategia-cartas-por-deck.html) — estratégia de 01/12/2026 para o laboratório de decks Commander de 4: relatório de cobertura por deck decide o motor (100% no motor próprio = simulação rápida; senão o Forge joga e simula), cartas que faltam viram fila (deck mais perto de 100% primeiro), ganham regra e só são promovidas com teste por carta (regras oficiais desempatam o Forge) — fontes: data/catalog.db, crates/mtg-server/src/protocol.rs, crates/mtg-server/src/sim.rs, crates/mtg-ai/, tools/forge-ponte/, decks em AppData/Roaming/Forge/decks/commander

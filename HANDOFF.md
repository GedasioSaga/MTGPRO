# HANDOFF — MTGPRO (simulador de Magic)

**Atualizado:** 2026-10-12, manhã (lista de 12 melhorias entregue; símbolos oficiais; motor do Forge jogável com você na mesa; tradutor do Forge fundido e medido)
**Diretório:** `C:\dev\Jogo Magic` (movido do OneDrive em 16/10/2026)
**Remoto:** https://github.com/GedasioSaga/MTGPRO — público, MIT, branch `main`

---

## Sessão 08-09/12/2026: 0.2.9 PUBLICADA em 09/12 (carta nas confirmações)

### Objetivo
Mostrar a carta nas perguntas de sim/não do Forge (vigiar 1 carta: "Colocar X no topo do grimório ou no cemitério?"; "Usar a habilidade de X?"), sem a linha "Nome (id)" e com a frase do vigiar traduzida. Publicada com o OK do usuário.

### Estado atual
- `1485c68`: a ponte guarda o `card` que o `InputConfirm` passa em `showPromptMessage` (`GuiPonte.cartaPorInput`) e o manda inteiro no `cards` do `ask`, em qualquer zona (`PerguntasRicas.cartasDaConfirmacao`); `Textos.semCabecalhoDaCarta` tira a linha "Nome (id)"; regra nova para `lblPutCardsOnTheTopLibraryOrGraveyard`. Na web, `cartaDaConfirmacao` (`perguntasRicas.ts`) e o `CardFace` de 140 px no `PromptPanel` (hover/clique = `onFocus`). Fixture `?fixture=confirmarComCarta`.
- `3228ee4`: versão 0.2.9. Notas em `scratchpad/notas-0.2.9.md`, log em `scratchpad/build-0.2.9.log` (scratchpad da sessão 606195822788).

### Próximos passos
- Jogar uma carta com vigiar 1 contra o Forge e ver a carta com a imagem real (só foi vista na fixture, sem o servidor de imagens).
- Ver se alguma confirmação com carta no campo fica estranha com a carta repetida no painel.

### Critério de pronto
- Na partida contra o Forge, o vigiar de 1 carta mostra a imagem da carta sob a pergunta em português, sem "(id)", e o hover abre a carta no painel da imagem.

### Evidência
- Ponte: `mvn -B -o -f tools/forge-ponte/pom.xml test`: Tests run: 249, Failures: 0. Os 3 testes novos nasceram vermelhos (`TextosTest`, `CartasForaDaMesaTest`).
- Web: `node --test --experimental-strip-types src/components/forge/panels/perguntasRicas.test.ts`: 25 pass, 0 fail; `tsc -p tsconfig.app.json --noEmit` e `oxlint` com exit 0.
- Rust: `cargo test -p mtg-server --lib forge::fio`: 34 passed.
- Release: sha256 do setup do rascunho = local (`7c81b54e…d396`); `javap` do `forge-ponte.jar` do pacote lista `semCabecalhoDaCarta` e `cartasDaConfirmacao`; `latest.json` público = 0.2.9.

---

## Sessão 05-06/12/2026: 0.2.8 PUBLICADA em 06/12

### Objetivo
O mesmo da seção abaixo: Laboratório com recomendações precisas, a IA jogando o melhor possível (medido) e as cartas funcionando. A 0.2.8 entrega o que foi provado. Publicar só com o OK do usuário.

### Estado atual
- **Commits novos na `jogabilidade-forge`:**
  - `8123b82`: 41 cartas sem `AI:RemoveDeck:All` em `tools/forge-ponte/forge-patches`. O manifesto passou de 6 para 47 arquivos, gerado por `scratchpad/lab/gerar-patches-marca.cjs` com a mesma regex do ambiente testado.
  - `ea1fcf5` + `e5879d5`: backport do commit oficial do Forge `752c281c7e` ("Fix blanket effects slow down"), em `tools/forge-ponte/forge-motor/`, com o patch e o README da receita.
  - `6d7c19b`: versão 0.2.8.
  - `6a276a1`: a IA tem 15 s por decisão no Laboratório (`aiTimeoutS` no `start`; `TEMPO_DA_IA_S` em `laboratorio/motor.rs`). A mesa contra o humano não manda o campo e fica nos 5 s. Medido em 17 mesas: decisões perdidas caíram de 31 para 1, e o tempo médio não subiu. **Ainda NÃO está no instalador da 0.2.8 já montado; refazer o build.**
- **Memória:** um vite órfão do E2E chegou a 11,9 GB e fez o sistema matar o build e os experimentos duas vezes. O `TaskStop` não mata o processo neto no Windows. Antes de rodar coisa longa, confira `Get-CimInstance Win32_Process`.
- **Clone do Forge (`%LOCALAPPDATA%\mtgpro\forge`)** com o patch do motor (3 arquivos de `forge-game`) e os 47 patches de carta aplicados. O `aplicar.cjs --verificar` dá exit 0.
- **`~/.m2` forge-game:** o jar foi trocado pelo que tem o patch, instalado com `flatten` a partir do clone. Original guardado em `scratchpad/m2-backup-forge-game/`, sha256 `95795F9E…`.
- **Trava que sobra no motor:** o baralho **The First Sliver**. Com uns 20 slivers em campo dando habilidades uns aos outros, cada habilidade que a IA avalia refaz a checagem de estáticas. 36% das mesas com ele não terminam, contra 7,6% no geral (238 mesas, `node prazo-por-deck.mjs ...`). O Forge oficial ainda não tem correção. Ficou de fora: mexer no motor de regras é arriscado. Vai nas notas como "Conhecido".
- **Prazo de 1800 s mantido:** com o motor novo, `mo023` precisa de 773 a 1464 s, conforme a carga da máquina.
- **Build local da 0.2.8:** `node scripts/publicar-versao.cjs` deu verde, sem envio (`MTGPRO_0.2.8_x64-setup.exe`, 92,2 MB, assinatura conferida). Nas cartas do pacote, Vampiric Tutor, Sylvan Library e Clock of Omens vão sem a marca, e Doomsday com ela. O jar do pacote tem `canStaticLookaheadChangeAnything`. **Refeito em 06/12** sobre o `9c55ba5`, sozinho na máquina:
  - `MTGPRO_0.2.8_x64-setup.exe`, 92,1 MB; a assinatura confere com a chave pública; `latest.json` = 0.2.8; nada enviado;
  - o `javap` do `forge/forge-ponte.jar` do pacote lista `hasModeThatLoops` (0002), `canStaticLookaheadChangeAnything` (0001) e `tempoDaIaS` (`6a276a1`);
  - log em `scratchpad/build-0.2.8b.log`. Notas da release em `scratchpad/notas-0.2.8.md`, já com os 15 s e o laço da IA.
- **Perfis de IA: decidido manter o Default** (06/12). O teste `runs-perfis-15` teve 240 mesas, 238 válidas, 2 por prazo e 0 fora do contrato. Foram 4 perfis por mesa, com rodízio de lugar, `ponte-to2.jar` e 15 s.
  - Cautious ganhou 72, Reckless 63, Default 51 e Experimental 51.
  - O qui-quadrado contra "todos iguais" deu 5,28, abaixo do corte de 5%, que é 7,81.
  - No confronto direto, Cautious × Default ficou 72-51, z=1,89. Não passa nem no corte de 5% (1,96), e o Laboratório pede z=3.
  - Para separar uma diferença desse tamanho com z=3, seriam precisas umas 600 mesas.
  - Scripts: `node analisa-perfis.mjs runs-perfis-15` e `node perfis-pares.mjs runs-perfis-15`.
- **Laço da IA com feitiço modal (patch `forge-motor/0002`, 06/12):** m040-r2 e m049-r3 davam `StackOverflowError` na IA.
  - Causa: copiar um Return the Favor ou um Jeska's Will que esteja na pilha.
  - Conserto em `CopySpellAbilityAi`, no clone (`forge-ai`). Instalado no `~/.m2`, com backup do jar original em `scratchpad/m2-backup-forge-ai/` (sha256 `7b52c47e…`).
  - Ponte: 246 testes verdes. Jar do lab: `scratchpad/lab/ponte-to4.jar`.
  - Primeiro jar (`to3`, só o modo de cópia): m040-r2 ficou com 0 exceções, mas m049-r3 seguiu com o 2º ciclo (Jeska's Will). O `to4` cobre os dois.
  - **Medido** em `runs-loop-check`: as 104 mesas dos perfis com Urabrask, Krenko, Kuja ou Gishath, com `to4`, contra as mesmas mesas em `runs-perfis-15`.
    - Antes: 104 válidas e 4 mesas com exceção sem timeout (m040-r0, m040-r2, m049-r2, m049-r3).
    - Depois: 104 válidas, 0 `StackOverflowError` (`grep -l StackOverflowError err-loop/*` dá 0) e 0 exceções fora os timeouts. Timeouts: 9 antes, 10 depois.
    - 98 das 104 deram o mesmo vencedor e o mesmo número de turnos. Das 6 que mudaram, 3 tinham o laço, 2 têm timeout (dependem do relógio) e 1 (m037-r0) manteve o vencedor e teve 2 turnos a menos.
    - Mediana de tempo: 62 s antes, 75 s depois. As partidas são as mesmas e o conserto é uma checagem barata, então a diferença deve ser carga da máquina, não o patch.
- **`labcli.mjs`:** grava `excecoesVistas`, e com `ERR_DIR` grava o stderr inteiro por mesa.

### Próximos passos
1. ~~Conferir `runs-loop-check`~~ (feito, 06/12: 0 laços e 104/104 válidas).
2. ~~Refazer o build da 0.2.8~~ (feito, 06/12; ver Estado atual).
3. ~~Publicar~~ (feito, 06/12, com o OK do usuário). Passos:
   - gitleaks nos 21 commits: "no leaks found";
   - push de `jogabilidade-forge` (`1cf75d2..9aacf65`);
   - `--rascunho`: o build foi refeito no `9aacf65` e o rascunho `v0.2.8` tem 3 arquivos;
   - o setup baixado do rascunho tem o mesmo sha256 do local (`6e577304620c8f4a…`);
   - `--publicar`. O `latest.json` público responde 0.2.8.
4. O usuário atualiza o app e roda o Laboratório do Mothman: deve dar 0 "fora do contrato".
5. Limpeza ainda por fazer, que pede confirmação porque apaga arquivos:
   - o worktree `<scratchpad>/forge-fix` tem arquivos mexidos (das tentativas de install) e o `worktree remove` recusou; precisa de `--force`;
   - os backups `scratchpad/m2-backup-forge-game` e `m2-backup-forge-ai` só servem para desfazer os patches 0001 e 0002 no `~/.m2`.
6. A branch `jogabilidade-forge` ainda não foi juntada na `main`.

### Critério de pronto
- `latest.json` do GitHub = 0.2.8.
- No PC do usuário, depois de atualizar, o Laboratório do Mothman roda sem "fora do contrato".
- O `aplicar.cjs --verificar` passa no clone que gerou o pacote.

### Evidência
- **Suítes:**
  - web: `tsc -b` exit 0; `node --test`: 1062 de 1062;
  - servidor: `cargo test -p mtg-server`: 374 passed em 14 suítes; `cargo clippy -p mtg-server --all-targets -- -D warnings` limpo;
  - ponte: `mvn -o package`: 243 testes, `BUILD SUCCESS`, com o forge-game com o patch. O `javap` do `GameAction` no jar lista `canStaticLookaheadChangeAnything`.
- **Motor novo × antigo** (`runs-mothman` × `runs-mothman-motor`, 24 mesas): 21 idênticas. `mo023` deixa de estourar o prazo (ok em 773 s). `mo020` não se reproduz nem no motor antigo (651 × 663 linhas: timeout da IA). Tempo médio 230 s antes, 193 s depois. 0 linhas recusadas pelo Rust.
- **A/B das 41 cartas** (`node analisa-ab.mjs runs-ab-orig runs-ab-seguro`): 69 pares válidos. Nos decks afetados, A=54 e B=58 vitórias em 234 assentos. 33 das 41 cartas usadas. Alvo próprio só em aura de terreno no próprio terreno; Beast Within só mira oponente.

---

## Sessão 05/12/2026, noite: 0.2.7 publicada + Laboratório confiável

### Objetivo
Pedido do usuário (goal): Laboratório com recomendações precisas, a IA do Forge jogando o melhor possível (medido, não suposto), as cartas funcionando e a configuração mais recomendada.

### Estado atual
- **v0.2.7 PUBLICADA** (`latest.json` = 0.2.7). Script que o Forge embutido não lê sai do lote (`a6c3a3d`), ★ de comandante pelo `canBeCommander` (`dfa5b8f`), versão nova refaz a checagem. No PC do usuário: ambiente `0.2.7-3a025af+6f28bbb` ativo, 368 cartas novas aceitas (Ni'Var, Unicomplex), 25 recusadas (Hela, `CardSplitType.Vengeance`; 24 cartas Star Trek com Assimilate).
- **Commits na branch `jogabilidade-forge`, ainda sem versão:**
  - `1b2d865` miniatura da carta na tabela do Laboratório (já trocada no `web-dist` instalado do usuário);
  - `4a8aa55` o resumo da ponte traz `aiUnplayable` (cartas com `AI:RemoveDeck:All`, que o `AiController.java:1571` nunca joga) e `firstSeen` (turno próprio da 1ª compra; 0 = mão inicial). Jar novo em `tools/forge-ponte/target`, AINDA NÃO instalado no PC;
  - `4710abe` log do app em arquivo, `%LOCALAPPDATA%\mtgpro\logs\mtgpro.log`;
  - `e739010` aviso da JVM vai para o stderr (`-Xlog:disable -Xlog:all=warning:stderr -XX:+DisplayVMOutputToStderr`). Uma causa provada de "fora do contrato": com `-XX:ReservedCodeCacheSize=3m`, sem os flags caem 8 linhas não-JSON no stdout, com eles 0.
  - `a4930bd` (designer-opus) recomendação por carta: faixa de Newcombe, "presa na mão", "IA não joga" e painel por ordem de certeza; `c1199db` faixa do efeito com z=3 e no mínimo 5 partidas de cada lado. Com 95%, umas 4 de ~80 cartas sairiam "ajuda/pesa" por acaso;
  - `13ad33c` terreno não entra em `aiUnplayable`: a IA baixa terreno pelo `chooseLandsToPlay` e usa a mana dele, o que a marca não bloqueia;
  - `5c6fe4f` + `69f3383` bin `validar-fio`, que passa cada linha pelo `QuadroPonte::ler` do Rust, e o **conserto do "fora do contrato"**. Quando o planeswalker atacado morre no dano de iniciativa, o `CombatView` do Forge devolve o defensor com id -1, e o `ObjectId(u32)` recusava a linha. Estava em 6 de 23 partidas do Mothman com a ponte velha (todas `.view.cards[].attacking.Planeswalker=-1`). Com a ponte nova, `mo007`, `mo008`, `mo012` e `mo015` repetidas dão 0 linhas recusadas, com o mesmo vencedor, os mesmos turnos e as mesmas linhas (a IA é determinística pela semente). Também derrubava partida humano × Forge;
  - `0a9df63` prazo da partida do Laboratório passa de 900 para 1800 s. Partida longa não é partida travada: `mo008` levou 742 e 770 s nas duas vezes, e `mo014` estourou os 900 s no turno 38 sem timeout da IA.
- **E2E em andamento:** `target/debug/mtg-server.exe` na porta 8790, com `MTG_FORGE_JAR=scratchpad/lab/ponte-nova.jar` e o ambiente instalado, mais vite `MTG_SERVER=http://127.0.0.1:8790` na 5173. Os decks do usuário foram injetados no `localStorage` do Playwright. Rodada real do Mothman, 20 partidas.
- **Medições** (scratchpad `C:\Users\gedasio.filho\AppData\Local\Temp\claude\s\480819395099\scratchpad\lab\`, executor `labcli.mjs`, que usa o mesmo java/jar/ambiente do app):
  - perfis de IA: `runs-perfis`, 240 partidas em quadrado latino; analisar com `node analisa-perfis.mjs runs-perfis`. PAUSADO em 30/240, sem separação entre os perfis até aqui. Retomar com `PONTE_JAR=ponte-nova.jar VALIDADOR_FIO=validar-fio.exe node labcli.mjs perfis-60.json runs-perfis 4`, que pula as partidas já feitas;
  - Mothman com validador: `runs-mothman`, analisar com `node analisa-fio.mjs <dir>`;
  - fumaça por carta: `fum-sem.log`. Das 75 cartas `AI:RemoveDeck:All` dos 27 decks, sem a marca 47 passam a ser usadas e nenhuma dá exceção. Com a marca, o uso é 0;
  - A/B das 41 cartas "seguras" (sem Doomsday, Pact of Negation, Food Chain, Krark-Clan Ironworks, Altar of Dementia): `runs-ab-orig` × `runs-ab-seguro`, 80 mesas pareadas, com o uso de cada carta e o alvo em `usosAlvo`.
- Decks do usuário: `localStorage mtgpro.baralhos.v1`, lido pelo WebView2 com `--remote-debugging-port` (`scratchpad/cdp.mjs`). Cópia em `scratchpad/baralhos.json`.

### Próximos passos
1. Fechar as medições: escolher o perfil (só trocar o Default se a faixa do outro perfil ficar toda acima); decidir as cartas desbloqueadas por evidência (uso real sem alvo próprio, taxa de vitória do deck sem piora) e virar `forge-patches` (manifesto com `shaOriginal`).
2. Revisar e verificar o commit do designer (tsc, suíte, build, olhar a tela).
3. Instalar no PC do usuário: jar novo + `web-dist`. Pedir para rodar o Laboratório e ler `mtgpro.log` se aparecer "fora do contrato".
4. 0.2.8 só com o OK do usuário.

### Critério de pronto
- `node analisa-perfis.mjs runs-perfis` com 240 válidas e a decisão do perfil escrita com a faixa.
- A/B: 80 + 80 válidas, nenhum uso de carta desbloqueada com alvo próprio prejudicial sem explicação, e a taxa por deck no mundo desbloqueado sem queda fora da faixa.
- Tela do Laboratório mostrando "IA não joga", "presa na mão" e a faixa, vista no navegador; `tsc`, suíte web e `cargo test` verdes.

### Evidência
- `latest.json` do GitHub: `version 0.2.7`. Doctor Doom (Ni'Var/Unicomplex) no `labcli`: `status=ok`, sem "não conhece".
- `cargo test -p mtg-server --lib forge::fio`: 34 passed. `forge::processo`: 24 passed. `mvn package` da ponte: exit 0, e o resumo do teste sai com `aiUnplayable` e `firstSeen`.
- Piloto de perfis: 8/8 válidas, 0 fora do contrato, 131 s em média por partida.

---

## Sessão 05/12/2026: v0.2.6 publicada, Forge em PC sem Java

### Objetivo
Amigos do usuário viam "Motor do Forge indisponível: Java não encontrado". Causa: o instalador da 0.2.4/0.2.5 não levava Java nem os arquivos do Forge. Conserto: lançar a 0.2.6 (plano autossuficiente da sessão abaixo).

### Estado atual
- **Branch `jogabilidade-forge` @ `cc266d5`, enviada ao GitHub.** Nela entraram:
  - `forge-patches` commitado (`d75c374`), com as 6 cartas de IA. Nesting Grounds e Toxic Deluge entram **sem medição**, a pedido do usuário.
  - Merges sem conflito de `pedidos/ponte` (`8e36f05`), `pedidos/mesa` (`0618593`) e `pedidos/editor` (`a98891a`).
  - Versão 0.2.6.
- **Release `v0.2.6` publicada** (https://github.com/GedasioSaga/MTGPRO/releases/tag/v0.2.6), setup de 96,6 MB. Apps 0.2.4/0.2.5 veem a versão ao abrir.
- **Ficou de fora, para a 0.2.7:** o aviso de cartas novas no Menu e o selo no editor (passo 8 do plano autossuficiente). A checagem roda em silêncio.
- **Avulsos TRK** (`nivar_science_academy`, `the_unicomplex`) saíram do clone. Cópia em `scratchpad/avulsos-trk/` da sessão. Agora vêm pela checagem de cartas novas.
- **Pegadinha deste PC:** a pasta de instalação `%LOCALAPPDATA%\mtgpro\forge\` é a mesma do clone de desenvolvimento. O instalador põe `res-base/`, `meta/` e `ambientes/` dentro do clone, que ficam untracked. Num PC de amigo, a pasta só tem jar, `res-base` e `meta`.

### Próximos passos
1. Confirmar com um amigo que a atualização chegou e o Forge liga.
2. 0.2.7:
   - aviso de cartas novas no Menu e selo "esperando atualização do app" no editor;
   - **leva o `dfa5b8f`**: o ★ de comandante segue o `canBeCommander` do Forge (frase "can be your commander", Background, veículo lendário). O commit ainda não foi enviado ao GitHub. O `web-dist` do app instalado no PC do usuário já foi trocado em 05/12; o backup está em `web-dist.bak-0.2.6`.
3. IA: Toxic Deluge (escolher o X no `PumpAllAi`) e Nesting Grounds, com medição em `forge-patches/medir/`.
4. Juntar ou apagar os worktrees `jm-editor`, `jm-mesa` e `jm-ponte`, que já estão juntados. **ANTES de apagar**, rode `cmd /c rmdir <pasta>\web\node_modules`.

### Critério de pronto (cumprido em 05/12)
- Suítes verdes.
- App 0.2.6 instalado sem Java no ambiente e sem o clone sobe o Forge com o Java do pacote e abre uma mesa Commander de 4.
- `latest.json` da release mais recente diz 0.2.6.

### Evidência
- Web: `node --test --experimental-strip-types` deu 1034/1034. `tsc -b` exit 0. `node --test scripts/*.test.cjs` deu 12/12.
- Rust: `cargo test -p mtg-server -p mtg-db` exit 0, sem falha. Desktop: 9/9. `cargo clippy -p mtg-server -p mtg-db --all-targets -- -D warnings` exit 0.
- Java: `mvn test` na ponte deu 239 testes, 0 falhas.
- gitleaks: 97 commits desde v0.2.2, "no leaks found".
- Build: `publicar-versao.cjs --rascunho` exit 0. Saída: "jre (44.6 MB, 14 módulos)", "forge-res (29.0 MB, 34085 scripts no zip, 6 patches de IA)" e "assinatura do setup confere".
- Simulação de PC limpo:
  - setup: `MTGPRO_0.2.6_x64-setup.exe /S`;
  - ambiente: `forge-gui` do clone renomeado, `JAVA_HOME` removido, `PATH` sem java e `ProgramFiles` vazio;
  - resultado: `/api/engines` deu `{"forge":{"ok":true}}`, o único java rodando foi `%LOCALAPPDATA%\mtgpro\jre\bin\java.exe`, e a mesa de 4 chegou à pergunta "quem começa" (`scratchpad/mesa-0.2.6-limpo.jpeg`).
- `curl .../releases/latest/download/latest.json` deu `version 0.2.6`.

---

## Sessão 03-04/12/2026 — varredura, consertos, editor novo e app autossuficiente

### Objetivo
Com sub-agentes em paralelo: bugs, efeitos faltando e otimização. Depois vieram os pedidos de 04/12, que vêm com prints:
1. ícone;
2. tirar "jogável/sem regras";
3. cartas novas ao abrir;
4. editor novo;
5. clique direito;
6. aura da carta conjurável;
7. cartas fora do padrão;
8. +1/+1;
9. retrato do comandante;
10. defensor do ataque em outra cor.

Por último, o app autossuficiente: Forge e Java no instalador, e a checagem de cartas novas ao abrir.

### Estado atual
- **Branch `jogabilidade-forge` @ `d7b5010`** (v0.2.5, instalada no PC do usuário em 04/12 por volta das 13:50, não publicada). O GitHub está em `3a1dd60` (v0.2.4, publicada em 04/12 com o ok do usuário).
- **0.2.5 traz os itens 1, 2, 4 a 10:**
  - ícone 1A;
  - editor em mosaico por tipo, abas Análise/EDHREC/Carta e Expandir;
  - aura;
  - selos de marcador, P/T e escolha;
  - imagem do verso das cartas de duas faces e reserva no padrão;
  - menu de informação no clique direito;
  - retrato do comandante;
  - defensor em laranja.
- **Item 8 (+1/+1):** a ponte está certa (roteiro `roteiros/metallic-mimic.jsonl`). O Mimic só dá o marcador a quem entra depois dele.
- **Pendência visual da 0.2.5:** os 5 filtros de cor do catálogo do editor ficaram em coluna em vez de linha. Corrigir.
- **Em andamento:** workflow `wf_61534159-315` ("mtgpro-autossuficiente"), plano em `scratchpad/plano-autossuficiente.md`:
  - trilha Java em `C:\dev\jm-ponte`: res mínima e paridade do zip, depois `--validar` com `--fumaca`;
  - trilha Rust em `C:\dev\jm-mesa`: java do pacote e ambientes, depois GitHub, orquestrador e Scryfall com `/api/cartas-novas`;
  - trilha instalador em `C:\dev\jm-editor`: jlink do Temurin 17 e `forge-res` no `tauri.conf`.
- **Decisões do usuário (gravadas no gbrain):**
  - ativa na próxima abertura;
  - zip único (instalador de cerca de 96 MB);
  - com a partida de fumaça.
- **Limpeza de disco feita em 04/12:** de 2,4 para 23 GB livres. Os worktrees `.claude/worktrees` foram apagados, menos `agent-ad591…` e os 3 `wf_68b49cca`, que têm trabalho não juntado.
- **Worktrees vivos com junction em `web\node_modules`:** `C:\dev\jm-editor`, `jm-mesa`, `jm-ponte`. **ANTES de apagar uma delas**, remova a junction com `cmd /c rmdir <pasta>\web\node_modules`.

### Próximos passos
1. Quando o workflow voltar: rodar as suítes (web, `cargo test -p mtg-server -p mtg-db` e o crate do desktop, `mvn package`) e juntar as 3 branches `pedidos/*`.
2. Etapa web: aviso de cartas novas no Menu e selo "esperando atualização do app" no editor (passo 8 do plano), mais o conserto dos filtros de cor.
3. Teste de ponta a ponta (passo 9): instalar num perfil limpo, sem Java e sem clone, abrir offline, depois com o upstream falso, e jogar uma carta nova.
4. Build 0.2.6, instalar no PC do usuário e publicar com o ok dele (o envio ao GitHub público também precisa do ok).
5. **Sobra:**
   - aviso de ordem dos efeitos de substituição;
   - dia/noite, cópia, mutate e o Anel;
   - V6 (porta aleatória perde os decks);
   - V16 (GameView inteiro por quadro);
   - teste `interactions_annihilator` do motor próprio, quebrado pelo catálogo de 02/12;
   - IA das 6 cartas (Toxic Deluge e Nesting Grounds sem patch salvo).

### Critério de pronto
- Suítes verdes.
- Num perfil limpo, sem Java e sem `%LOCALAPPDATA%\mtgpro\forge`, o app instalado sobe uma mesa de 4 no Forge.
- Com o upstream falso, cartas novas aparecem na abertura seguinte com o aviso, e a carta inválida fica marcada.
- Offline, nenhum erro aparece.

### Evidência
- Logs: `scratchpad/suites-*.log` e `build-0.2.*.log`.
- Medição: `perf-medicao/` (mesa da 0.2.4 em 0,9 s até a 1ª pergunta com a reserva).
- Prints: `scratchpad/print-*.png` e `app-0.2.5-editor.png`.

---

## Sessão 12/10/2026, madrugada e manhã — LEIA ESTA PRIMEIRO

### Objetivo
Entregar a lista de 12 melhorias que o usuário deixou antes de sair ("vou deixar você trabalhando"). Em paralelo, avançar os dois motores do Forge: a ponte com o motor real e o tradutor de scripts.

### Estado atual
- **Branch:** `jogabilidade-forge` @ `1b64ebe` (sem push; ~217 commits locais). Servidor 8787 = tarefa `b7dh5hry7`, Vite 5173 = `blg7cuo53`.
- **Em andamento (10h30):**
  - Dois agentes em worktree fecham o Commander no Forge.
    - A, porta 8799/5198: dano de comandante, mulligan, conceder em mesa de 3-4, dividir dano de combate.
    - B, porta 8797/5199: dividir quantia, reordenar cartas, pagar mana manual.
  - Depois deles: merge dos dois, `mvn package`, rebuild e restart do servidor, `npm run build`, smoke por WebSocket.
- **1b64ebe:** o comandante passou a ser conjurável pela janela da zona de comando, e o ícone da coroa acende quando há jogada lá.
  - Relato: Urabrask + Ruby Medallion "não consigo jogar".
  - O Forge oferecia a jogada; `scratchpad/urabrask.mjs` prova "Pagar {1}{R}{R} para Urabrask".
  - Faltava o gesto na janela da zona.
  - Prova no navegador: delegada a um agente.
- **Merges da sessão:** ficha moderna, símbolos oficiais (Mana font + Keyrune), modo grade, prévia maior, editor, mesa multijogador, painéis, avatares, foil, as 4 rodadas de correção e as ponte Forge Fase 1 e Fase 2. Do tradutor entraram as Fases 1-4 e as famílias F1-F5.
- **Ambiente no ar:**
  - servidor release na 8787, rodando como tarefa `bjgebb65l`;
  - Vite na 5173, como `b6tgz2o2g`;
  - `web/dist` reconstruído, então a 8787 serve a versão nova;
  - jar da ponte em `tools/forge-ponte/target/forge-ponte.jar`.
- **Catálogo** (`data/catalog.db`):
  - sincronizado com o Forge;
  - jogáveis depois da triagem: **11.613** = 11.022 do compilador + 85 da 2ª passada + **332 via Forge** + 174 em Lua (sync depois do merge `2d6f232`; backup `catalog-20261012-antes-triagem.db`);
  - impressões recarregadas com `finishes` e `promo_types`;
  - backups em `%LOCALAPPDATA%\mtgpro\backup\` (`catalog-20261012-antes-sync.db` e `-antes-fase4.db`).
- **A lista do usuário, item por item:**
  1. Chip "Terreno básico".
  2. Prompt e Mão independentes.
  3. Um campo por oponente; o 4º jogador vai em aba.
  4. Avatares (foto do computador ou arte de carta, salvos em IndexedDB e localStorage).
  5. Leitura no estilo moderno.
  6. Log com miniaturas.
  7. Foil em 13 tipos, escolhido na troca de arte.
  8. Caça a bugs com 4 revisores, ~45 achados corrigidos.
  9. Decks salvos como deckbox.
  10. Botão Jogar; deck salvo aparece no lobby; deck com cartas sem regras joga pelo Forge.
  11. Importação nos 5 formatos do Moxfield, incluindo .dek/.dck e cartas de duas faces.
  12. Correções.
- **Motor do Forge:** em Duelo construído e em **Commander com 2 a 4 jogadores** (ponte Fase 4, merge `7650d51`) você joga contra a IA do Forge com o seu baralho. A mesa já trata:
  - mulligan, alvo por clique, bloqueio, parada armada;
  - prompts em português, nome do deck;
  - zona de comando, imposto do comandante, ataque escolhendo o oponente, jogador eliminado.

  Cartas de duas faces vão pelo nome da frente (`7251cec`). O lobby mostra os decks como deckbox com a arte do comandante e esconde os que estão fora do formato (`96d12f8`).

  **Pendências da ponte:**
  - **Fácil:**
    - a mesa mostrar o dano de comandante (o `view` já leva o dado);
    - o mulligan não perguntar "ficar?" de novo depois de devolver cartas.
  - **Médio:**
    - "conceder" numa mesa de 3-4 com humano hoje mata a JVM; deveria só tirar você e deixar os bots terminarem;
    - dividir o dano de combate entre vários bloqueadores, que hoje vai no padrão automático.
  - **Maior:** dividir quantia, reordenar cartas, pagamento manual de mana.
- **Tradutor:** fundido (commit `0397b13`) e depois triado (merge `2d6f232`).
  - A triagem corrigiu 12 classes de bug do NOSSO compilador. Entre elas:
    - a ficha com o tipo virando subtipo;
    - "where X is";
    - "sacrifice all";
    - "enchanted/equipped", que jogava fora o resto da frase;
    - Caltrops e Duress.
  - Divergências: de 112 para 12, todas por script do Forge errado, e essas cartas ficam bloqueadas.
  - Concordância global de 99,85%, com **137 regras liberadas** e **332 cartas jogando via Forge**.
  - A auditoria cega da Fase 4 deu 40/40 sem erro.
  - O gargalo agora é a falta de regra no tradutor: 6.640 cartas recusadas como "sem regra ainda" e 1.405 como "peça desconhecida".
  - 23 cartas saíram do compilador porque compilavam com IR errado em silêncio.

### Próximos passos
1. **Nova rodada de famílias no tradutor**, desta vez medindo SEMPRE no código já juntado e no banco real (ver a memória `portao-por-familia-isolada-infla`). As maiores fontes de recusa:
   - memória/Remember: ~218 cartas;
   - Effect::Conditional: 199;
   - CheckSVar: 287;
   - T:AttackersDeclared: 122;
   - custo alternativo: 133;
   - Animate/Types: 93.

   **Decisão do usuário:** contar cada divergência só contra a peça nomeada na triagem, o que libera cerca de 80 cartas a mais.
2. **Achados pendentes** (lista em `scratchpad/achados-bugs.md` da sessão 32bda5bb, também resumida no `data/ponte-forge/`):
   - bugs do compilador: Caltrops, "enchant creature you control", Rathi Assassin, Yukora, Harsh Sustenance, Toil to Renown e o Duress em Lua;
   - Viscid Lemures ({0}) em loop na IA real;
   - `Effect::Conditional` ("if you do", 199 cartas);
   - memória/Remember (~218).
3. **Ponte Fase 3:** dividir dano de combate, pagamento manual, `manipulateCardList`, Commander e mesas de 3-4.
4. **Decisão do usuário:** passar a prioridade sozinho quando só há ação instantânea (estilo MTGO). Hoje o Mogg Fanatic gera de 6 a 13 OKs por turno nos dois motores.
5. Persistir os decks no servidor. Hoje o `localStorage` é separado por origem: 5173, 8787 e o app desktop não compartilham decks.

### Critério de pronto (desta sessão)
- `web/`:
  - `./node_modules/.bin/tsc -p tsconfig.app.json --noEmit --incremental false` → exit 0;
  - `node --test --experimental-strip-types $(git ls-files ... 'src/**/*.test.ts')` → 554/554;
  - `npm run build` passa.
- `cargo test --release -p mtg-forge-ir -p mtg-import` verde, e `cargo test --release -p mtg-server` verde.
- `curl http://127.0.0.1:8787/api/engines` → `forge.ok: true`.
- `git branch --no-merged jogabilidade-forge` não lista nenhum `worktree-agent-*` desta sessão, exceto o carteiro da triagem enquanto ele roda.

### Evidência
- `tsc` exit 0; `node --test`: `# pass 554` e `# fail 0` (12/10, depois do merge `8a6a882`); `vite build` "built in 516ms".
- Testes do servidor e do tradutor relatados pelos agentes:
  - tradutor + import 1.053 ok (merge F3 `979f8ce`);
  - mtg-server lib 168 ok;
  - `forge_it` 3/3 com a JVM real;
  - Java da ponte 118/118.
- `/api/engines` → `{"mtgpro":{"ok":true},"forge":{"ok":true,"forgeCommit":"3a025afa…"}}`.
- Auditorias cegas: Fase 2 com 39/40 (o erro "any target" sem batalha foi corrigido em `c9e19ae`); Fase 4 com 40/40. Resultados anotados no fim de `data/ponte-forge/auditoria-40*.md`.

---

## Sessão 11-12/10/2026 — LEIA ESTA PRIMEIRO

### Objetivo

Três frentes, todas pedidas pelo usuário nesta sessão:
1. **Redesign moderno de TODAS as telas** (menu, configurações, lobby, editor,
   perfil, mesa, fim de partida). Feito e mesclado.
2. **Tradutor de scripts do Forge** como terceira fonte de carta (atrás do Lua e
   do compilador de oráculo), motor PADRÃO. Planejado, não começado.
3. **Ponte para o motor do Forge** (Java), partida inteira com regras e IA do
   Forge na NOSSA mesa, selecionável por partida. Planejado, não começado.
   Seletor de motor nas Configurações (padrão = tradutor) e no lobby, com aviso
   quando o baralho tem carta que o tradutor não joga.

Decisões do usuário gravadas no gbrain (fatos #68–#73, entidade `mtgpro`):
uso pessoal, nada do Forge (GPL-3.0) entra no git, scripts em `data/forge/`
(ignorado); mesa com animação só simples e fluida; Maven pode ser instalado.

### Estado atual

- Ramo `jogabilidade-forge` @ `70639b1`. Tudo commitado.
- Redesign: base em `web/src/design/moderno/` (aurora, brasas, vidro, botão,
  seletor, topo de tela, pílula, pontos de mana, carta de vitrine, parallax,
  cascata); especificação em `docs/design/redesign-moderno.md`; mocks no Figma
  `https://www.figma.com/design/HyflEBJEtVTT918GjvdTDa` (cota de leitura do MCP
  do Figma esgotada neste mês — capturas listadas na especificação).
- Consertos de jogabilidade da sessão (commit `448fa35`): "Não atacar" travava a
  tela; trilha de fases deslocada; lentidão (servidor dormia o ritmo + tabela da
  tela 2,5× mais lenta: 6,1 s → 1,4 s); menu de desempate atrás da carta;
  contorno da carta virada; Shift+clique ataca com a pilha; setas e marcas de
  ataque/bloqueio. Tela de fim de partida: `856c12f`.
- Medição da ponte Forge e os dois planos: `data/ponte-forge/` (ignorado pelo
  git — os CSVs derivam de scripts GPL do Forge): `medicao.md`,
  `plano-tradutor.md`, `plano-motor-forge.md`, CSVs e scripts `.py`.
  Diagrama da ordem das fontes: `docs/diagrams/fontes-de-carta-com-forge.html`.
- Clone esparso do Forge @ `3a025af` (cardsfolder + fontes de
  forge-core/game/ai/gui) em `C:\Users\gedasio.filho\AppData\Local\mtgpro\forge`
  — FORA do OneDrive (decisão U1, 12/10). O código que ler o Forge usa a
  variável `MTG_FORGE_DIR` apontando para lá (os planos ainda citam
  `data/forge`; leia como esse caminho).
- `data/` limpo em 12/10: as 7 cópias antigas do banco (`r12-base`…`r17`,
  `catalog.db.antes-do-reparo`, ~707 MB) foram apagadas com aprovação do
  usuário. A próxima rodada de cartas que precisar de diff nome a nome tira um
  retrato novo do `catalog.db` antes de começar.

### Decisões tomadas em 12/10 (usuário: "faça o recomendado")

- Lobby: Jogador 1 já vem como "você" (`MatchSetup.tsx`, estado inicial).
- Tradutor (U1–U7): Forge fora do OneDrive via `MTG_FORGE_DIR`; portão 98% por
  regra / 97% global / auditoria cega com ≤1 erro em 40; meta da 1ª liberação
  2.000 cartas (final 3.000); versionar só listas com nome de carta, peça e
  veredito (`liberadas.txt`, `triagem.tsv`, `recusas.tsv`, `bloqueadas.txt`),
  nunca texto do Forge; crate `mtg-forge-ir` e `MTG_FORGE_DIR` compartilhado
  com a ponte; a UI mostra o motivo de recusa do compilador.
- Ponte (D1–D7): Java em `tools/forge-ponte/` com licença GPL-3.0 só nessa
  pasta; IA `Default`; prompts do Forge em pt-BR (nomes de carta em inglês);
  escolha múltipla incremental na Fase 2; pré-aquecer a JVM só se a Fase 0
  medir subida > 5 s; manter o prazo de 600 s com resposta padrão segura; sem
  "Desfazer" do Forge por agora.

### Próximos passos

1. (Decidido em 12/10 — ver acima.) Começar as duas frentes em paralelo.
2. Tradutor: Fase 0 (medições) → espinho com um dono (parser + 6 APIs + costura
   no sync + portão N0/N1) → portão completo → 5 frentes em paralelo (worktree).
3. Ponte Forge: Fase 0 (instalar Maven, compilar forge-core/game/ai/gui, medir
   subida da JVM e uma partida IA×IA) → assistir IA×IA na nossa mesa → duelo
   jogável → combate completo → Commander → robustez.
4. Seletor de motor (Configurações + lobby) depois que as duas frentes tiverem
   algo jogável.

### Critério de pronto

- Redesign: as 7 telas batem com os mocks; `tsc` exit 0, testes web verdes,
  `oxlint` sem aviso novo. **Cumprido** (ver Evidência).
- Tradutor: ≥2.000 cartas novas com fonte `forge`, portão ≥97% global e 0
  panic no gabarito de 10.964, auditoria cega de 40 com ≤1 erro, nada do Forge
  no git (critério completo em `plano-tradutor.md`).
- Ponte: cada fase com comando e resultado esperado (seção 11 de
  `plano-motor-forge.md`).

### Evidência

- `./node_modules/.bin/tsc -p tsconfig.app.json --noEmit --incremental false` →
  exit 0; `node --test --experimental-strip-types …` → **287/287** (em `70639b1`).
- Navegador (Playwright, 1600×900, servidor release na 8787): menu, config,
  lobby, editor, perfil e mesa conferidos contra os mocks; mesa abre 1,15 s após
  `start` (20 ms depois do mulligan chegar); fim de partida "Derrota" em Jost por
  cima da mesa.
- "Não atacar" confirmado jogando pelo usuário: log do servidor 01:17:04,
  `declareAttack pares=0` aceito, sem "pergunta já encerrada".
- Medição Forge: 32.471/33.518 com script; das 21.180 não suportadas com script,
  3.671 traduzíveis (≈3.100–3.300 após falso positivo auditado); top 15 peças
  +2.444; gabarito 10.964.

---

## Objetivo

Chegar a um jogo de **Commander jogável de verdade**: o usuário monta o baralho,
senta na mesa e joga contra uma IA forte, num campo de batalha à altura do
MTGO/Arena.

## Critério de pronto

**A condição de saída mudou em 24/08 e esta é a que vale.** A antiga —
`select count(*) from cards where playable=1` entre 10.000 e 15.000 — virou
**meio, não fim**. Passar de 10k sem poder jogar não encerra nada.

Pronto quando **as cinco** valerem, cada uma verificável por terceiro:

| # | Frente | Como saber que acabou |
|---|---|---|
| 1 | **Commander jogável** | Uma partida de Commander 1×3 roda do começo ao fim: zona de comando, imposto de comandante, 21 de dano de comandante, identidade de cor validando o baralho. Sem pânico, sem trava. |
| 2 | **Montar baralho** | O usuário monta um dos 11 baralhos dele no editor e a partida aceita a lista. |
| 3 | **Jogar contra a IA** | Existe `HumanAgent` e o usuário toma decisões pelo WebSocket. **FEITO e verificado no navegador em 27/08 (noite)** — mulligan respondido, `Turno 1 — Main 1`, prompt "Sua vez de agir", cartas jogáveis destacadas. Ver *Verificado NO NAVEGADOR* abaixo. |
| 4 | **IA forte** | Winrate medido contra baseline, e nenhuma jogada obviamente burra em revisão manual de partida. **Falta definir a barra numericamente.** |
| 5 | **Campo de batalha** | Vence comparação cega contra `docs/ref/forge/interface-overview.png` (Forge desktop, 3 jogadores). **A bar mudou em 27/08** — ver abaixo. |
| 6 | **Catálogo jogável** | **Bar nova, dada pelo usuário em 28/08: pelo menos 20.000 cartas com `playable=1`.** Hoje: **10.738 de 33.518 (32,0%)**, medido em `c7cff65`. Continua sendo *meio*, não fim — a linha 1 é que encerra o projeto —, mas agora tem número. |

## Entrega ao jogador — 30/08, fim de tarde (LEIA ESTA PRIMEIRO)

O usuário assumiu o teste manual. O ambiente foi preparado para ele **escolher
baralho**, e não só jogar um baralho fixo.

**Quatro baralhos Commander de 100 cartas, um por cor**, semeados no
`localStorage` do Chrome dele e visíveis no lobby com a etiqueta `MEU BARALHO`:

| Baralho | Comandante | Terreno |
|---|---|---|
| Ezuri Elfos | Ezuri, Renegade Leader | Forest |
| Ayara Preto | Ayara, First of Locthwain | Swamp |
| Balthor Vermelho | Balthor the Stout | Mountain |
| Laquatus Azul | Ambassador Laquatus | Island |

Com os 2 do motor (Conclave of Emmara, Storm of Adeliz) são **6 baralhos legais
em Commander** — mesa de 4 com quatro decks distintos é possível.

### Dois defeitos reais achados e corrigidos nesta preparação

**1. Contador de formato mentia** (`web/src/components/hud/MatchSetup.tsx`).
O `deckCount` de `GET /api/formats` conta só os `.lua` do motor; o servidor não
tem como saber dos baralhos do Editor, que vivem no `localStorage`. A barra
lateral dizia "Commander 2" com seis baralhos legais na lista ao lado. Agora
`formatosComContagem` reconta sobre `todosDecks` — a lista que a tela de fato
desenha. Medido: `Duelo 10 | Commander 6 | Standard 0 | Modern 3 | Pauper 0`.

**2. `<fieldset>` estourava a coluna em 3x** (mesmo arquivo, `SeatPanel`).
O UA stylesheet dá a todo `fieldset` um `min-inline-size: min-content`. Uma
linha de violação longa esticava o painel de assento para **2243px dentro de
730px**, e o `text-overflow: ellipsis` de `.matchSetup__deckSub` nunca disparava
— o elemento nunca chegava a ser apertado. `minInlineSize: 0` no `fieldset`
resolve. Medido: `scrollWidth` 2243 → 728, igual ao `clientWidth`.

Nenhum `min-width: 0` em descendente resolvia: a regra estava num ancestral, e
`min-content` não aparece em arquivo nenhum de `web/src/` — é do navegador.

**Efeito colateral que enganou:** enquanto o estouro existia,
`Page.captureScreenshot` do CDP dava timeout de 30s e parecia renderer travado.
Não estava: `PerformanceObserver({entryTypes:['longtask']})` voltou **vazio** e
uma sonda de 20 frames mediu **119 fps**. Depois do fix a captura voltou. Ou
seja — a página nunca travou, mas a falha de captura tinha causa real.

### Um defeito meu, que o lobby pegou

`docs/tmp/montar-deck.mjs` filtrava por `playable` e identidade de cor (CR
903.4), e **nunca olhava `legalities`**. São eixos independentes: *Ancestral
Recall* é mono-azul e o motor sabe executá-la, e é **banida** em Commander;
*Bag of Stroopwafels* é acorn, `not_legal`. Os decks azul e vermelho saíram
ilegais e a validação do lobby os reprovou — funcionou. `legalNoFormato()`
agora corta: **31 cartas** removidas em cada um dos dois.

### Como o jogador recupera os baralhos se limpar o navegador

`docs/baralhos/*.txt` — quatro listas em texto, prontas para o
**Editor de Deck → Importar**. É o caminho suportado; a semeadura por
`localStorage` foi só atalho.

### Arquivos novos desta preparação

- `docs/tmp/semear-baralhos.mjs` — converte lista de nomes na carga exata de
  `mtgpro.baralhos.v1`, com `color_identity` e `legalities` completos (o
  esqueleto reduzido de `cartaDoResumo` faria o lobby reprovar sem motivo)
- `docs/tmp/provar-4-baralhos.mjs` — mesa de 4 pelo protocolo, sem navegador
- `docs/tmp/deck-{ayara,balthor,laquatus}.json`, `docs/baralhos/*.txt`
- `web/public/baralhos-semente.json` — 303 KB servidos pelo Vite para semear

### Evidência

- `tsc -p tsconfig.app.json --noEmit --incremental false` → exit 0
- `node --test --experimental-strip-types` → **64 testes, 0 falhas**
- `node docs/tmp/provar-4-baralhos.mjs` → mesa de 4, os 4 baralhos aceitos pelo
  servidor, **120 turnos, `{"Winner":3}`**, 1389 frames de evento, 104 escolhas
- Lobby medido no DOM: 6 baralhos Commander, **zero texto de violação**,
  `painelScroll == painelClient == 728`, `subTemReticencia: true`

---

## Estado atual — 30/08, tarde (LEIA ESTA SEÇÃO PRIMEIRO)

Sessão de **jogar de verdade**, no navegador, em Commander. O pedido do usuário
foi explícito: parar de usar os baralhos pré-prontos e jogar com baralho montado
a partir das cartas jogáveis.

**11.307 jogáveis de 33.518 (33,7%)** — o número subiu de 10.738 com a rodada 17.

### O buraco que bloqueava o pedido, e que foi fechado

O Editor de Deck salvava em `localStorage` e **o baralho montado nunca podia ser
jogado**: `GET /api/decks` só lê os `.lua` do boot e não existe rota de escrita.
O próprio `deckStorage.ts:9-11` admitia isso em comentário. Sem ponte, "jogue com
seu baralho" era impossível.

Agora o assento aceita uma **lista embutida** na mensagem `start`
(`SeatRequest.deckList`), alternativa ao `deck` por id, e os dois caminhos passam
pela **mesma** validação (`AppState::violations` → `mtg-format`). Nada persiste no
servidor: o baralho viaja na mensagem e morre com a partida, de propósito.

Descoberta colateral que valia sozinha a rodada: o motor rodava **só o catálogo
curado em Lua (~174 cartas)**. `catalog::catalogo_de_partida` passou a fundir o
Lua com tudo que o SQLite marca `playable`, então as 11.307 do Editor agora são
alcançáveis em partida.

### Defeitos achados JOGANDO, não por teste

| # | Defeito | Onde | Estado |
|---|---|---|---|
| 12 | **O botão primário do prompt era `Conceder`** — `okOption = panelOptions[0]`, e "Conceder" sobrevivia ao filtro por não tocar carta e não ser passar. Quem apertasse o botão grande (ou Enter) **desistia da partida** | `PromptPanel.tsx` → hoje `state/cardapioDoPrompt.ts` | **corrigido e verificado na tela** |
| 17 | Virada de turno carimbada no passo `Cleanup` do turno anterior (`T6 Cleanup: turno 6 — …`). `run_turn` chama `begin_turn` antes do laço de passos, e `push_log` lê `state.step` do instante | `engine/turn.rs::begin_turn` | **corrigido, CR 500.1** |
| 2 e 5 | Menu dizia "Você assiste" e o lobby dizia "nenhuma mão humana" **com o assento humano já marcado** | `menuItems.ts`, `MatchSetup.tsx` | **corrigido** |
| 15 | `Auto-Pass` passou os turnos 3, 4 e 5 **do próprio jogador**: nenhum terreno jogado, 3 de dano levado. Era o comportamento documentado ("não se desliga na virada de turno"), mas na prática é armadilha | dock, `cardapioDoPrompt.ts` | **corrigido** — o botão continua ligado; só não responde sozinho no seu turno, em fase principal, com jogada real. Ativar mana sozinha não conta como jogada, espelhando `human.rs::cardapio_so_mana` |
| 16 | `Auto-Pass` é toggle e não expõe `aria-pressed` nem estado no rótulo; `Targeting Arcs (off)` do mesmo dock expõe os dois | dock | **aberto** |
| 13 | Terreno aparece com `summoningSick` (`[enjoo]`); enjoo só se aplica a criatura (CR 302.6) | `view` | **aberto, cosmético** |

**Sete suspeitas viraram falso positivo** e estão registradas no ledger para não
serem reabertas: deck ilegal selecionável (o botão de iniciar trava com motivo),
`color_identity` ausente no lookup (existe, vem como string), oponente com mão 0
(ordem de mulligan), prompt expirado com botão vivo (ambos `disabled`), contador
do dock (estava certo), "partida sumiu" e "carta sem nome acessível".

**Duas dessas foram erro de método meu, e valem mais que o achado:**

1. *"A partida sumiu para o lobby"* era **hot reload do Vite**, disparado por um
   agente meu editando `web/` enquanto eu jogava. Regra que fica: não jogar
   durante fase que escreve no front.
2. *"A carta na mão não tem nome acessível"* saiu de inspeção rasa — olhei o
   wrapper `.forge-hand__card` e a `<img>`. O elemento interativo é o `CardFace`
   interno, que tem `role="img"` e `aria-label` completo (*"Raging Goblin, {R},
   Creature — Goblin Berserker, 1/1"*), com a imagem corretamente decorativa
   (`alt="" aria-hidden="true"`). Regra que fica: acessibilidade se confere no
   elemento que recebe foco, não no contêiner.

### O incidente do banco — a ponte corrompeu `data/catalog.db` na subida

Achado lendo o log da subida do servidor, não por teste. **Custou 11.133 cartas
e foi consertado no mesmo turno**, mas é o que mais merece ser lembrado.

`catalogo_de_partida` fez `state.db` virar o catálogo fundido (~11 mil). O
problema: `build_router` chama `catalog::open_store(&state.db)`, e `open_store`
**semeia o SQLite** com o que recebe. Antes eram as 174 do Lua — inofensivo.
Depois da ponte, o servidor passou a regravar as 11.307 linhas importadas por
cima, com dados de carta curada — e **carta curada não tem `oracle_id`**.

Medido: `SEM oracle_id` foi de **0 para 11.307**, em silêncio, só por subir o
servidor. O log denunciava (`catálogo curado semeado no SQLite cards=11307`,
onde sempre dissera 174) e nada mais.

| Passo | O que foi feito |
|---|---|
| Conserto | `AppState` ganhou o campo `curadas`; `build_router` semeia com ele, nunca com `db` |
| Guarda | `router_semeia_com_as_curadas_e_nao_com_o_catalogo_fundido` — mutado, falha com a mensagem do defeito |
| Reparo | banco restaurado de `data/r17.db` (snapshot íntegro) + `mtg-import sync --offline` |
| Verificação | `SEM oracle_id = 174` — exatamente as curadas em Lua, que legitimamente não têm |

Backup do estado danificado em `data/catalog.db.antes-do-reparo`, caso alguém
queira periciar. **A lição:** ler o log da subida do servidor é barato e pegou
o que 1.655 testes não pegaram — porque nenhum teste sobe o servidor real
contra o banco real.

### Dois defeitos de jogabilidade achados JOGANDO com o baralho próprio

| # | Defeito | Causa raiz | Estado |
|---|---|---|---|
| 20 | Motor recusava um custo de `{G}` com uma Forest desvirada no campo | **CR 302.6 não era aplicada no PLANEJADOR.** `collect_sources` não chamava `enjoo_impede_o_custo`, então um Fyndhorn Elves recém-descido entrava na lista de fontes; o desempate `(flexibility, object.0)` o punha na frente da Forest (id 4 < 82); `match_all` gastava o único pip nele; `activate_mana_ability` — que *aplica* 302.6 — recusava na execução; e `pay_mana` não replaneja | **corrigido** |
| 10 | Um único timeout de 120s **matava a partida de vez** | `revelarEscolha` pausa a reprodução ao mostrar a pergunta (certo), mas nada religava quando a reserva decidia. A fila parava, o `choice` novo ficava preso em `pendingChoice`, e a tela seguia em "Tempo esgotado" para sempre — enquanto o servidor perguntava de novo a cada 120s | **corrigido** |

O defeito 20 é a **segunda** vez que o mesmo bug é consertado: o fix de 28/08
fechou `activate_mana_ability` e `collect_mana_activation_actions` e deixou
`collect_sources` aberto. O teste daquela rodada põe **um** elfo enjoado sozinho
no campo — com fonte única não há solução para roubar, e o buraco fica
invisível. Foi preciso a segunda fonte, sã, para o defeito aparecer.

A impressão digital estava no próprio cardápio, à vista: ele oferecia
`Ativar Forest (mana)` e **não** `Ativar Fyndhorn Elves (mana)`. Um caminho já
aplicava o enjoo, o outro não.

**#19 foi retirado — era falso positivo.** Eu havia relatado "carta do campo
fica inclicável sob outra", medindo o centro e uma grade de 9 pontos. Varrendo a
borda pixel a pixel, a carta de baixo **é** clicável numa faixa de **16px no
topo** (dy 0→14). O empilhamento com deslocamento é o comportamento do Forge
desktop, portado de propósito em `empacotarCampo.ts` (porte de `PlayArea.java`).

O que sobra é um alvo de clique estreito — 16px de 126px, 13% da altura —, não
um defeito de funcionamento. **Regra que fica:** para medir alcançabilidade de
elemento sobreposto, varrer a borda pixel a pixel; amostragem em grade mente
quando a área exposta é uma faixa fina. O Playwright também mira o centro por
padrão, e foi o "subtree intercepts pointer events" dele que me convenceu.

### Mesa de 4 fecha — critério de pronto nº 1 cumprido e medido

```
jogadores=["Ezuri, Renegade Leader","Storm of Adeliz","Conclave of Emmara","Ezuri, Renegade Leader #2"]
FIM — desfecho={"Winner":3} turnos=52
699 eventos · 45 escolhas · sem pânico, sem trava
```

Commander de quatro assentos, do começo ao fim, com o **baralho montado por mim
em dois deles**. Reproduzir: `node docs/tmp/provar-ponte.mjs legal 190000 4`.

### Mais três defeitos achados jogando, todos corrigidos

| # | Defeito | Causa raiz | Como foi achado |
|---|---|---|---|
| 22 | A tela deixava clicar em **uma criatura de seis** ao declarar atacantes | O motor manda **planos** de ataque (cada opção com N objetos), e o cliente filtrava por `objects.length === 1` — apoiado num comentário que afirmava que cada opção trazia o atacante em `objects[0]`. Das 7 opções, só uma tinha 1 objeto | Turno 15, seis criaturas prontas, oponente em 4 de vida |
| 21 | A guarda do Auto-Pass não cobria `DeclareAttackers` | `FASES_PRINCIPAIS` listava só as duas mains | Na **minha própria correção**, jogando o turno 13 |
| 27 | A guarda do Auto-Pass **travava a partida em toda main** | O critério "tem jogada real" contava habilidade de permanente já em jogo (`Ativar Arbor Elf`, `Ativar Ezuri`), e essas existem em toda janela. O botão nunca mais passava nada | Turno 11, partida **parada** com o Auto-Pass ligado |

O #27 é a **segunda** vez que a minha própria guarda precisou de conserto:
primeiro faltava `DeclareAttackers`, depois sobrava habilidade de campo. O
critério final é mais estreito e defensável: **só desenvolver segura** — carta da
mão (terreno é um por turno, feitiço só na sua main) ou da zona de comando.
Habilidade de permanente no campo continua disponível na janela seguinte, e é
exatamente o que quem liga o Auto-Pass quer atravessar.
| 23 | Dano de combate fatiado em **dois eventos** onde CR 510.1c define uma atribuição | `combat.rs` empurrava um segundo `Damage` para o mesmo par com o excedente preso no bloqueador. `damage::deal` roda a substituição de **CR 614 por item** — uma substituição que não escale pelo valor aconteceria duas vezes | Log da partida: "causa 2 de dano" duas vezes, para um 4/2 |

O #22 é o mais caro dos três: o mesmo cálculo alimenta o `handleAlphaStrike`, então
"atacar com tudo" atacava com **uma** criatura.

No #23 minha hipótese estava errada — culpei o `Toxic`. Toxic é gatilho, gated em
`DealsCombatDamageToPlayer`, e está correto. A coincidência que enganou:
`Toxic 2` == toughness 2 do bloqueador == cada parcela. Três "2" sem relação.
Mutando o conserto, o teste reproduz o **log exato** da partida real.

### O comandante era injogável pela interface — o pior defeito da sessão

Mesa de 4, turno 9, com três Forest em jogo. O motor oferecia
`Conjurar Ezuri, Renegade Leader` (`objects=[396]`, zona `Command`). Na tela:

| | |
|---|---|
| Painel de prompt | só "OK" e "End Turn" |
| Elemento `[data-card-id="396"]` | **não existe** |
| Modal da zona de comando | abre, mostra a carta, **nada clicável** |

**Nenhum gesto na interface lançava o comandante.** Em Commander, a carta que dá
nome ao formato.

Causa, e é a mesma família de `Propor empate` e `Conceder`: `opcoesDoPainel` tira
do painel toda opção com `objects` não-vazio, na premissa de que ela tem
representação própria — o realce na própria carta. A premissa vale para mão e
campo e **falha** para zona de comando, cemitério e exílio, que só têm contador
no dock. A opção ficava órfã: escondida do painel, e sem carta para acender.

`opcoesSemCartaClicavel` devolve ao painel a opção cujos objetos estão **todos**
em zona sem carta clicável. Com um refinamento que veio de olhar o resultado na
tela: a órfã entra na **lista**, nunca em `okOption` — deixá-la virar o botão
grande repetiria o defeito que ela mesma corrige, e o jogador lançaria o
comandante ao apertar Enter para passar.

Verificado ao vivo, botões do prompt:
`["3 Conjurar Ezuri, Renegade Leader", "OK", "End Turn"]` — comandante na lista
com atalho de tecla, "OK" de volta ao papel de avançar. Depois do clique: **Ezuri
no campo e a zona de comando vazia**.

### A mesma família, mais duas vezes: opção que o motor oferece e a tela esconde

O defeito do comandante não era um caso isolado — é um **padrão**, e ele reaparece
toda vez que a opção toca uma carta que a mesa não desenha como alvo clicável.

| # | Onde apareceu | Por quê |
|---|---|---|
| 28 | **Overrun do Ezuri** (`{2}{G}{G}{G}`: Elfos +3/+3 e atropelar) | A carta também tem `{G}: regenera outro Elfo`, que **pede alvo**. Clicar nela abre o modo de alvo, e `alvosDaOpcao` filtra a própria fonte fora — a habilidade sem alvo não produz candidato, e o modo só aceita clique em candidato |
| 29 | **Buscar terreno na biblioteca** (District Guide) | A opção chega com **33 objetos**, todas as Forest da biblioteca, e **nenhum está em `view.cards`** — a biblioteca é oculta por definição. Sem carta na view, não há nada para clicar |

O #28 se resolve pelo gesto que o jogador tenta primeiro: **clicar de novo na
própria fonte** escolhe a habilidade que não pede alvo. O comentário de `abrir`
já prometia isso ("uma opção sem alvo além da própria fonte"), mas só o caso de
opção única estava implementado.

O #29 é **erro meu, e do tipo pior**: o filtro que eu havia escrito para o
comandante exigia `zona !== undefined`, então id desconhecido não virava órfã. Eu
até escrevi um teste documentando a escolha — *"id sem zona conhecida não vira
órfã, para não inventar botão"* — e com isso tornei o erro permanente. O caso real
é o inverso: **a carta que a view não conhece é a que mais precisa de botão**.
Sem o conserto, a categoria inteira de tutores fica injogável.

### O prazo de decisão estava calibrado para o jogo errado

`LIMITE_PADRAO` eram **120 s**. Jogando Commander e *pensando* nas jogadas, o
prazo estourou três vezes em passos de combate — e a reserva decidiu a jogada
mais importante do turno por mim.

A ironia está no próprio comentário da constante: *"o custo de esperar de menos
é o jogo JOGAR POR ELE, que é pior"*. Era exatamente isso que acontecia.

O número vinha do modelo errado. Isto é uma partida **local contra bots**: não há
adversário humano esperando a vez, então não existe o motivo que faz um relógio
de jogada existir em jogo online. O único motivo real do teto é o que o
comentário já dizia — aba fechada não pode segurar a thread para sempre.

Agora são **600 s**: protegem contra a aba abandonada sem funcionar como relógio
de partida. Quem quiser jogo cronometrado configura por assento
(`LigacaoHumana::limite`), caminho que já existia.

### Verificado ao vivo nesta rodada

- **A correção do travamento (#10) funciona.** Deixei o prazo estourar de
  propósito no Declare Attackers: a tela mostrou "Tempo esgotado" com os botões
  desabilitados e, 45 s depois, a partida havia **destravado sozinha** — `seq`
  14 → 18, passo → Main 2, botões de volta a "OK"/"End Turn". Antes ficava presa
  para sempre.
- **A guarda do Auto-Pass cobre o combate (#21).** Ligado, ele segurou no
  Declare Attackers em vez de passar o ataque.
- **Declarar bloqueadores** funciona: prompt próprio, só o Ezuri elegível (o
  Boreal Druid estava tapado), e "Não bloquear" como opção legítima.

### Regras de Magic que passaram nesta rodada

- **Mana Leak** anulou minha Civic Wayfinder porque eu não tinha `{3}` sobrando —
  contramágica com custo condicional, resolvida certo.
- Gatilho opcional (`you may search`) pergunta **Sim/Não** com os rótulos do
  servidor, não "OK/Cancel" genéricos.
- A busca filtra corretamente (só terreno básico ou Gate) e oferece **"Nenhuma"**,
  que é falhar a busca de propósito — decisão legítima em Magic.
- `Confirmar ataque (1)` mostra a contagem de atacantes montados.

### O padrão dos meus erros: ler estado em transição

Quatro falsos positivos nesta sessão vieram da mesma causa — eu li a view no meio
de uma transição e tomei estado residual por estado final. O caso mais claro:
acusei "só uma criatura pode atacar" e o log mostrava as **seis** atacando.

**Regra que fica:** o log de eventos é o registro do que aconteceu; a view é uma
foto que pode estar no meio de um movimento. Antes de acusar, confirmar no log.

O quinto foi diferente e mostra o método funcionando: "habilidade ativada
oferecida com a carta na mão" — confirmei antes de acusar e era **Cycling**
(CR 702.29a só funciona da mão). O motor estava certo.

### O que os revisores acharam que o construtor não viu

Três revisores independentes, um por dimensão, convergiram no **mesmo** achado
crítico — o sinal mais forte que existe:

- **CR 903.5b furada.** `resolve_embedded_deck` não agregava por nome, e
  `validate_with` checa cópias **por linha**. Mandar a mesma carta em 40 linhas de
  `count: 1` passava pelo singleton de Commander. A validação devolvia `Ok` onde
  devia devolver `Err` — e era exatamente o caminho novo.
- **Faces descartadas em silêncio.** `catalogo_de_partida` montava o catálogo com
  um construtor que zera o mapa de faces: carta de transformar/dividida/MDFC
  passava a existir só com a face frontal, sem erro e sem log. É o padrão "carta
  compila e mente" que este projeto já sofreu.
- Teto de tamanho de mensagem do WebSocket ausente: os limites só agiam **depois**
  de desserializar o payload inteiro.

## Estado anterior — 29/08, noite

**10.738 jogáveis de 33.518 (32,0%)**, em `c7cff65`, ramo `jogabilidade-forge`.
`data/catalog.db` já está promovido — o servidor serve este número.

Rodadas 9 a 13 desta sessão, todas com portão fechado (clippy 0 warning +
`cargo test --workspace`) e regressão medida contra baseline reconstruído:

| Rodada | Antes | Depois | Delta | Perdidas |
|---|---|---|---|---|
| 11 | 10.499 | 10.584 | +85 | 0 |
| 12 | 10.669 | 10.676 | +7 (cota matou 3 de 4 agentes) | 0 |
| 13 | 10.676 | **10.738** | +62 (alvo era 505) | **0** |

**A lição da rodada 13, em número:** abrir família é caro, alargar família é
barato. 1,05M de tokens abriram três famílias e converteram 62 cartas; dentro
dessas mesmas famílias sobraram **716** cartas bloqueadas só por variante de
frase, com IR e motor prontos e testados.

### Próxima rodada (14) — alvo já medido, não suposto

| Peça | Cartas | Por que é barato |
|---|---|---|
| Família de desvirar alargada | ~53 | `StaticMod::DoesNotUntap` existe e tem teste; muda sujeito e possessivo |
| `the top card of your library` como objeto | 67 | Família aberta na rodada 13; falta o `ObjRef` genérico |
| `this spell can't be countered` | 52 | Um ponto de aplicação: `stack.rs::counter_item`, ~linha 1113 |

Reserva, com endereço verificado em `docs/taxonomia/seis-recusas-com-endereco.md`
(~300 cartas): `infect`, `changeling`, `enchant player`, `look at top any time`,
`attacks each combat if able`.

### Defeito de jogabilidade aberto — o preço mentido no cardápio

`docs/partidas/laco-de-lancamento-revertido.md`. Achado JOGANDO, não por teste:
uma partida gastou 19.995 lançamentos revertidos numa carta só.

`cost_delta` → `matches_filter` avalia o objeto **na zona atual**. O enumerador
cota o preço com a carta na mão (não é mágica, filtro não casa); o executor
reconfere com ela na pilha (é mágica, filtro casa, custo sobe). CR 601.2f diz
que vale o preço na pilha — **o enumerador cota errado**.

Conserto NÃO aplicado, de propósito: mexe na semântica de filtro de custo. Os
três caminhos estão no documento, com o certo e o errado marcados.

## Estado anterior — cartas jogáveis (28/08, noite)

**10.059 jogáveis de 33.518 (30,0%)**, medido no commit `4c0fb2c` por
`mtg-import sync --offline` sobre o bulk `oracle_cards` de 2026-08-24. Eram
**8.709** no começo da sessão. Delta da sessão: **+1.350**.

Cinco rodadas de carteiros, cada uma com commit incremental por reconhecedor e
um revisor de fidelidade por peça:

| Rodada | Antes | Depois | Destravadas | Apertadas |
|---|---|---|---|---|
| 1 | 8.709 | 9.179 | +470 | 0 |
| 2 | — | — | interrompida pela cota; resgatada na 3 | — |
| 2-resgate | 9.179 | 9.361 | +182 | 0 |
| 3 | 9.361 | 9.673 | +312 | 0 |
| 4 | 9.673 | 9.848 | +199 | −24 |
| 5 | 9.848 | 10.059 | +211 | 0 |

As 24 da rodada 4 **não são regressão**: um salvo-conduto em `compile/counters.rs`
(`other => Named(other)`) fazia marcador de palavra-chave e de escudo virarem
nome que o motor nunca lê, então as cartas compilavam e mentiam. Ver
`## Regressão nem sempre é quebra` mais abaixo.

**Mudança de estratégia a partir da rodada 6.** A rodada 5 rendeu +3 na maior
peça e descobriu por quê, com rastreio de código: o balde de 2.392 cartas de
"alvo não reconhecido" é **sintoma, não vocabulário**. O `unsupported_reason`
nomeia a palavra que emperra dentro de `selector.rs`, mas a causa mora em quem
entregou a frase mal cortada. A rodada 6 ataca causa, com endereço:
`effect_object.rs` não corta `until ~ leaves the battlefield` (82 cartas
culpadas em `opponent`), `static_ability.rs` não corta a condição de janela
(60 culpadas em `during`), e não existe separador de orações ligadas por
` and ` (70+).

O trabalho de cobertura vive em `crates/mtg-import/src/compile/`, um módulo por
família de capacidade, com a tabela de despacho em `compile/registry.rs`. Essa
separação é o que torna o fan-out possível: nove autores de reconhecedor
trabalharam em paralelo e só dois conflitos apareceram, ambos em `tests.rs` e
ambos apenas testes anexados.

**Onde o número está preso.** `docs/ORACLE_COVERAGE.md` (regravado hoje) ordena
as capacidades. A leitura que importa:

| Balde | Cartas | Custo |
|---|---|---|
| Falta padrão no parser | ~9.700 | 22 capacidades, **não toca `mtg-core`** |
| Falta capacidade no IR | ~4.400 | 23 capacidades, exige motor novo |
| **Sem taxonomia** | **10.808** | nem classificadas — maior linha do relatório |

Duas medições feitas hoje que não estavam no relatório e que decidem a
estratégia:

1. **526 cartas trocaram de bloqueio** entre a medição inicial e a pós-rodada.
   Fechar uma capacidade move a carta para o bloqueio seguinte em vez de
   destravá-la. É por isso que o rendimento real (+470) fica muito abaixo do
   piso da tabela (~9.700).
2. **17.633 das 24.339 não jogáveis têm no máximo dois parágrafos de texto.**
   O teto existe e é alto: a maioria das cartas presas é curta, ou seja, tem
   poucas travas. O que falta é volume de reconhecedores, não capacidade nova.

Diagrama: `docs/diagrams/onde-as-cartas-travam.html`.

## Próximos passos — cartas jogáveis

1. **Retomar os 10 ramos `wip/r2-*`.** A rodada 2 (14 carteiros) morreu com a
   cota de sessão antes que qualquer agente compilasse. O trabalho foi
   preservado sem merge, um ramo por peça:

   | Ramo | Arquivos |
   |---|---|
   | `wip/r2-4` | `compile/trigger.rs` |
   | `wip/r2-5` | `compile/static_ability.rs` |
   | `wip/r2-6` | `compile/effect_object.rs` |
   | `wip/r2-7` | `compile/effect_player.rs` |
   | `wip/r2-8` | `compile/counters.rs`, `compile/registry.rs` |
   | `wip/r2-9` | `compile/amount.rs` (+187 linhas, o maior) |
   | `wip/r2-11` | `compile/token_body.rs` |
   | `wip/r2-12` | `compile/cost.rs` |
   | `wip/r2-13` | `compile/keyword.rs`, `mtg-core/src/ir.rs`, `engine/combat.rs` |
   | `wip/r2-14` | `mtg-core/tests/multiplayer_life_total.rs` |

   **Nenhum passou pelo portão de validade.** Não mesclar sem rodar, por ramo:
   `cargo test -p mtg-import --lib -j 2`, depois `cargo build --release -p
   mtg-import` e o sync offline, e conferir regressão contra o banco medido.

2. **Separar loop interno de loop externo.** A rodada 1 perdeu quase todo o
   tempo em `cargo build --release` de 4 minutos por edição. O loop certo é
   `cargo test -p mtg-import --lib -j 2` (~30 s, incremental) para cada regra, e
   o sync completo só a cada bloco grande.

3. **Classificar antes de implementar.** Enquanto as 10.808 sem taxonomia forem
   a maior linha, a hora mais valiosa é em `crates/mtg-oracle/src/coverage.rs`,
   não em `compile/`. O próprio relatório diz isso.

4. **Palavras-chave são o maior aglomerado literal restante** e quase nenhuma
   foi feita: `changeling` 65, `crew` 54, `infect` 43, `shadow` 39, `affinity`
   37, `bushido` 34, `toxic` 31, `horsemanship` 27, `flanking` 26, `wither` 26 —
   cada uma é uma variante em `ir::Keyword` **mais** a regra no motor. Variante
   sem execução faz a carta mentir: foi o defeito que Annihilator teve.

## Evidência — a rodada do travamento (27/08, noite)

O usuário jogou de verdade e relatou seis coisas: tela preta ao iniciar, botões
mortos, cartas em dois estilos, bugs de regra, bot lento, e "EXTREMAMENTE
TRAVADO". **Duas das causas não eram código.**

### O que NÃO era código, e vinha primeiro

| Achado | Como foi medido | Estado |
|---|---|---|
| **Disco C: com 0 byte livre** (476 GB usados) | `cargo test` morreu com `failed printing to stdout: Espaço insuficiente no disco. (os error 112)`; `Get-PSDrive` confirmou `LivreGB 0` | `cargo clean` liberou **14,84 GB** → **13,63 GB livres**. Com disco cheio o navegador não grava cache HTTP, então **toda imagem de carta era rebaixada do Scryfall a cada partida** |
| **O servidor rodava em `debug`** | `Get-CimInstance Win32_Process` no PID 34532 (o que escutava a 8787) devolveu `target\debug\mtg-server.exe` | `README` agora manda `--release`; `Cargo.toml` ganhou `[profile.dev.package.*] opt-level = 2` para `mtg-core`/`mtg-ai`/`mtg-db`/`mtg-oracle` |

`AppData\Local` segue com **126,5 GB** (`Temp` = 12,4 GB) e o OneDrive com
74,6 GB — não foram tocados.

### A imagem da carta custava 11,5× o necessário

Medido com `curl -w "%{size_download}"` na mesma carta (`f7c6aba3`):

| variante | bytes |
|---|---|
| `png` (o que a mesa usava) | **840.967** |
| `large` | 110.788 |
| `normal` (o que passou a usar) | **72.885** |

Além do download, o PNG é 745×1040 — **~3,1 MB de bitmap decodificado por
carta**, ~80 MB numa mesa de 26 permanentes. O canto arredondado que
justificava o PNG já era resolvido por `border-radius: var(--r)` em
`play.css:92`. Troca de uma linha em `cardImage.ts:41`.

**Isso também explica a "divisão estranha de cartas".** `CardFace.tsx:169-173`
desenha a moldura montada **enquanto a imagem não chega**; com 840 KB ela
demorava, e a mesa ficava com metade impressa e metade montada. Não eram dois
tipos de carta — era a mesma carta em dois estados de carregamento.

### A camada de efeitos estava órfã da mesa

`fx/fxAnchors.ts` posiciona cada efeito procurando `data-fx-card`,
`data-fx-hand`, `data-fx-player`, `data-fx-stack` e `data-fx-steps` no DOM.
Depois do porte do Forge **o único desses que a mesa ainda emitia era
`data-fx-shake`** — os outros cinco só existem em `fx/FxDemo.tsx`, que não
entra em partida. Cada função caía no palpite dela (`stepsRect()` devolve uma
faixa de 6%×46% no meio do viewport), e o resultado era efeito desenhado em
cima de nada: o `TURN 12` atravessando a tela e a coluna fantasma escrita
`END COMBAT` que o usuário capturou.

Decisão dele: **tirar tudo da mesa**, porque o Forge desktop não tem banner de
turno, vinheta, tremor nem partícula. Saíram `FxLayer` e `Hud`/`Toast` de
`MatchScreen`, e com eles **37 arquivos inalcançáveis** (112,9 KB de TS +
16 KB de `fx.css`), confirmados por script de alcançabilidade a partir de
`main.tsx` — incluindo `import()` dinâmico, senão `mock/demoMatch.ts` teria
sido apagado por engano. `fx/particles/` **ficou**: é do `MenuScreen`.

### O ciclo de vida da partida tinha dois buracos

Diagrama: `docs/diagrams/ciclo-de-vida-da-partida.html`.

| Defeito | Causa, com arquivo:linha | Correção |
|---|---|---|
| Tela preta ao iniciar | `MatchSetup.tsx:317` só desenha o lobby em `connection === 'idle'`; `ForgeMatch` devolvia `null` sem mesa. Entre `start()` e o primeiro `init` **ninguém ocupava a área** | `forge/MatchBooting.tsx` — degraus que acendem pelo estado real da conexão, sem barra de porcentagem inventada |
| "Concedo e o Duelo volta pra partida anterior" | `matchStore.ts::teardown` fechava o socket mas **não devolvia `connection` a `'idle'`** | `ESTADO_INICIAL` extraído; `teardown` faz `set({ ...ESTADO_INICIAL })` |

### A pauta de animação era de um produto que não existe mais

`view.rs::suggested_duration_ms` foi calibrado quando o MTGPRO era um simulador
**que se assiste**. Com o humano na mesa, a mesma pausa virou espera — e
metade dela pagava por animação que acabou de ser apagada (`TurnStart` segurava
900 ms pela faixa de turno que não existe mais).

| turno tranquilo (1 `TurnStart` + 12 `StepChange` + 1 compra) | antes | depois |
|---|---|---|
| espera por turno, por jogador | **3.920 ms** | **1.490 ms** |

### Os bugs de regra: o motor estava certo

Escrevi teste de reprodução para o relato *"virei 3 mana e quando iria jogar um
myr incolor o jogo não deixou"*:
`cast.rs::tres_terrenos_tapados_pagam_custo_generico_de_tres`.

**Ele passa.** `{3}` genérico é pago com `{R}{R}{R}`, antes e depois de tapar,
e lançar consome o pool. Olhando a captura de novo com isso em mãos: o prompt
dizia *"Azorius Control: prioridade em fase principal pré-combate"* — **era o
turno do oponente**, e Palladium Myr é criatura, tempo de feitiço. O motor
recusou certo.

O defeito real ali é de legibilidade, não de regra: a tela não deixa óbvio de
quem é o turno, e clicar numa carta impossível não diz por quê. O teste fica
como cobertura de regressão.

Segue em aberto, com endereço: `human.rs:586-588`
(`vale_perguntar = legal.len() > 1`) faz o agente humano passar **em silêncio**
quando só resta `PassPriority`. O motor está certo em não perguntar o que não
tem escolha; falta a tela SABER que isso aconteceu — é o relato *"virei 3 land
e do nada acabou o meu turno"*.

### O `npx tsc` desta máquina MENTE — e por três horas eu acreditei nele

Achado do dia, e o mais perigoso: `npx tsc -p tsconfig.app.json --noEmit
--incremental false` imprimiu `TypeScript: No errors found` com **dois erros de
tipo reais** no projeto. O binário direto acusou os dois:

```
./node_modules/.bin/tsc -p tsconfig.app.json --noEmit --incremental false
src/components/hud/MatchSetup.tsx:818:28 - error TS2322: ...
Found 1 error   →   exit=2
```

É a mesma família do `npm run lint` já documentado: o proxy RTK lê a saída da
ferramenta como outro formato e informa sucesso onde houve falha. **No portão
deste projeto, chame o binário direto** — `./node_modules/.bin/tsc` e
`./node_modules/.bin/oxlint`. Um subagente que reporta "portão fechado, No
errors found" pode estar repetindo a mentira de boa-fé; confira você mesmo.

Descobri por acidente, testando se o sentinela de exaustividade novo
(`matchState.ts::CAMPOS_DE_CARTA_COMPARADOS`) de fato pegava um campo
esquecido. Apaguei `commanderTax` de propósito, `npx tsc` disse que estava
tudo bem, e foi essa contradição que expôs o proxy. **Guarda que nunca falhou
não é guarda** — testar a guarda foi o que encontrou o buraco.

### Portão de validade — todos verdes, medidos com o binário direto

| Verificação | Comando | Resultado |
|---|---|---|
| Clippy | `cargo clippy --all-targets --all-features -- -D warnings -W clippy::unwrap_used -W clippy::expect_used` | **exit 0** |
| Testes Rust | `cargo test --workspace` | **1034 passed, 0 failed**, 6 ignorados |
| Tipos | `./node_modules/.bin/tsc -p tsconfig.app.json --noEmit --incremental false` | **exit 0** |
| Lint | `./node_modules/.bin/oxlint` | 0 erros, 7 avisos pré-existentes |
| Build | `npm run build` | exit 0 — CSS 171,80 kB → **147,82 kB** |
| Testes do front | `node --test --experimental-strip-types` (6 arquivos) | **54/54** |

### Verificado NO NAVEGADOR, com motor release de verdade

Não deduzido do código: `mtg-server` release na 8787, Vite na 5173, Playwright
em 1920×1080. Capturas em `docs/shots/r9-*.png`.

| O que o usuário relatou | O que a tela mostrou depois |
|---|---|
| "fica essa tela preta sem loading" | `Duelo` → lobby → `Iniciar duelo` → **a mesa aparece direto**, sem vão preto (`r9-mesa-apos-iniciar.png`) |
| "divisão estranha de cartas" | mão inteira em imagem impressa do Scryfall (`r9-mesa-jogando.png`). O "meio sintético" que eu mesmo suspeitei era a **caixa de texto real** do terreno básico — Mountain tem o símbolo de mana grande impresso ali |
| "a maioria desses botões não funcionam" | **11 dos 14 ativos**; os 3 desligados dizem por quê: `Macro Play — Nada gravado ainda`, `Alpha Strike — Só durante Declare Attackers`, `Offer Draw — Precisa de resposta dos bots` |
| "se eu concedo e aperto duelo de novo ele volta pra anterior" | conceder → menu → `Duelo` → **lobby**, com `BARALHOS VINDOS DO MOTOR`, contagem por formato e **semente nova** (928559401 ≠ 1053993609) (`r9-segundo-duelo.png`) |
| "a jogabilidade é errada" | partida viva e interativa: mulligan respondido, avanço para `Turno 1 — Main 1`, prompt `Sua vez de agir`, quatro terrenos com borda verde de jogável (`r9-prompt-vivo.png`, `r9-mesa-jogando.png`) |

Console: **0 erros** em toda a sessão de teste.

### Os 7 botões mortos do dock, um por um

O usuário decidiu implementar os sete, não apenas marcá-los como indisponíveis.
Estado final, lido do `aria-label` da tela ao vivo:

| Botão | Estado | Como funciona |
|---|---|---|
| Auto-Pass | **ativo** | responde "Passar" continuamente, sem se desligar na virada de turno |
| Yield Settings | **ativo** | modal com os 12 passos, ligado ao `ClientMessage::ArmStop` que já existia |
| Auto Yields & Triggers | **ativo** | superconjunto do Auto-Pass; declina `ConfirmOptional` |
| Alpha Strike | **ativo em combate** | preenche o plano de ataque com toda criatura apta; desabilitado com motivo fora de Declare Attackers, **ou sem defensor legal** |
| Macro Record | **ativo** | grava índice + rótulo de cada resposta manual |
| Macro Play | **ativo com algo gravado** | reproduz enquanto o rótulo bater; para na primeira divergência |
| Offer Draw | **ativo** | CR 104.4a, acordo unânime — ver abaixo |

`Alpha Strike` só ficou honesto depois de uma revisão: ele estava habilitado
durante Declare Attackers mesmo sem defensor legal, e o clique retornava em
silêncio. **Botão habilitado que não faz nada é pior que botão desligado** — o
desligado ao menos é honesto.

### Offer Draw: o motor já tinha as peças

O primeiro builder devolveu este como bloqueado, dizendo que exigiria um canal
novo entre assentos. Conferindo, **`Action::Concede` (`action.rs:147`) e
`turn::force_draw` (`turn.rs:1420`) já existiam** — faltava só o *acordo*.

- `Agent::accepts_draw`, default `false`, então **nenhum dos agentes existentes
  precisou mudar** para compilar.
- `Game::resolver_oferta_de_empate` pergunta a cada assento vivo que não seja o
  proponente, pelo mesmo empréstimo de agente (`mem::replace`) que `Game::ask`
  já usava, e para no primeiro "não".
- `enumerate_priority` só oferece a ação ao assento **humano** — mesma porta do
  `ActivateManaAbility`, para não poluir a árvore de busca do bot.
- `HeuristicBot::accepts_draw` aceita quando a própria avaliação da posição cai
  abaixo de `-3 × LETHAL_THREAT`, reusando a escala já calibrada de `eval.rs`.

**Prova de que a variante nova não perturbou a IA:** mesma semente, antes e
depois — `21 turnos, 8.894 ms` → `21 turnos, 8.892 ms`, mesmo vencedor, mesmos
162 lotes de evento.

**Prova de que o teste tem dente.** Escrevi dois testes de mesa de quatro que
faltavam (assento eliminado não vota nem bloqueia; a consulta para no primeiro
"não"), e **testei a guarda mutando o código**: removendo o filtro
`!p.has_lost` de `resolver_oferta_de_empate`, o teste do assento eliminado
falha. Guarda que nunca falhou não é guarda — foi essa mesma disciplina que
descobriu a mentira do `npx tsc`.

Na tela, com motor release: `Offer Draw` habilitado, clique enviado, bot
recusou no turno 1 (posição não é perdida), `outcome` continuou `Ongoing`,
20×20 (`docs/shots/r9-offer-draw-recusado.png`). O caminho de aceitação está
coberto por `tests/offer_draw.rs::todos_aceitam_termina_em_empate`.

Suíte final: **1041 passed, 0 failed** (era 1034).

### Offer Draw quebrou o jogo em TRÊS lugares, e o usuário achou os três

Ele foi jogar e voltou com dois relatos. Ambos eram regressão desta feature.
Vale registrar porque a revisão passou nos dois — perguntou pelas coisas
erradas.

**Relato 1: "do nada virou propor empate ao invés de ok e passar de fase".**
`Action::OfferDraw` era enumerada em TODA janela de prioridade do assento
humano, e isso derrubou duas guardas de uma vez:

| Guarda | Como quebrou |
|---|---|
| `human.rs::vale_perguntar` = `legal.len() > 1` | com a oferta sempre presente, a lista nunca mais tinha tamanho 1 — o motor passou a **perguntar em todo passo**, inclusive Untap/Upkeep/Draw. É o afogamento que o comentário de `Cena` mediu em 64 perguntas por 14 turnos |
| `human.rs::cardapio_so_mana` (`_ => return None`) | a oferta na lista fazia devolver `None` sempre — a supressão de mana-pura, o defeito 8 inteiro, virou código morto |

E o `push` estava **antes** da varredura da mão (`cast.rs`), então a oferta era
sempre índice 1 — na frente de "Jogar Mountain".

Correções: a oferta foi para o **fim** da enumeração; `acoes_de_jogo()` não a
conta; `cardapio_so_mana` a ignora explicitamente.

**Relato 2: "por que ainda não mudou para OK? não to conseguindo passar de
turno".** O primeiro conserto não bastou, e o segundo defeito é de outra
camada. `PromptPanel.tsx:157` faz `okOption = panelOptions[0] ?? passOption`, e
`panelOptions` é "toda opção que não toca carta e não é passar". A oferta cai
exatamente aí, e é a única do tipo que existe em toda janela — então ela
**sequestrava o botão OK**, deixando o jogador sem o botão de seguir em frente.
Corrigido excluindo-a de `panelOptions`, reusando `findOfferDrawOption` para
não haver duas definições de "qual opção é a oferta".

**A lição, que é sobre revisão e não sobre empate:** eu revisei esta feature
por *honestidade do botão* e por *CR 104.4a*. Passou nas duas. A pergunta que
faltou foi **"o que uma ação nova em toda janela faz com quem CONTA ou ORDENA
a lista de ações legais?"** — e havia três consumidores contando ou ordenando,
em duas camadas. Ação onipresente é um tipo de mudança diferente de ação nova:
ela altera o denominador de todo mundo.

Os dois consertos têm teste com dente, verificado por mutação: revertendo cada
um, `propor_empate_sozinha_nao_transforma_momento_morto_em_pergunta` e
`propor_empate_nao_quebra_o_cardapio_de_mana_pura` falham.

Medido na tela depois: Untap/Upkeep/Draw atravessados **sem pergunta**;
primeira pergunta em `PrecombatMain`; opções `["Passar", "Jogar Mountain",
"Propor empate"]` nessa ordem; botões `["OK", "End Turn"]`; e o `Offer Draw` do
dock segue habilitado (`docs/shots/r9-ok-de-volta.png`).

---

## Evidência — o jogador passou a jogar (27/08, frente 3)

`gauntlet vs docs/ref/forge/interface-overview.png`: 3 rodadas, saída
**PERDEU**. O crítico cego escolheu o Forge. Gap nomeado, dentro da tela:
*"o campo de batalha é um retângulo preto liso sem nenhuma arte de fundo,
deixando área morta enorme sempre que há poucas cartas"*. A textura da mesa
existia e foi apagada no porte para o dock, junto com `Playmat` e os outros
20 arquivos — é o alvo da próxima rodada.

Ledger: `~/.claude/jobs/8d9a5030/tmp/gauntlet-jogabilidade.jsonl`.

| Verificação | Resultado |
|---|---|
| Suíte | **1032 testes, 0 falhas** (era 998) |
| `cargo clippy` com os `-W` do gate | exit 0 — **primeira vez que fecha** |
| `tsc` · `npm run build` · `oxlint` | exit 0 nos três |
| Portão de aceitação, medindo na TELA com motor real | **7 de 7 medidos passam**, 0 regressões, 0 erro de console |
| Defeito 8 (tapar terreno) | `tapped: false → true`, pool `[0,0,0,0,0] → [0,0,0,1,0]` |
| Fio 10 (cemitério) | `ZoneModal` abriu com Lightning Bolt real |
| Fio 11 (parada de fase) | parada em M2 armada e respeitada |
| Defeitos 7 e 9 | **PARCIAIS** — máquina e ligação com teste, fluxo ao vivo não capturado |

**O erro de medição que custou três rodadas** está em `docs/JOGABILIDADE.md`:
o instrumento lia o `aria-label` procurando "virada", e o rótulo de terreno
traz "com enjoo de invocação". Mediu-se uma terceira representação — nem o
estado, nem o pixel. Os instrumentos agora leem `CardView.tapped` e
`PlayerView.manaPool`, e `ForgeMatch` expõe `window.__mtgpro` sob
`import.meta.env.DEV`.

---

## Evidência — a mesa virou a tela do Forge desktop (27/08, frente 5)

**A bar da frente 5 mudou.** O usuário rejeitou o layout próprio e mandou copiar
o de `github.com/Card-Forge/forge` (forge-gui-desktop, Swing), portando de Java
para TypeScript, com movimento mais fluido como única diferença deliberada.
Decidido por ele em 27/08: porte fiel, campos de oponente em ABA (padrão do
Forge), dock arrastável desde o início, e o repositório continua MIT — o
conflito com a GPL do Forge foi levantado e ele reafirmou a decisão.

**O que existe** (commit `b7cd543`, 66 arquivos, +7.388/−4.317):

- Apagados: `BoardLayout`, `TableLayout`, `Playmat`, `ArenaFrame`, `PhaseTrack`,
  `HandRow`, `BattlefieldRow`, `CardSlot`, `MatZone`, `CombatSeam`,
  `StackPanel`, `PlayerBar`, `ZonePile` e mais 8 — 21 arquivos, 4.294 linhas.
- No lugar, `web/src/components/forge/`: `dock/` (grade em frações, abas com
  overflow, arrastar, dividir, redimensionar, persistir), `field/` (avatar,
  painel de 7×2 zonas/mana, trilha de 12 fases em 4 estados), `play/`
  (empacotador puro + carta), `panels/` (os nove painéis laterais), `hand/`.

**Números medidos, não estimados:**

| Verificação | Comando | Resultado |
|---|---|---|
| Tipos | `npx tsc -p tsconfig.app.json --noEmit --incremental false` | exit 0 |
| Build | `npm run build` | exit 0, CSS 171,80 kB |
| Lint | `./node_modules/.bin/oxlint` | exit 0, 6 avisos pré-existentes, **zero em `forge/`** |
| Testes | `node --test --experimental-strip-types` (3 arquivos) | 22/22 |
| Geometria 3 jogadores | `node tools/gauntlet/medirTela.cjs docs/cmp/nosso.png forge3p` | `VALIDADE: OK` |
| Geometria 4 jogadores | `node tools/gauntlet/medirTela.cjs docs/cmp/nosso-4p.png forge4p` | `VALIDADE: OK`, 3 abas de oponente |
| Dock interativo | `node tools/gauntlet/provarDock.cjs` | `DOCK: OK` — divisória +90px moveu a coluna inteira (341→431), centro cedeu 90 (1022→932), aba migrou de célula |
| Animação | `node tools/gauntlet/provarMovimento.cjs` | `MOVIMENTO: OK` — 10 assinaturas distintas em 10 quadros; **1** com `prefers-reduced-motion` |
| Paleta | pixels de `sprite_icons.png` × amostra do screenshot | 10 de 10 cores idênticas |

**Cuidado com o `npm run lint`:** o proxy RTK tenta ler a saída do `oxlint` como
JSON do ESLint e falha com `JSON parse failed`, devolvendo exit 1 mesmo sem erro
de lint. Chame `./node_modules/.bin/oxlint` direto para ter o código real.

**Gauntlet — encerrado em VENCE com swap confirmado.** Ledger completo em
`~/.claude/jobs/8d9a5030/tmp/gauntlet-mesa-forge.jsonl` (14 linhas).

| Rodada | Veredito | Gap nomeado |
|---|---|---|
| 1 | **INVALIDADA por mim** | bar contaminada: era o screenshot *anotado* do wiki, 13 distintivos numerados sobre a interface. O juiz escolheu o nosso, mas citou artefato de anotação. Vitória sobre bar suja não conta. |
| 2 | Forge venceu | *"a faixa direita não converte espaço em informação"* |
| 4 | Forge venceu | *"não existe indicador ligando atacante ao oponente atacado"* |
| 5 | **Nosso venceu** | (no Forge) rótulo de nome solto sobre a arte, quebrando linha e colidindo em pilha |
| 5-swap | **Nosso venceu**, ordem invertida | (no Forge) nome de carta em pilha girado 90° sobre a própria arte |

O veredito da rodada 1 **inverteu** assim que os distintivos foram mascarados
nas duas imagens — que é a prova de que ela media contaminação, não qualidade.
E o fato de os juízes terem escolhido o Forge duas vezes antes é o que dá peso à
vitória final: eles demonstravelmente conseguiam votar contra nós.

**Os dois gaps foram fechados por medição, não por opinião:**

- *Densidade*: as fichas ganhavam faixa própria, mas `PlayArea.java:426` lê
  `UI_TOKENS_IN_SEPARATE_ROW` (padrão falso) e `:443-457` redistribui ficha para
  criatura ou "outros". Eram 4 faixas onde o Forge usa 2, e a busca binária
  escolhia 76px. Agora 2 faixas, carta a **108px / 116px** — acima dos **85px**
  que a carta do Forge tem na referência, medidos na própria bar.
- *Quem ataca quem*: `TargetArrows` não desenhava seta de combate por uma
  decisão que estava certa na mesa de duelo (a coluna pareava atacante e
  bloqueador). Na mesa do Forge a coluna não pareia e há até 3 oponentes.
  Agora é um arco translúcido por atacante, como o `TargetingOverlay` original.

**Ressalva honesta:** a própria skill do gauntlet registra que o viés de
auto-preferência sobrevive ao contexto fresco (magnitude 0,520) e que se deve
desconfiar de vitória apertada contra bar de autoria humana. Aqui os dois juízes
ancoraram em defeito concreto e localizável (`x≈980-1260, y≈470-700`), e ambos
haviam votado contra nós em rodadas anteriores — mas a ressalva fica registrada.

**Aberto:** nada bloqueando. `PlaymatPicker` órfão, `docs/UI_BAR_SPEC.md`
desatualizado e o `StatsPanel` fixo em 2 assentos foram fechados em 27/08 —
ver *Dívidas e defeitos conhecidos*.

## Evidência — rodada visual de 25/08 (frente 5)

Tudo abaixo foi **medido**, não deduzido. Comandos e números:

| Afirmação | Instrumento | Resultado |
|---|---|---|
| Nenhuma carta cortada pelo painel | `node com-vite.js corte.js 22 220000` | `totalCortadas: 0`, 20 de campo, turno 24 |
| Nenhuma carta virada invade a coluna vizinha | `node com-vite.js misto5.js 220000 x.png` | `transbordos: 0` em 5 viradas |
| A vaga virada deita | `node com-vite.js moldura.js` | virada **151×106**, em pé **152×208** (antes: 152×208 nas duas) |
| Tipos compilam | `cd web && npx tsc --noEmit` | `No errors found` |

Commits: `d74745e` (quatro identidades de assento + anel de quem é a vez),
`0fe19e9` (geometria da carta virada), `9c53201` (campo centrado + vaga que
deita junto).

### Dois erros desta rodada, para não repetir

**1. Identidade derivada de dado pode colapsar.** A rodada anterior derivou a
cor do assento do comandante. O raciocínio era bom e o resultado foi PIOR que
o xadrez que substituía: numa mesa espelho — os quatro com o mesmo baralho,
que é o teste padrão, e só existem dois decks legais em Commander — os quatro
assentos recebiam o MESMO acento. Duas identidades garantidas viraram uma.
A invariante que importa não é "a cor vem de dado real", é "quatro assentos
são sempre distinguíveis"; `player.id` é o único campo que não pode colidir.

**2. `aspect-ratio` não é override de dimensionamento.** Ele só preenche a
dimensão que FALTA. `.mtgc--fill` declara `height: 100%` (`card.css:1406`),
então a primeira tentativa da carta virada não surtiu efeito nenhum — e subir
especificidade no `aspect-ratio` não muda nada, é a `height` que precisa sair
do caminho.

### O instrumento certo para carta virada

`corte.js` mede contra a borda do **assento**, então por construção **nunca**
pega carta invadindo a coluna vizinha. Para isso é `misto5.js`, que compara
`.mtgc__tilt` (a caixa que gira) contra `[data-card-id]` (o slot). Um "zero
cortadas" do `corte.js` não prova nada sobre transbordo de coluna.

**A decisão de 20/08 que adiava "jogar de verdade" até os 10k está REVERTIDA
pelo usuário em 24/08.** A seção mais abaixo com esse título guarda a
investigação técnica, que continua válida — só o "por que ainda não" caiu.

## Frente de jogabilidade — o gauntlet que joga (28/08, noite)

Frente nova, pedida pelo usuário: agentes jogando Commander uns contra os
outros com baralhos que não são os dele, testando botão, mecânica e regra, e
melhorando o que acharem. Os agentes têm de ser **manuais** — nada de bot
pré-pronto decidindo.

### O que existe agora

| Peça | Onde | O que faz |
|---|---|---|
| Gerador de baralho | `tools/gerar-decks-commander.mjs` | Scryfall + `catalog.db`, só carta com `playable=1`, 100 cartas, 36-38 terrenos, singleton, identidade de cor |
| Acervo | `data/decks-gerados/` | 12 baralhos variados por mecânica, com README |
| Validador | `crates/mtg-server/src/bin/validar-decks.rs` | roda `mtg_format::validate_with` sobre decklist em arquivo — não existia |
| Mesa manual | `crates/mtg-server/src/bin/mesa-manual.rs` | mesa de 4 assentos manuais, mesmo protocolo do WebSocket, `--respostas <arquivo>` e `--limite-s` |
| Leitor de pergunta | `tools/pergunta-aberta.mjs` | imprime o cardápio em aberto e a linha de resposta pronta |
| Mapa da interface | `docs/mapa-da-mesa.md` | 27 controles até o `ServerFrame` que respondem, e o que falta |
| Relatórios de partida | `docs/partidas/` | duas mesas jogadas, mais a sondagem da interface |

### Três consertos que a frente já obrigou

1. **A mesa via 174 cartas, não 9.859.** `catalog::load()` devolve só as curadas
   em Lua; `mtg_db::load_playable` existia e estava documentado como "é este o
   catálogo que vira `Game`", e ninguém chamava. Um baralho de Commander real
   nem subia.
2. **Um humano por mesa.** `run_table_blocking` recebia `Option<LigacaoHumana>`,
   então o segundo assento manual virava bot rotulado — e o teste pedido viraria
   um agente contra três bots.
3. **CR 302.6 não valia para habilidade de mana.** Elvish Mystic tapava por mana
   no turno em que entrava, e como `activate_mana_ability` é compartilhada, o bot
   também. A checagem existia só na habilidade ativada comum.

### Defeitos que as partidas provaram, e que estão em conserto

Duas mesas de quatro assentos manuais, 35 e 24 turnos, 306 e 349 decisões.

- o menu de ataque **nunca pergunta contra quem**, numa mesa de quatro
- o gatilho de upkeep de Nath dispara, não pede alvo e não descarta (CR 603.3)
- `declareAttack` exige `"Player"` maiúsculo e rejeita o resto **em silêncio**
- rótulo diz "jogador 1" enquanto o resto da mesa é 0-indexado
- ordenação de gatilhos mostra `objeto 4294967294`
- prompts em inglês cru, com `~` não substituído, em interface portuguesa
- **Concede não concede** — fecha o socket em vez de disparar `Action::Concede`

### O juiz cego pagou por si

A regra dada a ele foi ler o **log**, não o relatório. Foi assim que ele pegou
uma das mesas declarando "0 decisões por bot de reserva, verificado por grep"
enquanto a linha 1024 do log mostra `humano não respondeu em 1800s; a reserva
decide` — na mesma virada de turno onde aquele relatório registra o achado mais
grave dele.

## Evidência — rodada de cartas jogáveis (28/08, madrugada)

Bar do gauntlet, declarada antes de construir:

```
BAR:         >= 20.000 cartas com playable=1 num sync offline de 33.518
ARTEFATO:    crates/mtg-import/src/compile/** + cards/*.lua
INVARIANTES: clippy fecha; cargo test --workspace -j 2 sem falha;
             nenhuma carta hoje playable=1 vira playable=0;
             IR fiel confirmado por revisor cego de contexto fresco
```

Medições, cada uma com o comando que a produziu:

| O quê | Antes | Depois | Comando |
|---|---|---|---|
| Jogáveis | 8.709 | **10.059** | `mtg-import sync --cache .cache/scryfall --db <scratch> --offline` |
| Testes | 1.044 | **1.102**, 0 falhando | `cargo test --workspace -j 2` |
| Clippy | verde | **verde** | `cargo clippy --all-targets --all-features -- -D warnings -W clippy::unwrap_used -W clippy::expect_used` |
| Regressão | — | **0 cartas perdidas** | diff do conjunto de nomes `playable=1` entre os dois bancos |
| Baseline de cobertura | 138/500 | 142/500 | `UPDATE_COVERAGE_BASELINE=1 cargo test -p mtg-import --test coverage_regression` — todas as variações **para cima** |

**Rodada 1** — 9 carteiros em worktree isolado (um por família de módulo) + 9
revisores cegos de fidelidade. 18 agentes, 4,06M tokens, 111 min, zero erro.
Ganho isolado somado +459; ganho medido no merge **+470**. Oito dos nove
commits entraram; a peça `dano-e-modal` perdeu a rodada num build travado por
contenção de CPU (~15 `cargo.exe` simultâneos) e reportou honestamente zero.

**O revisor cego pagou por si.** Achou um defeito que nenhum teste do gate
pegaria: `engine/resolve.rs::note_produced` grava `ctx.chosen_number = n` — e
os braços `GainLife`, `LoseLife` e `DealDamageToPlayer` passavam o valor **por
jogador**, não o total. Numa mesa de quatro, *"each opponent loses 5 life. You
gain life equal to the life lost this way"* (Kokusho, the Evening Star) devolvia
5 em vez de 15 — errado exatamente no formato que o projeto persegue. Corrigido
em `128acaa`. **O teste de 4 jogadores que tranca a correção ainda não existe**:
está em `wip/r2-14`, sem verificação.

**Rodada 2** — 14 carteiros. **14 de 14 morreram** com `You've hit your session
limit`, antes de qualquer compilação. 2,64M tokens, 16 min, zero entrega.

**Saída do gauntlet: TETO DE RECURSO** (stop condition *d*), não vitória e não
seca. Delta restante para a bar: **10.821 cartas**. O loop não foi retomado por
conta própria, como o protocolo manda. Ledger da sessão:
`docs/gauntlet-cartas-20k.jsonl`.

## Evidência

| Afirmação | Prova |
|---|---|
| 8.554 jogáveis de 33.518 | python+sqlite3 em `data/catalog.db` pós-`sync`, commit `84abe76` |
| r10 deu +38, **zero regressões** | diff carta a carta **por ID**, snapshot do "antes" preservado |
| Suíte verde | **44 arquivos, 939 testes, 0 falhas, 0 pânicos** (`--no-fail-fast`) |
| Costuras da r10 ligadas | `ChosenNumber` 5, `TriggerPlayer` 11, `DamageMultiplier` 12, `AddManaRestricted` 10, `Annihilator` 2 |
| Costura solta achada | **`PreventAllDamage` = 0** cartas emitindo, construção viva em `ir.rs:975` |
| Grafo em dia | `built_at_commit` = HEAD, 5.917 nodes, 17.336 arestas |
| Commander chega na tela | medido ao vivo em mesa de 4: `.commander-dmg` em 3 jogadores, um deles **"2 2"** (dois comandantes contados em separado) |
| **Força da IA** | **Heurístico × Aleatório 88,5%**; **Heurístico × Ganancioso 50,0% × 45,5%** — 200 partidas por par |

## PLANO — `HumanAgent`: o usuário sentar na mesa (proposto 25/08, NÃO implementado)

Frente 3 do critério de pronto. Hoje o jogo é **100% automático**; este é o
maior buraco contra o que o usuário pediu. Regra 1 do `CLAUDE.md` exige plano
antes de mudança arquitetural, e este é o plano — **falta aprovação**.

### A costura já existe e não precisa ser reformada

| Peça | Onde | O que já faz |
|---|---|---|
| `trait Agent` | `engine/mod.rs:61` | `decide(&Game, &Request, &[Action]) -> Action`, **síncrono** |
| `SeededBot` | `mtg-server/src/bot.rs:17` | embrulha um `Box<dyn Agent>` por assento, resolvido por nome |
| `sim::run_table_blocking` | chamado em `routes.rs:765` | roda em `spawn_blocking` — **thread própria, não o executor async** |
| `sim_tx` | `routes.rs:729` | mpsc de `ServerFrame` que uma task async encaminha ao WebSocket |

`decide` ser síncrono e a simulação rodar em `spawn_blocking` é o que torna
isto barato: um `HumanAgent` cujo `decide` **bloqueia** num `recv()` não trava
o executor, porque não está nele.

### O que falta construir

1. **Canal de volta.** Hoje o WebSocket é mão única depois do frame `start`.
   Criar `mpsc::channel::<Escolha>` e dar o `Receiver` ao `HumanAgent`; a task
   que já lê o socket vira produtora.
2. **`HumanAgent::decide`** — emite `ServerFrame::Escolha { request, legal }`
   por um clone do `sim_tx`, depois `blocking_recv()` até o cliente responder.
3. **O cliente responde ÍNDICE, nunca uma `Action` reconstruída.** O servidor
   valida `0 <= i < legal.len()` e usa `legal[i]`. Entrada de cliente é
   hostil; um índice fora da faixa é rejeitado, não interpretado. Reconstruir
   `Action` no cliente abriria uma segunda fonte de verdade das regras.
4. **Auto-passar, e é aqui que mora o problema de verdade.** O motor chama
   `decide` a cada passagem de prioridade — dezenas de vezes por turno. Sem
   filtro o humano afoga em "passar? passar? passar?". É o mesmo problema que
   o MTGO resolve com *stops*: só perguntar quando a escolha é não-trivial
   (mais de uma opção com consequência), auto-passar no resto.
5. **Desconexão e tempo limite.** `blocking_recv()` sem teto pendura a thread
   para sempre se o socket morrer. Timeout que cai numa ação de bot, e o jogo
   segue.

### Riscos que eu levantaria antes de codar

- **(4) é design de produto, não de engenharia**, e é o que decide se jogar é
  agradável ou insuportável. Merece rodada própria com barra própria.
- A partida deixa de ser determinística por semente quando um humano entra —
  o replay por semente, que hoje é a base dos testes, só vale para mesa de
  bots. Não é regressão, mas precisa ficar escrito.
- Nada disto toca o motor. `mtg-core` não ganha dependência de rede.

## A IA, medida pela primeira vez (25/08)

Duelo, 200 partidas por par, mesmo deck dos dois lados para isolar decisão,
cadeira alternando por semente. Erro-padrão ±3,5pp no pior caso.

| Confronto | Resultado |
|---|---|
| Heurístico × Aleatório | **88,5%** × 4,5% (14 empates) |
| **Heurístico × Ganancioso** | **50,0% × 45,5%** (9 empates) |
| Ganancioso × Aleatório | 83,5% × 7,5% |

**A heurística funciona** — 88,5% contra o acaso, acima do piso de 65% que o
próprio projeto já exige em `crates/mtg-server/src/bot.rs:213`.

**Mas a escada de dificuldade é falsa.** Heurístico e Ganancioso diferem
4,5pp com erro-padrão de 3,5pp: indistinguível de moeda honesta. A tela de
montar partida oferece três níveis e só o Aleatório é de fato mais fraco.
O código já dizia — `greedy.rs:44-50` remove a correção de papel em apenas 3
tipos de decisão e delega ao Heurístico no resto — e ninguém tinha medido.

**E a IA não fecha jogo em Commander.** Quatro Heurísticos em mesa espelhada:
**4 de 4 empataram no teto de 160 turnos**, 100%. Quarenta rodadas completas
sem vencedor. Amostra pequena (N=4, ~137s por mesa), mas é execução real, não
suposição — e bate com a lacuna mapeada por leitura: busca de 1 ply, sem
modelo de curva de mana futura.

Custo medido: duelo 0,67–1,22s por partida; mesa de 4 de Commander
**48–137s por mesa**, ~100× mais cara. Medir força multijogador de verdade
custa horas.

### Por que ela não fecha: atacar pontua pior que passar

Teste determinístico de 0,8s. Mesa de 4, Commander, 40 de vida, campo com
três 3/3, ataque a um oponente **sem nenhum bloqueador**, 9 de dano passando:

```
nota de PASSAR   303
nota do ATAQUE    75          diferença  −228
```

Decomposição medida: os 9 de dano movem a posição **+36**; virar três
criaturas custa **−30**; `politics::exposure_penalty` cobra **−240**.

Três causas, cada uma um número:

| causa | onde |
|---|---|
| `LIFE=30` calibrado para **duelo de 20 de vida**; ninguém reescalou para os 40 do Commander | `eval.rs:31` (justificativa em `:18-27`) |
| dano no líder vale **22,0 pts**, num não-líder **4,0** — um sétimo de um ponto de criatura | `eval.rs:1029-1034`, `:64-65` |
| `EXPOSURE_PER_POINT=20` **sem teto**, somando a pressão de todos os não-alvos num único ataque — 5:1 contra atacar | `politics.rs:59`, `:189-212` |

Também: `ATTACK_TARGET_SPREAD=60` (`politics.rs:56`) — o desempate é 5× maior
que a substância que ele desempata.

**A IA não trava: ela calcula que atacar é ruim.** Em Commander ela não vence,
empata por tempo; contra um humano que ataca, perde de graça.

### O buraco de bloqueio, que é bug de jogabilidade também

`combat::block_options` com 3 atacantes e 3 bloqueadores devolve **20 opções e
nenhuma bloqueia dois atacantes diferentes**. `combat.rs:598-680` gera vazio,
o caso guloso (todos no de maior poder), pares únicos, e dois bloqueadores no
**mesmo** atacante. Não existe "A bloqueia o 1, B bloqueia o 2".

Os testes do motor só cobrem **um atacante** (`combat.rs:1553, 1561, 1696`) —
por isso o buraco nunca apareceu. `MAX_COMBAT_OPTIONS=60` tem folga: o cenário
medido usou 20.

Consequências: deixa `sim::plan_blocks` inútil (a forma que ele produz não
está na lista legal — DESLIGADO dentro de um BURACO); explica os 2 bloqueios
letais perdidos e os 4 de graça; e **o jogador humano também não vai poder
espalhar bloqueadores** quando o `HumanAgent` existir.

**Consertar o bloqueio NÃO conserta o ataque** — medido: dando a previsão
honesta de presente, o ataque sobe de −143 para +95 e continua abaixo dos 267
de passar. São dois defeitos independentes.

## O olho: como ver o que se está fazendo

Sem isto toda rodada de interface é cega. O Playwright MCP desconecta e o
Edge não alcança `localhost` (proxy — `ERR_CONNECTION_REFUSED` em três portas
apesar de `netstat` LISTENING e `curl` 200).

```
node "$CLAUDE_JOB_DIR/tmp/ver.js" saida.png --espera 90000
```

Sobe um Chromium sem janela, dirige até uma mesa de Commander de quatro,
grava PNG e imprime o que está na tela em números: cartas, imagens
carregadas, **pares de elementos sobrepostos**, nomes truncados, erros de
console, falhas de rede. `playwright-core` instalado **fora do repo**, no
diretório do próprio script; Chromium reusado do cache do MCP.

**`--espera 90000` não é negociável.** Com 15s a mesa está vazia e não se
julga nada. O crítico cego de uma rodada **aprovou fotografando o turno 13** e
não viu que os quatro assentos cortavam cartas ao meio — defeito que só
aparece do turno ~25 em diante. Fotografar cedo é o mesmo que não olhar.

**Olhar o PNG, não só o JSON.** O dono do projeto achou em dez segundos o que
três agentes, 975 testes e um crítico cego não acharam. Todos mediram DOM e
leram código; ninguém abriu os olhos.

## A arte estava toda no banco e nunca era pedida (25/08)

Medido antes: 13 cartas na tela, **1 tag `<img>`**, zero falhas de rede. A
arte não falhava ao carregar — nunca era pedida. Depois: **41 de 41**.

**A causa que eu apontei estava errada.** Eu disse que `viewgen` deveria
carregar a URL para o `CardView`. `art_key == name` é correto e testado —
`crates/mtg-cards/src/lib.rs:434` afirma isso para todo o catálogo curado,
que é o que o motor serve (`mtg-server/src/lib.rs:33`). `image_art_crop` vive
só em `data/catalog.db`, que o `mtg-core` não enxerga **nem deve**: levar a
URL por ali furaria a fronteira de I/O e quebraria aquele teste.

O que existia e ninguém usava: **`POST /api/cards/lookup`**
(`routes.rs:291`), em lote contra o catálogo amplo, já usado pelo editor de
deck. `web/src/components/card/artLookup.ts` enfileira nomes, agrupa em 30ms,
resolve a mesa inteira numa chamada **local** e cacheia por sessão. De N
chamadas ao Scryfall com limite de taxa para uma.

**Carta oculta não vaza**, conferido no payload **bruto** do WebSocket: 18
cartas com `zone="Hand"` e `controller != 0` vieram com `name:null` e
`artKey:null`. Verificar no fio, e não na renderização — arte que não chega ao
cliente não vaza depois por bug de CSS.

### Dois colapsos de layout com a mesma assinatura

Ambos são um filho que precisa de largura do pai e não recebe:

| onde | sintoma | causa |
|---|---|---|
| `.phase-rail__marks` | sete marcos (`UNT` `UPK` `DRW` `M1`…) impressos no **mesmo x** | `grid-template-columns: minmax(0,1fr)` num pai com `flex-basis:auto`; a régua colapsava para 22px |
| cartas do campo | renderizadas a **0×0** | `mtgc--fill` dentro de `grid min-h-0 flex-1` sem base |

O primeiro se resolveu com `flex-1 min-w-0` no `PhaseTrack` — de `w:22` para
`w:1789`. O segundo era estado **transitório** de um agente e se resolveu
sozinho: **estado transitório não é defeito, medir de novo antes de acusar.**

`TurnBanner` usa `top:34%` de uma camada `fixed` que cobre a viewport. No
duelo isso cai na costura entre os dois tapetes; na mesa de quatro pousa
dentro do assento 1. Suprimido para mesas de mais de dois — o agente recusou
inventar posição nova e não testada, e declarou o motivo.

### BARRA_COMANDANTE_V1 — o critério 4, numerado

Teste `#[ignore]` `ia_passa_na_barra_comandante_v1` em
`crates/mtg-ai/tests/barra_comandante.rs` (a escrever). Rodar em `--release`,
senão não cabe numa sessão.

| # | exigência | baseline medido |
|---|---|---|
| 1 | **Fecha a partida**: 50 mesas espelho, ≥90% com vencedor antes do teto, turno mediano ≤45 | **0%** (4 de 4 no teto, turno 161) |
| 2 | 1 novo × 3 atuais em 200 mesas ≥55%; duelo 200 partidas ≥60% | empate estatístico |
| 3 | Erros catalogados: letal perdido 0 · bloqueio de graça ≤1 · **remoção errada ≤5** · alvo errado ≤1 | 2 · 4 · **30** · 6 |
| 4 | **Escada real**: níveis da UI separados por ≥15pp em duelo N=200 | 4,5pp (±3,5) |

O item 1 decide se existe jogo; os outros três só importam se ele passar.

---

## Como retomar em 60 segundos

```bash
cd "C:\dev\Jogo Magic"
git log --oneline | head -10
cargo test --workspace -j 2                # esperado: verde, 0 falhando (998 em 27/08)
cargo clippy --all-targets -j 2 -- -D warnings -W clippy::unwrap_used -W clippy::expect_used
cargo test -p mtg-core --release --test fuzz -- --ignored   # a prova real: 8.508 cartas numa partida

# Servidor: MATAR, CONSTRUIR, SUBIR — nessa ordem.
# Reiniciar sem reconstruir regrava IR velho e tudo responde 200 com o banco errado.
cargo build -p mtg-server
MTG_PORT=8787 cargo run -p mtg-server      # 8787, e NÃO 8788 — ver abaixo
cd web && npm run dev                      # http://localhost:5173, proxy para o motor

# App desktop
cd web && npm run build && cd src-tauri && cargo run
```

**`-j 2` não é preferência, é necessidade nesta máquina.** Ver "Armadilhas".

**A porta é 8787, e esta linha já esteve errada.** `web/vite.config.ts:14` traz
`process.env.MTG_SERVER ?? 'http://127.0.0.1:8787'`, e é esse proxy que serve
`/api` e `/ws` em desenvolvimento. Subir o servidor em 8788 faz `localhost:5173`
responder **502 em todo `/api`** — e o cliente cai no modo offline com baralhos
embutidos, que é o pior sintoma possível: a tela sobe, a partida roda, e tudo
que for medido ali mede o mock, não o motor. Em 27/08 esta receita dizia 8788 e
custou uma rodada inteira de medição descartada. O próprio HANDOFF já
documentava a porta certa mais abaixo, na seção do proxy — duas partes do mesmo
arquivo discordando.

**`LNK1104: não é possível abrir o arquivo ...exe`** no meio de um `cargo test`
não é erro de código: o repositório mora dentro do **OneDrive**, e a
sincronização segura o binário enquanto o linker tenta escrevê-lo. Apagar o
`.exe` reclamado em `target/debug/deps/` e repetir resolve.

Se algo aqui contradiz o código, **o código ganha**. Isto é retrato, não verdade.

---

## O que é

Refatoração conceitual do Forge para: **motor em Rust**, **UI React**, **cartas em
Lua**, **catálogo do Scryfall**. Escopo: só card game, só simulador automático
(bots jogam, o usuário assiste), no espírito do YGOPro.

Modo de trabalho: `ultracode` + `gauntlet-loop` + fan-out multi-agente.

---

## Estado, com números verificados por execução

| Métrica | Valor |
|---|---|
| Testes | **864 no workspace**, 0 falhando, 6 `#[ignore]` |
| Catálogo | **33.518 cartas**, **8.508 jogáveis (25,4%)** |
| Cobertura de prioridade | **428/1.570 (27,3%)** dos decks do usuário — `tools/priority_report.py` |
| **Impressões (artes)** | **116.550** — carga de 19/08, banco de 84,4 → **140,2 MB** |
| Pauper jogável | 44,5% · Modern 27,3% · Pioneer 26,1% · Standard 21,3% |
| Cartas de face dupla | **108** com `FaceSet` |
| Cartas curadas em Lua | 174, sempre jogáveis |
| Cliente | `tsc` 0 erros · build limpo |
| App desktop | `mtgpro-desktop.exe`, **18,0 MB**, build de 20/08 validado por smoke test |

**A contagem é auditada, não declarada.** O teste `#[ignore]` `todas_as_cartas_jogaveis_do_banco_sao_lancaveis`
(item 65b em `crates/mtg-core/tests/fuzz.rs`) carrega as linhas `playable=1` do
banco real, monta partida e tenta lançar cada uma. Última execução: **8.508 de
8.508 desserializam**, 8.278 lançam e resolvem, **zero pânicos**, mais 200
partidas completas sem trava. As ~80 que não aparecem nas ações legais são
limite da fixture (sem alvo legal no cenário, ou sem o custo), medidas e
impressas de propósito — reprovar por elas seria medir a fixture, não o motor.

---

## O que as rodadas 4 a 8 entregaram (21 a 24/08)

**4.951 → 8.508 jogáveis (+72%).** Suíte de 545 → 864 testes. Commit `c164fbf`
fechou as rodadas 4 a 7; a 8 ainda não foi commitada quando isto foi escrito.

### A lei que passou a governar o trabalho

Cinco rodadas confirmaram a mesma coisa, e ela vale mais que qualquer lista de
alvos: **o ganho vem de ligar encanamento que já existe.** Ora o motor executa e
o compilador não produz, ora o compilador produz e o motor ignora. Achar a outra
ponta antes de escrever é o que separa rodada de +400 de rodada de +40.

Há **três** formas de o cano estar quebrado, e as três são silenciosas:

1. **Parser produz, motor ignora.** A carta conta como jogável e não faz nada.
   Foi assim que 386 cartas passaram seis rodadas contadas e inertes — 111
   Equipamentos que **nunca anexavam**, 157 Cycling, 73 Flashback.
2. **Motor executa, parser não produz.** `Effect::UnlessPays` nasceu completo,
   com execução testada, e ficou com **zero cartas** por uma rodada inteira
   porque a frase morava em arquivo de outro agente.
3. **Um lado do cano existe e o outro não.** `Value::ChosenNumber` tem leitor em
   `query.rs:461` e **nenhum escritor**; `PlayerRef::TriggerPlayer` é gravado e
   **ninguém lê**. Compila, roda, não quebra, e nada acusa.

### Fidelidade: 480 cartas que contavam e não funcionavam

Não aparece na contagem de jogáveis, e é o maior ganho de "o jogo está certo".

| rodada | o que passou a funcionar |
|---|---|
| 7 | Equip 111 (equipamentos que nunca anexavam), Cycling 157, Flashback 73, e 45 com `uses_per_turn` valendo uma vez por **partida** porque `ability_uses` só era limpo em troca de zona |
| 8 | Ward 15, Prowess 46, Exalted 30, Afflict 4 |

**Ward era o caso em que o código mentia.** `query.rs:603` trazia o comentário
*"quem trata disso é triggers, não este ponto"* e `triggers.rs` não tinha uma
linha de Ward. O comentário apontava para um consumidor inexistente, e o único
teste afirmava o que Ward **não** faz.

### Decisões de projeto que valem ser lembradas

- **`TargetSpec` com faixa** (`min`/`max`): cada spec reserva `max` posições
  consecutivas, e a não escolhida guarda `TargetChoice::EMPTY` — **o mesmo
  sentinela que CR 608.2b já usava** para alvo que ficou ilegal. "Não escolhi" e
  "ficou ilegal" percorrem o mesmo caminho, e a resolução não ganhou uma linha.
- **`ReplacementEvent::EntersTappedUnlessPay`** ficou separado de
  `EntersTappedUnless(Condition)`: condição é *pergunta ao estado* e recebe
  `&Game` imutável; shockland é *oferta ao controlador* e a decisão gasta vida.
  Reusar obrigaria toda avaliação de condição do motor a pedir `&mut Game`.
- **Um parágrafo pode virar várias habilidades**, mas `ReplacementRule` ficou
  com uma só de propósito — duas substituições no mesmo parágrafo se aplicariam
  à mesma entrada e se contradiriam (CR 616.1).
- **O corte por sentença foi implementado, medido e removido.** Alcançado 4.996
  vezes, concluiu **zero**. Pior: das 1.047 tentativas que cobriam a 1ª sentença
  e falhavam na 2ª, a 2ª era continuação (*"if you do, draw a card"*). Relaxar a
  exigência de cobertura total produziria em massa cartas **sem a restrição**.
  Os números ficaram no doc de `ability.rs` para ninguém reconstruir às cegas.

### O bug que derrubava o catálogo inteiro

`build_database` (`crates/mtg-db/src/lib.rs:1297`) propaga o `?` do serde. Três
linhas de carta curada com IR anterior à migração de `SearchDest` faziam
`load_playable` devolver `Err`, e **o consumidor ficava com zero carta**.

Duas coisas que ninguém adivinha:
- `sync` **nunca** regenera carta curada em Lua (`store.rs:134`, é intencional);
  quem as reescreve é o **servidor na subida**, via `seed_from`.
- Por isso, reiniciar o servidor **sem reconstruir** regrava o IR velho e tudo
  responde 200 com o banco errado. A ordem é **matar, construir, subir**.

### Método de medição, que os agentes endureceram sozinhos

Cada item abaixo pegou contaminação real:

- **A/B em `git worktree` sobre commit fixo**, build `--release` lá, mesmo cache
  `.cache/scryfall` offline, banco de rascunho fora do repo.
- **Diff carta a carta, nunca só o total.** Um agente viu `+17` no total
  escondendo **128 ganhos e 111 perdas**; outro viu `−74` que eram 99 perdas de
  um vizinho.
- **Travar a árvore por hash** antes/entre/depois, e reprovar a própria medição
  se mudar. E contar quantos crates o segundo build recompilou.
- **Atribuir por texto de oráculo** quando o par mostra mais ganhos que os seus.
  Um agente viu 125 ganhos e reivindicou **14**.

### Camadas de modelo

Rodar sete agentes em opus custava ~2h por rodada. Com **opus só no agente de
motor** (semântica de regra e decisão de projeto), sonnet@high em integração e
auditoria, e sonnet@medium em parser que segue padrão existente, a rodada 8
fechou os cinco trabalhadores em **~35 min** sem perda de qualidade.

---

## O que a sessão de 20/08 entregou

### 1. O filtro `NotPaper` estava jogando fora 1.062 cartas de papel

`reject_reason` decidia "existe em papel?" pelo campo `games` da linha do
`oracle_cards` — que descreve **uma impressão representativa**, escolhida pelo
Scryfall. Quando ele escolhia a de MTGO (Masters Edition, Vintage Masters,
Tempest Remastered), a carta inteira sumia, mesmo tendo dezenas de impressões
em papel.

**Vítimas: os 10 duais originais** (Tundra, Bayou, Underground Sea, Volcanic
Island, Badlands, Savannah, Scrubland, Plateau, Taiga, Tropical Island), mais
Wheel of Fortune, Timetwister, Mox Diamond, Lotus Petal, Strip Mine, Palinchron,
Goblin Lackey.

Conserto: varre `default_cards.jsonl.gz` e monta o conjunto de `oracle_id` com
ao menos uma impressão de papel. Custo medido: **+1,0 s** no import (8,5 → 9,5 s).
Sem heurística de nome de set — coleção nova de MTGO não volta a quebrar calada.

A/B rigoroso, mesmo binário e dois `--db` de rascunho: 2058 → 996 rejeições,
**+1.062 cartas, exatamente o diagnosticado**.

**Nenhum dos 545 testes pegaria isso.** A função estava correta para o dado que
recebia; errada era a premissa de que aquele dado representa a carta.

### 2. `compile.rs` virou `compile/` — 18 módulos

2.291 linhas num arquivo eram o gargalo de paralelismo: quatro agentes não cabem
nele. Agora `trigger.rs`, `selector.rs`, `effect_object.rs`, `effect_player.rs`,
`amount.rs`, `cost.rs`, `counters.rs`, `keyword.rs`, `static_ability.rs`,
`replacement.rs`, `text.rs`, `registry.rs`, `tests.rs`. Refatoração pura, com o
número de jogáveis idêntico antes e depois como prova.

`registry.rs` é o ponto de registro único: capacidade nova custa **uma linha
compartilhada**. A ordem da tabela é comportamento, não estilo — reconhecedor
genérico antes do específico rouba a frase.

### 3. Três telas saíram do "EM OBRA"

`web/src/components/{editor,profile,config}/`. Editor com validação por formato,
import/export em texto, troca de arte e baralhos salvos. Profile com histórico
persistido e **semente clicável** — a partida reproduzível é a feature que só
este projeto pode ter. Config só oferece ajuste que muda algo de verdade.

`VoltarAoMenu.tsx` é um componente só, usado pelas quatro telas. Na partida em
curso pede confirmação, e o `Esc` armado **nunca** volta — só desarma, em fase
de captura, para o mesmo `Esc` não fechar os painéis da mesa junto.

### 4. Painel da carta: sobreposição e escala

A sobreposição que o usuário fotografou não era `z-index`. `overflow-y-auto` no
painel fazia o flexbox **encolher** a linha imagem+ficha antes de rolar, e o
excedente transbordava por cima da tira "outros resultados". Agora quem rola é a
coluna direita, com `min-h-0` andando junto com `overflow`.

A galeria virou índice de coleção: `printing_sets_for()` no `mtg-db` devolve o
índice **nunca recortado** (é a soma dele que dá o total verdadeiro), a rota
aceita `?set=`, e a UI mostra chips `SET ano · N`. Forest tem **948 impressões
em 234 coleções**; a Alpha de 1993 fica a dois cliques.

### 5. `data/priority/` e `tools/priority_report.py`

2.221 nomes colhidos do EDHREC para os 10 comandantes que o usuário joga, mais
staples gerais. O relatório ordena as capacidades por **quantas cartas do
usuário** cada uma destrava — e essa ordem não é a da tabela bruta.

Foi essa métrica que denunciou o bug do `NotPaper`: contar 32.452 cartas parece
bastante. Só quando a pergunta virou "as cartas que este usuário joga estão
aqui?" o buraco apareceu, com os 10 duais faltando de uma vez.

### 6. A placa do Bolas — medido, para ninguém procurar de novo

Não existe arte HD. Dimensões reais dos bytes baixados da API:

| Impressão | `art_crop` |
|---|---|
| WAR 207 · Swanland (a que o app usa) | **633×397** |
| SLD 1246 · Fujisawa | 745×390 |
| PS19 207 · Paquette | **745×465** (maior do catálogo) |

Teto do Scryfall é 745px. Não há wallpaper oficial da Wizards hotlinkável.
Esticar 633px para 1920 é upscale de **3,03×** — é daí que vem a moleza, e o
conserto é **composição**, não arquivo maior.

**Bug junto:** `BolasPlate.tsx:41` afirma que `art_crop` é 626×457 e deriva
`EYE_FOCUS_X/Y` dessa conta. O valor real é 633×397, e essas constantes
alimentam cinco coisas (bloom, olhos do fallback, origem do push-in, centro do
flash, alvo do rastro), com espelho em `--menu-eye-x`/`--menu-eye-y`.

---

## O que a sessão de 19/08 entregou

### 1. App desktop com Tauri — `web/src-tauri/`

Crate novo, **workspace próprio** (fora do da raiz, para não inflar
`cargo test --workspace` com `wry`/`webview2-com`/`windows`).

Desenho: a janela aponta para `http://127.0.0.1:<porta>` servida pelo **nosso
próprio axum**, não pelo protocolo `tauri://`. Interface, API e WebSocket na
**mesma origem** — zero CORS, e um só caminho de execução em produção. Detalhes
e a alternativa descartada em `docs/DESKTOP.md`.

`mtg-server` virou **lib + bin** para isso: o servidor roda dentro do processo
da janela, então fechar a janela mata o servidor, sem processo órfão.

### 2. Tela de menu — `web/src/components/menu/`

Nicol Bolas do Scryfall em runtime (nada de arte da Wizards commitada), cinco
opções (`Duelo · Editor de Deck · Profile · Configurações · Sair`), `EM OBRA`
honesto nas três telas que não existem, navegação por teclado, brasas
reaproveitando o sistema de partículas da partida.

Rodapé carrega **estado real do motor** (`MenuStatus.tsx`): contagem de cartas,
jogáveis, baralhos, formatos, e ponto de vida verde/vermelho. Foi construído em
resposta a um veredito de comparação cega — ver o placar do gauntlet abaixo.

### 3. Explorar Cartas: painel expandido + galeria de artes

- `CardModal.tsx` — clique na grade abre a carta grande com texto de oráculo,
  legalidade por formato, palavras-chave.
- **Navegação `‹ 3/24 ›` + tira dos outros resultados** dentro do painel. Sem
  isso o painel era beco sem saída e comparar duas cartas custava 3-4 cliques.
- **Galeria das outras impressões**: clicar troca a arte da carta grande.

### 4. Tabela `printings` e o bulk `default_cards`

`docs/DECK_EDITOR.md` planejava; agora existe.

```bash
cargo run --release -p mtg-import -- printings
```

Baixa `default_cards` (73,9 MB), lê 116.712 linhas, grava 116.550 impressões em
11,5s. **Não compila regra nenhuma** — impressão é dado de interface, e as 110
mil linhas passariam pelo compilador produzindo a mesma regra 110 mil vezes.

Rota: `GET /api/cards/:oracle_id/printings?name=<nome>`, que devolve
`{ total, items }`.

**O teto de 60 esconde a impressão original se você só ordenar por data.** Medido
no banco real: Lightning Bolt tem 71 impressões e a de Alpha (1993) não aparecia
entre as 60 devolvidas — a 60ª já era de 1996. Vinte cartas passam de 60
(Forest tem 948). `printings_for` agora **garante a mais antiga** dentro do teto,
e `total` existe para a galeria dizer "60 de 948" em vez de fingir que mostrou
tudo. Achado de um crítico cego; teste `a_impressao_original_sobrevive_ao_teto`
tranca a regressão.

Carga completa poda o que saiu do bulk (`prune_printings_except`), espelhando o
que a tabela `cards` já fazia. Com `--limit` a poda não roda — lista parcial
apagaria tudo que o limite não alcançou.

**A tabela ganhou uma coluna `name` que o desenho original não previa.** Carta
curada em Lua entra no catálogo **sem `oracle_id`** — `cards.name` é UNIQUE e a
linha Lua venceu a importada —, então casar só por `oracle_id` deixaria
justamente as 174 cartas escritas à mão sem arte alternativa. A rota aceita o
coringa `-` no lugar do id e cai no nome.

### 5. Motor: CR 614, efeitos de substituição — COMPLETO

`crates/mtg-core/src/engine/replacement.rs` (863 linhas) +
`crates/mtg-core/src/engine/damage.rs` (335 linhas) +
`crates/mtg-core/tests/interactions_replacement.rs` (**32 testes**).

**As 5 variantes de `ReplacementEvent` estão ligadas.** `EntersTapped`,
`EntersWithCounters`, `DamageWouldBeDealt`, `WouldDieReplace`, `IfWouldDraw`.

O gancho de entrada fica em `turn.rs::move_object_inner`, entre a inserção na
zona e a emissão de `EnteredBattlefield`, de propósito: antes do reset os
marcadores seriam apagados; depois do evento, um gatilho de entrada leria um
permanente desvirado, estado que CR 614 diz nunca ter existido.

O funil de dano foi unificado em `damage.rs` — `combat.rs` e `resolve.rs` tinham
duas pilhas paralelas duplicando a checagem de proteção. Dívida que este HANDOFF
nomeava, agora paga, com teste anti-drift provando que a mesma substituição vale
em combate e fora dele.

#### ⚠️ Correção de uma afirmação falsa que este arquivo trazia

Versões anteriores deste HANDOFF diziam que o trabalho **"destrava as 563
cartas"**. É **falso**, e um crítico cego derrubou re-rodando a própria
ferramenta de cobertura do projeto.

O que foi medido, com o comando:

```sql
SELECT playable, count(*) FROM cards WHERE definition LIKE '%Replacement%' GROUP BY playable
→ 280 cartas, TODAS já playable = 1
```

As 563 de `ORACLE_COVERAGE.md` são cartas que o **compilador recusa**
(`Gap::Ir`). Ligar o motor não muda o que o compilador aceita — **nenhuma carta
nova ficou jogável**.

O ganho real é outro, e é sério: as **280 cartas que já compilavam** tinham
`Ability::Replacement` no IR e o motor **descartava em silêncio**. São
majoritariamente terrenos — check-lands, gates, "Diamond" rocks — que **entravam
destapadas quando deveriam entrar viradas**. Isso mudava o resultado de partidas
sem ninguém ver. É correção de regra, não desbloqueio de conteúdo.

**Para reduzir o 563, o trabalho é em `mtg-import/src/compile.rs::parse_replacement`
(o parser), não em `engine/`.**

`docs/ORACLE_COVERAGE.md` **está desatualizado**: ele ainda afirma "o motor não
lê nenhuma: zero ocorrências de `Ability::Replacement` em `engine/`", o que
deixou de ser verdade. Precisa de nova rodada de `mtg-import sync --coverage`.

#### Verificação que passou

- **Teste de mutação em 3 testes**, quebrados de propósito e restaurados: injetar
  `emit(GameEvent::Tapped)` em `commit_entry`, bypassar
  `replacement::damage_would_be_dealt`, e inverter a ordem CR 614.1b × CR 704.5b
  em `turn::draw` — **os três falharam** e voltaram a passar após restaurar.
- Fuzzing: 200 sementes de duelo e 100 mesas de 4 jogadores, **0 pânicos**.
- `cargo clippy --workspace`: 20 warnings no total; `replacement.rs` e
  `damage.rs` com **0**.
- Determinismo: `BTreeSet<(ObjectId, u16)>` para o registro CR 614.5, sem
  iteração de `HashMap` em lugar nenhum da ordenação.

### 6. Dois bugs pré-existentes, achados montando o Tauri

- `vite.config.ts` fazia proxy de `/api` para `127.0.0.1:8080`, mas o servidor
  sempre escutou em **8787**. O proxy nunca funcionou e ninguém notou, porque
  `net/api.ts` chamava URL absoluta e o ignorava.
- `net/api.ts` agora usa **origem relativa** (`API_BASE = ''`), e o WebSocket
  deriva de `window.location`. Porta fixa escrita no cliente estaria errada
  toda vez que a preferida estivesse ocupada — e o app desktop escolhe a porta
  em tempo de execução.

---

## Gauntlet — placar

Bars em `docs/bar/` (fora do git: capturas da Wizards e do MTGO).

| Peça | vs | Rodada | Resultado |
|---|---|---|---|
| Menu | `arena-home.jpg` | 1 | ⚠️ **anulada — barra errada** |
| Menu | `mtgo-home.png` | 1 | ⚠️ **anulada — barra errada** |
| Menu | `mtgo-home.png` | 2 | ⚠️ **anulada — barra errada** |
| Explorar Cartas | `mtgo-collection.png` | 1 | ❌ perdeu |
| Explorar Cartas | `mtgo-collection.png` | 2 | ✅ **venceu** |
| Editor de Deck | `mtgo-collection.png` | 1 | ❌ perdeu — vão: versões/artes |
| Editor de Deck | `mtgo-collection.png` | 2 | ❌ perdeu — vão novo: noção de coleção |
| Mesa de partida | `arena-board-01.jpg` | 1 | ⚠️ **anulada — captura no upkeep** |

### As três rodadas de menu foram anuladas, e o motivo importa

`mtgo-home.png` é um **lobby** e `arena-home.jpg` é a **aba Home** de uma loja
com live-ops — carrossel de eventos, moedas, passe de temporada. Nenhuma das
duas é um menu principal. Comparar o menu do MTGPRO contra elas premiaria encher
a tela de coisas que o produto não tem e não quer.

Vitória contra a barra errada não é vitória. As três saem do placar.

`docs/bar/SOURCES.md` foi reescrito: **cada imagem agora declara para que
comparação vale e para qual não vale**, porque a falta disso foi o que deixou
três rodadas correrem contra a referência errada.

### A rodada da mesa foi anulada por erro meu de captura

O critic deu "não há sinal de combate em curso" — mas a captura foi tirada no
**upkeep**. A visualização de combate **existe**: `combatPlan.ts`, as classes
`board-creature--attacking` / `--blocking`, e o motor manda os campos em
`viewgen.rs:290-292`.

Para refazer: capturar **só** quando `.board-creature--attacking` > 0, e
conferir na imagem que a barra de fases mostra `COMBAT` ativo.

### Regra dura que saiu dessas duas anulações

**Conferir a premissa do critic antes de agir sobre o vão.** Aconteceu duas
vezes em um dia: no editor ele disse que não havia noção de posse e havia (as
linhas mostram `7x no deck`); na mesa disse que não havia combate e havia.
Aceitar qualquer uma das duas teria feito construir uma segunda versão de algo
que já existe.

**Os dois gaps das rodadas 1 eram o mesmo defeito**, e é o que o MTGO ensina:
densidade de informação útil. O menu gastava ~70% da tela em arte sem dizer nada
sobre o estado do sistema; o painel da carta gastava a tela inteira numa carta
só, sem caminho para a próxima.

**Os dois foram fechados atacando o gap nomeado, não redesenhando.** Na rodada 2
o crítico cego (ordem invertida, para descartar viés de posição) citou como
motivo da vitória exatamente o que tinha sido construído: o rodapé de estado e a
navegação `‹ 3/24 ›`.

Rodadas anteriores da mesa de partida (1-8) estão no histórico do git; a rodada
8 aplicou perspectiva (`--mat-tilt: 9deg`) e **nunca foi julgada**.

### A medição pendente da rodada 8 — método, e dois becos já percorridos

A dúvida: `TargetArrows.tsx:202` ancora as setas em
`getBoundingClientRect().center`, e sob `rotateX` esse retângulo passa a ser a
caixa da projeção. O alinhamento era 758,3/758,3 com desvio 0px antes.

**O código afirma que está resolvido.** `App.css:415-424` documenta que
`.mat-plane` gira em `rotateX(var(--mat-tilt))` e as cartas recebem
`rotateX(calc(-1 * var(--mat-tilt)))` (`App.css:632`) do mesmo ponto, cancelando
a matriz do pai — "é isso, e não medição, que mantém atacante e bloqueador na
mesma coluna". Falta confirmar com número.

**Beco 1:** `--mat-tilt` **não vive em `:root`**. Sobrescrever
`document.documentElement.style` não muda nada e a medição volta com zeros —
zeros que parecem prova e não são. Confira que a leitura da variável voltou
não-vazia antes de confiar no resultado.

**Beco 2:** o servidor caiu no meio (o `cargo build` do workflow precisa
substituir `mtg-server.exe`). Confirme `GET /api/health` antes de medir.

**Método que deve funcionar**, com `tools/shot.mjs`:

1. Suba um duelo e espere cartas chegarem ao campo (`.mat-plane [data-card-id]`,
   não `[data-card-id]` solto — este último pega a mão, que tem transformação
   própria de leque e não serve de medida).
2. Meça `cx`, `cy`, `w`, `h` de cada uma.
3. Injete `<style>*{--mat-tilt:0deg !important}</style>` — a variável está numa
   classe, não na raiz, então o coringa é o que alcança.
4. Meça de novo e compare. **Desvio de `cx` é o número que decide.** `w` e `h`
   podem variar sem quebrar nada; o que move a seta é o centro.

---

## Arquitetura

```
cards/*.lua ──► mtg-script (mlua sandboxed) ──┐
                                              ├──► CardDef (IR) ──► SQLite
Scryfall oracle_cards ──► mtg-import ─────────┘                    (data/catalog.db)
Scryfall default_cards ──► mtg-import printings ──► tabela `printings`
                                              │
                                    ┌─────────▼─────────┐
                                    │     mtg-core      │  camadas 613, pilha,
                                    │                   │  gatilhos, SBA 704,
                                    │                   │  combate 506-511, CR 903,
                                    └───┬───────────┬───┘  substituição CR 614
                                 mtg-ai │           │ mtg-server (lib + bin)
                                        │           │        │
                                   mtg-format ──────┘        ▼
                                   (legalidade)         web/ React 19
                                                             │
                                                    web/src-tauri (desktop)
```

### Decisões que não devem ser reabertas sem motivo

1. **Carta é dado, não código.** Lua roda uma vez no carregamento e *produz* o
   IR; em partida o motor interpreta IR puro — zero Lua no laço quente.
2. **Sandbox no Lua é requisito, não zelo.**
3. **Arena de índices.** Todo objeto é `ObjectId`.
4. **Motor síncrono com callback.** `Agent::decide` responde na hora.
5. **UI só desenha.**
6. **`players: Vec<PlayerState>` desde o contrato inicial.**
7. **Impressão ≠ carta.** `oracle_id` é regra (motor); `printing_id` é arte
   (UI/deck). **O motor nunca vê impressão** — `mtg-core` não conhece o tipo
   `Printing` e não deve passar a conhecer. Sem essa separação, trocar a arte
   contaria como trocar a carta na regra de 4 cópias e no singleton do Commander.
8. **App desktop usa a mesma origem do servidor**, não `tauri://`. Ver
   `docs/DESKTOP.md`.

---

## Onde está cada coisa

| Caminho | O que é |
|---|---|
| `crates/mtg-core` | regras, IR, estado, view · `engine/replacement.rs` CR 614 · `engine/damage.rs` funil de dano |
| `crates/mtg-script` | Lua sandboxed + DSL (`lua/prelude.lua`) |
| `crates/mtg-cards` | catálogo curado + decks |
| `crates/mtg-db` | SQLite: `CardStore`, `Printing`, `printings_for`, `search_page`, `stats` |
| `crates/mtg-import` | `sync` (regras) e `printings` (artes); **tem compilador próprio** |
| `crates/mtg-oracle` | segundo compilador + `layouts` + `coverage` |
| `crates/mtg-format` | validação de deck por formato |
| `crates/mtg-ai` | `random`, `heuristic`, `greedy` |
| `crates/mtg-server` | **lib + bin**; axum + WS; `sim.rs` roda 2-4 assentos |
| `web/src/components/menu` | tela de entrada |
| `web/src/components/card/CardModal.tsx` | painel expandido + galeria de artes |
| `web/src-tauri` | app desktop |

**Docs:** `ENGINE_CONTRACT.md` · `RULES_TESTS.md` · `ORACLE_COVERAGE.md` ·
`CARD_FACTORY.md` · `AI_LADDER.md` · `DECK_EDITOR.md` · `UI_BAR_SPEC.md` ·
**`DESKTOP.md`**

---

## PRÓXIMOS PASSOS

### O que a rodada de 27/08 (noite) deixou aberto, com endereço

Nenhum destes bloqueia jogar. Estão em ordem do que mais incomoda quem joga.

| # | Aberto | Endereço |
|---|---|---|
| 1 | **"View Deck List" mente.** O botão tem o nome do Forge, que mostra o baralho DA PARTIDA, mas abre o catálogo global do Scryfall (~32 mil cartas). Defeito pré-existente, não introduzido agora. | `forge/ForgeMatch.tsx:920-923` chama `hud/CardBrowser.tsx:100-106`. Precisa que o motor exponha a lista do assento — hoje o cliente só conhece mão, campo, cemitério e exílio. |
| 2 | **A miniatura do lobby é uma letra, não arte.** No `quest-duels.png` do Forge cada linha tem arte real da carta; a nossa tem a inicial do baralho num quadrado. É o maior vão visual restante contra a bar. | `hud/MatchSetup.tsx`, `matchSetup__deckThumb`. A arte existe: `deck.commander` já vem do motor e `card/artLookup.ts` resolve nome → URL. |
| 3 | **Auto-Pass, Yield Settings e Auto Yields vivem só no cliente.** Funcionam, mas não sobrevivem a um F5 nem a reconexão. | `forge/ForgeMatch.tsx`; para persistir precisariam virar estado de sessão no `human.rs`, como `paradas_armadas` já é. |
| 4 | **A tela não diz de quem é o turno com força suficiente.** O relato "não me deixou jogar o Myr" era o motor recusando CERTO (turno do oponente, criatura é tempo de feitiço) — e a tela não explicava. Clicar numa carta impossível continua não dizendo por quê. | `forge/panels/PromptPanel.tsx` já mostra "Priority:" e "Turn:"; falta a recusa aparecer ao clicar. `human.rs` já tem o canal (`ServerFrame::Notice`). |
| 5 | **Ficha fora da lista curada cai em busca carta a carta no Scryfall.** Seis fichas têm URL fixa; o resto vai a `cards/named?exact=`, sujeito a limite de taxa e a correspondência aproximada errada. | `card/artLookup.ts:51-58`, `ART_DE_FICHA`. |

O gauntlet visual da mesa **não foi reaberto** nesta rodada: o trabalho foi de
jogabilidade e de defeito medido, não de disputa de gosto. A bar da frente 5
continua `docs/ref/forge/interface-overview.png`, e o último veredito registrado
continua sendo o de 27/08 de manhã (perdeu, vão nomeado: campo de batalha sem
arte de fundo). Esse vão **segue aberto** — as capturas de hoje
(`docs/shots/r9-mesa-jogando.png`) mostram o mesmo retângulo escuro.

---

**A ordem abaixo mudou de critério em 20/08.** Não é mais "capacidade com mais
cartas na tabela" — é **alavanca estrutural**, porque o rendimento foi medido e
desmente a leitura ingênua da tabela.

### O número que decide a estratégia

| O que foi feito | First-blockers fechados | Jogáveis ganhos | Rendimento |
|---|---|---|---|
| Rodada 1, 4 famílias de parser | ~9.700 | +617 | **6,4%** |
| `devoid` sozinho | 130 | +19 | **15%** |

A tabela de `ORACLE_COVERAGE.md` conta cada carta no seu **primeiro** bloqueio,
porque é o único que o compilador consegue observar — ele para no primeiro erro.
Fechar a capacidade move a carta para o bloqueio **seguinte**, não para o
catálogo jogável. Somar as colunas da tabela e prometer o total é mentir com
número verdadeiro.

Faltam **+4.157** para o piso de 10.000. A 15% de rendimento seriam 27.700
first-blockers a fechar — mais do que os 27.675 que existem. Logo o rendimento
**tem** que subir, e sobe por dois caminhos:

1. **Composição.** Carta com 3 bloqueios só vira jogável quando o terceiro cai.
   As rodadas iniciais pagam o primeiro bloqueio de cartas colhidas depois. A
   curva é convexa.
2. **Alavanca estrutural.** O top-20 de bloqueios cobre só **11%** das 27.675
   não jogáveis — não há bala de prata, mas há famílias inteiras atrás de uma
   mudança só.

### A fila, em ordem de alavanca

1. **`Filter::AttachedHost` — 486 cartas** (`enchanted` 280 + `equipped` 206).
   **É a mais barata da lista e a de maior retorno por linha.** O motor já
   modela anexação inteira: `state.rs:64` tem `attached_to`, `query.rs:390`
   resolve `ObjRef::Attached` com CR 301.5c, `resolve.rs:1026` anexa e
   desanexa, `sba.rs:183` aplica CR 704.5m. E `matches_filter` já recebe
   `ctx.source` (`query.rs:218`). Falta **uma variante de `Filter` e um braço
   de match**:

   ```rust
   Filter::AttachedHost => ctx.source
       .and_then(|s| game.state.object(s))
       .and_then(|s| s.attached_to) == Some(obj),
   ```

   Mais o parser reconhecendo "enchanted creature" / "equipped creature".
   Destrava Lightning Greaves e Swiftfoot Boots, nº 2 e nº 4 nas listas do
   usuário.

2. **Modelo de face no `CardDef` — 732 cartas** (`transform` 342 + `adventure`
   158 + `split` 134 + `modal_dfc` 98). Arquitetural: `CardDef` representa uma
   face só. É a maior contagem, e a mais cara.

3. **Léxico de seletor — 803 cartas** (`you` 147, `as` 143, `and` 123, `it`
   109, `of` 102, `opponent` 90, `~` 89). Parser puro, sem tocar `mtg-core`.

4. **Custo adicional de lançamento — 242.** `Cost` existe, o campo em
   `CardDef` não.

5. **P/T característico `*` — 229.** `CardDef.power` é número; falta P/T que se
   recalcula.

6. **Modal com alvo por modo — 264** (`choose one —` 132 + `modal com alvo por
   modo` 132). `Effect::Modal` guarda efeitos, não `TargetSpec` por modo.

### Fora da fila de cobertura

7. **Rodar `mtg-import printings`.** As 1.066 cartas resgatadas pelo conserto do
   `NotPaper` entraram **sem arte** — a tabela de impressões não foi recarregada.
   Offline funciona, o `default_cards` já está em cache.
8. **UI rodada 2** (morreu no limite de sessão, refazer): hierarquia do Editor
   (perdeu a comparação cega vs `arena-home.jpg` — falta ação primária, e o
   alerta crítico tem peso de rodapé), contraste da `ConfigScreen` (**1,65:1**
   medido, mínimo WCAG é 3:1 — causa em `.metal-plate` sem `background-size`,
   token compartilhado por 4 telas), layout da config (880px de conteúdo em
   canvas de 1920), assinatura de `fetchPrintings` (4º argumento depois do
   `signal`, e `TrocaDeArte` não passa `setCode`), placa do Bolas.
9. **Escada de IA** (`AI_LADDER.md`): `Game::fork()` + determinização, depois MCTS.

## Dívidas e defeitos conhecidos

Só o que está ABERTO. O que fechou vive nos commits e na seção de evidência —
lista de dívida que acumula item resolvido deixa de ser lista de dívida e vira
changelog, e aí ninguém mais lê.

- **`docs/ORACLE_COVERAGE.md` está desatualizado** — afirma que o motor não lê
  substituição, o que deixou de ser verdade.
- **`seatSwatch`/`seatAccent` ainda dão a volta na paleta acima de 4 assentos.**
  A tabela tem quatro cores desde 27/08/2026, uma por assento da maior mesa que
  existe aqui, e `% seatAccent.length` continua no lugar como rede: um
  `PlayerId` fora de faixa devolve cor errada, que é feio, em vez de
  `undefined`, que quebraria a tela. Só vira problema se a mesa passar de 4.
- **Só 2 decks de Commander**, então "vitórias por assento" mede força de deck.
- **Multijogador só em Commander** (`AppState::seat_range`).
- **25 warnings de clippy no workspace** — número medido em 27/08/2026 com o
  comando exato do gate, que **já não fecha** por causa deles
  (`could not compile mtg-core (lib) due to 25 previous errors`). Zerar isso é
  tarefa própria; o que se exige por ora é não ACRESCENTAR nenhum.
- **O menuzinho de desempate nunca foi visto rodando.** Ele aparece quando a
  mesma carta aparece em duas opções da pergunta (dois caminhos para lançar o
  mesmo feitiço). A lógica está escrita e tipada, mas nenhuma partida jogada até
  agora ofereceu esse caso no turno em que se olhou.

## Arte local: como trocar a arte do menu por uma melhor

Largue o arquivo em **`data/art/menu-bolas.jpg`** (ou `.png`, `.jpeg`, `.webp`).
Nada mais — sem rebuild, sem variável de ambiente, sem editar código.

```
data/
├── catalog.db
└── art/
    └── menu-bolas.jpg
```

Funciona igual no Vite e no `mtgpro-desktop.exe`: a rota `GET /api/art/:nome`
(`mtg-server/src/routes.rs`) procura o diretório **ao lado do banco**, herdando
`MTG_DB_PATH` — que o app desktop já resolve para caminho absoluto em tempo de
execução. Sem arquivo, a rota responde 404 e o cliente cai no Scryfall sozinho.
`MTG_ART_DIR` sobrescreve o diretório, se um dia precisar.

`data/` está no `.gitignore`, então **arte da Wizards nunca entra no repositório**
— fica na máquina de quem baixou. É a mesma regra que faz toda arte vir do
Scryfall em runtime.

O nome pedido é validado contra travessia: só `[a-z0-9-]`, no máximo 40 chars,
sem ponto e sem barra. Quem escolhe a extensão é a rota, não o pedido — senão a
pasta de arte viraria servidor de arquivos.

### Por que existe: o teto do Scryfall, medido

| Fonte | Resolução | Carrega no app? |
|---|---|---|
| Scryfall `art_crop` WAR 207 (o padrão) | 633×397 | sim |
| Scryfall `art_crop` PS19 207 (Paquette) | 745×465 | sim |
| Scryfall `png` carta inteira | **745×1040** | sim |
| artofmtg, pintura completa | **960×1200** | **não — 403** |
| MTGNexus | — | não — 403 |

A artofmtg bloqueia hotlink: devolve 200 sem `Referer` e **403** com `Referer`
de outro site. Testados os dois casos. Por isso o caminho é arquivo local, e não
uma URL melhor no código.

**Não saia procurando arte HD do Bolas de novo — não existe fonte aberta e
carregável acima de 745px.** O ganho real vem de parar de esticar 633px até
1920 (upscale de 3,03×), que é trabalho de composição, não de asset.

---

## Modelo de face — `split`, `adventure`, `modal_dfc`, `transform`

**Face é um `CardDef`.** Nenhum tipo novo.

```rust
pub enum FaceLayout { Normal, Split, Adventure, ModalDfc, Transform }
pub struct FaceSet { layout: FaceLayout, alternates: Vec<CardDef> }
pub struct CardDatabase { cards: Vec<CardDef>, faces: BTreeMap<CardDefId, FaceSet> }
```

A face 0 é o próprio `CardDef` em `cards[id]`; as 1..n são `alternates`.
`db.get(id)` continua devolvendo a face 0 — nada que existia mudou de resposta.

Reusando `CardDef`, as 31 leituras de `db.get(state.card)` viraram
`db.face(state.card, state.face)` **e mais nada**: o motor que já sabia executar
uma carta passou a executar uma face sem saber que é uma. É o mesmo padrão que
rendeu 57% no `Filter::AttachedHost`, aplicado ao próprio tipo.

O mapa mora em `CardDatabase` e não num campo de `CardDef` porque `CardDef` é
construído por literal exaustivo em `compile/mod.rs` — campo novo lá quebraria o
arquivo. De quebra, face fica **fora** de `cards`: não entra em deck, não conta
no catálogo, não é achada por `by_name`.

### Quem é lançável de onde

Uma função só: `CardDatabase::hand_faces`, com `origin_faces` em `cast.rs`
consultando por zona. Nenhum outro ponto do motor faz `match` em layout.

| layout | da mão | do exílio | por transformação |
|---|---|---|---|
| Normal | `[0]` | — | — |
| Split | `[1..n]` | — | — (face 0 é a carta inteira, **nunca** lançável) |
| Adventure | `[0, 1]` | `[0]` depois da aventura | — |
| ModalDfc | `[0, 1]` | — | — |
| Transform | `[0]` | — | `0 ↔ 1` |

### Tudo ou nada, e o que isso custa

Se **qualquer** face falhar, a carta inteira fica não jogável. Meia carta de duas
faces é o mesmo erro silencioso que meia habilidade.

O preço é rendimento baixo — **70 de 783 (8,9%)** —, porque a probabilidade é o
quadrado da de uma face. O ganho é que cada capacidade de texto fechada daqui
para frente destrava face dupla em progressão **quadrática**, não linear.

| layout | catálogo | jogáveis |
|---|---|---|
| transform | 393 | 12 |
| modal_dfc | 98 | 20 |
| split | 134 | 10 |
| adventure | 158 | 28 |

### Duas armadilhas que já morderam

1. **O texto do catálogo tem de ter TODAS as faces.** `compile_face` guarda só o
   texto da face que compilou — certo para o IR, errado para a linha do banco.
   `Heaven // Earth` perdeu a metade Earth e sumiu de qualquer busca por texto.
   `faces.rs` restaura com `all_faces_text(card)` na face 0. Um assert do teste
   antigo pegou; sem ele teria passado.
2. **Moldura de aventura com face de trás que não é Aventura** (o subtipo
   `Omen`) embaralha na biblioteca em vez de exilar. `FaceLayout::Adventure`
   exila sempre, então aceitá-la ofereceria uma jogada que não existe. O portão
   está em `compile/adventure.rs::back_face_is_an_adventure` — 13 cartas do bulk
   ficam de fora até o motor ter a regra.

### Cinco testes mudaram de sentido, com data e motivo

Eles trancavam a recusa de `split`/`transform`/`adventure`, e a recusa estava
certa enquanto o IR não representasse faces. Foram reescritos, não apagados:
`transform_front_that_names_the_other_face_is_not_playable`,
`a_siege_is_blocked_even_without_saying_transform`,
`split_is_blocked_and_the_catalog_keeps_both_halves`,
`layout_de_duas_faces_sem_modelo_e_bloqueado_com_motivo`, e
`second_pass_does_not_rescue_a_card_blocked_by_layout` — este último **inverteu**
e virou `split_com_as_duas_metades_compilaveis_entra_jogavel`, o teste positivo
do modelo, que não existia porque o caminho feliz não existia.

**Teste que muda de sentido é evento de projeto.** Merece comentário no lugar,
não `git blame`.

---

## Jogar de verdade: o caminho — AGORA É O OBJETIVO

**Decisão do usuário em 24/08: DESADIADA.** A decisão de 20/08 que mandava
chegar a 10.000 cartas antes de jogar foi revertida pelo próprio usuário. Jogar
contra a IA virou critério de pronto (ver "Critério de pronto" no topo).

O receio de 20/08 era que as duas frentes disputassem o mesmo `mtg-core` e
deixassem a árvore instável. O que mudou: as rodadas 9, 10 e 11 mostraram que o
trabalho de cobertura vive quase todo em `crates/mtg-import/src/compile/`
(parser) e em pontos pequenos e nomeados do motor. **Jogar mexe em outro lugar**
— `Agent`, `sim`, `mtg-server`, protocolo. A disputa era menor do que parecia,
e a regra de agente-dono-da-costura-inteira já dá a disciplina que faltava.

O investimento em cobertura **não foi desperdiçado e continua**: sem cartas não
há baralho para montar. Só deixou de ser o critério de parada.

Esta seção guarda a investigação técnica, que segue válida palavra por palavra.

### Não é limitação de arquitetura

```rust
pub trait Agent: Send {
    fn decide(&mut self, game: &Game, request: &Request, legal: &[Action]) -> Action;
}
```

`decide` é **síncrono**, e `sim::run_table_blocking` monta um `Box<dyn Agent>`
**por assento**. Jogador humano é uma implementação nova de `Agent` cujo
`decide` bloqueia esperando mensagem do WebSocket em vez de calcular. A decisão
nº 4 do projeto — "motor síncrono com callback" — é o que torna isso barato.

O que a etapa exige: `HumanAgent` bloqueando num canal alimentado pelo leitor do
WS, protocolo `Request` + lista legal na ida e escolha na volta, e um caminho de
desconexão que não deixe a partida pendurada para sempre.

### O que é caro, e é onde mora o mês

```rust
CastSpell { object, face, targets, x, modes, mana_plan }
```

A ação chega **inteiramente resolvida**, e `Game::legal_actions_for` enumera as
combinações. Uma mágica com dois alvos entre oito candidatos e três planos de
mana vira dezenas de entradas. Perfeito para bot, que escolhe uma. Inviável para
humano: ninguém escolhe numa lista de 400.

Humano precisa de **escolha progressiva** — carta, depois alvo, depois X, depois
mana. Isso não tem representação hoje: o contrato do motor é "aqui está toda
ação completa, escolha uma". É preciso estado de escolha parcial, validado a
cada passo.

### As duas etapas, em ordem de custo

| Etapa | O que libera | Custo |
|---|---|---|
| **1** | Mulligan, baixar terreno, declarar ataque e bloqueio, passar prioridade, lançar mágica **sem alvo/X/modo** | pequeno — essas listas não explodem |
| **2** | Seleção progressiva de alvo, X e plano de mana | grande — exige escolha parcial no motor |

A etapa 1 já é jogar na maior parte dos turnos.

**Não esqueça o auto-passe.** Sem regra de passar prioridade sozinho, o jogador
é perguntado ~100 vezes por turno. O Arena tem isso exatamente por isso, e é
requisito da etapa 1, não polimento.

---

## Armadilhas desta máquina — leia antes de perder uma hora

- **`cargo test --workspace` PRECISA de `-j 2`.** Sem isso morre com
  `os error 1455` / `STATUS_STACK_BUFFER_OVERRUN` (page file).
- **DISCO.** Esta máquina chegou a **1,84 GB livres de 476 GB** e derrubou um
  build com `rustc-LLVM ERROR: no space on device`. Liberado com
  `npm cache clean --force` (6,79 GB). Hoje ~11 GB livres.
- **`cargo build` retorna exit 0 com o disco cheio.** O erro real fica no log.
  **Código de saída não é prova; artefato no disco é** — confira com `ls`.
- **O projeto vive dentro do OneDrive, e `target/` (16 GB) está com
  `FILE_ATTRIBUTE_PINNED`** — o OneDrive sincroniza artefato de build para a
  nuvem. Conserto pendente: excluir `target/` e `node_modules/` da
  sincronização (GUI do OneDrive), ou apontar `CARGO_TARGET_DIR` para fora.
- **`npx tsc --noEmit` NÃO checa nada aqui.** Use
  `npx tsc -p tsconfig.app.json --noEmit`, e **apague
  `web/node_modules/.tmp/*.tsbuildinfo` antes** — o cache incremental já
  reportou "sem erros" sobre árvore antiga.
- **Heredoc longo no Bash trunca** (~200+ linhas). Arquivo grande → tool `Write`.
- **`cargo build` falha com "Acesso negado"** se o `.exe` estiver rodando:
  `taskkill //F //IM mtg-server.exe`.
- **Caminho do projeto tem espaço e acento** — sempre entre aspas.
- **Limite de sessão mata agente no meio.** O trabalho parcial fica no disco mas
  o workflow reporta falha. **Inspecionar o disco antes de refazer.** Aconteceu
  duas vezes nesta sessão: tanto o menu quanto o motor tinham código gravado e
  funcionando enquanto o workflow dizia `failed`.

### Captura de tela sem depender de MCP

`tools/shot.mjs` dirige um Chrome **headless com perfil próprio** por CDP,
usando o `WebSocket` nativo do Node 22 — zero dependência, e não toca a sessão
de navegação real. Existe porque o MCP do playwright caiu no meio da sessão e o
Chrome do usuário está fora de alcance por decisão dele.

```bash
node tools/shot.mjs http://127.0.0.1:8787/ saida.png 1920 1080 \
  "(()=>{const e=[...document.querySelectorAll('button')].find(x=>/^Duelo/.test(x.textContent||'')); e.click(); return 1})()"
```

Cada `passo` é JS avaliado na página, em ordem. Passo que devolve `false`
aborta — é assim que "clique na carta" vira asserção, não esperança.

**Armadilha do próprio script:** `document.querySelector('[role=dialog]')` casa
com o `CardBrowser`, que também é dialog. Use
`[role=dialog][aria-label^="Detalhes"]` para o modal da carta. Errar isso me fez
clicar num filtro de cor e concluir que o modal tinha fechado sozinho.

---

## A lição que se repetiu três vezes

**A costura entre crates é onde o trabalho paralelo falha.** import↔db (a
importação gravava 32 mil cartas num arquivo que o servidor nunca abria),
import↔oracle (1.786 linhas de compilador viraram código morto), e agora
**Tauri↔db**: o app desktop subiu reportando `174` cartas porque
`data/catalog.db` é caminho relativo e não resolve do diretório do executável.

**A defesa que funcionou as três vezes foi a mesma:** uma rota que reporta o
estado real de ponta a ponta. `/api/stats` denunciou o "174" em cinco segundos.
Endpoint de estatística é barato e paga sozinho.

Corolário novo desta sessão: **`printing_count()` existe pelo mesmo motivo** — é
o número que denuncia que a carga de `default_cards` nunca rodou.

---

## Grafo (graphify)

`graphify-out/graph.json`, `--code-only`, fora do git. Hooks `post-commit` e
`post-checkout` reconstroem em background. Staleness: comparar `built_at_commit`
com `git rev-parse HEAD`.

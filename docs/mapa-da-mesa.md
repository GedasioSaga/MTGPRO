# Mapa da mesa web -- onde clicar, o que dispara, o que responde

Levantado em 28/08/2026, worktree jogabilidade-forge. Cobre a mesa de partida
(web/src/components/forge/). Nao cobre lobby/menu/editor de deck.

Convencao de leitura da coluna ServerFrame que responde: e o ClientFrame
que o clique produz e o ServerFrame do lado do motor que o valida --
crates/mtg-server/src/protocol.rs (Rust) e web/src/types/protocol.ts
(espelho TS) sao o mesmo contrato.

## Tabela

| controle (o que o jogador ve) | arquivo:linha | o que dispara | qual ServerFrame ele responde |
|---|---|---|---|
| Botao OK do PromptPanel (rotulo dinamico: OK, Ficar com esta mao, Nao atacar etc.) | web/src/components/forge/panels/PromptPanel.tsx:261-271,480-489 | handleOk chama onAnswer(okOption.index), que sobe para ForgeMatch.handleAnswer (linha 562) e matchStore.answerChoice (linha 250) | ClientFrame tipo choice com seq e index (protocol.ts:670); o servidor espera em HumanAgent::esperar (human.rs:230) e responde contra o ServerFrame::Choice em aberto |
| Botao da direita do PromptPanel -- End Turn / Cancel / 2a opcao binaria (ex.: Mulligan) | PromptPanel.tsx:273-292,490-495 | handleCancel: se decisao binaria, onAnswer(cancelOption.index); senao onRequestEndTurn chama ForgeMatch.handleEndTurnRequest (linha 587), que arma, confirma e liga skipMode -- este responde "Passar" sozinho a cada choice ate o turno virar | Decisao binaria: mesmo frame choice/seq/index. End Turn/skip: nenhum frame novo, so repete answerChoice sobre a opcao "Passar" |
| Lista rolavel de opcoes (forgePrompt__optionList) -- escolher cor, ordenar bloqueadores, mais de 2 opcoes sem carta | PromptPanel.tsx:457-478 (clique) e 305-331 (atalho de teclado 1-9) | onClick chama onAnswer(option.index) | ClientFrame tipo choice com seq e index |
| Clique numa carta da mao (lancar, jogar terreno, ativar mana da mao) | web/src/components/forge/hand/Hand.tsx (clique cai em onCardChoice) -> ForgeMatch.handleCardChoice (linhas 784-835) | 1 opcao: responde direto; 2+ opcoes da mesma carta com alvo: abre modoAlvo (input/modoAlvo.ts); 2+ sem alvo que as distinga: abre o menuzinho de desempate (pickerCardId) | ClientFrame tipo choice -- a opcao ja veio rotulada e enumerada por human.rs::rotular / objetos_de dentro do ServerFrame::Choice |
| Clique numa carta do campo (ativar habilidade, atacar/bloquear, escolher alvo) | web/src/components/forge/play/CardPanel.tsx (mesmo onCardChoice/choiceLinks, ver ForgeMatch.tsx:875-916) | Mesmo handleCardChoice; se modoCombate estiver aberto, o clique vai para clicarAtaque/clicarBloqueio (input/modoCombate.ts) em vez de responder direto | Fora de combate: choice/seq/index. Em combate: nenhum frame ainda -- so monta o rascunho local; a confirmacao e outro clique (ver linha "Confirmar ataque/bloqueio") |
| Clique no avatar/vida de um jogador (alvo de magica, ou defensor durante ataque) | web/src/components/forge/field/Field.tsx:147 (onClick condicionado a alvoAceso) -> ForgeMatch.handlePlayerChoice (linhas 839-849) | Fora de combate: aplicarEfeito(escolher(modoAlvo, jogador)); em ataque: clicarAtaque escolhe o defensor | Alvo de magica: choice/seq/index. Escolha de defensor: nenhum frame ainda, so rascunho local |
| "Confirmar ataque (N)" / "Nao atacar" (botao OK durante DeclareAttackers) | PromptPanel.tsx:216-223 (rotulo); ForgeMatch.handleConfirmarCombate (linhas 742-746) | Clique manda paresAtaque(modoCombate.modo) | ClientFrame tipo declareAttack com seq e assignments (protocol.ts:633) -> HumanAgent::esperar_combate (human.rs:284) valida via Game::validate_combat_action; aceito ou ServerFrame::Rejected com seq/message e a pergunta ainda aberta |
| "Confirmar bloqueio (N)" / "Nao bloquear" | PromptPanel.tsx:216-223; ForgeMatch.handleConfirmarCombate (linhas 742-746) | paresBloqueio(modoCombate.modo) | ClientFrame tipo declareBlock com seq e assignments (protocol.ts:641) -- mesma validacao/rejeicao de esperar_combate |
| "Clique nas criaturas para atacar/bloquear" (linha de instrucao; botao direito desabilitado durante combate) | PromptPanel.tsx:240-259 | Nenhum clique util -- so texto de estado; cancelDisabled fica true em combate (linha 259) | Nenhum -- nao ha caminho de "cancelar" o combate uma vez aberto |
| "Escolha o alvo de X -- Esc cancela" (instrucao do modo de alvo) + tecla Esc | PromptPanel.tsx:399-403; cancelamento em ForgeMatch.tsx:851-861 (listener de Escape) e no botao direito quando escolhendoAlvo (PromptPanel.tsx:280-283) | onCancelarAlvo chama setModoAlvo(null) | Nenhum -- sai do modo local sem falar com o servidor; o seq em aberto continua esperando outra resposta |
| Chip de passo na trilha de fases (arma/desarma parada, defeito 11) | web/src/components/forge/field/PhaseTrack.tsx:104 (onClick chama onToggleStop) -> ForgeMatch.toggleStop (linhas 383-399) | armStop(LOCAL_SEAT, step, ligar) | ClientFrame tipo armStop com seat/step/armed (protocol.ts:655) -- NAO responde pergunta nenhuma, e pedido de ESTADO; routes.rs recusa seat que nao seja o assento humano com ServerFrame::Error (encerra a conexao) |
| Modal "Yield Settings" (12 checkboxes, um por Step) | ForgeMatch.tsx:180-252 (YieldSettingsModal), aberto por handleDockAction com id yieldSettings | Cada checkbox chama onToggle(step), que e o mesmo toggleStop acima | Mesmo armStop, um por checkbox alternado |
| Icone de zona (Biblioteca/Cemiterio/Exilio) no PlayerDetailsPanel | web/src/components/forge/field/PlayerDetailsPanel.tsx:142 (onClick chama onOpenZone) -> ForgeMatch.tsx:1210 (abrirZona) -> abre ZoneModal | Nenhuma -- e leitura local de GameView.graveyards/exiles/etc, ja presentes no GameView corrente | Nenhum frame novo; ZoneModal.tsx so le estado ja recebido em events/init |
| Botao "Fechar" / clique fora / Esc do ZoneModal | web/src/components/forge/field/ZoneModal.tsx:54-60,78-84 | onClose fecha o modal local | Nenhum |
| Dock -- botao "End Turn" (mesma logica do botao direito do prompt, versao sempre visivel) | web/src/components/forge/panels/DockPanel.tsx (renderiza o botao); ForgeMatch.handleDockAction:1078-1080 chama handleEndTurnRequest | Identico a linha "End Turn" acima | choice/seq/index repetido, via skipMode |
| Dock -- botao "Concede" (abandonar a partida) | DockPanel.tsx; ForgeMatch.handleConcedeRequest (linhas 605-611) | 1o clique arma, 2o chama onVoltarAoMenu() | NENHUM -- nao passa pelo protocolo do motor (Action::Concede existe em mtg-core mas este botao nao o dispara); e so fechar o socket e voltar ao menu. Ver secao "controle que nao existe" |
| Dock -- botao "Offer Draw" | DockPanel.tsx; ForgeMatch.handleOfferDrawRequest (linhas 621-624) | handleAnswer(offerDrawOption.index) -- so habilitado quando Action::OfferDraw ja esta no cardapio da pergunta corrente | choice/seq/index apontando para a opcao Propor empate |
| Dock -- "Targeting Arcs" (off/mouseover/on) | DockPanel.tsx; ForgeMatch.tsx:1087-1091 | So alterna estado visual local (TargetArrowsGate) | Nenhum |
| Dock -- "View Deck List" | DockPanel.tsx; ForgeMatch.tsx:1092-1094 | Abre CardBrowser (catalogo ja carregado) | Nenhum |
| Dock -- "Auto-Pass" (toggle) | DockPanel.tsx; ForgeMatch.tsx:1097-1099 | Liga/desliga; o efeito combinado (ForgeMatch.tsx:505-554) passa a responder sozinho a toda choice futura com a opcao Passar enquanto ligado | choice/seq/index automatico, repetido a cada pergunta |
| Dock -- "Auto Yields & Triggers" (toggle) | DockPanel.tsx; ForgeMatch.tsx:1100-1104 (mesmo padrao do Auto-Pass) | Liga/desliga; sem opcao de passar, responde Nao a Action::Confirm (Sim/Nao) | choice/seq/index automatico |
| Dock -- "Alpha Strike" (atalho de combate) | ForgeMatch.handleAlphaStrike (linhas 763-769) | Preenche modoCombate.modo.plano com toda criatura apta contra o defensor corrente -- NAO despacha sozinho | Nenhum ainda; precisa do clique em "Confirmar ataque" depois |
| Dock -- "Macro Record" / "Macro Play" | ForgeMatch.tsx:443-446,510-524,573-578 | Grava/reproduz a sequencia de index de respostas manuais anteriores, casando por rotulo; para na primeira divergencia | choice/seq/index (reproduzido) |
| Mulligan -- "Ficar com esta mao" / "Mulligan" | Caminho binario puro do PromptPanel (isBinary, PromptPanel.tsx:170-184,196) -- sem carta, sem "passar"; as duas opcoes vem de Request::Mulligan (human.rs:756-762), rotulos Action::KeepHand / Action::Mulligan (human.rs:826-827) | handleOk/handleCancel chamam onAnswer(index) | choice/seq/index |
| Mulligan de Londres -- devolver N cartas ao fundo (Request::BottomCards) | Sem componente dedicado -- cai na lista rolavel generica do PromptPanel OU no clique de carta comum, dependendo de como Action::PutOnBottom e enumerada (rotulo human.rs:828, objetos_de inclui os ids das cartas) | Se a carta estiver visivel e clicavel, handleCardChoice; senao, item da lista rolavel | choice/seq/index |

## Controle que NAO existe

Isto e o que impede um agente/humano de jogar Commander de verdade pela mesa
web hoje, na ordem em que a ausencia doi:

1. NAO EXISTE SELECAO MULTIPLA DE OBJETOS NUM SO CLIQUE. Action::SelectObjects,
   Action::PutOnBottom, Action::ArrangeCards e Action::AssignDamage pedem um
   CONJUNTO de cartas (organizar o topo do deck, distribuir dano de combate
   entre bloqueadores, descartar N cartas). A UI so sabe responder "escolhi
   ESTA opcao" (um index unico) -- nao ha um modo de "marcar 3 cartas e
   confirmar". Rastreado em handleCardChoice (ForgeMatch.tsx:784) e em
   modoAlvo (input/modoAlvo.ts): os dois resolvem um alvo por vez. Se o
   cardapio (ChoiceOption[]) ja enumerou cada combinacao possivel como uma
   opcao separada, o clique unico ainda funciona (lista rolavel); se nao --
   e AssignCombatDamage/ArrangeCards explodem combinatorialmente -- nao ha
   como o jogador compor a resposta pela tela.

2. O BOTAO "CONCEDE" DO DOCK NUNCA DESPACHA Action::Concede DO MOTOR.
   handleConcedeRequest (ForgeMatch.tsx:605-611) so fecha o socket e chama
   onVoltarAoMenu() -- nao manda nenhum frame que resolva em Action::Concede
   dentro da simulacao. Do ponto de vista do motor, a partida nao teve uma
   concessao: teve uma conexao que caiu, e a reserva de HumanAgent (o bot de
   fallback, human.rs:104) assume dali para frente ate sim.rs decidir o que
   fazer com um assento orfao. Uma concessao de verdade e uma queda de
   conexao ficam indistinguiveis no log, do lado do cliente.

3. NAO EXISTE CONTROLE NENHUM PARA Request::OrderTriggers/OrderBlockers COMO
   ORDENACAO DE VERDADE. human.rs::rotular ja enumera essas acoes como uma
   lista de permutacoes prontas ("Ordem: X, Y, Z") -- a tela so oferece essas
   permutacoes na lista rolavel, item por item. Nao ha arrastar-para-ordenar
   nem nenhuma affordance que diga "isto e uma ordem, nao uma escolha
   simples"; o jogador le N frases quase identicas e escolhe por leitura
   atenta, nao por manipulacao direta.

4. NAO EXISTE MODAL OU TELA DEDICADA PARA Request::ArrangeCards (organizar o
   topo do deck, tipo scry). Cai na mesma lista generica de texto do item 3
   -- sem visualizar as cartas fisicamente, so o nome delas dentro do rotulo
   da opcao (funcao lista(), human.rs:915-917).

5. ZoneModal NAO COBRE TODAS AS ZONAS QUE GameView EXPOE. Ele cobre
   biblioteca (com aviso de zona oculta), cemiterio e exilio
   (PlayerDetailsPanel.tsx:36-38,170-174). A ZONA DE COMANDO
   (GameView.command, protocol.ts:324) -- essencial em Commander, onde o
   comandante fica quando nao esta em jogo -- nao tem icone nem modal
   dedicado em PlayerDetailsPanel.tsx. O jogador nao tem onde clicar para ver
   "meu comandante esta na zona de comando, pronto para eu pagar o imposto e
   relanca-lo".

6. NENHUM CONTROLE VISUAL DISTINGUE "nao respondeu por timeout" de "respondeu
   errado". O relogio (PromptPanel.tsx:333-368) mostra segundos restantes,
   mas nao ha como o jogador (ou um agente automatizado que so ve a tela)
   saber ANTES de estourar que uma resposta esta prestes a ser tomada pela
   reserva (HumanAgent.reserva, human.rs:104) -- so o texto descreve o fato
   depois que ja aconteceu ("Tempo esgotado -- um bot decidiu por voce").

7. O MODO DE COMBATE (modoCombate) NAO TEM SAIDA/CANCELAMENTO. cancelDisabled
   e sempre true durante DeclareAttackers/DeclareBlockers
   (PromptPanel.tsx:259) e nao ha tecla Esc equivalente a do modo de alvo
   (ForgeMatch.tsx:851-861 so escuta Esc para modoAlvo, nunca para
   modoCombate). Um agente que entrou no modo por engano, ou mudou de ideia
   sobre quais criaturas atacam, so desfaz clique a clique ("clique de novo
   desfaz"), sem reset em lote nem cancelamento total do rascunho.

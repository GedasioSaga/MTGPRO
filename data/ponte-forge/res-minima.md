# res minima do Forge e paridade do cardsfolder.zip (04/12/2026)

Passo 1 do plano "MTGPRO autossuficiente". Forge `3a025afacf8f1c522ea528ff9bdeaf6e8324abfe` (o do `FORGE_VERSION`),
ponte `target/forge-ponte.jar` do worktree, Java 17.0.12, `-Xmx768m`, perfil novo e vazio (userDir/cacheDir numa pasta
temporaria, sem o `forge-perfil` do app). Copia da `forge-gui/res` do clone numa pasta de teste; o clone ficou intocado.

## Lista final (o que o publicar leva em `forge-res/`)

```
res/
  ai/                      Cautious/Default/Experimental/Reckless.ai (81 KB)
  blockdata/               (282 KB)
  cardsfolder/cardsfolder.zip   TODO .txt de cardsfolder: a-z + rebalanced/ + upcoming/ (15,6 MB, 34.085 .txt)
  editions/                (4,2 MB)
  formats/                 (1,9 MB)
  languages/en-US.properties    (179 KB)
  lists/                   so TypeLists.txt, NonStackingKWList.txt e os 5 do bracket de Commander:
                           commander-bracket-combos.txt, gamechangers.txt, mass-land-denial.txt,
                           extra-turns.txt, chained-extra-turns.txt (123 KB)
  setlookup/               (1 KB)
  tokenscripts/            (154 KB)
```

Total: **22,3 MB em 2.970 arquivos** (tamanho aparente), contra 98,3 MB em 37.118 arquivos da `res` do clone
(no disco, com cluster de 4 KB, a `res` do clone ocupa ~184 MB; a pasta `cardsfolder` solta sozinha, 103 MB).

Regras do zip (contrato com o `scripts/publicar-versao.cjs`):
- O zip fica DENTRO da pasta: `res/cardsfolder/cardsfolder.zip`. O `CardStorageReader` exige `res/cardsfolder` como
  pasta (`CardStorageReader.java:88-98`) e a ponte tambem (`Principal.validarAssets`).
- Entra todo `*.txt` debaixo de `cardsfolder`, com o caminho relativo e barra normal (`a/abc.txt`,
  `rebalanced/a-xyz.txt`, `upcoming/the_darkhold.txt`). Sem pastas soltas ao lado do zip: o Forge le as duas coisas
  e so desduplica pelo nome (`CardStorageReader.java:262-297`), pagando o parse duas vezes.
- Gerado aqui com `jar --create --no-manifest --file cardsfolder.zip a b ... z rebalanced upcoming` (cd em
  `cardsfolder`); `jar` grava barra normal. Nao usar `Compress-Archive` do PowerShell 5.1 (grava `\`).

## Paridade do zip: causa dos 33.553 x 33.563

| cardsfolder | cards no ready |
|---|---|
| pastas soltas (clone) | **33.563** |
| zip so a-z | 33.323 (faltam 230 de `rebalanced` + 10 de `upcoming`) |
| zip a-z + rebalanced | **33.553** (a medicao antiga) |
| zip a-z + rebalanced + upcoming | **33.563** = clone |

Causa: `collectCardFiles` so pula `upcoming/` quando o Forge nao e versao de desenvolvimento
(`CardStorageReader.java:401`, `BuildInfo.isDevelopmentVersion`). O jar sombreado da ponte nao tem
`Implementation-Version` no MANIFEST, entao `BuildInfo.getVersionString()` devolve `"GIT"` e o Forge se acha
"desenvolvimento": com as pastas soltas ele carrega as 10 cartas de `upcoming/` (Borg Queen, Gargantos, Hela's
Arcanum, Join the Collective, Magik, Penance Stare, Rise from the Nether, Starfleet Communicator, The Darkhold,
Tricorder). Ja o leitor do zip (`getZipEntries`) nunca filtra `upcoming`: leva o que estiver no zip. O zip antigo nao
tinha `upcoming/`. Correcao: o zip leva `upcoming/` (e `rebalanced/`). Atencao: se um dia o jar da ponte ganhar
`Implementation-Version` sem "git"/"snapshot", as pastas soltas passam a pular `upcoming` mas o zip continua lendo;
ai a paridade quebra de novo (para menos no clone) e o zip tem de deixar `upcoming/` de fora.

Nao houve nome duplicado nem arquivo fora de a-z alem de `rebalanced/` e `upcoming/` (o resto de `cardsfolder` e
`.gitattributes` e `mkzip.sh`, que o Forge ignora).

## Medicao: tirando uma pasta da res por vez

Cada linha: `--selftest --seed 1 --prazo 300` (IA x IA) e `--roteiro roteiros/humano-vermelho-x-ia-verde.jsonl`
(humano simulado x IA), com a pasta tirada e o resto completo. Referencia: res completa = cards 33.563, selftest
exit 0 em 32 turnos (vence Verde Robusto), roteiro exit 0 em 19 turnos.

| Tirado | selftest | roteiro | Veredito |
|---|---|---|---|
| ai | exit 0, 33.563, mas **42 turnos** e "AIProfile > can't find AI profile directory!" | exit 0 | **fica**: a IA joga diferente |
| blockdata | exit 0, 33.563, 32 turnos, stderr igual | exit 0 | fica (282 KB): `blocks.txt` e printsheets dos efeitos que abrem pacote (FModel.java:136-138) |
| defaults | exit 0, 33.563, 32 turnos, stderr igual | exit 0 | **sai**: xml de janela e imagens da GUI desktop |
| editions | **exit 1**, sem ready | exit 1 | fica |
| formats | **exit 1**, sem ready | exit 1 | fica |
| languages (inteira) | **exit 1**, sem ready | exit 1 | fica so `en-US.properties` |
| languages/cardnames-* | exit 0, 33.563, 32 turnos | exit 0 | **sai** (63 MB): a ponte fixa en-US |
| languages/*.properties exceto en-US | exit 0, 33.563, 32 turnos | exit 0 | **sai** (1,8 MB): idem |
| lists (inteira) | exit 0 mas **108 turnos**, "Did not have activator set" em toda magia | **exit 3** (nao conjurou nada) | fica `TypeLists.txt` e `NonStackingKWList.txt` (FModel.java:363,373) |
| lists exceto os 7 da lista final | exit 0, 33.563, 32 turnos | exit 0 | **sai** (5,3 MB): net-decks, imagens, conquistas, skins, fontes so a GUI le |
| setlookup | exit 0, 33.563, 32 turnos, stderr igual | exit 0 | fica (1 KB): StaticData.java:162 escolhe a edicao |
| tokenscripts | **exit 1**, sem ready | exit 1 | fica |
| howto.txt | exit 0, 33.563, 32 turnos | exit 0 | **sai** |

## Aceite (lista final inteira, zip dentro de cardsfolder, MARCA.json na raiz do assets, sem .git)

```
selftest: exit=0 done=1 "forgeCommitReal":"3a025afacf8f1c522ea528ff9bdeaf6e8324abfe" "cards":33563 initMs=5068
          {"type":"done","outcome":{"Winner":1},"turns":32,...,"winner":"Verde Robusto","status":"ok"}
roteiro:  exit=0 done=1, 19 turnos, igual a res completa
stderr:   igual ao da res completa, so troca "Read cards: N files" por "Read cards: N archived files"
```

`initMs`: res completa 7.409 ms; lista minima com pastas soltas 5.934 ms; lista minima com zip 4.408 a 5.068 ms.

## VersaoForge.doClone sem .git

`forgeCommitReal` do `ready` vem do `.git` da pasta-mae de `--assets` quando ele existe (clone de desenvolvimento).
Sem `.git` (app instalado), vem do `forgeCodigo` do `MARCA.json` em `<assets>/MARCA.json` ou, se nao houver, em
`<assets>/res/MARCA.json`. MARCA ilegivel ou sem `forgeCodigo` = `null`, como antes. Teste:
`tools/forge-ponte/src/test/java/mtgpro/ponte/VersaoForgeTest.java`.

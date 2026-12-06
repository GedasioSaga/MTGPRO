# Patches do motor do Forge (Java)

A ponte embute o `forge-game` que estiver no `~/.m2` (o `pom.xml` puxa `forge-gui`, que puxa
`core`, `game` e `ai`). O commit do Forge é o de `../FORGE_VERSION`. Estes patches vão por cima
dele antes do `mvn install` do `forge-game`. Já os scripts de carta ficam em `../forge-patches`, e
o jogo lê esses no clone em tempo de execução.

## 0001: `752c281c7e` "Fix blanket effects slow down" (Forge oficial, 05/12/2026)

Backport do commit oficial, só com os 3 arquivos de `forge-game` (os testes do commit ficaram de
fora). Houve um conflito no `ReplacementHandler`. O commit oficial supõe uma variável `etbCheck`
de um commit anterior que o `3a025af` não tem, então ficou a linha local:
`final CardCollection preList = new CardCollection();`.

**Por quê:** em 05/12, 2 de 24 partidas do Mothman travavam dentro do motor. Pelos thread dumps, o
`checkStaticAbilities` era refeito a cada ficha criada (lookahead de ETB no `ReplacementHandler`)
e a cada vez que a IA listava custos alternativos (`GameActionUtil.getAlternativeCosts`). Com uma
estática do tipo `xCount ... OppCtrl`, cada carta contada chama `getOpponents`, que varre as
estáticas de todas as cartas para saber se a ordem dos turnos está invertida.

**Medido** (as mesmas 24 mesas, com a mesma semente, nos dois motores; `scratchpad/lab`):
- 21 de 24 partidas idênticas: mesmo vencedor, mesmos turnos e mesmo número de linhas do fio;
- `mo023` travava, passando de 1800 s; agora termina em 773 s;
- `mo020` mudou de vencedor; ela tem timeout da IA (5 s) nas duas rodadas, então depende do tempo;
- `mo014` continua travando no turno 40, por outro caminho: o `ChangeZoneAll` move carta por carta
  para o grimório, com checagem cheia a cada uma. Esse caminho não está corrigido aqui;
- tempo médio das partidas válidas: 230 s antes, 193 s com o patch.

## Como aplicar

```powershell
$forge = "$env:LOCALAPPDATA\mtgpro\forge"
git -C $forge apply --check tools\forge-ponte\forge-motor\0001-752c281c7e-fix-blanket-effects-slow-down.patch
git -C $forge apply tools\forge-ponte\forge-motor\0001-752c281c7e-fix-blanket-effects-slow-down.patch
$env:JAVA_HOME = "C:\Program Files\Java\jdk-17"
& "$env:LOCALAPPDATA\mtgpro\tools\apache-maven-3.9.16\bin\mvn.cmd" -o -q -f "$forge\forge-game\pom.xml" install -DskipTests
# depois o mvn package da ponte (ou scripts/publicar-versao.cjs), que embute o forge-game novo
```

Para voltar: `git -C $forge apply -R <patch>` e o mesmo `mvn install`.

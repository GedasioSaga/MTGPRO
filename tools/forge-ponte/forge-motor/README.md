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
- `mo020` mudou de vencedor. A partida tem timeout da IA (5 s), então depende do relógio:
  repetida no motor antigo, deu 651 linhas em vez de 663 e manteve o vencedor. Não é
  reproduzível nem no motor antigo, logo a diferença não é do patch;
- `mo014` continua travando no turno 40, por outro caminho que este patch não corrige. É o
  baralho The First Sliver com uns 20 slivers em campo, cada um dando habilidades aos outros:
  cada habilidade que a IA avalia refaz a checagem cheia das estáticas. Nas 238 mesas medidas,
  36% das que tinham esse baralho não terminaram, contra 7,6% no geral;
- tempo médio das partidas válidas: 230 s antes, 193 s com o patch.

## Como aplicar

Use o clone inteiro: o `checkstyle.xml` fica na raiz dele. Rode o goal `flatten` explicitamente,
senão o pom instalado sai com `${revision}` cru e a ponte não resolve a dependência (ver
`data/ponte-forge/fase0-ponte.md`, seção 2).

```bash
export JAVA_HOME="/c/Program Files/Java/jdk-17"
F="$LOCALAPPDATA/mtgpro/forge"
M="$LOCALAPPDATA/mtgpro/tools/apache-maven-3.9.16/bin/mvn"
P="C:/Dev/Jogo Magic/tools/forge-ponte/forge-motor/0001-752c281c7e-fix-blanket-effects-slow-down.patch"
git -C "$F" apply --check "$P" && git -C "$F" apply "$P"
"$M" -B -o -f "$F/forge-game/pom.xml" org.codehaus.mojo:flatten-maven-plugin:1.6.0:flatten install -DskipTests
# depois o mvn package da ponte (ou scripts/publicar-versao.cjs), que embute o forge-game do ~/.m2
```

Para conferir se a classe entrou no jar da ponte, rode
`javap -cp <forge/game/GameAction.class extraído> forge.game.GameAction`: ele lista
`canStaticLookaheadChangeAnything`. Para voltar, rode `git -C "$F" apply -R "$P"` e o mesmo `install`.

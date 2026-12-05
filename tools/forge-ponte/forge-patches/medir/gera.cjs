// Uso: node gera.cjs <fase> <experimento> <sementes>  -> escreve ./runs/<fase>/<exp>-s<N>.json (no diretorio atual)
// e imprime a lista. Experimentos: swan swanbarato deluge coffers beacon gemstone cavernsmana nesting.
// Fluxo (num diretorio de trabalho fora do repo): gera -> node lote.cjs runs/<fase>/*.json -> node analisa.cjs <exp> runs/<fase>/<exp>-s*.jsonl
const fs = require('fs');
const path = require('path');
const [fase, exp, nSem] = process.argv.slice(2);
const N = parseInt(nSem || '8', 10);
const c = (name, count) => ({ name, count });
const ia = (name, cards, extra = {}) => ({ name, human: false, aiProfile: 'Default', cards, ...extra });
const forests = (n) => Array(n).fill('Forest').join(';');

const verde = [c('Forest', 16), c('Llanowar Elves', 4), c('Elvish Mystic', 4), c('Grizzly Bears', 4),
  c('Centaur Courser', 4), c('Garruk\'s Companion', 4), c('Craw Wurm', 4)];

const EXP = {
  swan: () => ({ format: 'constructed', seats: [
    ia('Azul', [c('Island', 16), c('Swan Song', 8), c('Phantom Warrior', 4), c('Wind Drake', 4), c('Air Elemental', 4), c('Divination', 4)]),
    ia('Rakdos', [c('Swamp', 8), c('Mountain', 8), c('Faithless Looting', 4), c('Duress', 4), c('Murder', 4), c('Lightning Strike', 4), c('Sign in Blood', 4), c('Gray Merchant of Asphodel', 4)])] }),
  deluge: () => ({ format: 'constructed', seats: [
    ia('Verde', verde),
    ia('Preto', [c('Swamp', 16), c('Toxic Deluge', 8), c('Sign in Blood', 4), c('Gray Merchant of Asphodel', 4), c('Duress', 4), c('Murder', 4)])] }),
  coffers: () => ({ format: 'constructed', seats: [
    ia('Preto', [c('Swamp', 16), c('Cabal Coffers', 4), c('Exsanguinate', 4), c('Gray Merchant of Asphodel', 4), c('Grave Titan', 4), c('Sign in Blood', 4), c('Vampire Nighthawk', 4)]),
    ia('Verde', verde)] }),
  beacon: () => ({ format: 'commander', matchTimeoutS: 420, seats: [
    ia('Ayara', [c('Swamp', 22), c('Command Beacon', 6), c('Vampire Nighthawk', 4), c('Sign in Blood', 4), c('Gray Merchant of Asphodel', 4)], { commanders: ['Ayara, First of Locthwain'] }),
    ia('Sheoldred', [c('Swamp', 24), c('Murder', 8), c('Hero\'s Downfall', 8)], { commanders: ['Sheoldred, Whispering One'] })] }),
  gemstone: () => {
    const d = [c('Forest', 14), c('Gemstone Caverns', 6), c('Llanowar Elves', 4), c('Grizzly Bears', 4), c('Centaur Courser', 4), c('Craw Wurm', 4), c('Doom Blade', 4)];
    return { format: 'constructed', seats: [ia('Verde A', d), ia('Verde B', d)] };
  },
  // Cenarios fixos (GameState): human = assento 0, ai = assento 1
  nesting: (s) => ({ format: 'constructed', matchTimeoutS: 120, seats: [
    ia('Ninho', [c('Forest', 20)]), ia('Alvo', [c('Forest', 20)])],
    scenario: ['turn=3', 'activeplayer=human', 'activephase=UPKEEP', 'humanlife=20', 'ailife=20',
      s % 2 === 1
        ? 'humanbattlefield=Nesting Grounds;Forest;Forest;Grizzly Bears|Counters:M1M1=1'
        : 'humanbattlefield=Nesting Grounds;Forest;Forest;Centaur Courser|Counters:P1P1=2',
      'humanhand=', 'humanlibrary=' + forests(8),
      'aibattlefield=Forest;Llanowar Elves;Grizzly Bears', 'aihand=', 'ailibrary=' + forests(8)] }),
  // Swan Song na mao com Island livre; o oponente so tem magica barata irrelevante (Faithless Looting, mv 1)
  swanbarato: () => ({ format: 'constructed', matchTimeoutS: 120, seats: [
    ia('Cisne', [c('Island', 20)]), ia('Saque', [c('Island', 20)])],
    scenario: ['turn=3', 'activeplayer=ai', 'activephase=UPKEEP', 'humanlife=20', 'ailife=20',
      'humanbattlefield=Island;Island;Wind Drake', 'humanhand=Swan Song;Swan Song',
      'humanlibrary=' + Array(8).fill('Island').join(';'),
      'aibattlefield=Island;Island;Island', 'aihand=Opt;Opt;Opt;Ponder;Island;Island',
      'ailibrary=' + Array(4).fill('Island;Opt').join(';')] }),
  cavernsmana: () => ({ format: 'constructed', matchTimeoutS: 120, seats: [
    ia('Caverna', [c('Swamp', 20)]), ia('Alvo', [c('Swamp', 20)])],
    scenario: ['turn=3', 'activeplayer=human', 'activephase=UPKEEP', 'humanlife=20', 'ailife=20',
      'humanbattlefield=Gemstone Caverns|Counters:LUCK=1;Swamp;Swamp', 'humanhand=Llanowar Elves;Giant Growth;Grizzly Bears',
      'humanlibrary=' + Array(8).fill('Swamp').join(';'),
      'aibattlefield=Swamp;Swamp', 'aihand=', 'ailibrary=' + Array(8).fill('Swamp').join(';')] }),
};

const dir = path.join(process.cwd(), 'runs', fase);
fs.mkdirSync(dir, { recursive: true });
const saida = [];
for (let s = 1; s <= N; s++) {
  const e = EXP[exp](s);
  // nome de jogador que nao colide com nome de carta no log
  e.seats[0].name = 'Norte';
  e.seats[1].name = 'Sul';
  const pedido = { type: 'start', format: e.format, seed: s, timeoutMs: 5000, matchTimeoutS: e.matchTimeoutS || 300,
    observer: 'onisciente', seats: e.seats };
  if (e.scenario) pedido.scenario = e.scenario;
  const f = path.join(dir, `${exp}-s${s}.json`);
  fs.writeFileSync(f, JSON.stringify(pedido));
  saida.push(f);
}
console.log(saida.join('\n'));

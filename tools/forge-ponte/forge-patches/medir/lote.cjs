// Uso: node lote.cjs <pedido.json> ...   roda no maximo 2 partidas ao mesmo tempo; saida ao lado (.jsonl)
const { spawn } = require('child_process');
const path = require('path');
const fila = process.argv.slice(2);
const PARALELO = 2;
let ativos = 0;
let feitos = 0;
function proximo() {
  while (ativos < PARALELO && fila.length) {
    const f = fila.shift();
    ativos++;
    const saida = f.replace(/\.json$/, '.jsonl');
    const p = spawn(process.execPath, [path.join(__dirname, 'partida.cjs'), f, saida], { stdio: 'inherit' });
    p.on('exit', () => { ativos--; feitos++; console.log('feito', feitos, path.basename(f)); proximo(); });
  }
}
proximo();

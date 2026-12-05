// Uso: node partida.cjs <pedido.json> <saida.jsonl>
// Sobe a ponte, manda o start do pedido, grava todo o stdout em saida.jsonl e fecha ao ver "done".
const { spawn } = require('child_process');
const fs = require('fs');
const [pedidoPath, saidaPath] = process.argv.slice(2);
const pedido = fs.readFileSync(pedidoPath, 'utf8').trim();
const path = require('path');
const JAVA = process.env.JAVA_EXE || 'C:/Program Files/Java/jdk-17/bin/java.exe';
const JAR = path.resolve(__dirname, '..', '..', 'target', 'forge-ponte.jar');
const ASSETS = process.env.FORGE_ASSETS
  || path.join(process.env.LOCALAPPDATA || '', 'mtgpro', 'forge', 'forge-gui');
const p = spawn(JAVA, ['-Xmx768m', '-Djava.awt.headless=true', '-Dsun.stderr.encoding=UTF-8',
  '-jar', JAR, '--assets', ASSETS], { stdio: ['pipe', 'pipe', 'pipe'] });
const out = fs.createWriteStream(saidaPath);
const err = fs.createWriteStream(saidaPath + '.err');
let buf = '';
let mandou = false;
const prazo = setTimeout(() => { console.error('PRAZO'); p.kill(); }, 15 * 60 * 1000);
p.stderr.pipe(err);
p.stdout.on('data', (d) => {
  buf += d.toString('utf8');
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const linha = buf.slice(0, i);
    buf = buf.slice(i + 1);
    out.write(linha + '\n');
    if (!mandou && linha.includes('"type":"ready"')) {
      p.stdin.write(pedido.replace(/\r?\n/g, ' ') + '\n');
      mandou = true;
    }
    if (linha.startsWith('{"type":"done"')) {
      p.stdin.end();
    }
  }
});
p.on('exit', (c) => { clearTimeout(prazo); out.end(); console.log('saiu', c); });

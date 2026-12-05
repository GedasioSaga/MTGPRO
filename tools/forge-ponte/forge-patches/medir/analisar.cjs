// Uso: node analisar.cjs <saida.jsonl> [...]
// Reconstroi o log completo do Forge (juntando os logTail de 30 linhas pela sobreposicao) e grava
// <saida>.log; devolve tambem os quadros (view) para os analisadores por carta.
const fs = require('fs');

function juntarLog(total, cauda) {
  if (total.length === 0) return { total: cauda.slice(), lacuna: false };
  // maior k tal que o fim de total == inicio de cauda[0..k)
  for (let k = Math.min(cauda.length, total.length); k >= 1; k--) {
    let ok = true;
    for (let i = 0; i < k; i++) {
      if (total[total.length - k + i] !== cauda[i]) { ok = false; break; }
    }
    if (ok) return { total: total.concat(cauda.slice(k)), lacuna: false };
  }
  // sem sobreposicao: ou nada mudou (cauda igual ao fim) ou houve lacuna
  return { total: total.concat(['<<LACUNA>>'], cauda), lacuna: true };
}

function ler(caminho) {
  const linhas = fs.readFileSync(caminho, 'utf8').split('\n').filter(Boolean);
  let log = [];
  let ultimaCauda = null;
  let lacunas = 0;
  const quadros = [];
  let done = null;
  let jogadores = null;
  for (const l of linhas) {
    let m;
    try { m = JSON.parse(l); } catch { continue; }
    if (m.type === 'init') jogadores = m.players;
    if (m.type === 'done') done = m;
    const v = m.view;
    if (!v) continue;
    const cauda = v.logTail || [];
    const chave = JSON.stringify(cauda);
    if (chave !== ultimaCauda) {
      // a cauda tem sempre as ultimas 30: se for identica ao fim do log, nada a juntar
      const fim = log.slice(-cauda.length);
      if (JSON.stringify(fim) !== chave) {
        const r = juntarLog(log, cauda);
        log = r.total;
        if (r.lacuna) lacunas++;
      }
      ultimaCauda = chave;
    }
    quadros.push({ msg: m, logLen: log.length });
  }
  return { log, quadros, done, jogadores, lacunas };
}

module.exports = { ler };

if (require.main === module) {
  for (const c of process.argv.slice(2)) {
    const r = ler(c);
    fs.writeFileSync(c.replace(/\.jsonl$/, '.log'), r.log.join('\n'));
    console.log(c, 'linhas', r.log.length, 'lacunas', r.lacunas, 'vencedor', r.done && r.done.winner, 'turnos', r.done && r.done.turns);
  }
}

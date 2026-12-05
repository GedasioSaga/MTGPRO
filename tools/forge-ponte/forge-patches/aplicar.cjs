#!/usr/bin/env node
// Aplica no clone do Forge os scripts de carta que ensinam a IA (forge-patches/res/** -> <forge>/forge-gui/res/**).
//
// Uso (da raiz do repo):
//   node tools/forge-ponte/forge-patches/aplicar.cjs              aplica (idempotente: arquivo ja igual fica como esta)
//   node tools/forge-ponte/forge-patches/aplicar.cjs --verificar  so confere; sai 1 se algum arquivo nao esta aplicado
//   node tools/forge-ponte/forge-patches/aplicar.cjs --reverter   volta cada arquivo ao do commit do Forge (git show)
//   --forge <dir>  clone do Forge (padrao: %LOCALAPPDATA%/mtgpro/forge)
//
// Seguranca: so escreve por cima de um arquivo se ele for o original do commit (sha256 no manifesto.json) ou ja
// for o patch. Se o Forge mudou o arquivo (outro commit), para e avisa: o patch precisa ser refeito sobre o novo.
'use strict';
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { execFileSync } = require('child_process');

const AQUI = __dirname;
const args = process.argv.slice(2);
const modo = args.includes('--verificar') ? 'verificar' : args.includes('--reverter') ? 'reverter' : 'aplicar';
const iForge = args.indexOf('--forge');
const forge = iForge >= 0 ? args[iForge + 1]
  : path.join(process.env.LOCALAPPDATA || path.join(process.env.HOME || '', 'AppData', 'Local'), 'mtgpro', 'forge');
const manifesto = JSON.parse(fs.readFileSync(path.join(AQUI, 'manifesto.json'), 'utf8'));
const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');

if (!fs.existsSync(path.join(forge, 'forge-gui', 'res'))) {
  console.error(`clone do Forge nao encontrado em ${forge} (use --forge <dir>)`);
  process.exit(2);
}

let problemas = 0;
for (const item of manifesto.arquivos) {
  const rel = item.caminho; // relativo a res/, com barra normal
  const patch = fs.readFileSync(path.join(AQUI, 'res', ...rel.split('/')));
  const alvo = path.join(forge, 'forge-gui', 'res', ...rel.split('/'));
  const atual = fs.existsSync(alvo) ? fs.readFileSync(alvo) : null;
  const shaAtual = atual ? sha(atual) : null;
  const aplicado = atual !== null && atual.equals(patch);
  const original = shaAtual === item.shaOriginal;

  if (modo === 'verificar') {
    console.log(`${aplicado ? 'aplicado ' : original ? 'ORIGINAL ' : 'DIVERGE  '} ${rel}`);
    if (!aplicado) problemas++;
  } else if (modo === 'reverter') {
    if (original) { console.log(`ja original ${rel}`); continue; }
    if (!aplicado) { console.error(`DIVERGE (nem patch nem original), nao mexo: ${rel}`); problemas++; continue; }
    const orig = execFileSync('git', ['-C', forge, 'show', `${manifesto.forgeCommit}:forge-gui/res/${rel}`]);
    if (sha(orig) !== item.shaOriginal) { console.error(`git show nao bate com o sha do manifesto: ${rel}`); problemas++; continue; }
    fs.writeFileSync(alvo, orig);
    console.log(`revertido ${rel}`);
  } else {
    if (aplicado) { console.log(`ja aplicado ${rel}`); continue; }
    if (!original) {
      console.error(`DIVERGE: ${rel} nao e o original do Forge ${manifesto.forgeCommit.slice(0, 7)} (sha ${shaAtual}); refaca o patch`);
      problemas++;
      continue;
    }
    fs.writeFileSync(alvo, patch);
    console.log(`aplicado ${rel}`);
  }
}
process.exit(problemas ? 1 : 0);

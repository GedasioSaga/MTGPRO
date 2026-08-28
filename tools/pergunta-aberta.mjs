// Mostra a pergunta que a mesa-manual está esperando responder, e o estado
// visível de quem tem a vez.
//
// A mesa BLOQUEIA na pergunta até alguém responder, então o último frame
// `choice` do log é sempre a pergunta em aberto — não precisa casar com o
// arquivo de respostas para saber qual é.
//
// uso:
//   node tools/pergunta-aberta.mjs <mesa.log> [--view]
//
// Imprime a linha de resposta pronta para copiar. `--view` inclui o resumo do
// estado de jogo (vida, mão, campo) do último frame que trouxe uma visão.

import { readFileSync } from 'node:fs';

const [, , caminho, ...resto] = process.argv;
if (!caminho) {
  console.error('uso: node tools/pergunta-aberta.mjs <mesa.log> [--view]');
  process.exit(2);
}

const linhas = readFileSync(caminho, 'utf8').split('\n');
let pergunta = null;
let visao = null;
let fim = null;

for (const linha of linhas) {
  if (!linha.startsWith('FRAME ')) continue;
  let f;
  try {
    f = JSON.parse(linha.slice(6));
  } catch {
    continue;
  }
  if (f.view) visao = f.view;
  if (f.type === 'choice') pergunta = f;
  if (f.type === 'done') fim = f;
}

if (fim) {
  console.log('PARTIDA ENCERRADA:', JSON.stringify(fim));
  process.exit(0);
}
if (!pergunta) {
  console.log('nenhuma pergunta ainda — a mesa pode estar carregando o catálogo (leva alguns segundos)');
  process.exit(0);
}

console.log(`assento ${pergunta.player} — ${pergunta.prompt}`);
for (const o of pergunta.options) {
  const alvos = [
    o.objects?.length ? `objetos=${JSON.stringify(o.objects)}` : null,
    o.players?.length ? `jogadores=${JSON.stringify(o.players)}` : null,
  ].filter(Boolean).join(' ');
  console.log(`  [${o.index}] ${o.label}${alvos ? '  ' + alvos : ''}`);
}
console.log('');
console.log('responda acrescentando UMA linha ao arquivo de respostas:');
console.log(`  ${pergunta.player} {"type":"choice","seq":${pergunta.seq},"index":<indice>}`);

if (resto.includes('--view') && visao) {
  console.log('');
  console.log(`turno ${visao.turn} · ${visao.stepLabel} · ativo=${visao.activePlayer} · prioridade=${visao.priorityPlayer}`);
  for (const p of visao.players ?? []) {
    console.log(`  jogador ${p.id} ${p.name}: vida=${p.life} mão=${p.handCount} biblioteca=${p.libraryCount}`);
  }
}

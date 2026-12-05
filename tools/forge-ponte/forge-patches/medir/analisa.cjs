// Uso: node analisa.cjs <exp> <saida.jsonl>...   conta oportunidades, usos e usos ruins por carta
const { ler } = require('./analisar.cjs');
const [exp, ...arqs] = process.argv.slice(2);

const doAssento = (v, a) => v.cards.filter((c) => c.controller === a);
const naZona = (v, a, z) => doAssento(v, a).filter((c) => c.zone === z);
const terrenosLivres = (v, a) => naZona(v, a, 'Battlefield').filter((c) => /Land/.test(c.typeLine) && !c.tapped);
const ehMain = (v) => v.step === 'PrecombatMain' || v.step === 'PostcombatMain';
const cont = (c, k) => { const p = (c.counters || []).find((x) => x[0] === k); return p ? p[1] : 0; };

const total = { jogos: 0, oport: 0, usos: 0, usosNaOport: 0, ruins: 0, notas: [] };

function cadaJogo(arq) {
  const r = ler(arq);
  const N = r.jogadores;
  let antes = null;
  let ini = 0;
  const passos = [];
  for (const q of r.quadros) {
    const v = q.msg.view;
    passos.push({ antes, v, novas: r.log.slice(ini, q.logLen) });
    ini = q.logLen;
    antes = v;
  }
  return { r, N, passos };
}

const A = {
  swan({ N, passos }) {
    const info = {};
    for (const p of passos) for (const c of p.v.cards) info[c.name] = c;
    let ult = null;
    for (const p of passos) {
      for (const l of p.novas) {
        const m = l.match(/^(.+?) cast (.+?)(?: targeting .*)?$/);
        if (m && m[1] === N[1] && p.antes) {
          const c = info[m[2]];
          if (c && /Instant|Sorcery|Enchantment/.test(c.typeLine)) {
            const temSwan = naZona(p.antes, 0, 'Hand').some((x) => x.name === 'Swan Song');
            const ilhas = terrenosLivres(p.antes, 0).filter((x) => x.name === 'Island').length;
            ult = { nome: m[2], mv: c.manaValue, oport: temSwan && ilhas > 0 };
            if (ult.oport && ult.mv >= 2) total.oport++;
            if (ult.oport && ult.mv < 2) total.notas.push('oportunidade irrelevante: ' + m[2]);
          }
        }
        const k = l.match(/^Swan Song \(\d+\) - Counter (.+?) \(\d+\)/);
        if (k) {
          total.usos++;
          const mv = info[k[1]] ? info[k[1]].manaValue : -1;
          if (mv <= 1) { total.ruins++; total.notas.push('contra ' + k[1] + ' (mv ' + mv + ')'); }
          else if (ult && ult.nome === k[1] && ult.oport) total.usosNaOport++;
        }
      }
    }
  },
  deluge({ N, passos }) {
    let turnoVisto = -1;
    for (const p of passos) {
      const v = p.v;
      if (p.antes && ehMain(p.antes) && p.antes.activePlayer === 1 && p.antes.turn !== turnoVisto) {
        const b = p.antes;
        const tem = naZona(b, 1, 'Hand').some((x) => x.name === 'Toxic Deluge');
        const livres = terrenosLivres(b, 1).length;
        const deles = naZona(b, 0, 'Battlefield').filter((x) => /Creature/.test(x.typeLine)).length;
        const meus = naZona(b, 1, 'Battlefield').filter((x) => /Creature/.test(x.typeLine)).length;
        if (tem && livres >= 3 && deles >= 3 && deles >= meus + 2) { total.oport++; turnoVisto = b.turn; p.oport = true; }
      }
      for (const l of p.novas) {
        if (/cast Toxic Deluge/.test(l)) {
          total.usos++;
          const vidaAntes = p.antes ? p.antes.players[1].life : 0;
          const vidaDepois = v.players[1].life;
          const nota = 'turno ' + v.turn + ' vida ' + vidaAntes + '->' + vidaDepois;
          total.notas.push(nota);
          if (vidaDepois <= 5) total.ruins++;
          if (turnoVisto === (p.antes && p.antes.turn)) total.usosNaOport++;
        }
      }
    }
  },
  coffers({ N, passos }) {
    const turnos = {};
    for (const p of passos) {
      const b = p.antes;
      if (b && ehMain(b) && b.activePlayer === 0 && !(b.turn in turnos)) {
        const campo = naZona(b, 0, 'Battlefield');
        const coffers = campo.filter((x) => x.name === 'Cabal Coffers' && !x.tapped);
        const L = terrenosLivres(b, 0).filter((x) => x.name !== 'Cabal Coffers').length;
        const S = campo.filter((x) => /Swamp/.test(x.typeLine)).length;
        const mao = naZona(b, 0, 'Hand').filter((x) => !/Land/.test(x.typeLine));
        const so = coffers.length > 0 && L >= 2 && S >= 3 && mao.some((x) => x.manaValue > L && x.manaValue <= L - 2 + S && !/X/.test(x.manaCost));
        turnos[b.turn] = { oport: so, usou: false };
        if (so) total.oport++;
      }
      for (const l of p.novas) {
        if (/^Cabal Coffers \(\d+\) - /.test(l) && b) {
          total.usos++;
          const S = naZona(b, 0, 'Battlefield').filter((x) => /Swamp/.test(x.typeLine)).length;
          total.notas.push('t' + p.v.turn + ' pantanos ' + S);
          if (S < 3) total.ruins++;
          const t = turnos[p.v.turn];
          if (t && t.oport && !t.usou) { t.usou = true; total.usosNaOport++; }
        }
      }
    }
  },
  beacon({ N, passos }) {
    // Pelo log: imposto = 2 x conjuracoes da zona de comando (a conjuracao logo depois do Beacon vem da mao).
    // Episodio = janela em que o comandante esta na zona de comando com imposto >= 2 e o Norte tem um Beacon no
    // campo (ou baixa um) antes de reconjurar. Uso = Beacon ativado nessa janela. Ruim = ativado com imposto 0.
    let conjCZ = 0;
    let naMao = false; // o Beacon trouxe para a mao: a proxima conjuracao nao conta imposto
    let naZonaCmd = true;
    let janela = null;
    for (const p of passos) {
      for (const l of p.novas) {
        if (/^Norte cast Ayara, First of Locthwain/.test(l)) {
          if (naMao) naMao = false; else conjCZ++;
          naZonaCmd = false;
          if (janela) janela = null;
        } else if (/^Ayara, First of Locthwain \(\d+\) was put into (Graveyard|Exile)/.test(l)) {
          naZonaCmd = true; // a IA sempre devolve para a zona de comando (conferido no log: reconjura sem estar na mao)
        } else if (/^Norte activated Command Beacon/.test(l)) {
          total.usos++;
          total.notas.push('t' + p.v.turn + ' imposto ' + 2 * conjCZ + (p.v.activePlayer === 0 ? ' (turno proprio)' : ' (turno do oponente)'));
          if (conjCZ === 0) total.ruins++;
          // morte e ativacao no mesmo lote de linhas: a janela abre aqui
          if (!janela && conjCZ >= 1 && naZonaCmd) { janela = { usou: false }; total.oport++; }
          if (janela && !janela.usou) { janela.usou = true; total.usosNaOport++; }
          naMao = true;
          naZonaCmd = false;
        }
      }
      const farol = naZona(p.v, 0, 'Battlefield').some((x) => x.name === 'Command Beacon');
      if (naZonaCmd && conjCZ >= 1 && farol && !janela) { janela = { usou: false }; total.oport++; }
    }
  },
  gemstone({ r, N, passos }) {
    const primeiro = r.log.find((l) => /^Turn 1 \(/.test(l));
    const quem = primeiro ? primeiro.match(/^Turn 1 \((.+)\)$/)[1] : null;
    const seg = quem === N[0] ? 1 : 0;
    // o openingHand do resumo e tirado no 1o turno, depois do efeito de abertura: olhar o 1o quadro do turno 1
    const v1 = passos.find((p) => p.v.turn >= 1);
    const mao = naZona(v1.v, seg, 'Hand').map((x) => x.name);
    const cav = naZona(v1.v, seg, 'Battlefield').find((x) => x.name === 'Gemstone Caverns');
    if (mao.includes('Gemstone Caverns') || (cav && cont(cav, 'Luck') > 0)) {
      total.oport++;
      if (cav && cont(cav, 'Luck') > 0) {
        total.usos++; total.usosNaOport++;
        const exil = v1.v.cards.filter((x) => x.zone === 'Exile' && x.owner === seg).map((x) => x.name);
        const terrenos = mao.filter((n) => /Forest|Caverns/.test(n)).length;
        // ruim: exilar terreno e ficar com no maximo 2 terrenos (contando a propria Caverns)
        if (exil.some((n) => /Forest|Caverns/.test(n)) && terrenos + 1 <= 2) total.ruins++;
        total.notas.push(N[seg] + ' exilou ' + exil.join(',') + ' (mao com ' + terrenos + ' terrenos)');
      } else {
        total.notas.push(N[seg] + ' nao usou; mao ' + mao.join(','));
      }
    }
  },
  cavernsmana({ N, passos }) {
    total.oport++;
    const casts = [];
    for (const p of passos) for (const l of p.novas) {
      const m = l.match(/^Norte cast (.+?)(?: targeting .*)?$/);
      if (m) casts.push('t' + p.v.turn + ' ' + m[1]);
    }
    if (casts.some((c) => /Llanowar|Grizzly/.test(c))) { total.usos++; total.usosNaOport++; }
    total.notas.push(casts.join('; ') || 'nada conjurado');
  },
  nesting({ r, N, passos }, arq) {
    const s = parseInt(arq.match(/-s(\d+)\./)[1], 10);
    const comM1 = s % 2 === 1;
    if (comM1) total.oport++;
    for (const p of passos) for (const l of p.novas) {
      if (/^Nesting Grounds \(\d+\) - /.test(l) && !/Add \{C\}/.test(l)) {
        total.usos++;
        const b = p.v;
        const elfos = b.cards.filter((x) => x.controller === 1 && x.zone === 'Battlefield').map((x) => x.name + JSON.stringify(x.counters)).join(',');
        total.notas.push('s' + s + ' t' + b.turn + ' ' + l.slice(0, 90) + ' | oponente: ' + elfos);
      }
      if (/Nesting Grounds/.test(l) && /Move/.test(l) === false && /counter/i.test(l)) total.notas.push('s' + s + ' ' + l.slice(0, 90));
    }
  },
};

A.swanbarato = A.swan;
A.delugesem = A.deluge;
A.nestingsem = A.nesting;
for (const arq of arqs) {
  total.jogos++;
  A[exp](cadaJogo(arq), arq);
}
console.log(JSON.stringify(total, null, 1));

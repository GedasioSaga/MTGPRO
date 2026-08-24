#!/usr/bin/env python3
"""Mede cobertura do motor sobre as cartas que o usuario REALMENTE joga.

A metrica global (playable=1 no catalogo inteiro) mistura 32k cartas que ninguem
vai lancar. Aqui a unidade de medida sao os decks reais em data/priority/*.txt:
uma carta que aparece em 6 decks pesa 6x mais que uma que aparece em 1, e o
ranking de capacidade responde a unica pergunta que importa para priorizar o
proximo trabalho no compilador: qual unsupported_reason destrava mais decks.
"""

from __future__ import annotations

import sqlite3
import sys
from collections import defaultdict
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
DB = RAIZ / "data" / "catalog.db"
LISTAS = RAIZ / "data" / "priority"
SAIDA_MD = RAIZ / "docs" / "PRIORITY_COVERAGE.md"

TOP_CARTAS = 40
TOP_MOTIVOS = 20
TOP_PADROES = 25


def ler_listas() -> dict[str, list[str]]:
    """Uma carta por linha; ignora vazias e comentarios."""
    listas: dict[str, list[str]] = {}
    for caminho in sorted(LISTAS.glob("*.txt")):
        nomes: list[str] = []
        vistos: set[str] = set()
        for linha in caminho.read_text(encoding="utf-8").splitlines():
            nome = linha.strip()
            if not nome or nome.startswith("#"):
                continue
            # Deck costuma repetir terreno basico; para cobertura interessa o nome unico.
            chave = nome.casefold()
            if chave in vistos:
                continue
            vistos.add(chave)
            nomes.append(nome)
        listas[caminho.stem] = nomes
    return listas


def carregar_catalogo(con: sqlite3.Connection) -> dict[str, dict]:
    """Indexa por nome dobrado e tambem pela face frontal de carta de duas faces.

    Deck exportado pelo usuario quase sempre escreve so a face frontal ("Malakir
    Rebirth"), enquanto o Scryfall guarda "Malakir Rebirth // Malakir Mire".
    Sem esse alias o relatorio acusaria ausencia onde ha grafia diferente.
    """
    indice: dict[str, dict] = {}
    consulta = (
        "select name, playable, unsupported_reason, unsupported_pattern, "
        "type_line_text, mana_value from cards"
    )
    for nome, playable, motivo, padrao, tipo, cmc in con.execute(consulta):
        registro = {
            "name": nome,
            "playable": bool(playable),
            "reason": motivo,
            "pattern": padrao,
            "type": tipo,
            "cmc": cmc,
        }
        indice[nome.casefold()] = registro
        if " // " in nome:
            frente = nome.split(" // ", 1)[0].casefold()
            indice.setdefault(frente, registro)
    return indice


def resolver(indice: dict[str, dict], nome: str) -> dict | None:
    chave = nome.casefold()
    achado = indice.get(chave)
    if achado is not None:
        return achado
    # Alguns exports trazem a carta inteira com barra dupla; o catalogo pode ter so a frente.
    if " // " in chave:
        return indice.get(chave.split(" // ", 1)[0])
    return None


SEM_PADRAO = "(sem padrao registrado)"


def limpar(texto: str | None, vazio: str = "(sem motivo registrado)") -> str:
    return (texto or vazio).replace("\n", " ").strip()


def analisar() -> dict:
    if not DB.exists():
        sys.exit(f"catalogo nao encontrado: {DB}")
    con = sqlite3.connect(f"file:{DB.as_posix()}?mode=ro", uri=True)
    try:
        indice = carregar_catalogo(con)
        total_catalogo = con.execute("select count(*) from cards").fetchone()[0]
        jogaveis_catalogo = con.execute(
            "select count(*) from cards where playable=1"
        ).fetchone()[0]
    finally:
        con.close()

    listas = ler_listas()
    por_lista = []
    # Peso = em quantas listas a carta aparece; e a moeda do ranking de capacidade.
    peso: dict[str, int] = defaultdict(int)
    listas_da_carta: dict[str, list[str]] = defaultdict(list)
    registro_da_carta: dict[str, dict] = {}
    ausentes: dict[str, list[str]] = defaultdict(list)

    for lista, nomes in listas.items():
        achados = 0
        jogaveis = 0
        for nome in nomes:
            reg = resolver(indice, nome)
            if reg is None:
                ausentes[nome].append(lista)
                continue
            achados += 1
            canonico = reg["name"]
            registro_da_carta[canonico] = reg
            peso[canonico] += 1
            listas_da_carta[canonico].append(lista)
            if reg["playable"]:
                jogaveis += 1
        por_lista.append(
            {
                "lista": lista,
                "total": len(nomes),
                "no_catalogo": achados,
                "jogaveis": jogaveis,
                "pct_do_total": 100.0 * jogaveis / len(nomes) if nomes else 0.0,
                "pct_do_catalogo": 100.0 * jogaveis / achados if achados else 0.0,
            }
        )

    unicas = sorted(registro_da_carta)
    dedup_total = len(unicas)
    dedup_jogaveis = sum(1 for n in unicas if registro_da_carta[n]["playable"])
    bloqueadas = [n for n in unicas if not registro_da_carta[n]["playable"]]

    # Ranking de capacidade: soma de pesos, nao contagem de cartas. Um motivo que
    # trava 5 cartas presentes em 8 decks cada rende mais que 20 cartas de 1 deck.
    por_motivo: dict[str, dict] = {}
    por_padrao: dict[str, dict] = {}
    for nome in bloqueadas:
        reg = registro_da_carta[nome]
        p = peso[nome]
        for chave, alvo in (
            (limpar(reg["reason"]), por_motivo),
            (limpar(reg["pattern"], SEM_PADRAO), por_padrao),
        ):
            entrada = alvo.setdefault(
                chave, {"cartas": 0, "peso": 0, "listas": set(), "exemplos": []}
            )
            entrada["cartas"] += 1
            entrada["peso"] += p
            entrada["listas"].update(listas_da_carta[nome])
            entrada["exemplos"].append((p, nome))

    for tabela in (por_motivo, por_padrao):
        for entrada in tabela.values():
            entrada["exemplos"].sort(key=lambda x: (-x[0], x[1]))
            entrada["exemplos"] = [n for _, n in entrada["exemplos"][:5]]
            entrada["listas"] = len(entrada["listas"])

    ranking_motivo = sorted(
        por_motivo.items(), key=lambda kv: (-kv[1]["peso"], -kv[1]["cartas"], kv[0])
    )
    # O balde de pattern nulo mistura dezenas de motivos distintos e dominaria o
    # ranking sem apontar trabalho nenhum; fica fora, contabilizado a parte.
    sem_padrao = por_padrao.pop(SEM_PADRAO, {"cartas": 0, "peso": 0})
    ranking_padrao = sorted(
        por_padrao.items(), key=lambda kv: (-kv[1]["peso"], -kv[1]["cartas"], kv[0])
    )
    top_cartas = sorted(
        bloqueadas, key=lambda n: (-peso[n], registro_da_carta[n]["cmc"], n)
    )

    return {
        "total_catalogo": total_catalogo,
        "jogaveis_catalogo": jogaveis_catalogo,
        "por_lista": por_lista,
        "dedup_total": dedup_total,
        "dedup_jogaveis": dedup_jogaveis,
        "bloqueadas": bloqueadas,
        "top_cartas": top_cartas,
        "peso": peso,
        "listas_da_carta": listas_da_carta,
        "registro": registro_da_carta,
        "ranking_motivo": ranking_motivo,
        "ranking_padrao": ranking_padrao,
        "sem_padrao": sem_padrao,
        "ausentes": ausentes,
    }


def render(r: dict) -> str:
    L: list[str] = []
    add = L.append
    pct = lambda a, b: (100.0 * a / b) if b else 0.0

    add("# Cobertura das listas de prioridade")
    add("")
    add(
        f"Catalogo inteiro: **{r['jogaveis_catalogo']} de {r['total_catalogo']}** "
        f"jogaveis ({pct(r['jogaveis_catalogo'], r['total_catalogo']):.1f}%). "
        "Esse numero conta 30k cartas que ninguem vai lancar; as tabelas abaixo "
        "medem so os decks reais."
    )
    add("")
    add("## 1. Por lista")
    add("")
    add("| lista | nomes | no catalogo | jogaveis | % dos nomes | % do que existe |")
    add("|---|---:|---:|---:|---:|---:|")
    for x in sorted(r["por_lista"], key=lambda x: -x["pct_do_total"]):
        add(
            f"| {x['lista']} | {x['total']} | {x['no_catalogo']} | {x['jogaveis']} "
            f"| {x['pct_do_total']:.1f}% | {x['pct_do_catalogo']:.1f}% |"
        )
    add("")
    add("## 2. Consolidado (deduplicado)")
    add("")
    soma = sum(x["total"] for x in r["por_lista"])
    add(f"- Entradas somadas nas listas: **{soma}**")
    add(f"- Cartas distintas encontradas no catalogo: **{r['dedup_total']}**")
    add(
        f"- Distintas jogaveis: **{r['dedup_jogaveis']}** "
        f"({pct(r['dedup_jogaveis'], r['dedup_total']):.1f}%)"
    )
    add(f"- Distintas bloqueadas: **{len(r['bloqueadas'])}**")
    add(f"- Nomes sem correspondencia no catalogo: **{len(r['ausentes'])}**")
    add("")
    add("## 3. Cartas bloqueadas de maior prioridade")
    add("")
    add("| # | carta | listas | motivo | padrao |")
    add("|---:|---|---:|---|---|")
    for i, nome in enumerate(r["top_cartas"][:TOP_CARTAS], 1):
        reg = r["registro"][nome]
        add(
            f"| {i} | {nome} | {r['peso'][nome]} | {limpar(reg['reason'])} "
            f"| {limpar(reg['pattern'])} |"
        )
    add("")
    add("## 4. Ranking de capacidade (onde o proximo trabalho rende mais)")
    add("")
    add(
        "Peso = soma de aparicoes em listas. E o numero de slots de deck que "
        "voltam a funcionar se essa capacidade for implementada."
    )
    add("")
    add("| # | unsupported_reason | peso | cartas | listas atingidas | exemplos |")
    add("|---:|---|---:|---:|---:|---|")
    for i, (motivo, d) in enumerate(r["ranking_motivo"][:TOP_MOTIVOS], 1):
        add(
            f"| {i} | {motivo} | {d['peso']} | {d['cartas']} | {d['listas']} "
            f"| {', '.join(d['exemplos'])} |"
        )
    add("")
    add("### Por unsupported_pattern")
    add("")
    add(
        f"Fora da tabela: {r['sem_padrao']['cartas']} cartas (peso "
        f"{r['sem_padrao']['peso']}) sem `unsupported_pattern` gravado — sao layout "
        "e gatilho, que o compilador rejeita antes de isolar um trecho de texto. "
        "Elas contam no ranking por motivo acima."
    )
    add("")
    add("| # | unsupported_pattern | peso | cartas | listas | exemplos |")
    add("|---:|---|---:|---:|---:|---|")
    for i, (padrao, d) in enumerate(r["ranking_padrao"][:TOP_PADROES], 1):
        add(
            f"| {i} | `{padrao}` | {d['peso']} | {d['cartas']} | {d['listas']} "
            f"| {', '.join(d['exemplos'])} |"
        )
    add("")
    add("## 5. Nomes ausentes do catalogo")
    add("")
    add(
        "Quase sempre e grafia (face dupla usa ' // ', acento, apostrofo curvo). "
        "Ficam listados de proposito: esconder ausencia inflaria a cobertura."
    )
    add("")
    if r["ausentes"]:
        for nome in sorted(r["ausentes"]):
            add(f"- `{nome}` — {', '.join(sorted(r['ausentes'][nome]))}")
    else:
        add("- nenhum")
    add("")
    return "\n".join(L)


def imprimir(r: dict) -> None:
    pct = lambda a, b: (100.0 * a / b) if b else 0.0
    print("=" * 78)
    print("COBERTURA DE PRIORIDADE — o que o usuario realmente joga")
    print("=" * 78)
    print(
        f"catalogo inteiro: {r['jogaveis_catalogo']}/{r['total_catalogo']} "
        f"({pct(r['jogaveis_catalogo'], r['total_catalogo']):.1f}%)"
    )
    print()
    print(f"{'lista':<14}{'nomes':>7}{'no cat':>8}{'jogav':>7}{'%nomes':>9}{'%cat':>8}")
    for x in sorted(r["por_lista"], key=lambda x: -x["pct_do_total"]):
        print(
            f"{x['lista']:<14}{x['total']:>7}{x['no_catalogo']:>8}{x['jogaveis']:>7}"
            f"{x['pct_do_total']:>8.1f}%{x['pct_do_catalogo']:>7.1f}%"
        )
    print()
    print(
        f"CONSOLIDADO deduplicado: {r['dedup_jogaveis']}/{r['dedup_total']} "
        f"({pct(r['dedup_jogaveis'], r['dedup_total']):.1f}%) — "
        f"{len(r['bloqueadas'])} bloqueadas, {len(r['ausentes'])} ausentes"
    )
    print()
    print(f"--- TOP {TOP_CARTAS} CARTAS BLOQUEADAS (por nº de listas) ---")
    for i, nome in enumerate(r["top_cartas"][:TOP_CARTAS], 1):
        reg = r["registro"][nome]
        print(f"{i:>3}. [{r['peso'][nome]}x] {nome} — {limpar(reg['reason'])}")
    print()
    print("--- RANKING DE CAPACIDADE (peso = slots de deck destravados) ---")
    for i, (motivo, d) in enumerate(r["ranking_motivo"][:TOP_MOTIVOS], 1):
        print(
            f"{i:>3}. peso {d['peso']:>3} | {d['cartas']:>3} cartas | "
            f"{d['listas']:>2} listas | {motivo}"
        )
        print(f"       ex.: {', '.join(d['exemplos'])}")
    print()
    print(
        f"--- POR PADRAO (fora: {r['sem_padrao']['cartas']} cartas / peso "
        f"{r['sem_padrao']['peso']} sem pattern gravado, ver ranking por motivo) ---"
    )
    for i, (padrao, d) in enumerate(r["ranking_padrao"][:TOP_PADROES], 1):
        print(f"{i:>3}. peso {d['peso']:>3} | {d['cartas']:>3} cartas | {padrao}")
    print()
    print(f"--- {len(r['ausentes'])} NOMES AUSENTES DO CATALOGO ---")
    for nome in sorted(r["ausentes"]):
        print(f"  {nome}  ({', '.join(sorted(r['ausentes'][nome]))})")


def main() -> None:
    r = analisar()
    imprimir(r)
    SAIDA_MD.parent.mkdir(parents=True, exist_ok=True)
    SAIDA_MD.write_text(render(r), encoding="utf-8")
    print()
    print(f"markdown: {SAIDA_MD}")


if __name__ == "__main__":
    main()

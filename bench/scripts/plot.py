"""Draw the benchmark charts in docs/images from bench/results/summary.json.

    python bench/scripts/plot.py [summary.json] [out folder]

Writes 1_times_faster.png, 2_calibration_loop.png, 3_per_example.png,
4_agreement.png and summary.json (the numbers each chart shows). Fails when two
labels in a chart overlap.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import numpy as np
from matplotlib.ticker import FixedLocator, NullLocator
from plot_style import (
    ENGINE,
    INK,
    INK2,
    MF6_GREY,
    MUTED,
    SURFACE,
    figure,
    fmt_s,
    foot,
    legend,
    overlaps,
    save,
    style,
    tick_s,
    titles,
)

ROOT = Path(__file__).resolve().parents[2]
ORANGE = ENGINE["flors-rs"][1]


def machine_line(s: dict) -> str:
    m = s["machine"]
    first = min(v[0] for v in s["dates"].values())[:10]
    last = max(v[1] for v in s["dates"].values())[:10]
    when = first if first == last else f"{first} to {last}"
    return (
        f"{m['cpu']}, {m['logical_cpus']} logical CPUs, {m['memory_gib']} GiB RAM, "
        f"Windows 11; measured {when}; {len(s['repeats'])} repeats."
    )


def chart_steps(s: dict, out: Path) -> dict:
    """Times faster per step, min of the repeats."""
    st, imp = s["steps"], s["imports"]
    n = s["examples"]
    rows = [
        (
            "Import the package\n(fresh Python process)",
            imp["flopy"]["import_s"]["min"],
            imp["flors"]["import_s"]["min"],
        ),
        (
            f"Load {n} examples",
            st["load_s"]["flopy"]["min"],
            st["load_s"]["flors"]["min"],
        ),
        (
            f"Write {n} examples",
            st["write_s"]["flopy"]["min"],
            st["write_s"]["flors"]["min"],
        ),
        (
            "Read every output file",
            st["read_s"]["flopy"]["min"],
            st["read_s"]["flors"]["min"],
        ),
        (
            "Whole cycle: load, write,\nrun MODFLOW 6, read",
            st["cycle_s"]["flopy"]["min"],
            st["cycle_s"]["flors"]["min"],
        ),
        (
            "MODFLOW 6 runs\n(same program both sides)",
            st["mf6_s"]["flopy"]["min"],
            st["mf6_s"]["flors"]["min"],
        ),
    ]
    fig = figure(11, 6.8)
    titles(
        fig,
        "How many times faster flors is than FloPy, step by step",
        f"All {n} official MODFLOW 6 examples. Each bar: FloPy's time divided by flors' "
        "time, fastest of the repeats.",
    )
    ax = fig.add_axes([0.25, 0.2, 0.62, 0.64])
    style(ax)
    top = max(a / b for _, a, b in rows)
    shown = {}
    for i, (name, a, b) in enumerate(rows):
        x = a / b
        mf6 = i == len(rows) - 1
        ax.barh(i, x, height=0.5, color=MF6_GREY if mf6 else ORANGE)
        tail = "  not a gain: the same program" if mf6 else ""
        ax.text(
            x + top * 0.012,
            i,
            f"{x:.1f}x   ({fmt_s(b)} vs {fmt_s(a)}){tail}",
            va="center",
            fontsize=9.5,
            color=INK,
        )
        shown[name.replace("\n", " ")] = {"flopy_s": a, "flors_s": b, "times_faster": x}
    ax.axvline(1, color=INK2, linewidth=1.5, linestyle=(0, (6, 4)))
    ax.set_yticks(range(len(rows)))
    ax.set_yticklabels([r[0] for r in rows], color=INK, fontsize=9.5)
    ax.invert_yaxis()
    ax.set_xlim(0, top * 1.45)
    ax.set_xticks(ax.get_xticks())
    ax.set_xticklabels([f"{t:.0f}x" for t in ax.get_xticks()])
    ax.text(1, -0.55, " 1x = same speed", fontsize=8.5, color=INK2, va="center")
    foot(
        fig,
        "Times in brackets: flors, then FloPy, summed over the examples. Import: one "
        f"fresh start of the flors Python package, most of it numpy's "
        f"{fmt_s(imp['numpy']['import_s']['min'])}. Other rows: flors from Rust (cargo "
        "test --release), FloPy 3.12.0 from Python 3.12, four examples at a time on both "
        "sides. Read = decode every record and hash its values. " + machine_line(s),
    )
    check(fig, out / "1_times_faster.png")
    return shown


def chart_calib(s: dict, out: Path) -> dict:
    """Total time of the calibration loop per engine, MODFLOW 6's part in grey."""
    c = s["calibration"]
    order = ["flopy", "flors-py", "flors-rs", "mf6"]
    n = c["iterations"]
    fig = figure(11, 6.0)
    titles(
        fig,
        f"A calibration loop: change one value, write, run, read heads, {n} times",
        f"{c['example']}, fresh process each, start-up and imports included. Fastest of "
        "the repeats.",
    )
    legend(fig, [("Running MODFLOW 6 (launch it, wait for it)", MF6_GREY)])
    fig.text(
        0.37,
        0.839,
        "Coloured part: start, import, load, edit, write, read",
        fontsize=9.5,
        color=INK2,
        va="center",
    )
    ax = fig.add_axes([0.2, 0.22, 0.6, 0.53])
    style(ax)
    best = c["fastest"]
    top = max(best[e]["process_s"] for e in order)
    shown = {}
    for i, e in enumerate(order):
        total = best[e]["process_s"]
        run = best[e]["run_total_s"]

        ax.barh(i, run, height=0.5, color=MF6_GREY)
        ax.barh(i, total - run, left=run, height=0.5, color=ENGINE[e][1])
        share = run / total
        ax.text(
            total + top * 0.012,
            i,
            f"{fmt_s(total)}, {fmt_s(total / n)} per run, {share:.0%} in MODFLOW 6",
            va="center",
            fontsize=9.5,
            color=INK,
        )
        shown[e] = {
            "total_s": total,
            "per_iteration_s": total / n,
            "mf6_s": run,
            "mf6_share": share,
        }
    ax.set_yticks(range(len(order)))
    ax.set_yticklabels([ENGINE[e][0] for e in order], color=INK, fontsize=9.5)
    ax.invert_yaxis()
    ax.set_xlim(0, top * 1.55)
    ax.set_xlabel("seconds", color=INK2)
    foot(
        fig,
        "MODFLOW 6 alone: the same input run again and again, the floor for any "
        "tool. Coloured part of each bar: total minus the time spent running MODFLOW 6 "
        "(launching it and waiting). " + machine_line(s),
    )
    check(fig, out / "2_calibration_loop.png")
    return shown


def chart_examples(s: dict, out: Path) -> dict:
    """Load + write time per example, FloPy against flors, log scales."""
    pe = s["per_example"]
    names = sorted(pe)
    x = np.array([pe[e]["flopy"]["load_write_s"] for e in names])
    y = np.array([pe[e]["flors"]["load_write_s"] for e in names])
    fig = figure(9, 9.0)
    titles(
        fig,
        f"Load and write time of each of the {len(names)} examples",
        "One dot per example, fastest of the repeats. Below the grey line = flors "
        "faster.",
    )
    ax = fig.add_axes([0.13, 0.15, 0.8, 0.69])
    style(ax, "both")
    lo = 10 ** np.floor(np.log10(min(x.min(), y.min())))
    hi = 10 ** np.ceil(np.log10(max(x.max(), y.max())))
    for k, lab in ((1, "same time"), (10, "10x faster"), (100, "100x faster")):
        ax.plot(
            [lo, hi],
            [lo / k, hi / k],
            color=MUTED if k == 1 else INK2,
            linewidth=1.2 if k == 1 else 1.0,
            linestyle="-" if k == 1 else (0, (6, 4)),
            zorder=1,
        )
        at = hi / 3
        ax.text(
            at,
            at / k * 1.25,
            lab,
            fontsize=9,
            color=INK2,
            ha="right",
            rotation=45,
            rotation_mode="anchor",
        )
    ax.scatter(x, y, s=34, color=ORANGE, edgecolor="#fcfcfb", linewidth=1.2, zorder=3)
    ratio = x / y
    for i in sorted({int(np.argmax(ratio)), int(np.argmax(x))}):
        ax.annotate(
            f"{names[i]}, {ratio[i]:.0f}x",
            (x[i], y[i]),
            xytext=(-10, 0),
            textcoords="offset points",
            ha="right",
            va="center",
            fontsize=9,
            color=INK,
            bbox={"facecolor": SURFACE, "edgecolor": "none", "pad": 1.5},
            zorder=4,
        )
    ax.set_xscale("log")
    ax.set_yscale("log")
    ax.set_xlim(lo, hi)
    ax.set_ylim(lo, hi)
    ax.set_aspect("equal")
    ticks = [10.0**e for e in range(int(np.log10(lo)), int(np.log10(hi)) + 1)]
    for axis in (ax.xaxis, ax.yaxis):
        axis.set_major_locator(FixedLocator(ticks))
        axis.set_minor_locator(NullLocator())
    ax.set_xticklabels([tick_s(t) for t in ticks])
    ax.set_yticklabels([""] + [tick_s(t) for t in ticks[1:]])  # corner: x label only
    ax.tick_params(axis="both", pad=9)
    ax.set_xlabel("FloPy 3.12.0", color=INK2)
    ax.set_ylabel("flors (Rust)", color=INK2)
    ratio = x / y
    foot(
        fig,
        f"Per-example ratio: median {np.median(ratio):.1f}x, from {ratio.min():.1f}x "
        f"to {ratio.max():.0f}x. " + machine_line(s),
        120,
    )
    check(fig, out / "3_per_example.png")
    return {
        "median_ratio": float(np.median(ratio)),
        "min_ratio": float(ratio.min()),
        "max_ratio": float(ratio.max()),
        "examples": len(names),
    }


def counts(s: dict) -> dict:
    """The agreement counts every repeat's golden test printed; they must all agree."""
    pats = {
        "original": r"flors equals the original run bit for bit: (\d+) of (\d+) examples "
        r"\((\d+) of (\d+) files\)",
        "flopy": r"flors equals FloPy bit for bit: (\d+) of (\d+) examples \((\d+) of (\d+) "
        r"files, (\d+) of (\d+) series\)",
        "parity": r"input parity in (\d+) examples: (\d+) numbers exact, (\d+) equal after "
        r"FloPy's 8-decimal rounding, (\d+) differ",
    }
    found = {}
    for run, lines in s["golden_counts"].items():
        text = "\n".join(lines)
        got = {
            k: [int(v) for v in re.search(p, text).groups()] for k, p in pats.items()
        }
        if found and got != found:
            raise SystemExit(f"repeat {run} gave other counts: {got} against {found}")
        found = got
    return found


def chart_agreement(s: dict, out: Path) -> dict:
    """Four numbers: what was compared and how much of it was identical."""
    c = counts(s)
    o, f, p = c["original"], c["flopy"], c["parity"]
    tiles = [
        (f"{o[0]} of {o[1]}", "examples give output identical\nto MODFLOW 6's own run"),
        (f"{o[2]} of {o[3]}", "output files identical,\nbit for bit"),
        (f"{f[4]:,} of {f[5]:,}", "series identical to what\nFloPy's run gives"),
        (
            f"{p[1] / 1e6:.1f} million",
            f"input numbers flors loads from FloPy's\nwritten input equal the original ({p[3]} differ)",
        ),
    ]
    fig = figure(11, 5.4)
    titles(
        fig,
        "flors gives the same answers as MODFLOW 6 and FloPy",
        f"All {o[1]} official MODFLOW 6.8.2 examples: loaded, written and run by flors, "
        "compared with the original input's run and with FloPy 3.12.0.",
    )
    for i, (big, small) in enumerate(tiles):
        x0, y0 = 0.02 + (i % 2) * 0.49, 0.47 - (i // 2) * 0.36
        ax = fig.add_axes([x0, y0, 0.47, 0.31])
        ax.set_facecolor("#f3f2ef")
        ax.set_xticks([])
        ax.set_yticks([])
        for sp in ax.spines.values():
            sp.set_visible(False)
        ax.text(
            0.05,
            0.62,
            big,
            fontsize=26,
            fontweight="semibold",
            color=INK,
            transform=ax.transAxes,
            va="center",
        )
        ax.text(
            0.05,
            0.25,
            small,
            fontsize=10,
            color=INK2,
            transform=ax.transAxes,
            va="center",
        )
    foot(
        fig,
        "Counts printed by every repeat of cargo test --release --test golden "
        "(crates/flors/tests/golden.rs); all repeats gave the same counts. Largest "
        "difference in any value: 0. One input item has no partner: ex-gwe-geotherm sets "
        "output for periods 51 and 100 of 50, which FloPy does not write. "
        + machine_line(s),
    )
    check(fig, out / "4_agreement.png")
    return {"original": o, "flopy": f, "input_parity": p}


def check(fig, path: Path) -> None:
    bad = overlaps(fig)
    if bad:
        raise SystemExit(f"{path.name}: labels overlap: {bad}")
    save(fig, path)
    print(f"wrote {path}")


def main() -> int:
    src = (
        Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "bench/results/summary.json"
    )
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "docs/images"
    out.mkdir(parents=True, exist_ok=True)
    s = json.loads(src.read_text())
    shown = {
        "source": "bench/results/summary.json",
        "repeats": s["repeats"],
        "dates": s["dates"],
        "machine": s["machine"],
        "1_times_faster": chart_steps(s, out),
        "2_calibration_loop": chart_calib(s, out),
        "3_per_example": chart_examples(s, out),
        "4_agreement": chart_agreement(s, out),
    }
    (out / "summary.json").write_text(json.dumps(shown, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())

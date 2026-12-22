"""Shared look of the benchmark charts, after aquacrop-rs's bench/scripts/plot.py:
off-white surface, recessive grid, Poppins when installed, fixed engine colours.

Colours checked with the dataviz validator (blue, orange, green, all pairs, light
surface): colour-blind separation passes; green is below 3:1 contrast, so every
green mark also carries a text label.
"""

from __future__ import annotations

import os
import textwrap
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib import font_manager

FONT_DIRS = [os.environ.get("FLORS_FONT_DIR", ""), r"C:\Windows\Fonts"]
FONT_DIRS.append(str(Path.home() / "AppData/Local/Microsoft/Windows/Fonts"))
_fonts = [f for d in FONT_DIRS if d for f in Path(d).glob("Poppins-*.ttf")]
for f in _fonts:
    font_manager.fontManager.addfont(str(f))
plt.rcParams.update(
    {"font.family": "Poppins" if _fonts else "DejaVu Sans", "font.size": 10.5}
)

SURFACE, INK, INK2, MUTED, GRID = "#fcfcfb", "#0b0b0b", "#52514e", "#8a8984", "#e6e5e1"
MF6_GREY = "#b9b8b3"
ENGINE = {
    "flopy": ("FloPy 3.12.0 (Python)", "#2a78d6"),
    "flors-rs": ("flors from Rust", "#eb6834"),
    "flors-py": ("flors from Python", "#1baf7a"),
    "mf6": ("MODFLOW 6 alone", MF6_GREY),
}
DPI = 200


def fmt_s(s: float) -> str:
    """Seconds in plain words: 12 ms, 1.4 s, 2 min 05 s."""
    if s < 1:
        return f"{s * 1000:.0f} ms"
    if s < 10:
        return f"{s:.2f} s"
    if s < 100:
        return f"{s:.1f} s"
    if s < 600:
        return f"{s:.0f} s"
    return f"{int(s // 60)} min {s % 60:02.0f} s"


def figure(w: float, h: float):
    fig = plt.figure(figsize=(w, h), dpi=DPI, facecolor=SURFACE)
    return fig


def style(ax, grid_axis: str = "x") -> None:
    ax.set_facecolor(SURFACE)
    for s in ("top", "right", "left"):
        ax.spines[s].set_visible(False)
    ax.spines["bottom"].set_color(GRID)
    ax.tick_params(colors=INK2, length=0)
    ax.grid(axis=grid_axis, color=GRID, linewidth=0.8)
    ax.set_axisbelow(True)


def titles(fig, title: str, sub: str) -> None:
    """Title and subtitle at a fixed distance from the top, whatever the height."""
    h = fig.get_figheight()
    top = 1 - 0.24 / h
    fig.text(0.02, top, title, fontsize=15, fontweight="semibold", color=INK, va="top")
    fig.text(0.02, 1 - 0.66 / h, sub, fontsize=10, color=INK2, va="top")


def tick_s(s: float) -> str:
    """A round number of seconds for a log axis: 1 ms, 100 ms, 1 s, 1000 s."""
    return f"{s * 1000:.0f} ms" if s < 1 else f"{s:.0f} s"


def legend(fig, items: list[tuple[str, str]], y: float = 0.835) -> None:
    """Colour squares with names, left to right."""
    x = 0.02
    for name, colour in items:
        fig.patches.append(
            plt.Rectangle(
                (x, y - 0.008),
                0.012,
                0.024,
                transform=fig.transFigure,
                color=colour,
                figure=fig,
            )
        )
        fig.text(x + 0.018, y + 0.004, name, fontsize=9.5, color=INK2, va="center")
        x += 0.018 + 0.0066 * len(name) + 0.03


def foot(fig, text: str, width: int = 170) -> None:
    fig.text(
        0.02, 0.015, textwrap.fill(text, width), fontsize=8.5, color=MUTED, va="bottom"
    )


def save(fig, path: Path) -> None:
    fig.savefig(path, dpi=DPI, facecolor=SURFACE)
    plt.close(fig)


def overlaps(fig) -> list[tuple[str, str]]:
    """Pairs of visible texts whose boxes overlap once drawn; empty when none do."""
    from matplotlib.text import Text

    fig.canvas.draw()
    r = fig.canvas.get_renderer()
    texts = [t for t in fig.findobj(Text) if t.get_visible() and t.get_text().strip()]
    boxes = [(t.get_text(), t.get_window_extent(r)) for t in texts]
    return [
        (a, b)
        for i, (a, ba) in enumerate(boxes)
        for b, bb in boxes[i + 1 :]
        if ba.overlaps(bb)
    ]

"""Print the white paper to docs/flors-white-paper.pdf with headless Chrome, then check it.

Usage: python docs/white-paper/build.py [--chrome PATH]

The check prints the page count and the number of images, and fails if the text of the
PDF holds an em dash, an en dash or another dash character that the house rules forbid.
It needs PyMuPDF (fitz).
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

import fitz

HERE = Path(__file__).resolve().parent
SOURCE = HERE / "flors-white-paper.html"
OUTPUT = HERE.parent / "flors-white-paper.pdf"
CHROME = Path("C:/Program Files/Google/Chrome/Application/chrome.exe")
DASHES = {"\u2012", "\u2013", "\u2014", "\u2015", "\u2212"}


def print_pdf(chrome: Path) -> None:
    """Print SOURCE to OUTPUT; the page header and footer come from style.css."""
    subprocess.run(
        [
            str(chrome),
            "--headless",
            "--disable-gpu",
            "--no-pdf-header-footer",
            "--allow-file-access-from-files",
            f"--print-to-pdf={OUTPUT}",
            SOURCE.as_uri(),
        ],
        check=True,
        capture_output=True,
    )


def check_pdf() -> int:
    """Print page count, images and any forbidden dash; return the number of problems."""
    doc = fitz.open(OUTPUT)
    images = sum(len(page.get_images()) for page in doc)
    print(f"{OUTPUT.name}: {doc.page_count} pages, {images} images")
    problems = 0
    for number, page in enumerate(doc, start=1):
        text = page.get_text()
        found = sorted({f"U+{ord(c):04X}" for c in text if c in DASHES})
        if found:
            problems += 1
            print(f"page {number}: forbidden dash {', '.join(found)}")
    print(f"pages with a forbidden dash: {problems}")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chrome", type=Path, default=CHROME)
    args = parser.parse_args()
    print_pdf(args.chrome)
    return 1 if check_pdf() else 0


if __name__ == "__main__":
    sys.exit(main())

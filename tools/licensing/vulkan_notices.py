"""Skia builds its Vulkan support into the main archive, with no extra .lib."""
from pathlib import Path

from tools.licensing.common import Ledger

COPY = "crates/div-cli/src/licences/skia/LICENSE-vulkan"
REGISTRY_COPY = COPY + "-0.97.2"


def generated(ledger: Ledger, root: Path) -> dict[str, str]:
    # A smaller fixture ledger has no Vulkan entries.
    rows = {m.id: m for m in ledger.materials if m.id in {"M0026", "M0027", "M0028"}}
    if not rows:
        return {}
    if rows.keys() != {"M0026", "M0027", "M0028"}:
        raise ValueError("the two Skia builds need distinct header notices")
    return {
        COPY: combined((rows["M0026"], rows["M0027"]), root),
        REGISTRY_COPY: combined((rows["M0026"], rows["M0028"]), root),
    }


def combined(rows, root: Path) -> str:
    if {m.name for m in rows} != {"Vulkan Memory Allocator", "Vulkan headers in Skia"}:
        raise ValueError("the Vulkan notice needs both the allocator and the headers")
    parts = []
    for row in rows:
        body = (root / row.notice).read_text(encoding="utf-8").strip()
        if not body:
            raise ValueError(f"empty notice for {row.name}")
        parts.append(f"{row.name} {row.version} ({row.spdx})\n\n{body}")
    return "\n\n".join(parts) + "\n"


def for_demos(native, linked, root: Path) -> None:
    # Cargo already brings ash's licence files with its package.
    if any(name == "ash" for name, _ in linked):
        skia = next(c for c in native if c.name == "Skia")
        skia.texts.append(("LICENSE-vulkan", (root / COPY).read_text(encoding="utf-8")))

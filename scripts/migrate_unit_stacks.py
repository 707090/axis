#!/usr/bin/env python3
"""Migrate unit stack wire format from kind-discriminated to flat UnitStack + abilities."""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any


def migrate_stack(stack: dict[str, Any]) -> dict[str, Any]:
    kind = stack.pop("kind", None)
    if kind is None:
        abilities = stack.get("abilities")
        if abilities is None:
            stack["abilities"] = {}
        return stack

    if kind == "Generic":
        stack.setdefault("abilities", {})
        return stack

    if kind == "Carrier":
        cargo = stack.pop("cargo", [])
        stack["count"] = stack.get("count", 1)
        stack["abilities"] = {"cargo": cargo}
        return stack

    if kind == "Aircraft":
        inner = stack.pop("stack")
        stack["power"] = inner["power"]
        stack["unit"] = inner["unit"]
        stack["count"] = inner["count"]
        if "moved" in inner:
            stack["moved"] = inner["moved"]
        stack["abilities"] = {"fuel": stack.pop("fuel")}
        return stack

    raise ValueError(f"unknown stack kind: {kind}")


def migrate_value(value: Any) -> Any:
    if isinstance(value, dict):
        if "kind" in value:
            return migrate_stack(dict(value))
        if {"power", "unit", "count"}.issubset(value.keys()):
            value = dict(value)
            value.setdefault("abilities", {})
        return {key: migrate_value(item) for key, item in value.items()}
    if isinstance(value, list):
        return [migrate_value(item) for item in value]
    return value


def migrate_file(path: Path) -> None:
    data = json.loads(path.read_text())
    migrated = migrate_value(data)
    path.write_text(json.dumps(migrated, indent=2) + "\n")
    print(f"migrated {path}")


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    for name in ("aa_1942.json", "tiny.json"):
        migrate_file(root / "server" / "config" / name)
    return 0


if __name__ == "__main__":
    sys.exit(main())

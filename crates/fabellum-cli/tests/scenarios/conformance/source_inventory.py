# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Copyright 2026 Fabellum <syn.kolbasyn.06@gmail.com>
"""Inventory the SDK source without executing it or importing any games."""

import ast
import json
import sys
from pathlib import Path


def definitions(path: Path) -> dict:
    """Return Python declarations only, never evaluate defaults or decorators."""
    if not path.is_file():
        return {}
    return {
        node.name: node
        for node in ast.parse(path.read_bytes()).body
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef))
    }


def describe(node: ast.ClassDef | ast.FunctionDef | ast.AsyncFunctionDef) -> dict | str:
    """Record the declared shape separately from observable runtime behaviour."""
    if isinstance(node, ast.ClassDef):
        return {
            "class": {
                name: describe(method)
                for method in node.body
                if isinstance(method, (ast.FunctionDef, ast.AsyncFunctionDef))
                and (not (name := method.name).startswith("_") or name == "__init__")
            }
        }
    return ast.unparse(node.args)


def collect(root: Path) -> dict:
    """Follow explicit aliases and inventory both audio namespaces."""
    source = root / "renpy/exports/__init__.py"
    result = {}
    unresolved = []
    for node in ast.parse(source.read_bytes()).body:
        if not isinstance(node, ast.ImportFrom) or not (node.module or "").startswith(
            "renpy."
        ):
            continue
        targets = definitions(root.joinpath(*node.module.split(".")).with_suffix(".py"))
        for alias in node.names:
            name = alias.asname or alias.name
            if name.startswith("_"):
                continue
            if alias.name in targets:
                result[name] = describe(targets[alias.name])
            else:
                unresolved.append(name)
    for prefix, path in (
        ("", source),
        ("music.", root / "renpy/audio/music.py"),
        ("sound.", root / "renpy/audio/sound.py"),
    ):
        for name, node in definitions(path).items():
            if not name.startswith("_"):
                result[prefix + name] = describe(node)
    return {
        "declarations": result,
        "unresolved": sorted(set(unresolved) - result.keys()),
    }


if __name__ == "__main__":
    sys.stdout.write(
        json.dumps(
            collect(Path(sys.argv[1])), ensure_ascii=False, indent=2, sort_keys=True
        )
    )

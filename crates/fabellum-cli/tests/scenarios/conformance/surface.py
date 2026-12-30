# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Copyright 2026 Fabellum <syn.kolbasyn.06@gmail.com>
"""Run inside each trusted fixture, without invoking any SDK functions."""

import inspect
import json
from pathlib import Path


def describe(value: object) -> list | None:
    """Ignore addresses and annotations. Distinguish required and optional arguments."""
    try:
        parameters = inspect.signature(value).parameters.values()
    except (ValueError, TypeError):
        return None
    result = []
    for item in parameters:
        entry = {"name": item.name, "kind": item.kind.name}
        if item.default is not inspect.Parameter.empty:
            try:
                json.dumps(item.default, allow_nan=False)
            except (TypeError, ValueError):
                entry["default_type"] = type(item.default).__name__
            else:
                entry["default"] = item.default
        result.append(entry)
    return result


def surface(namespace: object) -> dict:
    """Only public functions and classes, including directly declared methods."""
    output = {}
    for name in sorted(dir(namespace)):
        if name.startswith("_"):
            continue
        value = getattr(namespace, name)
        if inspect.isclass(value):
            output[name] = {"class": describe(value)}
            for key, method in vars(value).items():
                if not key.startswith("_") and inspect.isroutine(method):
                    output[name + "." + key] = {"method": describe(method)}
        elif inspect.isroutine(value):
            output[name] = {"function": describe(value)}
    return output


def save_surface(namespace: object, destination: str) -> None:
    """Use a separate result file so UI text formatting cannot alter signatures."""
    Path(destination).write_text(
        json.dumps(surface(namespace), sort_keys=True), encoding="utf-8"
    )

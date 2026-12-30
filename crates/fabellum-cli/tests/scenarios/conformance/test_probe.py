# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Copyright 2026 Fabellum <syn.kolbasyn.06@gmail.com>
"""Self-tests for the reference driver and the independent source scanner."""

import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

import source_inventory
import surface
from case_report import report
from probe import driver as probe


def _equal(actual: object, expected: object) -> None:
    if actual != expected:
        message = f"expected {expected!r}, got {actual!r}"
        raise AssertionError(message)


class ObserverTests(unittest.TestCase):
    """Test instrumentation independently of either engine."""

    def test_driver(self) -> None:
        """Record choices, speaker names and unconsumed input."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "input.json").write_text(
                '{"choices":[1,0],"pixels":false}', encoding="utf-8"
            )
            probe.begin(
                root,
                SimpleNamespace(
                    version_tuple=(8, 6, 2, 0), run=lambda action: action()
                ),
            )
            probe.say("Kai", "Привет")
            items = [
                SimpleNamespace(caption=value, action=lambda v=value: v)
                for value in ("A", "B")
            ]
            _equal(probe.menu(items), "B")
            probe.say(None, "B")
            probe.finish()
            result = json.loads((root / "trace.json").read_text(encoding="utf-8"))
            _equal(result["remaining"], 1)
            _equal(result["stdout"], "Kai: Привет\n1. A\n2. B\n> B\n")
            _equal(result["version"], "8.6.2")

    def test_signatures(self) -> None:
        """Preserve parameter kinds and default values."""

        def sample(a: int, /, b: int | None = None, *, c: bool = False) -> None:
            del a, b, c
            raise AssertionError

        result = surface.surface(SimpleNamespace(_private=sample, action=sample))
        _equal(list(result), ["action"])
        shape = result["action"]["function"]
        _equal(shape[0], {"name": "a", "kind": "POSITIONAL_ONLY"})
        _equal(shape[1]["default"], None)
        _equal(shape[2], {"name": "c", "kind": "KEYWORD_ONLY", "default": False})

    def test_inventory(self) -> None:
        """Follow aliases without running the module."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            exports = root / "renpy/exports"
            exports.mkdir(parents=True)
            (exports / "__init__.py").write_text(
                "from renpy.impl import speak as say, other, Actor\n", encoding="utf-8"
            )
            (root / "renpy/impl.py").write_text(
                "raise AssertionError\ndef speak(who, *, color=None): pass\n"
                "class Actor:\n    def move(self, x): pass\n",
                encoding="utf-8",
            )
            data = source_inventory.collect(root)
            _equal(data["unresolved"], ["other"])
            _equal(data["declarations"]["say"], "who, *, color=None")
            _equal(data["declarations"]["Actor"]["class"]["move"], "self, x")

    def test_story_reentry(self) -> None:
        """A rollback may re-enter the wrapper after removing its redirect."""
        redirects = {"start": "fbl_reference_start", "other": "keep"}
        boundaries = []
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "input.json").write_text("{}", encoding="utf-8")
            probe.begin(
                root,
                SimpleNamespace(checkpoint=lambda: boundaries.append(dict(redirects))),
            )
            probe.enter_story(redirects)
            probe.enter_story(redirects)
        _equal(boundaries, [{"other": "keep"}, {"other": "keep"}])


class ReportTests(unittest.TestCase):
    """Distinguish SDK evidence from actual comparisons."""

    def test_sections(self) -> None:
        """A reference pass cannot cover a comparison, even on an aborted run."""
        case = "scenarios::conformance::control::route"
        other = "scenarios::conformance::pixels::scene"
        listing = f"{case}: test\n{other}: test"
        log = (
            f"=== SDK controls ===\ntest {case} ... ok\n"
            f"=== Scene comparison ===\ntest {other} ... FAILED\n"
        )
        _equal(report(listing, log, "compare")["not_run"], ["control::route"])
        _equal(report(listing, log, "sdk")["passed"], ["control::route"])
        _equal(report(listing, log, "compare")["failed"], ["pixels::scene"])

    def test_repeated_failure(self) -> None:
        """Keep failed attempts visible when a rerun passes."""
        case = "scenarios::conformance::api::menu"
        log = f"test {case} ... FAILED\ntest {case} ... ok"
        _equal(report(f"{case}: test", log, "candidate")["failed"], ["api::menu"])

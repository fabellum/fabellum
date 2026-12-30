# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Copyright 2026 Fabellum <syn.kolbasyn.06@gmail.com>
"""Observer for trusted Ren'Py fixtures. No project logic runs here."""

import json
from pathlib import Path


class Observer:
    """Keep the test driver's transcript and input outside rollback state."""

    def __init__(self) -> None:
        """Keep one transcript per session."""
        self.lines = []

    def begin(self, directory: str | Path, api: object) -> None:
        """Start one game in a fresh profile."""
        self.lines.clear()
        self.root = Path(directory)
        self.api = api
        self.settings = json.loads(
            (self.root / "input.json").read_text(encoding="utf-8")
        )

    def enter_story(self, redirects: dict[str, str]) -> None:
        """Keep early loads from rewinding past the observer into SDK startup."""
        redirects.pop("start", None)
        self.api.checkpoint()

    def say(self, who: str | None, what: str) -> None:
        """Read the rendered scene before dismissing the dialogue."""
        if self.settings["pixels"] and not self.api.screenshot(
            str(self.root / f"reference-{len(self.lines) + 1}.png")
        ):
            message = "SDK screenshot failed"
            raise RuntimeError(message)
        self.lines.append(f"{who}: {what}\n" if who else f"{what}\n")

    def menu(self, items: list) -> object:
        """Consume input only when the timer fires, never during prediction."""
        selected = items[self.settings["choices"].pop(0)]
        for number, item in enumerate(items, start=1):
            self.lines.append(f"{number}. {item.caption}\n")
        self.lines.append("> ")
        return self.api.run(selected.action)

    def finish(self) -> None:
        """Publish results only when the story has returned."""
        data = {
            "version": ".".join(map(str, self.api.version_tuple[:3])),
            "stdout": "".join(self.lines),
            "remaining": len(self.settings["choices"]),
            "complete": True,
        }
        (self.root / "trace.json").write_text(json.dumps(data), encoding="utf-8")


driver = Observer()

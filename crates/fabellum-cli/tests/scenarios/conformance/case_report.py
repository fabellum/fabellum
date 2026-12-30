# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: Copyright 2026 Fabellum <syn.kolbasyn.06@gmail.com>
"""Summarize differential libtest logs against the current test inventory."""

import argparse
import json
import re
import sys
from pathlib import Path

_CASE = r"scenarios::conformance::(\w+::\w+)"
_SECTIONS = {
    "SDK controls": "sdk",
    "SDK save, load and rollback": "sdk",
    "SDK reference cases": "sdk",
    "Scene comparison": "compare",
    "SDK vs Fabellum": "compare",
}


def report(listing: str, log: str, mode: str) -> dict[str, object]:
    """Count only completed tests in the requested run mode."""
    names = re.findall(rf"^{_CASE}: test$", listing, re.MULTILINE)
    if not names or len(set(names)) != len(names):
        message = "empty or duplicate conformance inventory"
        raise ValueError(message)
    results = dict.fromkeys(names, "not_run")
    active = not re.search(r"^=== .* ===$", log, re.MULTILINE)
    for line in log.splitlines():
        if section := re.fullmatch(r"=== (.*) ===", line):
            active = _SECTIONS.get(section[1]) == mode
        elif active and (
            match := re.fullmatch(rf"test {_CASE} \.\.\. (ok|FAILED)", line)
        ):
            name, outcome = match.groups()
            if name not in results:
                message = f"unknown test {name}"
                raise ValueError(message)
            if results[name] != "failed":
                results[name] = "passed" if outcome == "ok" else "failed"
    statuses = ("passed", "failed", "not_run")
    detail = {
        status: sorted(k for k, v in results.items() if v == status)
        for status in statuses
    }
    groups = sorted({key.split("::")[0] for key in names})
    return {
        "mode": mode,
        "total": len(names),
        "counts": {key: len(value) for key, value in detail.items()},
        "groups": {
            group: {
                key: sum(name.startswith(group + "::") for name in value)
                for key, value in detail.items()
            }
            for group in groups
        },
        **detail,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["sdk", "candidate", "compare"])
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    data = report(sys.stdin.read(), args.log.read_text(encoding="utf-8"), args.mode)
    sys.stdout.write(json.dumps(data, indent=2) + "\n")

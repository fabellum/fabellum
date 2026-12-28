# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
# One Linux /proc snapshot. Output tree RSS and largest rustc HWM in KiB.
# Read paths with getline so a disappearing PID does not abort the sample.
BEGIN {
    for (i = 1; i < ARGC; ++i) {
        path = ARGV[i]
        pid = ppid = name = ""
        rss = hwm = 0
        while ((getline < path) > 0) {
            if ($1 == "Name:") name = $2
            if ($1 == "Pid:") pid = $2
            if ($1 == "PPid:") ppid = $2
            if ($1 == "VmHWM:") hwm = $2
            if ($1 == "VmRSS:") { rss = $2; break }
        }
        close(path)
        if (pid != "") {
            parent[pid] = ppid
            resident[pid] = rss
            if (name == "rustc") compiler[pid] = hwm
        }
    }
    for (pid in parent) {
        ancestor = pid
        while (ancestor != root && ancestor in parent && seen[ancestor] != pid) {
            seen[ancestor] = pid
            ancestor = parent[ancestor]
        }
        if (ancestor != root) continue
        total += resident[pid]
        if (compiler[pid] + 0 > peak) peak = compiler[pid] + 0
    }
    print total + 0, peak + 0
    exit
}

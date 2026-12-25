#!/usr/bin/env python3
"""Runs a command and prints wall time and peak RSS of the child (Linux)."""
import resource, subprocess, sys, time
t0 = time.monotonic()
rc = subprocess.call(sys.argv[1:])
wall = time.monotonic() - t0
peak_kb = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
print(f"medida: exit={rc} wall={wall:.1f}s pico_rss={peak_kb/1024:.0f}MiB", file=sys.stderr)
sys.exit(rc)

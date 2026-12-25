#!/usr/bin/env python3
"""How many tests ran and failed in each module, from Gradle's reports."""
import glob
import re
import sys

failed = 0
for module in ("core", "protocol", "simphone", "server"):
    # The first two are QuitLock's, built here but read from its checkout.
    base = f"build/{module}" if module in ("core", "protocol") else f"{module}/build"
    counts = [0, 0, 0]
    for path in glob.glob(f"{base}/test-results/*/*.xml"):
        with open(path, encoding="utf-8") as report:
            m = re.search(r'tests="(\d+)" skipped="(\d+)" failures="(\d+)" errors="(\d+)"', report.read())
        counts = [counts[0] + int(m[1]), counts[1] + int(m[2]), counts[2] + int(m[3]) + int(m[4])]
    failed += counts[2]
    print(f"{module}: {counts[0]} ran, {counts[1]} skipped, {counts[2]} failed")
sys.exit(1 if failed else 0)

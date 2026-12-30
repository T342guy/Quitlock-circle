#!/usr/bin/env python3
"""Checks that links in the docs lead somewhere, and that the pages and headings the code names exist."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKIP = {"target", ".git", "node_modules"}
problems = []


def files(*suffixes):
    for path in ROOT.rglob("*"):
        if path.is_file() and not SKIP & set(path.relative_to(ROOT).parts) and (path.suffix in suffixes or path.name in suffixes):
            yield path


def headings(page):
    text = re.sub(r"```.*?```", "", page.read_text(), flags=re.S)
    return [h.strip() for h in re.findall(r"^#+ (.+)$", text, flags=re.M)]


def anchor(heading):
    return re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")


for page in files(".md"):
    for target in re.findall(r"\]\(([^)\s]+)\)", page.read_text()):
        if re.match(r"[a-z]+:", target):
            continue
        name, _, part = target.partition("#")
        to = (page.parent / name).resolve() if name else page
        if not to.exists():
            problems.append(f"{page.relative_to(ROOT)}: {target} is not there")
        elif part and part not in map(anchor, headings(to)):
            problems.append(f"{page.relative_to(ROOT)}: {target} has no such heading")

# As in: docs/protocol.md, "Signed messages". A page of QuitLock's is written with docs/src/ and is not ours to check.
CITED = re.compile(r'(?<![\w/])(docs/[\w-]+\.md|README\.md)(?:[`]?, \\?"([^"\\]+)\\?")?')
for source in files(".rs", ".js", ".md", ".toml", ".yml", ".yaml", ".css", ".service", ".example", ".container", ".pod", "Dockerfile"):
    for name, heading in CITED.findall(source.read_text()):
        page = ROOT / name
        if not page.exists():
            problems.append(f"{source.relative_to(ROOT)}: {name} is not there")
        elif heading and heading not in headings(page):
            problems.append(f"{source.relative_to(ROOT)}: {name} has no heading \"{heading}\"")

print("\n".join(problems) if problems else "Links and headings are right.")
sys.exit(1 if problems else 0)

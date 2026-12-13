#!/usr/bin/env python3
"""Write the licences of everything on the CDs that is not VenusOS's own.

usage: third_party_licenses.py <tcc source folder> <dotnet root, may be empty> <output file>

Run from the top of the repository, on Debian or Ubuntu. A missing licence text is an error, so
a release never goes out without one.
"""
import html.parser
import json
import pathlib
import subprocess
import sys

tcc, dotnet, out = pathlib.Path(sys.argv[1]), sys.argv[2], pathlib.Path(sys.argv[3])
MUSL = "x86_64-unknown-linux-musl"
# Each Cargo workspace and the target its programs are built for.
CRATES = {".": "x86_64-unknown-none", "examples/rust-no-std": "x86_64-unknown-none",
          "userland": MUSL, "examples/rust": MUSL, "examples/rust-wasm": "wasm32-wasip1"}
sections = []
printed = {}  # each licence text, without its spacing, and the section that has it


def add(title, *files, note=""):
    texts = []
    for f in files:
        text = pathlib.Path(f).read_text(encoding="utf-8", errors="replace").strip()
        first = printed.setdefault(" ".join(text.split()), title)
        texts.append(text if first == title else f"{pathlib.Path(f).name}: the same text as under {first}.")
    if not texts:
        sys.exit(f"no licence text for {title}")
    sections.append((title, "\n\n".join(([note] if note else []) + texts)))


def is_licence(f):
    return f.is_file() and f.name.upper().startswith(
        ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"))


def own_files(package):
    """Every licence file in a crate, also those of C sources it carries (QuickJS)."""
    return sorted(f for f in pathlib.Path(package["manifest_path"]).parent.rglob("*") if is_licence(f))


def licence_files(package, packages):
    """A crate's licence files; if it ships none, those of a crate from the same repository, or
    else of one under the same licence, or the standard text."""
    files = own_files(package)
    repo = (package["repository"] or "").split("/tree/")[0].removesuffix(".git")
    licence = package["license"] or ""
    for same in (lambda p: repo and (p["repository"] or "").startswith(repo),
                 lambda p: "LLVM" in licence and p["license"] == licence):
        for other in packages:
            if not files and same(other):
                files = own_files(other)
    if not files and "Apache-2.0" in licence and ("LLVM" not in licence or " OR " in licence):
        files = [pathlib.Path("/usr/share/common-licenses/Apache-2.0")]
    return files


class Text(html.parser.HTMLParser):
    """The text of an HTML page without its style sheet."""
    def __init__(self):
        super().__init__()
        self.parts, self.skip = [], False

    def handle_starttag(self, tag, attrs):
        self.skip = tag in ("style", "title")
        if tag in ("h1", "h2", "h3", "h4", "p", "div", "li", "summary", "pre", "br"):
            self.parts.append("\n")

    def handle_endtag(self, tag):
        self.skip = False

    def handle_data(self, data):
        if not self.skip and (data.strip() or "\n" not in data):
            self.parts.append(data)


add("GRUB (GPL 3 or later), the boot loader on the boot CD", "/usr/share/doc/grub-common/copyright",
    "/usr/share/common-licenses/GPL-3", note="Its source is in VenusOS-sources.tar.gz.")
add("TCC (LGPL 2.1), /apps/tcc.elf and /tcc on the boot CD", tcc / "COPYING",
    note="Its source is in VenusOS-sources.tar.gz; VenusOS's Makefile has the build commands.")
add("musl (MIT), the C library of the C and Rust programs", "/usr/share/doc/musl-dev/copyright")

font = pathlib.Path("kernel/src/drivers/display/font.rs").read_text(encoding="utf-8")
notice = [line[2:].strip() for line in font.splitlines() if line.startswith("//")]
sections.append(("Spleen (BSD 2-Clause), the font of the framebuffer console", "\n".join(notice)))

sysroot = pathlib.Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
page = Text()
page.feed((sysroot / "share/doc/rust/COPYRIGHT-library.html").read_text(encoding="utf-8"))
sections.append(("The Rust standard library (MIT or Apache 2.0)", "".join(page.parts).strip()))

if dotnet:
    add(".NET (MIT), /dotnet on the apps CD", pathlib.Path(dotnet) / "LICENSE.txt",
        pathlib.Path(dotnet) / "ThirdPartyNotices.txt")

crates = {}
for folder, target in CRATES.items():
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", target], cwd=folder))
    used = {node["id"] for node in meta["resolve"]["nodes"]}
    for p in meta["packages"]:
        if p["source"] and p["id"] in used:
            crates[p["name"], p["version"]] = p
for (name, version), p in sorted(crates.items()):
    add(f"{name} {version} ({p['license']})", *licence_files(p, crates.values()),
        note=f"By {', '.join(p['authors']) or 'its authors'}. {p['repository'] or ''}")

rule = "=" * 80
parts = ["Third-party software on the VenusOS CDs\n\nVenusOS itself is under the MIT licence "
         "(LICENSE). The CDs also carry the programs and\nlibraries below, each under its own "
         "licence.\n\n" + "\n".join(f"- {title}" for title, _ in sections)]
parts += [f"{rule}\n{title}\n{rule}\n\n{text}" for title, text in sections]
out.write_text("\n\n".join(parts) + "\n", encoding="utf-8")
print(f"{out}: {len(sections)} licences")

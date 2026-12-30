# SPDX-License-Identifier: MIT
"""OCCT's files that changed port patches touch, for check-root-compile.py
(mitcad#7334): vcpkg builds the port with the host's compiler, so an OCCT
handle that GCC 15 takes and GCC 13 refuses showed first in the Linux
release's own build of the port.

Which patches: those of third_party/vcpkg-ports/opencascade that differ from
the merge base (new, changed, taken away, or put into or out of
portfile.cmake's list); all of them with --all, when OCCT itself changed
(the port's version or archive) and when this check changed.

Which files: the source files such a patch names (as it is and as it was at
the merge base), and for a header the sources that include it. Only what the
build compiles: files their package's FILES.cmake lists, of the toolkits the
installed OCCT has.

The files are OCCT's archive from vcpkg's downloads with the whole patch
chain applied, kept in <build>/root-compile:

  occt-<hash>/src   the archive's sources, unpacked once, with
                    includes.json, what each of them includes
  port/src          the patched tree, whole: the files the patches touch,
                    written each run, and a link to every other one
  port/include      for every header a file that includes it at its place in
                    port/src, as OCCT's own build has them

Every source is compiled at its place in port/src. GCC looks for a quoted
include beside the file that names it first, so that a source no patch
touches gets the patched header beside it, and a patched one the untouched
files it names by a relative path (mitcad#7617, mitcad#7682). A file that only another
chain's run had is renamed to <name>.last-run, which nothing includes.

The definitions and flags are those the installed OCCT was built with.
Warnings do not count: OCCT's own code has them, and no build of the port
fails on one.
"""

import glob
import hashlib
import json
import os
import re
import shutil
import subprocess

PORT = "third_party/vcpkg-ports/opencascade"
SOURCES = (".cxx", ".cpp", ".c")
HEADERS = (".hxx", ".h", ".hpp", ".lxx", ".gxx", ".pxx")
# What a file of an earlier run is renamed to when it has no place in this one.
LAST_RUN = ".last-run"
# Headers that are a part of another one: a change of theirs is a change of it.
PARTS = (".lxx", ".gxx", ".pxx")
INCLUDE = re.compile(rb'^[ \t]*#[ \t]*include[ \t]*[<"](?:[^>"\n]*/)?([^>"/\n]+)[>"]', re.M)


class PortError(Exception):
    """The port's files cannot be laid out: a setup error of the check."""


def patch_list(portfile):
    """The patch files of a portfile.cmake's PATCHES, in their order."""
    block = re.search(r"^\s*PATCHES\s(.*?)\)", portfile, re.S | re.M)
    return re.findall(r"[\w.-]+\.patch", block.group(1)) if block else []


def archive(portfile, manifest):
    """OCCT's archive as vcpkg_from_github names it, and its SHA-512."""
    repo = re.search(r"^\s*REPO\s+(\S+)", portfile, re.M)
    sha = re.search(r"^\s*SHA512\s+([0-9a-fA-F]+)", portfile, re.M)
    version = re.search(r'"version"\s*:\s*"([^"]+)"', manifest)
    if not repo or not sha or not version:
        raise PortError(f"{PORT}: no REPO, SHA512 or version to find OCCT's archive by")
    name = f"{repo.group(1).replace('/', '-')}-V{version.group(1).replace('.', '_')}.tar.gz"
    return name, sha.group(1).lower()


def patched_files(patch):
    """The files under src/ that a patch's text changes, adds or takes away."""
    names = set()
    for old, new in re.findall(r"^diff --git a/(\S+) b/(\S+)", patch, re.M):
        names.update((old, new))
    for old, new in re.findall(r"^--- (?:a/)?(\S+)[^\n]*\n\+\+\+ (?:b/)?(\S+)", patch, re.M):
        names.update((old, new))
    return {name for name in names if name.startswith("src/")}


def number(patch):
    return patch.split("-", 1)[0]


def tree(top):
    """The files under src/ of a folder, by their paths in it, without OCCT's
    own tests and what earlier runs left."""
    found = set()
    for folder, folders, names in os.walk(os.path.join(top, "src")):
        if "GTests" in folders:
            folders.remove("GTests")
        place = os.path.relpath(folder, top)
        found.update(os.path.join(place, name) for name in names if not name.endswith(LAST_RUN))
    return found


def put_away(path):
    os.replace(path, path + LAST_RUN)


class Port:
    """The port of a checkout. `git` runs git there and returns its output,
    or None when it fails."""

    def __init__(self, checkout, build, git):
        self.checkout = checkout
        self.build = build
        self.git = git
        self.work = os.path.join(build, "root-compile")
        self.src = os.path.join(self.work, "port", "src")
        self.include = os.path.join(self.work, "port", "include")
        self.order = patch_list(self.read("portfile.cmake") or "")
        self.files = {}
        self.touched = set()
        self.base = None
        self.all_patches = None

    def read(self, name, commit=None):
        """A file of the port folder, in the working tree or at a commit;
        None when it is not there."""
        if commit:
            return self.git("show", f"{commit}:{PORT}/{name}")
        path = os.path.join(self.checkout, PORT, name)
        if not os.path.isfile(path):
            return None
        with open(path, encoding="utf-8", errors="replace") as handle:
            return handle.read()

    def changed(self, merge):
        """{patch: the files it touches} of the patches the change since
        `merge` touches, in the chain's order, and whether that is every
        patch because OCCT's archive changed."""
        listed = self.git("diff", "--name-only", "--no-renames", merge, "--", PORT) or ""
        listed += self.git("ls-files", "--others", "--exclude-standard", "--", PORT) or ""
        names = {os.path.basename(line) for line in listed.splitlines()}
        if not names:
            return {}, False
        portfile = self.read("portfile.cmake", merge) or ""
        if "portfile.cmake" in names or "vcpkg.json" in names:
            try:
                before = archive(portfile, self.read("vcpkg.json", merge) or "")
            except PortError:
                before = None
            if before != self.archive():
                return self.every(), True
        patches = {name for name in names if name.endswith(".patch")}
        patches |= set(patch_list(portfile)) ^ set(self.order)
        place = {name: index for index, name in enumerate(self.order)}
        chosen = {}
        for name in sorted(patches, key=lambda name: (place.get(name, len(place)), name)):
            chosen[name] = patched_files(self.read(name) or "") | patched_files(self.read(name, merge) or "")
        return chosen, False

    def every(self):
        """changed()'s {patch: files} for every patch of the port."""
        if self.all_patches is None:
            self.all_patches = {name: patched_files(self.read(name) or "") for name in self.order}
        return self.all_patches

    def archive(self):
        return archive(self.read("portfile.cmake") or "", self.read("vcpkg.json") or "")

    # ------------------------------------------------------------ the files

    def find_archive(self, name):
        places = [os.environ.get("VCPKG_DOWNLOADS")]
        cache = os.path.join(self.build, "CMakeCache.txt")
        if os.path.isfile(cache):
            with open(cache, encoding="utf-8", errors="replace") as handle:
                root = re.search(r"^Z_VCPKG_ROOT_DIR:\w+=(.+)$", handle.read(), re.M)
            if root:
                places.append(os.path.join(root.group(1), "downloads"))
        if os.environ.get("VCPKG_ROOT"):
            places.append(os.path.join(os.environ["VCPKG_ROOT"], "downloads"))
        places.append(os.path.expanduser("~/vcpkg/downloads"))
        places = [place for place in places if place]
        for place in places:
            if os.path.isfile(os.path.join(place, name)):
                return os.path.join(place, name)
        raise PortError(f"OCCT's archive {name} is not in vcpkg's downloads ({', '.join(places)}): "
                        "vcpkg downloads it when it builds the port, not when it restores the package")

    def unpack(self):
        """OCCT's sources as the archive has them, unpacked once."""
        name, sha = self.archive()
        folder = os.path.join(self.work, f"occt-{sha[:12]}")
        if os.path.isdir(folder):
            return folder
        path = self.find_archive(name)
        with open(path, "rb") as handle:
            digest = hashlib.sha512()
            for block in iter(lambda: handle.read(1 << 20), b""):
                digest.update(block)
        if digest.hexdigest() != sha:
            raise PortError(f"{path} is not the archive portfile.cmake names (its SHA-512 differs)")
        part = folder + ".part"
        os.makedirs(part, exist_ok=True)
        done = subprocess.run(["tar", "-xzf", path, "-C", part, "--strip-components=1", "--wildcards", "*/src/*"],
                              capture_output=True, text=True)
        if done.returncode != 0:
            raise PortError(f"{path} could not be unpacked: {done.stderr.strip()}")
        os.rename(part, folder)
        return folder

    def lay_out(self):
        """The patched tree and the headers' folder; self.files is then
        {path in OCCT: real path} of every file under src/ of OCCT's
        packages."""
        base = self.base = self.unpack()
        touched = self.touched = set().union(*self.every().values())
        root = os.path.dirname(self.src)
        os.makedirs(self.src, exist_ok=True)
        os.makedirs(self.include, exist_ok=True)
        archived = tree(base)
        for name in tree(root) - archived - touched:
            put_away(os.path.join(root, name))  # another chain's
        for folder in {os.path.dirname(name) for name in archived | touched}:
            os.makedirs(os.path.join(root, folder), exist_ok=True)
        for name in archived - touched:
            self.link(os.path.join(root, name), os.path.join(base, name))
        for name in touched:
            target = os.path.join(root, name)
            if os.path.isfile(os.path.join(base, name)):
                # Never written in place: it may be a link into the archive's
                # sources, from a chain that did not touch it.
                new = f"{target}.{os.getpid()}"
                shutil.copyfile(os.path.join(base, name), new)
                os.replace(new, target)
            elif os.path.lexists(target):
                # A file a patch adds, from the last run: git apply refuses
                # to write over it.
                put_away(target)
        if touched:
            # As vcpkg applies them, but in one call. The folder is in a git
            # checkout, where git apply would take the paths from its top.
            patches = [os.path.join(self.checkout, PORT, name) for name in self.order]
            env = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
            env["GIT_CEILING_DIRECTORIES"] = os.path.dirname(root)
            done = subprocess.run(["git", "apply", "--ignore-whitespace", "--whitespace=nowarn",
                                   "--include=src/*", *patches], cwd=root, env=env, capture_output=True, text=True)
            if done.returncode != 0:
                raise PortError(f"the port's patches do not apply to OCCT's sources:\n{done.stderr.strip()}")
        self.files = {path: os.path.join(root, path) for path in tree(root)}
        headers = {os.path.basename(path): real for path, real in self.files.items() if path.endswith(HEADERS)}
        for name in os.listdir(self.include):
            if name not in headers and not name.endswith(LAST_RUN):
                put_away(os.path.join(self.include, name))
        for name, real in headers.items():
            self.forward(os.path.join(self.include, name), real)

    def link(self, link, real):
        target = os.path.relpath(real, os.path.dirname(link))
        if os.path.islink(link) and os.readlink(link) == target:
            return
        new = f"{link}.{os.getpid()}"
        os.symlink(target, new)
        os.replace(new, link)

    def forward(self, header, real):
        """A header that includes the real one, whose own includes are then
        looked for beside the real one."""
        text = f'#include "{real}"\n'
        if os.path.isfile(header) and not os.path.islink(header):
            with open(header, encoding="utf-8") as handle:
                if handle.read() == text:
                    return
        new = f"{header}.{os.getpid()}"
        with open(new, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.replace(new, header)

    # ------------------------------------------------------------ what is compiled

    def installed(self):
        """The folder of the build's installed vcpkg packages with OCCT."""
        for config in sorted(glob.glob(os.path.join(
                self.build, "vcpkg_installed", "*", "share", "opencascade", "OpenCASCADEConfig.cmake"))):
            return os.path.dirname(os.path.dirname(os.path.dirname(config)))
        raise PortError(f"no installed OCCT under {self.build}/vcpkg_installed (configure the build first)")

    def compiled_sources(self, installed):
        """The sources the port's build compiles: {path: toolkit}."""
        with open(os.path.join(installed, "share", "opencascade", "OpenCASCADEConfig.cmake"),
                  encoding="utf-8") as handle:
            found = re.search(r"^set *\(OpenCASCADE_LIBRARIES ([^)\n]*)\)", handle.read(), re.M)
        if not found:
            raise PortError("the installed OCCT's CMake config names no toolkits")
        toolkits = set(found.group(1).split(";"))
        lists = {}
        sources = {}
        for path in self.files:
            # src/<module>/<toolkit>/<package>/<file>
            parts = path.split("/")
            if len(parts) != 5 or not path.endswith(SOURCES) or parts[2] not in toolkits:
                continue
            folder = os.path.dirname(path)
            if folder not in lists:
                listing = self.files.get(folder + "/FILES.cmake")
                lists[folder] = set()
                if listing:
                    with open(listing, encoding="utf-8", errors="replace") as handle:
                        lists[folder] = set(re.findall(r"[\w.+-]+", handle.read()))
            if parts[4] in lists[folder]:
                sources[path] = parts[2]
        return sources

    def includes(self):
        """{path: the names of the files it includes} of self.files. The
        archive's own files never change, so theirs are read once."""
        kept = os.path.join(self.base, "includes.json")
        known = {}
        if os.path.isfile(kept):
            with open(kept, encoding="utf-8") as handle:
                known = json.load(handle)
        found = {}
        fresh = False
        for path, real in self.files.items():
            if not path.endswith(SOURCES + HEADERS):
                continue
            ours = path not in self.touched
            if ours and path in known:
                found[path] = known[path]
                continue
            with open(real, "rb") as handle:
                found[path] = sorted({name.decode("utf-8", "replace") for name in INCLUDE.findall(handle.read())})
            if ours:
                known[path] = found[path]
                fresh = True
        if fresh:
            part = f"{kept}.{os.getpid()}"
            with open(part, "w", encoding="utf-8") as handle:
                json.dump(known, handle)
            os.replace(part, kept)
        return found

    def includers(self, headers, sources):
        """The sources that include one of the headers themselves. A header
        that is a part of another (.lxx, .gxx, .pxx) counts for that one, and
        one that only headers include for those."""
        users = {}
        for path, names in self.includes().items():
            if path in sources or path.endswith(HEADERS):
                for name in names:
                    users.setdefault(name, set()).add(path)
        found = set()
        for header in headers:
            seen = set()
            level = {header}
            while level:
                seen |= level
                above = set()
                hit = False
                for name in level:
                    for user in users.get(os.path.basename(name), ()):
                        if user in sources:
                            found.add(user)
                            hit = True
                        elif name.endswith(PARTS) or user.endswith(PARTS):
                            above.add(user)
                if not hit and not above:
                    for name in level:
                        above |= users.get(os.path.basename(name), set())
                level = above - seen
        return found

    def entries(self, chosen):
        """Compile entries, as compile_commands.json has them, of the chosen
        patches' files; each with "occt", its name in OCCT."""
        self.lay_out()
        installed = self.installed()
        sources = self.compiled_sources(installed)
        touched = set()
        for files in chosen.values():
            touched |= files
        selected = {path for path in touched if path in sources}
        headers = {path for path in touched if path.endswith(HEADERS)}
        if headers:
            selected |= self.includers(headers, sources)
        with open(os.path.join(installed, "share", "opencascade",
                               "OpenCASCADECompileDefinitionsAndFlags-release.cmake"), encoding="utf-8") as handle:
            text = handle.read()
        definitions = re.findall(r"COMPILE_DEFINITIONS \$<\$<CONFIG:Release>:([^>]+)>", text)
        flags = re.search(r'OpenCASCADE_CXX_FLAGS_RELEASE\s+"([^"]*)"', text)
        common = ["-fPIC", "-fexceptions", *(flags.group(1).split() if flags else []),
                  *(f"-D{name}" for name in definitions)]
        packages = os.path.join(installed, "include")
        folders = ["-I", self.include, "-isystem", packages,
                   # What OCCT's configure writes (Standard_Version.hxx).
                   "-idirafter", os.path.join(packages, "opencascade")]
        entries = []
        for path in sorted(selected):
            compiler = ["cc"] if path.endswith(".c") else ["c++", "-std=gnu++17"]
            real = self.files[path]
            entries.append({
                "directory": self.work, "file": real, "occt": path,
                "arguments": [*compiler, *common, f"-D{sources[path]}_EXPORTS", *folders, "-c", real],
            })
        return entries

# SPDX-License-Identifier: MIT
"""The packed size of a library's history (mitcad#4270).

MitCad keeps a fetched library as a bare clone and refuses one larger than
MAX_LIBRARY_SIZE (core/vcs/src/library/mod.rs, docs/libraries.md "Fetch
and update"). A clone holds every version, so each version adds what it
changed to every later Fetch: a library grows with its history, never
shrinks. make-parts-library.py measures, before it commits, the pack a
Fetch of the library would get with the new version (the clone's
branches and tags and the folder's files as they would be committed) and
the pack without it, reports both against the limit, warns while there is
room for fewer than WARN_VERSIONS more versions of the same growth, and
stops when the new version would be over the limit.

The limit is read from the Rust source, its one place; only git and the
standard library are needed.
"""

import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
LIMIT_SOURCE = os.path.join(HERE, "..", "..", "core", "vcs", "src", "library", "mod.rs")
# A warning while the room left takes fewer versions of this version's growth.
WARN_VERSIONS = 3
# ... or while less than this share of the limit is left.
WARN_SHARE = 0.1
# What a clone holds besides its pack: the pack's index (a header and a
# fan-out table, 28 bytes per object and two checksums) and the clone's
# small files (config, HEAD, packed refs), a few kB.
# The limit of MitCad versions released before mitcad#4270 raised it: a
# library past it is not updated there (their Fetch keeps the versions
# fetched before, `too_large`).
EARLIER_LIMIT = 200 << 20
INDEX_HEADER = 8 + 256 * 4 + 2 * 20
INDEX_PER_OBJECT = 28
CLONE_FILES = 16 << 10


class SizeError(Exception):
    """The size could not be measured (no git, no clone)."""


def limit(source=LIMIT_SOURCE):
    """MAX_LIBRARY_SIZE in bytes, from its definition in the Rust source
    (`pub const MAX_LIBRARY_SIZE: u64 = 500 << 20;`). Raises SizeError when
    it is not found there."""
    try:
        with open(source, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        raise SizeError(f"the library size limit could not be read ({e})") from e
    match = re.search(r"pub const MAX_LIBRARY_SIZE: u64 = (\d+)(?: << (\d+))?;", text)
    if match is None:
        raise SizeError(f"no MAX_LIBRARY_SIZE in {source}")
    return int(match.group(1)) << int(match.group(2) or 0)


def megabytes(size):
    """A size as the app's messages give it: MB of 2^20 bytes, one decimal."""
    return f"{size / (1 << 20):.1f} MB"


def _git(folder, arguments, env=None, stdin=None):
    try:
        result = subprocess.run(["git", "-C", folder] + arguments, capture_output=True, env=env, input=stdin)
    except OSError as e:
        raise SizeError(f"git could not be run ({e})") from e
    if result.returncode != 0:
        raise SizeError(f"git {' '.join(arguments[:2])} failed: "
                        f"{result.stderr.decode('utf-8', 'replace').strip()[-300:]}")
    return result.stdout


def _packed(folder, starts, env):
    """The bytes of the pack of everything reachable from `starts` (refs
    options and object names), as `git pack-objects` makes it for a
    fetch, plus its index and the clone's small files: (bytes, objects)."""
    if not starts:
        return 0, 0
    objects = _git(folder, ["rev-list", "--objects"] + starts, env)
    count = sum(1 for line in objects.splitlines() if line.strip())
    if count == 0:
        return 0, 0
    # Counted as it comes, not kept: the pack is as large as the library.
    with tempfile.TemporaryFile() as listing:
        listing.write(objects)
        listing.seek(0)
        try:
            process = subprocess.Popen(["git", "-C", folder, "pack-objects", "-q", "--stdout"], stdin=listing,
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
        except OSError as e:
            raise SizeError(f"git could not be run ({e})") from e
        size = 0
        while True:
            chunk = process.stdout.read(1 << 20)
            if not chunk:
                break
            size += len(chunk)
        error = process.stderr.read()
        if process.wait() != 0:
            raise SizeError(f"git pack-objects failed: {error.decode('utf-8', 'replace').strip()[-300:]}")
    return size + INDEX_HEADER + INDEX_PER_OBJECT * count + CLONE_FILES, count


def _refs(folder, env):
    """The branches and tags a Fetch gets, as rev-list options; none in a
    repository without them."""
    names = _git(folder, ["for-each-ref", "--format=%(refname)", "refs/heads", "refs/tags"], env)
    return ["--branches", "--tags"] if names.strip() else []


def measure(out, scratch):
    """The library's packed history in `out` (a git repository of its
    own): {"before": bytes of the branches' and tags' history, "after":
    with the folder's files as they would be committed}. The folder's
    objects are written into a temporary object folder in `scratch`, the
    clone's own objects only read. Raises SizeError."""
    if not os.path.isdir(os.path.join(out, ".git")):
        raise SizeError(f"{out} is no git repository of its own")
    git_dir = os.path.join(out, ".git")
    os.makedirs(scratch, exist_ok=True)
    cleanup_options = {"ignore_cleanup_errors": True} if sys.version_info >= (3, 10) else {}
    with tempfile.TemporaryDirectory(prefix="library-size-", dir=scratch, **cleanup_options) as work:
        objects = os.path.join(work, "objects")
        os.makedirs(objects)
        env = dict(os.environ)
        env.update({"GIT_INDEX_FILE": os.path.join(work, "index"), "GIT_OBJECT_DIRECTORY": objects,
                    "GIT_ALTERNATE_OBJECT_DIRECTORIES": os.path.join(git_dir, "objects"),
                    "GIT_DIR": git_dir, "GIT_WORK_TREE": out})
        starts = _refs(out, env)
        before, _ = _packed(out, starts, env)
        _git(out, ["add", "-A"], env)
        tree = _git(out, ["write-tree"], env).decode("ascii").strip()
        after, _ = _packed(out, starts + [tree], env)
    return {"before": before, "after": after}


def report(sizes, maximum, version):
    """What the generator says about the sizes of measure(): (lines,
    whether to warn, whether the version is over the limit)."""
    before, after = sizes["before"], sizes["after"]
    growth = max(0, after - before)
    room = maximum - after
    lines = [f"packed history with {version}: {megabytes(after)} of the {megabytes(maximum)} a fetched "
             f"library may have ({megabytes(before)} before it; {version} adds {megabytes(growth)})"]
    if room < 0:
        lines.append(f"error: with {version} the library is {megabytes(-room)} over the limit: a Fetch of it "
                     f"would be refused (too_large); keep unchanged files as they were, or raise "
                     f"MAX_LIBRARY_SIZE with its reason (docs/libraries.md)")
        return lines, True, True
    versions = room // growth if growth > 0 else None
    if versions is not None:
        lines.append(f"room left: {megabytes(room)}, {versions} more versions of the same growth")
    else:
        lines.append(f"room left: {megabytes(room)}")
    if EARLIER_LIMIT < maximum and after > EARLIER_LIMIT:
        lines.append(f"note: over the {megabytes(EARLIER_LIMIT)} of the MitCad versions before mitcad#4270: "
                     f"their Fetch keeps the versions fetched before")
    warn = room < WARN_SHARE * maximum or (versions is not None and versions < WARN_VERSIONS)
    if warn:
        lines.append(f"warning: the library is close to the limit: a next version adding as much would "
                     f"{'go over it' if versions == 0 else 'leave little room'}")
    return lines, warn, False

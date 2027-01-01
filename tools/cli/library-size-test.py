# SPDX-License-Identifier: MIT
"""The size of a library's history (mitcad#4270): the library generators
keep the files that did not change, and make-parts-library.py reports the
packed history against the limit of a fetched library.

- library_size.py: the limit read from MAX_LIBRARY_SIZE in the Rust source
  (and from a file of another value; none without it); the packed size of
  a clone's branches and tags, and with the folder's files as they would be
  committed (a new incompressible file of 100 kB adds about 100 kB), the
  clone left as it was (its status and objects); the report: no warning
  with room, a warning with room for fewer than three versions of the same
  growth, an error over the limit, a note past the 200 MB of the earlier
  MitCad versions; make-parts-library.py's step stops
  before it records anything when the version would be over the limit.
- library_keep.py, pictures: a picture with a few levels of noise keeps
  the library's bytes; one with a square of 16 pixels changed, one 4
  levels lighter everywhere (a colour's change), one of another size and
  a file that is no PNG image are written new.
- library_keep.py, designs (mitcad-cli): a design with a base feature (a
  block written to STEP and read back) whose body data differs from the
  library's only in the last bit of one number keeps the library's bytes,
  also one that differs in the file's own picture or has one where the
  library's has none; one renamed, and one with the body data of a longer block, are written
  new.

    python3 library-size-test.py --cli <mitcad-cli> --libraries <tools/libraries> --work <folder>
        [--git <git>]
"""

import argparse
import base64
import importlib.util
import json
import os
import random
import shutil
import struct
import subprocess
import sys
import zlib

FAILURES = []


def check(condition, message):
    if not condition:
        FAILURES.append(message)


def git(executable, folder, *arguments):
    result = subprocess.run([executable, "-C", folder, "-c", "user.name=Library Test",
                             "-c", "user.email=test@example.invalid"] + list(arguments),
                            capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(f"library size: git {' '.join(arguments)} failed:\n{result.stdout}{result.stderr}")
    return result.stdout.strip()


def load(libraries, name, file_name=None):
    spec = importlib.util.spec_from_file_location(name, os.path.join(libraries, file_name or f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def write_bytes(path, data):
    with open(path, "wb") as f:
        f.write(data)


def read_bytes(path):
    with open(path, "rb") as f:
        return f.read()


def objects(executable, clone):
    """The clone's objects, loose and packed, and its status."""
    counts = dict(line.split(": ", 1) for line in git(executable, clone, "count-objects", "-v").splitlines())
    return (counts.get("count"), counts.get("in-pack"), git(executable, clone, "status", "--porcelain"))


def test_size(args, libraries, work):
    size = load(libraries, "library_size")
    # The limit from the Rust source, its one place.
    limit = size.limit()
    check(limit > 0 and limit % (1 << 20) == 0, f"the limit read from the Rust source is {limit}")
    other = os.path.join(work, "mod.rs")
    with open(other, "w", encoding="utf-8") as f:
        f.write("/// A limit.\npub const MAX_LIBRARY_SIZE: u64 = 3 << 10;\n")
    check(size.limit(other) == 3 << 10, f"MAX_LIBRARY_SIZE = 3 << 10 read as {size.limit(other)}")
    with open(other, "w", encoding="utf-8") as f:
        f.write("pub const OTHER: u64 = 1;\n")
    try:
        size.limit(other)
        check(False, "a source without MAX_LIBRARY_SIZE gave a limit")
    except size.SizeError:
        pass

    # A clone of a published library: a tagged commit with 200 kB that do
    # not compress.
    clone = os.path.join(work, "parts")
    os.makedirs(clone)
    git(args.git, work, "init", "-q", "-b", "main", clone)
    rng = random.Random(4270)
    write_bytes(os.path.join(clone, "old.bin"), bytes(rng.getrandbits(8) for _ in range(200_000)))
    with open(os.path.join(clone, "README.md"), "w", encoding="utf-8") as f:
        f.write("# A published library\n")
    git(args.git, clone, "add", "-A")
    git(args.git, clone, "commit", "-q", "-m", "Library 1.0.0")
    git(args.git, clone, "tag", "-a", "v1.0.0", "-m", "Library 1.0.0")
    # The next version, not recorded: 100 kB more that do not compress.
    write_bytes(os.path.join(clone, "new.bin"), bytes(rng.getrandbits(8) for _ in range(100_000)))
    before = objects(args.git, clone)
    sizes = size.measure(clone, os.path.join(work, "scratch"))
    check(200_000 <= sizes["before"] <= 260_000, f"the published history measured {sizes['before']} bytes")
    growth = sizes["after"] - sizes["before"]
    check(100_000 <= growth <= 110_000, f"the new version's 100 kB measured {growth} bytes")
    check(objects(args.git, clone) == before, f"the measuring changed the clone: {before} -> "
                                              f"{objects(args.git, clone)}")

    # The report: room, little room, over.
    lines, warn, over = size.report(sizes, 100 << 20, "1.1.0")
    text = "\n".join(lines)
    check(not warn and not over, f"100 MB: a warning or over:\n{text}")
    check("packed history with 1.1.0:" in text and "of the 100.0 MB" in text and "1.1.0 adds 0.1 MB" in text,
          f"100 MB: the size line:\n{text}")
    lines, warn, over = size.report(sizes, sizes["after"] + 2 * growth, "1.1.0")
    text = "\n".join(lines)
    check(warn and not over and "warning:" in text and "2 more versions" in text,
          f"room for two more versions: no warning:\n{text}")
    lines, warn, over = size.report(sizes, sizes["after"] - 1, "1.1.0")
    text = "\n".join(lines)
    check(over and "error:" in text and "over the limit" in text, f"over the limit: no error:\n{text}")
    # Past the earlier versions' 200 MB, within 500 MB: a note, no warning.
    lines, warn, over = size.report({"before": 190 << 20, "after": 210 << 20}, 500 << 20, "2.14.0")
    text = "\n".join(lines)
    check(not warn and not over and "note: over the 200.0 MB" in text and "14 more versions" in text,
          f"past the earlier limit:\n{text}")

    # make-parts-library.py's step: over the limit it stops before the
    # commit, and the clone stays as it was.
    parts = load(libraries, "make_parts_library", "make-parts-library.py")
    head = git(args.git, clone, "rev-parse", "HEAD")
    parts.library_size.limit = lambda *_: sizes["after"] - 1
    try:
        parts.measure_size(clone, os.path.join(work, "scratch"), "1.1.0", True)
        check(False, "make-parts-library.py went on over the limit")
    except SystemExit as e:
        check("too large to fetch" in str(e) and "nothing was recorded" in str(e),
              f"make-parts-library.py's stop over the limit: {e}")
    check(git(args.git, clone, "rev-parse", "HEAD") == head, "a commit was made over the limit")
    check(objects(args.git, clone) == before, "the generator's measuring changed the clone")
    parts.library_size.limit = lambda *_: 100 << 20
    try:
        parts.measure_size(clone, os.path.join(work, "scratch"), "1.1.0", True)
    except SystemExit as e:
        check(False, f"make-parts-library.py stopped with room: {e}")


def gradient(previews, size, noise=0, patch=None, seed=1, shift=0):
    rng = random.Random(seed)
    rows = []
    for y in range(size):
        row = bytearray()
        for x in range(size):
            for c in range(3):
                value = 30 + (x * 150 // size) + c * 20 + (y * 30 // size) + shift
                if noise:
                    value += rng.randint(-noise, noise)
                if patch and patch[0] <= x < patch[0] + 4 and patch[1] <= y < patch[1] + 4:
                    value += 60
                row.append(max(0, min(255, value)))
        rows.append(bytes(row))
    return previews.write_png(size, size, rows, "test")


def test_pictures(libraries):
    previews = load(libraries, "library_previews")
    keep = load(libraries, "library_keep")
    old = gradient(previews, 256)
    noisy = gradient(previews, 256, noise=3, seed=2)
    changed = gradient(previews, 256, patch=(100, 120))
    shaded = gradient(previews, 256, shift=4)
    smaller = gradient(previews, 128)
    check(noisy != old, "the noisy picture is the same file")
    difference = keep.picture_difference(old, noisy)
    check(keep.same_picture(difference), f"a picture with noise of 3 levels differs by {difference}")
    picture, same = keep.keep_picture(old, noisy)
    check(same and picture == old, "a picture with noise did not keep the library's")
    picture, same = keep.keep_picture(old, changed)
    check(not same and picture == changed,
          f"a picture with 16 pixels changed kept the library's (difference "
          f"{keep.picture_difference(old, changed)})")
    picture, same = keep.keep_picture(old, shaded)
    check(not same and picture == shaded,
          f"a picture 4 levels lighter everywhere kept the library's (difference "
          f"{keep.picture_difference(old, shaded)})")
    picture, same = keep.keep_picture(old, smaller)
    check(not same and picture == smaller, "a picture of another size kept the library's")
    picture, same = keep.keep_picture(b"no picture", noisy)
    check(not same and picture == noisy, "a file that is no PNG image was kept")
    picture, same = keep.keep_picture(None, noisy)
    check(not same and picture == noisy, "a new picture was not written")
    check(keep.same_numbers({"v": 1.0, "c": [0.0, 2.0]}, {"v": 1.0 + 1e-12, "c": [1e-12, 2.0]}),
          "numbers 1e-12 apart are not the same")
    check(not keep.same_numbers({"v": 1.0}, {"v": 1.001}), "numbers 1e-3 apart are the same")
    check(not keep.same_numbers({"v": True}, {"v": 1}), "true and 1 are the same")


def make_block(cli, work, name, height):
    """A design whose base feature is a 10 x 20 x `height` block written to
    STEP and read back (its body stored as data)."""
    script = os.path.join(work, f"{name}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([
            {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 10, "width": 20, "height": height,
                                           "operation": "new_body"}},
            {"cmd": "export", "path": f"{name}.step"},
            {"cmd": "import_file", "path": f"{name}.step", "structure": "base", "wrap": False},
        ], f, indent=1)
    design = os.path.join(work, f"{name}.mitcad")
    result = subprocess.run([cli, "run", script, "--save", design], capture_output=True, text=True, cwd=work)
    if result.returncode != 0 or not os.path.isfile(design):
        sys.exit(f"library size: FAILED: the block {name} could not be made:\n{result.stdout}{result.stderr}")
    return design


def base_brep(document):
    for feature in document.get("features") or []:
        if feature.get("type") == "base":
            for body in feature.get("bodies") or []:
                if isinstance(body.get("brep"), dict) and "data" in body["brep"]:
                    return body
    return None


def with_data(document, data):
    """The design (JSON) with its base body's data replaced (bytes)."""
    copy = json.loads(json.dumps(document))
    brep = base_brep(copy)["brep"]
    brep["data"] = base64.b64encode(zlib.compress(data) if brep.get("compression") == "zlib" else data).decode()
    return (json.dumps(copy, indent=2) + "\n").encode("utf-8")


def nudged(data):
    """The body data with the last bit of one coordinate (30 mm, else 20 or
    10) changed; None when none is found."""
    for value in (30.0, 20.0, 10.0):
        for order, low in (("<d", 0), (">d", 7)):
            at = data.find(struct.pack(order, value))
            if at >= 0:
                out = bytearray(data)
                out[at + low] = out[at + low] + 1 if out[at + low] < 255 else out[at + low] - 1
                return bytes(out)
    return None


def test_designs(args, libraries, work):
    keep = load(libraries, "library_keep")
    scratch = os.path.join(work, "keep")
    os.makedirs(scratch)
    old_path = make_block(args.cli, work, "block", 30)
    old = read_bytes(old_path)
    document = json.loads(old.decode("utf-8"))
    body = base_brep(document)
    if body is None:
        check(False, "the block read back from STEP has no stored body data")
        return
    brep = body["brep"]
    raw = base64.b64decode(brep["data"])
    data = zlib.decompress(raw) if brep.get("compression") == "zlib" else raw
    changed = nudged(data)
    if changed is None:
        check(False, "no coordinate of the block found in its body data")
        return
    target = os.path.join(work, "library-block.mitcad")
    # The last bit of one number: the library's bytes kept.
    write_bytes(target, with_data(document, changed))
    check(keep.keep_design(args.cli, target, old, scratch), "a design differing in the last bit of a number "
                                                            "was not kept")
    check(read_bytes(target) == old, "the kept design is not the library's bytes")
    # The picture a save draws into the file: another one, and one the
    # library's file does not have.
    pictured = {"format": "png", "width": 1, "height": 1, "data": "AAAA"}
    bare = {key: value for key, value in document.items() if key != "preview"}
    for name, library in (("another", dict(bare, preview=dict(pictured, data="BBBB"))), ("a new", bare)):
        library = (json.dumps(library, indent=2) + "\n").encode("utf-8")
        write_bytes(target, (json.dumps(dict(bare, preview=pictured), indent=2) + "\n").encode("utf-8"))
        check(keep.keep_design(args.cli, target, library, scratch), f"a design with {name} picture of its own was "
                                                                    "not kept")
        check(read_bytes(target) == library, f"the design kept with {name} picture is not the library's bytes")
    # Renamed: written new.
    renamed = json.loads(json.dumps(document))
    base_brep(renamed)["name"] = "Another name"
    new = (json.dumps(renamed, indent=2) + "\n").encode("utf-8")
    write_bytes(target, new)
    check(not keep.keep_design(args.cli, target, old, scratch), "a renamed body kept the library's design")
    check(read_bytes(target) == new, "the renamed design was not written")
    # The body data of a longer block, the rest the same: written new.
    longer = json.loads(read_bytes(make_block(args.cli, work, "longer", 31)).decode("utf-8"))
    lbrep = base_brep(longer)["brep"]
    lraw = base64.b64decode(lbrep["data"])
    ldata = zlib.decompress(lraw) if lbrep.get("compression") == "zlib" else lraw
    new = with_data(document, ldata)
    write_bytes(target, new)
    check(not keep.keep_design(args.cli, target, old, scratch), "the longer block's body kept the library's design")
    check(read_bytes(target) == new, "the longer block's design was not written")
    print(f"library size: designs checked (body data of {len(data)} and {len(ldata)} bytes)")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True, help="mitcad-cli")
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True, help="a folder of the build tree (emptied first)")
    parser.add_argument("--git", default="git")
    args = parser.parse_args()
    libraries = os.path.abspath(args.libraries)
    work = os.path.abspath(args.work)
    args.cli = os.path.abspath(args.cli) if os.path.exists(args.cli) else args.cli

    def writable_again(function, path, _excinfo):
        os.chmod(path, 0o700)
        function(path)

    if os.path.exists(work):
        shutil.rmtree(work, onerror=writable_again)
    os.makedirs(work)
    # The user's and the system's git settings (signing, hooks) stay out.
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8") as f:
        f.write("")
    os.environ["GIT_CONFIG_GLOBAL"] = config
    os.environ["GIT_CONFIG_NOSYSTEM"] = "1"
    os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
    sys.path.insert(0, libraries)

    test_size(args, libraries, work)
    test_pictures(libraries)
    test_designs(args, libraries, work)
    if FAILURES:
        sys.exit("library size: FAILED:\n" + "\n".join(FAILURES))
    print("library size: ok")


if __name__ == "__main__":
    main()

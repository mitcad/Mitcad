#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The C++ files a change touches, compiled with the build root's GCC.

The Linux release builds in an Ubuntu 24.04 build root
(tools/dev-env/build-root.sh, docs/development.md "Linux on a newer
host"), whose GCC is older than a newer host's. Code the host's compiler
accepts can fail there: 0.53.0-rc1 and 0.54.0-rc1 failed on an OCCT handle
of a derived class copy-initialized or returned as a handle of its base,
which GCC 15 accepts and GCC 13 refuses (mitcad#1551). check-all's
root-compile step runs this script, so that such code fails the scoped
check before a merge rather than the release.

Each selected file is compiled with -fsyntax-only by the root's compiler,
inside the root (build-root.sh run), with the flags of the dev build's
compile_commands.json: the same tree, its generated headers and the
build's own dependencies, only the compiler and its system headers are the
root's. Include folders outside /usr, /etc and /var (vcpkg's packages in
the build folder, a Qt installation, the render prefix) are bound into
the root at their real paths. An error or a warning fails the file: the
release's build counts warnings as failures too.

Which files:
- by default the change's: the C and C++ files that differ from the merge
  base with the nearest of origin/dev, origin/features and origin/main
  (the fewest commits from HEAD; --base REF instead), committed or not,
  and that have compile commands; for a changed header, every source file
  whose dependencies (ninja -t deps) name it, or with --header-users one
  only as many of them as it takes for each changed header to be compiled
  once. A bundle check passes that: a bundle of ten branches changes some
  header nearly every file includes, so that about 1,800 files were compiled
  for some 50 changed ones (7 minutes), and in 31 of the 33 checks this
  step failed in its first month the file was one the change itself touched.
  The check machine's checks that carry every test category pass --all:
  the headers of the bundles before them are no change of theirs any more;
- with --all every source file under geometry/, core/cpp/ and app/ that
  has compile commands;
- OCCT's own files that changed port patches touch
  (third_party/vcpkg-ports/opencascade, mitcad#7334): they are in no
  compile_commands.json, since vcpkg builds the port, and
  tools/root_compile_port.py says how they are found and laid out. All
  patches' files with --all, when OCCT's version changed and when this
  check itself changed; none when no port patch did. There an error fails a
  file, a warning does not.

It runs only where it can tell something: MITCAD_LINUX_BUILD_ROOT names the
root (--root), the build's compiler is GCC, and newer than the root's.
Otherwise it says why and exits with 77, which check-all shows as a
skipped row; so it skips on machines without a build root, on Windows and
macOS, and inside the root itself, where the build's compiler is the
root's (the release's own check-all).

The compilers run on this machine at nice 19, so that they take what its
other work leaves free, and as many at once as default_jobs says
(mitcad#7560).

  check-root-compile.py [--build DIR] [--root DIR] [--home DIR] [--all]
      [--base REF] [--header-users all|one] [--jobs N] [--list]

Exit status: 0 every file compiled cleanly (or none was selected), 1 a
file failed, 2 a usage or setup error, 77 skipped.
"""

import argparse
import concurrent.futures
import glob
import json
import os
import re
import shlex
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import root_compile_port  # noqa: E402

SKIPPED = 77
SOURCE_SUFFIXES = (".c", ".cc", ".cpp", ".cxx")
HEADER_SUFFIXES = (".h", ".hh", ".hpp", ".hxx", ".inl", ".ipp", ".tpp")
# The folders --all compiles.
ALL_FOLDERS = ("geometry", "core/cpp", "app")
# The root's own folders: include paths there are the root's headers.
ROOT_FOLDERS = ("/usr/", "/etc/", "/var/")
# Flags that take a path, separately or attached.
PATH_FLAGS = ("-isystem", "-iquote", "-idirafter", "-include", "-imacros", "-I")
# A compiler's warning line, as check-all's build step counts them.
WARNING = re.compile(r"(^| )warning(\[[^]]*\])?: ")
CHECKOUT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# This check's own files: a change of theirs is tried on every port patch.
OWN_FILES = tuple(os.path.join(CHECKOUT, "tools", name)
                  for name in ("check-root-compile.py", "root_compile_port.py"))
BUILD_ROOT_SH = os.path.join(CHECKOUT, "tools", "dev-env", "build-root.sh")


def skip(reason):
    print(f"skipped: {reason}")
    sys.exit(SKIPPED)


def fail_setup(message):
    print(f"error: {message}", file=sys.stderr)
    sys.exit(2)


def git(*args):
    result = subprocess.run(["git", "-C", CHECKOUT, *args], capture_output=True, text=True,
                            encoding="utf-8", errors="replace")
    return result.stdout if result.returncode == 0 else None


def version_tuple(text):
    return tuple(int(part) for part in re.findall(r"\d+", text or ""))


def host_compiler(build):
    """The build's C++ compiler as CMake found it: (id, version)."""
    files = glob.glob(os.path.join(build, "CMakeFiles", "*", "CMakeCXXCompiler.cmake"))
    if not files:
        fail_setup(f"no CMakeCXXCompiler.cmake in {build}/CMakeFiles (configure the build first)")
    text = open(max(files, key=os.path.getmtime), encoding="utf-8").read()

    def value(name):
        found = re.search(rf'set\({name} "([^"]*)"\)', text)
        return found.group(1) if found else ""

    return value("CMAKE_CXX_COMPILER_ID"), value("CMAKE_CXX_COMPILER_VERSION")


def resolve_in_root(root, path):
    """A path of the root's file system, its symbolic links followed within
    the root (c++ -> /etc/alternatives/c++ -> /usr/bin/g++ -> g++-13)."""
    for _ in range(40):
        host_path = root + path
        if not os.path.islink(host_path):
            return path
        target = os.readlink(host_path)
        path = target if target.startswith("/") else os.path.normpath(
            os.path.join(os.path.dirname(path), target))
    return path


def root_major(root):
    """The root's default GCC's major version from its c++ link's name
    (g++-13), without running it; None when the name does not tell."""
    found = re.search(r"-(\d+)$", os.path.basename(resolve_in_root(root, "/usr/bin/c++")))
    return int(found.group(1)) if found else None


def clean_env():
    """The caller's environment less what build-root.sh would pass into the
    root (MITCAD_* and the build parallelism), which a compile does not
    need and which build-root.sh reports when it is outside the binds."""
    passed = ("CMAKE_BUILD_PARALLEL_LEVEL", "CARGO_BUILD_JOBS", "VCPKG_MAX_CONCURRENCY")
    return {name: value for name, value in os.environ.items()
            if not name.startswith("MITCAD_") and name not in passed}


def positive(text):
    """The number of a variable's text; None when it names none above 0."""
    return int(text) if text and text.isdecimal() and int(text) > 0 else None


def default_jobs():
    """The compilers at once without --jobs: the machine's threads divided by
    the checks that may test there at once (MITCAD_TEST_SLOTS, 2 unless set),
    or CMAKE_BUILD_PARALLEL_LEVEL when it is less. That variable alone counts
    a distributed build's compilers on other machines too, and these all run
    here: two checks with 32 each on 32 threads kept the test queue from
    answering (mitcad#7560)."""
    share = max(1, (os.cpu_count() or 2) // (positive(os.environ.get("MITCAD_TEST_SLOTS")) or 2))
    return min(share, positive(os.environ.get("CMAKE_BUILD_PARALLEL_LEVEL")) or share)


def in_root(root, home, binds, command, cwd):
    args = ["bash", BUILD_ROOT_SH, "run"]
    for folder in binds:
        args += ["--bind", folder]
    args += [root, home, *command]
    return subprocess.run(args, cwd=cwd, capture_output=True, text=True, env=clean_env())


def change_base(base):
    """The merge base the change is measured from: --base, else that with
    the nearest of origin/dev, origin/features and origin/main."""
    if base:
        merge = git("merge-base", base, "HEAD")
        if merge is None:
            fail_setup(f"no merge base of {base} and HEAD")
        return merge.strip(), base
    best = None
    for ref in ("origin/dev", "origin/features", "origin/main"):
        merge = git("merge-base", ref, "HEAD")
        if merge is None:
            continue
        merge = merge.strip()
        count = int((git("rev-list", "--count", f"{merge}..HEAD") or "0").strip() or 0)
        if best is None or count < best[0]:
            best = (count, merge, ref)
    if best is None:
        return None, None
    return best[1], best[2]


def changed_paths(merge):
    """The absolute paths of the files the change touches: committed since
    the merge base, changed in the working tree, and new untracked ones."""
    names = set()
    for args in (("diff", "--name-only", merge, "HEAD"), ("diff", "--name-only", "HEAD"),
                 ("ls-files", "--others", "--exclude-standard")):
        names.update(line for line in (git(*args) or "").splitlines() if line)
    return {os.path.join(CHECKOUT, name) for name in names
            if os.path.exists(os.path.join(CHECKOUT, name))}


def entry_argv(entry):
    if "arguments" in entry:
        return list(entry["arguments"])
    return shlex.split(entry["command"])


def entry_output(entry):
    if "output" in entry:
        return entry["output"]
    argv = entry_argv(entry)
    for index, arg in enumerate(argv[:-1]):
        if arg == "-o":
            return argv[index + 1]
    return None


def header_users(build, headers, entries):
    """[(entry, {header, ...}), ...]: the compile entries whose objects
    depend on some of the headers, with those, from ninja's dependency log
    (ninja -t deps); None when it cannot be read."""
    result = subprocess.run(["ninja", "-C", build, "-t", "deps"], capture_output=True, text=True)
    if result.returncode != 0:
        return None
    by_output = {}
    for entry in entries:
        output = entry_output(entry)
        if output:
            by_output[os.path.normpath(os.path.join(entry["directory"], output))] = entry
    users = []
    current = None
    for line in result.stdout.splitlines():
        # An entry's block: "<object>: #deps ...", its indented dependencies.
        if not line:
            current = None
        elif not line[0].isspace():
            current = by_output.get(os.path.normpath(os.path.join(build, line.split(":", 1)[0])))
            if current is not None:
                users.append((current, set()))
        elif current is not None:
            dependency = os.path.normpath(os.path.join(build, line.strip()))
            if dependency in headers:
                users[-1][1].add(dependency)
    return [(entry, named) for entry, named in users if named]


def one_user_each(users, sources):
    """The entries of users that compile each header once: none for a header
    that one of the changed sources includes, then always the entry with the
    most headers still open (the first by path of equals)."""
    left = set().union(*(named for _, named in users)) if users else set()
    for entry, named in users:
        if entry["file"] in sources:
            left -= named
    chosen = []
    while left:
        entry, named = min(users, key=lambda user: (-len(user[1] & left), user[0]["file"]))
        chosen.append(entry)
        left -= named
    return chosen


def root_command(entry):
    """The entry's command for the root: its compiler (the root's cc or c++,
    without a compiler cache in front), -fsyntax-only instead of an
    object, and include paths outside the root's own folders at their real
    paths; with the folders to bind for them."""
    argv = entry_argv(entry)
    while argv and os.path.basename(argv[0]) in ("ccache", "sccache"):
        argv = argv[1:]
    name = os.path.basename(argv[0])
    compiler = "cc" if re.search(r"(^|-)(gcc|cc)(-\d+)?$", name) else "c++"
    command = [compiler, "-fsyntax-only"]
    folders = set()

    def outside(path):
        if not os.path.isabs(path) or path.startswith(ROOT_FOLDERS):
            return path
        real = os.path.realpath(path)
        folder = real if os.path.isdir(real) else os.path.dirname(real)
        if os.path.isdir(folder):
            folders.add(folder)
        return real

    args = argv[1:]
    index = 0
    while index < len(args):
        arg = args[index]
        index += 1
        if arg == "-o" and index < len(args):
            index += 1
            continue
        if arg in ("-MD", "-MMD"):
            continue
        if arg in ("-MF", "-MT", "-MQ") and index < len(args):
            index += 1
            continue
        if arg in PATH_FLAGS and index < len(args):
            command += [arg, outside(args[index])]
            index += 1
            continue
        flag = next((flag for flag in PATH_FLAGS if arg.startswith(flag) and len(arg) > len(flag)), None)
        if flag:
            command.append(flag + outside(arg[len(flag):]))
            continue
        command.append(arg)
    return command, folders


def shown(entry):
    """A file as the log names it: by its place in the checkout, OCCT's by
    its place there."""
    return f"OCCT {entry['occt']}" if "occt" in entry else os.path.relpath(entry["file"], CHECKOUT)


def collapse(folders):
    """The folders less those inside another one of them."""
    kept = []
    for folder in sorted(folders):
        if not any(folder == other or folder.startswith(other + "/") for other in kept):
            kept.append(folder)
    return kept


def port_entries(port, chosen, why):
    """The compile entries of the OCCT files the chosen port patches touch,
    after a line for each patch with the files it changes."""
    if not chosen:
        print("OCCT: no port patch changed, none of its files is compiled")
        return []
    try:
        entries = port.entries(chosen)
    except root_compile_port.PortError as error:
        fail_setup(str(error))
    compiled = {entry["occt"] for entry in entries}
    print(f"OCCT: {why}, {len(chosen)} patches; the files each changes "
          "(+ compiled, others through the sources that include them or not part of the build):")
    for name, files in chosen.items():
        listed = " ".join(("+" if path in compiled else "") + os.path.basename(path) for path in sorted(files))
        print(f"  port patch {root_compile_port.number(name)}: {listed or 'no source of OCCT'}")
    return entries


def own_test_passes(root, build):
    """Whether this check, with the root's GCC, fails a small port whose
    patch copy-initializes a handle of a base from a derived one, and passes
    one whose unpatched sources need a patched header: its own test, run when
    OCCT's files were compiled, so that their passing says something. True too
    where the test is not there (its own checkouts)."""
    test = os.path.join(CHECKOUT, "tools", "test_check_root_compile.py")
    if not os.path.isfile(test):
        return True
    env = {**os.environ, "MITCAD_LINUX_BUILD_ROOT": root, "ROOT_COMPILE_BUILD": build,
           "ROOT_COMPILE_WORK": os.path.join(build, "root-compile", "self-test")}
    result = subprocess.run([sys.executable, test, "BuildRootGcc"], stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True, env=env)
    if result.returncode != 0:
        print("---- tools/test_check_root_compile.py BuildRootGcc")
        print(result.stdout.strip())
        return False
    print("ok: a port patch that copies a derived handle into one of its base is refused, "
          "and an unpatched source is compiled with the patched headers (the check's own test)")
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--build", default=os.path.join(CHECKOUT, "build", "dev"))
    parser.add_argument("--root", default=os.environ.get("MITCAD_LINUX_BUILD_ROOT", ""))
    parser.add_argument("--home", help="the root's home folder (default: <build>/root-compile/home)")
    parser.add_argument("--all", action="store_true", help="every source file of " + ", ".join(ALL_FOLDERS))
    parser.add_argument("--base", help="measure the change from the merge base with this ref")
    parser.add_argument("--header-users", choices=("all", "one"), default="all",
                        help="for the changed headers, every source file that includes one (default), "
                             "or only so many that each header is compiled once")
    parser.add_argument("--jobs", type=int, default=default_jobs(),
                        help="compilers at once (default: this machine's threads divided by the checks that may "
                             "test at once, at most CMAKE_BUILD_PARALLEL_LEVEL)")
    parser.add_argument("--list", action="store_true", help="list the files and compile nothing")
    options = parser.parse_args()
    build = os.path.realpath(options.build)

    # Where it can tell something.
    if not options.root:
        skip("no build root (MITCAD_LINUX_BUILD_ROOT is not set; docs/development.md, The check script)")
    root = os.path.realpath(options.root)
    if not os.access(os.path.join(root, "usr", "bin", "apt-get"), os.X_OK):
        skip(f"no build root at {options.root} (MITCAD_LINUX_BUILD_ROOT)")
    compile_commands = os.path.join(build, "compile_commands.json")
    if not os.path.isfile(compile_commands):
        fail_setup(f"no {compile_commands} (configure and build first)")
    compiler_id, host_version = host_compiler(build)
    if compiler_id != "GNU":
        skip(f"the build's compiler is {compiler_id or 'unknown'} {host_version}, not GCC")
    major = root_major(root)
    if major is not None and version_tuple(host_version)[:1] <= (major,):
        skip(f"the build's compiler, GCC {host_version}, is not newer than the build root's GCC {major}")
    if shutil.which("bwrap") is None:
        skip("bwrap (bubblewrap), which enters the build root, is not installed")
    home = os.path.realpath(options.home or os.path.join(build, "root-compile", "home"))
    os.makedirs(home, exist_ok=True)
    asked = in_root(root, home, [], ["c++", "-dumpfullversion"], home)
    if asked.returncode != 0:
        print(f"the build root {root} does not run its compiler:", asked.stderr.strip(), sep="\n")
        return 1
    root_version = asked.stdout.strip()
    if version_tuple(host_version) <= version_tuple(root_version):
        skip(f"the build's compiler, GCC {host_version}, is not newer than the build root's GCC {root_version}")

    # The files.
    entries = json.load(open(compile_commands, encoding="utf-8"))
    port = root_compile_port.Port(CHECKOUT, build, git)
    for entry in entries:
        entry["file"] = os.path.normpath(os.path.join(entry["directory"], entry["file"]))
    if options.all:
        folders = tuple(os.path.join(CHECKOUT, folder) + "/" for folder in ALL_FOLDERS)
        selected = [entry for entry in entries if entry["file"].startswith(folders)]
        what = "every source file of " + ", ".join(f"{folder}/" for folder in ALL_FOLDERS)
        chosen, why = port.every(), "every port patch (--all)"
    else:
        merge, ref = change_base(options.base)
        if merge is None:
            skip("no merge base with origin/dev, origin/features or origin/main to measure the change from")
        changed = changed_paths(merge)
        sources = {path for path in changed if path.endswith(SOURCE_SUFFIXES)}
        headers = {path for path in changed if path.endswith(HEADER_SUFFIXES)}
        selected = [entry for entry in entries if entry["file"] in sources]
        what = f"the change's C and C++ files since the merge base with {ref} ({merge[:10]})"
        if headers:
            users = header_users(build, headers, entries)
            if users is None:
                print(f"note: ninja -t deps could not be read in {build}: "
                      f"the sources that include the {len(headers)} changed headers are not compiled")
            elif options.header_users == "one":
                chosen = one_user_each(users, sources)
                selected += chosen
                what += (f", with {len(chosen)} of the {len({entry['file'] for entry, _ in users} - sources)} other sources "
                         f"that include its {len(headers)} changed headers, each header at least once "
                         "(the checks of every test category compile every file)")
            else:
                selected += [entry for entry, _ in users]
                what += f", with the sources that include its {len(headers)} changed headers"
        chosen, new_occt = port.changed(merge)
        why = "OCCT's archive changed" if new_occt else "changed port patches"
        if changed.intersection(OWN_FILES):
            chosen, why = port.every(), "every port patch, since this check changed"
    unique = {}
    for entry in selected:
        unique.setdefault(entry["file"], entry)
    selected = [unique[path] for path in sorted(unique)]
    own = len(selected)
    selected += port_entries(port, chosen, why)
    print(f"compiling {own} files and {len(selected) - own} of OCCT's with the build root's GCC {root_version} "
          f"(the build's is GCC {host_version}), -fsyntax-only, {options.jobs} at once: {what}")
    if options.list:
        for entry in selected:
            print("  " + shown(entry))
        return 0
    if not selected:
        print("nothing to compile")
        return 0

    # The compiles, each in the root with its folders bound, at the lowest
    # priority: they and this check's own test inherit it.
    os.nice(19)

    def compile_one(entry):
        command, folders = root_command(entry)
        folders.update({os.path.realpath(CHECKOUT), build, os.path.realpath(entry["directory"])})
        result = in_root(root, home, collapse(folders), command, entry["directory"])
        output = (result.stdout + result.stderr).strip()
        warns = "occt" not in entry and any(WARNING.search(line) for line in output.splitlines())
        return entry, result.returncode, warns, output

    failed = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, options.jobs)) as pool:
        for entry, status, warns, output in pool.map(compile_one, selected):
            name = shown(entry)
            if status != 0 or warns:
                failed.append(name)
                verdict = "errors" if status != 0 else "warnings"
                lines = output.splitlines()
                print(f"---- {name}: {verdict} with GCC {root_version}")
                if "occt" in entry:
                    print("changed by port patches: " + (" ".join(
                        root_compile_port.number(patch) for patch, files in port.every().items()
                        if entry["occt"] in files) or "none (it includes a changed header)"))
                print("\n".join(lines[:60]))
                if len(lines) > 60:
                    print(f"... ({len(lines) - 60} more lines)")
    if failed:
        print(f"FAILED: {len(failed)} of {len(selected)} files with the build root's GCC {root_version}: "
              + ", ".join(failed))
        return 1
    if len(selected) > own and not own_test_passes(root, build):
        print("FAILED: the check's own test with the build root's GCC")
        return 1
    print(f"ok: {own} files and {len(selected) - own} of OCCT's compile cleanly with the build root's GCC {root_version}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Modeled Threads in the parts library of every size (mitcad#7715).

The library is the one that cli.library_every_size made
(tools/libraries/make-fastener-library.py) and handed over as an archive. For
every component with rows and a cosmetic thread, its smallest, a middle and
its largest row (by diameter, then by length) are placed with their threads
modeled: `insert_component` says that no thread stays cosmetic. A library
whose rows change the shank while its thread keeps the default row's size
fails here with the rows named, each with its thread and what the model says
of it modeled. A design whose threads are of the table's sizes (the tapping
screws) has one for each diameter of its rows. Only the washers have no
thread. Each component's time is printed.

The library, its cache and the designs go to the folder the test runner made
for this test alone (TMPDIR, `mitcad-test-...`: on the machine the test runs
on, removed after it), else to --work.

  python3 library-every-size-threads-test.py --cli <mitcad-cli> --library <mitcad-parts.tar>
          --work <folder> [--jobs N]
"""

import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import time

import test_time_scale

VERSION = "v1.0.0"


def fail(message):
    sys.exit(f"library threads of every size: FAILED: {message}")


def own_folder(work):
    own = os.path.normpath(os.environ.get("TMPDIR") or ".")
    if os.path.basename(own).startswith("mitcad-test-") and os.path.isdir(own):
        return os.path.join(own, "library-every-size-threads")
    return work


def millimetres(text):
    """A row's value: `5 mm`, `0.25 in`, `1 in / 13`."""
    found = re.fullmatch(r"([0-9.]+) (mm|in)(?: / ([0-9]+))?", text)
    if not found:
        raise ValueError(f"a row's value {text!r}")
    return float(found[1]) * (25.4 if found[2] == "in" else 1.0) / float(found[3] or 1)


def three_rows(rows):
    """The names of the smallest, a middle and the largest row."""
    order = sorted(rows, key=lambda row: (millimetres(row["values"]["d"]), millimetres(row["values"].get("L", "0 mm")),
                                          row["name"]))
    return list(dict.fromkeys(order[at]["name"] for at in (0, len(order) // 2, -1)))


def sizes_without_thread(rows, threads):
    """The diameters of the rows that no thread of the design has, where its
    threads are of the table's sizes (`ST3.5x1.3`) and follow no parameter."""
    sizes = [thread["thread"] for thread in threads]
    if any(size.get("standard") == "custom" for size in sizes):
        return []
    majors = {float(re.search(r"[0-9.]+", size["designation"])[0]) for size in sizes}
    return sorted({millimetres(row["values"]["d"]) for row in rows} - majors)


class Runner:
    def __init__(self, cli, library, work):
        self.cli, self.library, self.work = os.path.abspath(cli), library, work

    def call(self, name, steps, *arguments):
        script = os.path.join(self.work, f"{name}.json")
        with open(script, "w", encoding="utf-8", newline="\n") as f:
            json.dump(steps, f, indent=1)
        return subprocess.run([self.cli, "run", script, *arguments], cwd=self.work, capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=test_time_scale.limit(90), check=False)

    def why(self, component, design, threads, row):
        """What the design's report says of its threads in the row once they
        are modeled: those left out there are suppressed."""
        steps = [{"cmd": "apply_configuration", "name": row}]
        for thread in threads:
            definition = {key: value for key, value in thread.items()
                          if key not in ("uid", "name", "suppressed", "suppressed_when")}
            steps.append({"cmd": "edit_feature", "uid": thread["uid"], "def": dict(definition, modeled=True)})
        done = self.call(f"{component['id']}-why", steps, "--open", design, "--json")
        try:
            timeline = json.loads(done.stdout).get("timeline") or {}
        except ValueError:
            return f"{done.stdout[-1000:]}{done.stderr[-1000:]}"
        made = timeline.get("features") if isinstance(timeline, dict) else timeline
        sizes = {thread["uid"]: thread["thread"].get("designation", "the row's size") for thread in threads}
        return "; ".join(f"{feature.get('name')} ({sizes[feature['uid']]}) modeled: {feature.get('status')}, "
                         f"{feature.get('error')}, {feature.get('warnings')}"
                         for feature in made or [] if feature.get("uid") in sizes)

    def component(self, component):
        """A component of the manifest: whether it has a thread, the rows
        placed, and what is wrong."""
        cid, started = component["id"], time.monotonic()
        design = os.path.join(self.library, component["path"])
        with open(design, encoding="utf-8") as f:
            stored = json.load(f)
        threads = [feature for feature in stored["features"]
                   if feature["type"] == "thread" and not feature.get("modeled")]
        rows = (stored.get("configurations") or {}).get("rows") or []
        if not threads or not rows:
            return cid, bool(threads), [], []
        wrong = [f"{cid}: no thread of its own for the diameter {size:g} mm"
                 for size in sizes_without_thread(rows, threads)]
        names = three_rows(rows)
        library = {"id": "mitcad-parts", "url": self.library.replace("\\", "/"), "rev": VERSION, "component": cid}
        steps = [{"cmd": "insert_component", "library": dict(library, config=name), "modeled_threads": True}
                 for name in names]
        answers = os.path.join(self.work, f"{cid}-answers.json")
        done = self.call(cid, steps, "--answers", answers)
        if done.returncode != 0:
            return cid, True, names, wrong + [f"{cid} ({done.returncode}):\n{done.stdout[-2000:]}{done.stderr[-2000:]}"]
        with open(answers, encoding="utf-8") as f:
            told = json.load(f)
        for name, answer in zip(names, told):
            if answer.get("cosmetic_threads") != 0:
                wrong.append(f"{cid} {name}: {answer.get('cosmetic_threads')} threads stay cosmetic: "
                             f"{self.why(component, design, threads, name)}")
        print(f"{time.monotonic() - started:5.1f} s  {cid}: {', '.join(names)}", flush=True)
        return cid, True, names, wrong


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--library", required=True, help="the archive of cli.library_every_size")
    parser.add_argument("--work", required=True)
    parser.add_argument("--jobs", type=int, default=1)
    args = parser.parse_args()
    archive = os.path.abspath(args.library)
    work = own_folder(os.path.abspath(args.work))

    # git's objects are read-only on Windows.
    def writable_again(function, path, _excinfo):
        os.chmod(path, 0o700)
        function(path)

    if os.path.exists(work):
        shutil.rmtree(work, onerror=writable_again)
    os.makedirs(work)
    with tarfile.open(archive) as made:
        made.extractall(work, **({"filter": "data"} if hasattr(tarfile, "data_filter") else {}))
    library = os.path.join(work, "mitcad-parts")
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8") as f:
        f.write("")
    os.environ.update(GIT_CONFIG_GLOBAL=config, GIT_CONFIG_NOSYSTEM="1",
                      MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"))
    fetched = subprocess.run([os.path.abspath(args.cli), "library", "fetch", library.replace("\\", "/")], cwd=work,
                             capture_output=True, text=True, encoding="utf-8", errors="replace",
                             timeout=test_time_scale.limit(60), check=False)
    if fetched.returncode != 0:
        fail(f"library fetch ({fetched.returncode}):\n{fetched.stdout}{fetched.stderr}")
    with open(os.path.join(library, "mitcad-library.json"), encoding="utf-8") as f:
        components = json.load(f)["components"]
    run = Runner(args.cli, library, work)
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = list(pool.map(run.component, components))
    wrong = [line for _, _, _, lines in results for line in lines]
    if wrong:
        fail("\n".join(wrong))
    washers = sorted(c["id"] for c in components if c["category"] == "washers")
    plain = sorted(cid for cid, threaded, _, _ in results if not threaded)
    if plain != washers:
        fail(f"the components without a thread are {plain}, not the washers {washers}")
    placed = sum(len(names) for _, _, names, _ in results)
    if not placed:
        fail("no component has rows")
    print(f"library threads of every size: passed, {placed} rows of {len(components) - len(plain)} components modeled")
    return 0


if __name__ == "__main__":
    sys.exit(main())

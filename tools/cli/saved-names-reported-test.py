# SPDX-License-Identifier: MIT
"""The names of the reported designs that a join's merge of faces can lose
(W-768): every design under MITCAD_MITCAD_REPORTED (never committed) with a join,
a combine or a pattern before a feature that names a face, an edge or a vertex
of a body is opened and evaluated by the real kernel, and no such name may be
lost or fit two places.

A join makes one face of those of its bodies that lie in one surface. A design
saved while the kernel could not, names what they were before
(docs/architecture.md, "Topological naming").

For each lost name: the report's folder, the design's content id, the feature,
the name, what of the body before that feature lies between the same faces
whatever their piece numbers, and after which features those faces were others.
A name lost for a reason of its own is in KNOWN, by the design's id and the
feature. Names found again as what they were before a join are counted.

Not judged, but said: a name of a feature that is in error itself, and a feature
in error for another reason (its report has its own test), such as B-rep data
that did not come with the report; each reason once for a design, with how many
more of its features say the same. Never printed: a name that somebody gave a
design, a feature or a part of one, which can hold a person's (Told).

The designs are divided by their folders into parts, each a test of its own that
opens AT_ONCE side by side; those that take long are in ALONE, and the last parts
have one of them each. The script has no clock of its own: how long a design takes
by the clock depends on what else the computer does (W-814). ctest's TIMEOUT stops
a part; the test runner leaves the wait for a processor out of it and runs a
stopped part once more alone. Every TELL seconds the designs still open are
printed with how far they are, so a stopped part's output names them.

  python3 saved-names-reported-test.py --cli <mitcad-cli> --work <folder> --part 1 --parts 24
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
import zipfile
import zlib

from reported_designs import _candidates, content_id, untimed

SKIP = "saved names reported: skipped"
AT_ONCE = 4
TELL = 10.0  # seconds between two reports of the designs still open
FITTING = 12  # places printed per name
NAMES = 3  # names worked out per feature that lost one
OTHERS = 12  # other reasons of features in error printed per design

# Lost for a reason of its own: (design's id, feature): the reason.
KNOWN = {}
# Designs that need a part of their own: their id, and the report's folder.
ALONE = {
    "a3584218": "cloud-2820",
    "be5fba0a": "cloud-2381",
    "1528a551": "github-2131",
    "435a9879": "cloud-1971",
    "92c814d2": "cloud-2223",
    "34cebc7f": "cloud-2249",
    "62150003": "cloud-1324",
    "c5ae922d": "cloud-1541",
}
# Designs opened with the kernel's trace of a boolean's steps, for the step one is
# stuck in to be said (cloud-2820's last feature did not end in 110 s, W-843).
STEPS = {"a3584218"}
# Designs that take longer than a part has: their id, and what opens them.
SLOW = {
    "b4acd9d4": "cli.twice_wrapped_ring_reported.open",
}

JOINS = re.compile(r'"operation": "join"|"type": "(?:combine|[a-z_]*pattern|mirror)"')
NAMED = re.compile(r'[EV]\{F\d+:|"F\d+:[a-z]')
# What a lost name and one that fits several places are told with: core.model's
# words (renamed.rs, face_refs.rs, features/mod.rs, a sketch's and a path's), and
# the kernel's own (require_edge, face_geometry, vertex_point, a vertex chamfer),
# which come as they are where the name's faces are all there.
LOST = re.compile(r"has no (?:face|edge|vertex) |has no such (?:face|edge|vertex)|is ambiguous after |"
                  r"(?:face|edge|vertex) .* no longer exists| is gone: its faces |"
                  r"(?:face|edge|vertex)(?: [^ ;]+)? does not exist at this point|"
                  r"edge is no longer on its body|"
                  r"; (?:add|name one with) #k|the name means \d+ |"
                  r"(?:names|stands for|is now) (?:several|\d+) (?:face|edge|vert)")
# (A notice's words, notice.rs found_pieces_text: how many, never the names, which are its places.)
AGAIN = re.compile(r"\b(an?|\d+) (?:faces?|edges?|vertex|vertices) found again after an earlier change joined ", re.IGNORECASE)
BODY = re.compile(r"\bF\d+\.b\d+\b")
MAKER = re.compile(r"\b(F\d+):")
STEP = re.compile(r"^boolean-trace(?:-step)?: .*$", re.MULTILINE)
EVALUATED = re.compile(r"^Timing evaluate (\S+) .*: (started|[0-9.]+ ms)$", re.MULTILINE)


class Told:
    """A design's messages without the names somebody gave in it: a feature's as
    its uid, any other as "..."."""

    def __init__(self, stored):
        self.names = {}
        self._collect(stored)
        known = sorted((n for n in self.names if len(n) > 1), key=len, reverse=True)
        self.any = re.compile(r"(?<!\w)(?:" + "|".join(map(re.escape, known)) + r")(?!\w)") if known else None

    def _collect(self, value):
        if isinstance(value, dict):
            name = value.get("name")
            if isinstance(name, str) and name.strip():
                uid = value.get("uid")
                self.names.setdefault(name, uid if isinstance(uid, str) else "...")
            for inner in value.values():
                self._collect(inner)
        elif isinstance(value, list):
            for inner in value:
                self._collect(inner)

    def __call__(self, text):
        return self.any.sub(lambda m: self.names[m.group(0)], text) if self.any else text


def names_in(text):
    """The names of faces, edges and vertices in a message, each once."""
    found = []
    at = 0
    while True:
        start = re.compile(r"[EV]\{F\d+:|\bF\d+:[a-z]").search(text, at)
        if not start:
            return found
        depth, end = 0, start.start()
        while end < len(text):
            c = text[end]
            if c in "{([":
                depth += 1
            elif c in "})]":
                if depth == 0:
                    break
                depth -= 1
            elif depth == 0 and c in " ,;:\"'" and text[start.start():end].find(":") >= 0:
                break
            end += 1
        name = text[start.start():end]
        if name not in found:
            found.append(name)
        at = max(end, start.end())


def plain(name):
    return re.sub(r"#\d+", "", name)


def wording(text):
    """A message without its names, ids and numbers: what it says of any design."""
    for name in names_in(text):
        text = text.replace(name, "...")
    return re.sub(r"\b(?:F\d+(?:\.b\d+)?|[0-9a-f]{16,}|\d[\d.,]*)", "...", text)


def faces_of(name):
    """The faces of an edge's or a vertex's name, without piece numbers."""
    if name[:2] not in ("E{", "V{"):
        return {plain(name)}
    inside, faces, depth, start = plain(name)[2:-1], set(), 0, 0
    for i, c in enumerate(inside + "|"):
        if c in "{([":
            depth += 1
        elif c in "})]":
            depth -= 1
        elif c == "|" and depth == 0:
            faces.add(inside[start:i])
            start = i + 1
    return faces


def merges_before_names(design):
    """Whether a feature names a place of a body after one that joins."""
    joined = False
    for f in design.get("features") or []:
        text = json.dumps(f)
        if joined and NAMED.search(text):
            return True
        joined = joined or bool(JOINS.search(text))
    return False


def bring_store(folder, found, work):
    """Copies the project's store (`.mitcad/`) that came with the design `found`
    (its name by reported_designs) into `work`, beside the design."""
    store = os.path.join(work, ".mitcad")
    shutil.rmtree(store, ignore_errors=True)
    file, _, inner = found.partition("/")
    if not inner:
        if os.path.isdir(os.path.join(folder, ".mitcad")):
            shutil.copytree(os.path.join(folder, ".mitcad"), store)
        return
    path = os.path.join(folder, file)
    if file.lower().endswith(".zip"):
        with zipfile.ZipFile(path) as z:
            take_store([i.filename for i in z.infolist() if not i.is_dir()], z.read, inner, work, store)
    else:
        with tarfile.open(path, "r:gz") as t:
            members = {m.name: m for m in t.getmembers() if m.isfile()}
            take_store(list(members), lambda name: t.extractfile(members[name]).read(), inner, work, store)


def take_store(names, read, design, work, store):
    """The store in an archive: that of the nearest folder above the design."""
    above = design.rpartition("/")[0]
    while True:
        start = f"{above}/" if above else ""
        own = [n for n in names if n.startswith(start + ".mitcad/")]
        if own or not above:
            break
        above = above.rpartition("/")[0]
    for name in own:
        target = os.path.normpath(os.path.join(work, name[len(start):]))
        if target.startswith(store + os.sep):  # (Never outside it, whatever the archive says.)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with open(target, "wb") as out:
                out.write(read(name))


def answers_of(cli, work, case, design, steps):
    script, answers = (os.path.join(work, f"{case}-{end}.json") for end in ("script", "answers"))
    log = os.path.join(work, f"{case}-log.txt")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f)
    # (No timeout: ctest's TIMEOUT stops a part, see above.)
    with open(log, "wb") as f:
        done = subprocess.run([cli, "run", script, "--open", design, "--answers", answers],
                              stdout=subprocess.DEVNULL, stderr=f, check=False,
                              env=dict(os.environ, MITCAD_LOG_TIMING="1",
                                       **({"MITCAD_BOOLEAN_TRACE": "steps"} if os.path.basename(work) in STEPS else {})))
    if done.returncode != 0:
        raise RuntimeError(f"mitcad-cli ended with {done.returncode}: {untimed(logged(log))[-400:]}")
    with open(answers, encoding="utf-8") as f:
        return json.load(f)


def logged(log):
    try:
        with open(log, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def progress(log, features):
    """How far the evaluation of a design's `features` has come, from the log it
    writes, with the last step of the kernel's booleans where they are traced."""
    took, at = {}, None
    said = logged(log)
    for uid, what in EVALUATED.findall(said):
        at = uid if what == "started" else None
        if what != "started":
            took[uid] = took.get(uid, 0.0) + float(what.split()[0]) / 1000.0
    slowest = ", ".join(f"{uid} {s:.1f} s" for uid, s in sorted(took.items(), key=lambda i: -i[1])[:4])
    kind = next((f" ({f.get('type')})" for f in features if f.get("uid") == at), "")
    steps = STEP.findall(said)
    step = f"; last step: {steps[-1][:300]}" if steps else ""
    return (f"{len(took)} of {len(features)} features done, then at {at}{kind}; the slowest: {slowest or 'none'}"
            f"{step}")


def listed(answer, key):
    return (answer.get(key) if isinstance(answer, dict) else answer) or []


def marked_before(work, stored, uid):
    """A copy of the design whose timeline marker stands before the feature:
    opening it evaluates nothing from there on."""
    path = os.path.join(work, f"before-{uid}.mitcad")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(dict(stored, marker=[f["uid"] for f in stored["features"]].index(uid)), f, ensure_ascii=False)
    return path


def fitting(cli, work, design, stored, uid, names, several=False):
    """What of the bodies before the feature lies between the faces of each
    name, whatever their piece numbers; `several`: of the names that fit more
    than one place alone, the first NAMES of them."""
    order = [f["uid"] for f in stored["features"]]
    bodies = sorted(set(BODY.findall(json.dumps(stored["features"][order.index(uid)]))))
    steps = [{"cmd": "set_marker", "position": order.index(uid)}]
    for body in bodies:
        steps += [{"query": {"query": "edges", "body": body, "geometry": True, "most": 100000}},
                  {"query": {"query": "faces", "body": body, "geometry": True}}]
    answers = answers_of(cli, work, f"fit-{uid}", design, steps)[1:]
    said, told = [], 0
    for name in names:
        meant = faces_of(name)
        fits = []
        for body, edges, faces in zip(bodies, answers[0::2], answers[1::2]):
            if name.startswith(("E{", "V{")):
                for edge in listed(edges, "edges"):
                    # (Of a vertex, the edges that end there.)
                    own = faces_of(edge.get("name") or "")
                    if own == meant or (name[0] == "V" and own <= meant):
                        place = edge.get("geometry") or edge
                        fits.append(f"{body} {edge['name']} from {place.get('start')} to {place.get('end')}")
            else:
                fits += [f"{body} {face['names'][0]}, {face.get('area')} mm2" for face in listed(faces, "faces")
                         if meant & {plain(n) for n in face.get("names") or []}]
        if several and len(fits) < 2:
            continue
        said.append(f"       {name} fits {len(fits)}:")
        said += [f"         {fit}" for fit in fits[:FITTING]]
        told += 1
        if several and told == NAMES:
            break
    return said


def pieces_since(cli, work, design, stored, uid, name):
    """The faces with the names of `name`, whatever their piece numbers, on every
    body after each feature from the one that made them to the one before
    `uid`: a line where they became others."""
    order = [f["uid"] for f in stored["features"]]
    makers = [order.index(m) for m in MAKER.findall(name) if m in order]
    if not makers:
        return []
    meant = faces_of(name)
    after = range(min(makers) + 1, order.index(uid) + 1)
    steps = [s for at in after for s in ({"cmd": "set_marker", "position": at}, {"query": {"query": "bodies"}})]
    bodies = [[b["uid"] for b in listed(a, "bodies")]
              for a in answers_of(cli, work, f"bodies-{uid}", design, steps)[1::2]]
    steps, asked = [], []
    for at, there in zip(after, bodies):
        steps.append({"cmd": "set_marker", "position": at})
        asked.append(None)
        for body in there:
            steps.append({"query": {"query": "faces", "body": body, "geometry": True}})
            asked.append((at, body))
    answers = answers_of(cli, work, f"pieces-{uid}", design, steps)
    held = {at: [] for at in after}
    for place, answer in zip(asked, answers):
        for face in listed(answer, "faces") if place else []:
            own = [n for n in face.get("names") or [] if plain(n) in meant]
            if own:
                held[place[0]].append(f"{place[1]} {' = '.join(own)} {float(face.get('area') or 0):.6g} mm2")
    said, last = [f"       {name}, the faces of these names:"], None
    for at in after:
        if held[at] != last:
            last = held[at]
            f = stored["features"][at - 1]
            what = " ".join(str(w) for w in (f.get("type"), f.get("operation")) if isinstance(w, str))
            more = f"; {len(last) - FITTING} more" if len(last) > FITTING else ""
            said.append(f"         after {f['uid']} ({what}): {'; '.join(last[:FITTING]) or 'none'}{more}")
    return said


def survey(cli, work, folder, found, data):
    """(the lines about a design, "ok", "lost" or "broken", names found again)."""
    name = content_id(data)
    where = f"{os.path.basename(folder)} {name}"
    stored = json.loads(data.decode("utf-8"))
    told = Told(stored)
    work = os.path.join(work, name)
    os.makedirs(work, exist_ok=True)
    design = os.path.join(work, "design.mitcad")
    with open(design, "wb") as f:
        f.write(data)
    with open(os.path.join(work, "open-log.txt"), "wb"):
        pass  # (None of an earlier run is told as this one's progress.)
    started = time.monotonic()
    try:
        bring_store(folder, found, work)
        timeline = answers_of(cli, work, "open", design, [{"query": {"query": "timeline"}}])[0]
    except (RuntimeError, ValueError, OSError, zipfile.BadZipFile, tarfile.TarError) as e:
        return [f"FAIL {where}: {told(str(e))}"], "broken", 0
    took = time.monotonic() - started
    lines, others, good, again = [], [], True, 0
    failed = {f["uid"] for f in timeline["features"] if f.get("status") == "error"}
    for f in timeline["features"]:
        again += sum(int(n) if n.isdigit() else 1 for n in AGAIN.findall(json.dumps(f.get("notices") or [])))
        error = str(f.get("error") or "")
        if f.get("status") != "error":
            continue
        # (The error itself has names in the agents' words, the notice too.)
        text = error + " " + " ".join(str(n.get("detail") or "") for n in f.get("notices") or [])
        what = f"{f['uid']} ({f.get('type')})"
        if not LOST.search(text):
            others.append((wording(error), f"     {where}: {what} is in error for another reason: {told(error)[:160]}"))
            continue
        names = names_in(text)[:NAMES]
        makers = sorted((set(MAKER.findall(names[0])) & failed) - {f["uid"]}) if names else []
        if makers:
            others.append(("in error too", f"     {where}: {what} names a place of {', '.join(makers)}, in error too"))
            continue
        reason = KNOWN.get((name, f["uid"]))
        lines.append(f"{'     ' if reason else 'LOST '}{where}: {what}: {told(error)[:600]}"
                     f"{f' ({reason})' if reason else ''}")
        if reason:
            continue
        good = False
        print(lines[-1], flush=True)  # (At once: a part can be stopped while the rest is worked out.)
        if others:
            lines.append(f"       ({len(others)} features before it are in error for another reason)")
        # (The kernel's own words have no name in them: those of the feature that fit several.)
        asked = names or names_in(json.dumps(stored["features"][[s["uid"] for s in stored["features"]].index(f["uid"])],
                                             ensure_ascii=False))
        try:
            before = marked_before(work, stored, f["uid"])
            for more in (lambda: fitting(cli, work, before, stored, f["uid"], asked, several=not names),
                         lambda: pieces_since(cli, work, before, stored, f["uid"], names[0]) if names else []):
                lines += more()
                print("\n".join(lines[-1 - FITTING:]), flush=True)
        except (OSError, RuntimeError, ValueError, KeyError, TypeError) as e:
            lines.append(f"       {names}: the rest is not known ({type(e).__name__})")
    head = (f"{'ok  ' if good else 'FAIL'} {where}: {len(timeline['features'])} features in {took:.1f} s, "
            f"{again} names found as before a join, {len(others)} features in error for another reason")
    alike = {}
    for kind, line in others:
        alike.setdefault(kind, []).append(line)
    said = [same[0] + (f" ({len(same) - 1} more say the same)" if len(same) > 1 else "") for same in alike.values()]
    if len(said) > OTHERS:
        said[OTHERS:] = [f"     {where}: {len(said) - OTHERS} other reasons more"]
    return [head] + lines + said, "ok" if good else "lost", again


def designs_of(reported, part, parts):
    """The designs of a part: (the report's folder, the design's name there, its
    bytes)."""
    shared = parts - len(ALONE)
    if part > shared:
        name = list(ALONE)[part - shared - 1]
        path = os.path.join(reported, ALONE[name])
        found = [(path, file, data) for file, data, _ in (_candidates(path) if os.path.isdir(path) else [])
                 if content_id(data) == name]
        print(f"part {part} of {parts}: {ALONE[name]} {name} alone", flush=True)
        return found[:1]
    designs, seen = [], set()
    for folder in sorted(os.listdir(reported)):
        path = os.path.join(reported, folder)
        if zlib.crc32(folder.encode("utf-8")) % shared != part - 1 or not os.path.isdir(path):
            continue
        for file, data, _ in _candidates(path):
            name = content_id(data)
            if name in seen:
                continue
            seen.add(name)
            try:
                wanted = merges_before_names(json.loads(data.decode("utf-8")))
            except (UnicodeDecodeError, ValueError, AttributeError):
                continue
            if name in SLOW or ALONE.get(name) == folder:
                print(f"     {folder} {name}: opened by {SLOW.get(name, 'a part of its own')}")
            elif wanted:
                designs.append((path, file, data))
    print(f"part {part} of {parts}: {len(designs)} of {len(seen)} designs name a place after a join", flush=True)
    return designs


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", type=int, default=1)
    parser.add_argument("--parts", type=int, default=len(ALONE) + 1)
    args = parser.parse_args()
    if not len(ALONE) < args.parts >= args.part >= 1:
        parser.error(f"--part is 1 to --parts, which is at least {len(ALONE) + 1}")
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not reported or not os.path.isdir(reported):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not there)")
        return 0
    work = os.path.join(args.work, f"part-{args.part}")
    os.makedirs(work, exist_ok=True)
    designs = designs_of(reported, args.part, args.parts)
    if not designs:
        print(f"{SKIP} (no design of this part is there)")
        return 0
    states, again, last = [], 0, []
    with concurrent.futures.ThreadPoolExecutor(max_workers=AT_ONCE) as pool:
        waiting = {pool.submit(survey, args.cli, work, *design): design for design in designs}
        left, began, told = set(waiting), time.monotonic(), time.monotonic()
        while left:
            ended, left = concurrent.futures.wait(left, timeout=TELL,
                                                  return_when=concurrent.futures.FIRST_COMPLETED)
            for done in ended:
                lines, state, found = done.result()
                states.append(state)
                again += found
                print("\n".join(lines), flush=True)
                if state != "ok":
                    last += lines
            if left and time.monotonic() - told >= TELL:
                told = time.monotonic()
                for folder, _, data in (waiting[f] for f in left if f.running()):
                    name = content_id(data)
                    log = os.path.join(work, name, "open-log.txt")
                    features = json.loads(data.decode("utf-8"))["features"]
                    print(f"     after {told - began:.0f} s still open: {os.path.basename(folder)} {name}: "
                          f"{progress(log, features)}", flush=True)
    # (What matters once more at the end: a long log is cut in its middle.)
    print("\n".join(last + [f"{states.count('ok')} of {len(designs)} designs lose no name; {again} names found as "
                            f"before a join"]))
    return 1 if "lost" in states or "broken" in states else 0


if __name__ == "__main__":
    sys.exit(main())

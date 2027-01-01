# SPDX-License-Identifier: MIT
"""Where a run of mitcad-cli spent its time, for the logs of the tests on reported
designs whose booleans are most of it (mitcad#8151, mitcad#8148): the stages
of the run, and the phases of the booleans of its slow features.

Read from the standard error of a run with MITCAD_LOG_TIMING and
MITCAD_BOOLEAN_TRACE set (reported_designs.timed_run keeps it as `timing`)."""

import re
import textwrap

# MITCAD_LOG_TIMING's lines (tools/cli/import.hpp's RunStage, core/model
# recompute.rs).
STAGE = re.compile(r"^Timing run (.+): ([0-9.]+) ms, processor (.*)$")
EVALUATED = re.compile(r"^Timing evaluate (\S+) (.*): ([0-9.]+) ms$")
# MITCAD_BOOLEAN_TRACE's line of an operation (geometry/src/boolean.cpp's
# PhaseTrace): its kind, `total=<s>` and each phase's seconds, six decimals.
TRACED = "boolean-trace: "
# Its lines on a face that the face merge broke (trace_broken_merge).
BROKEN = TRACED + "broken merge: "
PHASE = re.compile(r"(?<!\S)([A-Za-z_-]+)=([0-9]+\.[0-9]{6})(?!\S)")
SLOW = 4.0  # s: a feature whose booleans' phases are printed
# MITCAD_IMPORT_TRACE's lines of a body's integrals that took a second or more
# (geometry/analysis/src/common.cpp's Timing): the sum, then its slowest faces.
ANALYSIS = "analysis trace: "
INTEGRALS = re.compile(r"^analysis trace: .* of ([0-9]+) faces: [0-9.]+ s \(([0-9.]+) s on all threads\)")
FACE = re.compile(r"^analysis trace:   number [0-9]+ in the body, (.*): ([0-9.]+) s, (.*)$")


def print_stages(case, timing, watched=()):
    """The stages of the run `case`, the time of each evaluation of the
    features `watched`, where the booleans of the slow features spent theirs,
    and how many features the run evaluated."""
    evaluations = 0
    operations = []  # the trace's lines since the last feature's end
    integrals = []  # and those of the bodies' integrals
    for line in timing.splitlines():
        stage, evaluated = STAGE.match(line), EVALUATED.match(line)
        if stage:
            print(f"stage {case}: {stage.group(1)}: {float(stage.group(2)) / 1000.0:.1f} s, "
                  f"processor {stage.group(3)}")
        elif evaluated:
            evaluations += 1
            seconds = float(evaluated.group(3)) / 1000.0
            if evaluated.group(1) in watched:
                print(f"stage {case}:   {evaluated.group(1)} {evaluated.group(2)}: {seconds:.2f} s")
            if seconds >= SLOW:
                print_phases(f"stage {case}:   {evaluated.group(1)}", operations)
                print_integrals(f"stage {case}:   {evaluated.group(1)}", integrals)
            operations = []
            integrals = []
        elif line.startswith(BROKEN):
            print(f"stage {case}:   {line[len(TRACED):]}")
        elif line.startswith(TRACED):
            operations.append(line[len(TRACED):])
        elif line.startswith(ANALYSIS):
            integrals.append(line)
    print(f"stage {case}: {evaluations} evaluations")


def print_integrals(what, lines):
    """Of the volume and surface integrals of a feature's bodies that took a
    second or more each (`analysis trace`): how many, their faces and seconds
    on all threads, and the slowest faces of any, with their pieces and the
    surface points evaluated (none for an integral kept from the same face)."""
    sums = [m for m in map(INTEGRALS.match, lines) if m]
    if not sums:
        return
    print(f"{what}: {len(sums)} slow integrals of {sum(int(m.group(1)) for m in sums)} faces: "
          f"{sum(float(m.group(2)) for m in sums):.1f} s on all threads")
    faces = [m for m in map(FACE.match, lines) if m]
    for m in sorted(faces, key=lambda m: -float(m.group(2)))[:3]:
        print(f"{what}: a face: {m.group(1)}: {m.group(2)} s, {m.group(3)}")


def print_phases(what, operations):
    """For each kind of operation of a feature (the trace's first word: `cut`,
    the kernel's operation; `whole-cut`, that with its retries; `after-cut`,
    the join of its faces) how many there were, their seconds together and
    those of each phase that took a second or more, and the longest one's
    line. Operations beside each other count each, so the sums can exceed the
    feature's time."""
    kinds = {}
    longest = {}  # kind: (seconds, line)
    for line in operations:
        phases = PHASE.findall(line)
        if not phases or phases[0][0] != "total":
            continue
        name = line.split()[0]
        kind = kinds.setdefault(name, {"operations": 0})
        kind["operations"] += 1
        if name not in longest or float(phases[0][1]) > longest[name][0]:
            longest[name] = (float(phases[0][1]), line)
        for phase, seconds in phases:
            kind[phase] = kind.get(phase, 0.0) + float(seconds)
    for name, kind in kinds.items():
        count = kind.pop("operations")
        slow = ", ".join(f"{phase} {seconds:.1f}" for phase, seconds in sorted(kind.items(), key=lambda p: -p[1])
                         if seconds >= 1.0)
        if slow:
            print(f"{what}: {count} {name}: {slow} s")
            line = longest[name][1].strip()
            # Its end too: the reason for an operation made twice (such as
            # "made again without the merge") comes after the kernel's steps.
            # In lines of their own, since a log's reader may shorten a long one.
            shown = line if len(line) <= 1100 else f"{line[:400]} [...] {line[-700:]}"
            rows = textwrap.wrap(shown, 240, break_long_words=False, break_on_hyphens=False)
            print(f"{what}: the longest: " + f"\n{what}:     ".join(rows))

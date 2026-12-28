# SPDX-License-Identifier: MIT
"""A mitcad-cli that crashes is no passed test (mitcad#6761): the timed
probes of shell-combined-joint-reported-test.py passed while the program ended
with a broken heap, and printed the answer of an earlier run as this one's.
Its timed_probe run here on a stand-in for the program's run, no kernel and no
design: ended with 0 it passes, whatever the shell's outcome; crashed it
fails, with an answer written before the crash too; cut after its budget it
passes.

  python3 crashed-run-test.py --work <folder>
"""

import argparse
import contextlib
import importlib.util
import io
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OPENED = [{"names": ["F1:start"], "area": 1.0}, {"names": ["F1:end"], "area": 1.0}]
REFUSED = {"status": "error", "error_notice": {"level": "error", "message": "shell failed; refused in words"}}


def probe_module():
    sys.path.insert(0, HERE)
    spec = importlib.util.spec_from_file_location(
        "shell_combined_joint", os.path.join(HERE, "shell-combined-joint-reported-test.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def probed(module, work, code, answer):
    """timed_probe on a run that writes `answer` (None: nothing) and ends
    with `code` (None: cut): whether it passed, and what it printed."""

    def stand_in(command, **options):
        if answer is not None:
            with open(command[-1], "w", encoding="utf-8") as f:
                json.dump(answer, f)
        if code is None:
            raise subprocess.TimeoutExpired(command, options.get("timeout"))
        return subprocess.CompletedProcess(command, code, "", "")

    said = io.StringIO()
    real = module.subprocess.run
    module.subprocess.run = stand_in
    try:
        with contextlib.redirect_stdout(said):
            module.timed_probe("mitcad-cli", work, "design", OPENED, 1.0, True, os.path.join(work, "dump"), 1)
        return True, said.getvalue()
    except SystemExit as ended:
        return ended.code in (0, None), said.getvalue()
    finally:
        module.subprocess.run = real


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    module = probe_module()
    failures = []
    # (in this order: a refusal's answer lies there when the next one crashes)
    for what, code, answer, passes in (
            ("refused in words", 0, REFUSED, True),
            ("crashed before its answer", -6, None, False),
            ("crashed after its answer", -6, REFUSED, False),
            ("crashed on Windows", 0xC0000374, REFUSED, False),
            ("cut after its budget", None, None, True)):
        passed, said = probed(module, args.work, code, answer)
        if passed != passes:
            failures.append(f"{what}: the probe {'passed' if passed else 'failed'}:\n{said}")
        elif answer is None and "refused in words" in said:
            failures.append(f"{what}: an earlier run's answer is printed:\n{said}")
        else:
            print(f"ok   {what}: the probe {'passes' if passed else 'fails'}")
    if failures:
        print("FAIL: " + "\n".join(failures))
        sys.exit(1)


if __name__ == "__main__":
    main()

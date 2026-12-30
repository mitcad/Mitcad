#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Gives the catalogues back the translations a merge dropped (mitcad#7720).

A merge that conflicts in a catalogue (app/translations/*.ts) and keeps one
side whole drops every text the other side had changed, and merging the
branch again brings nothing, as it is an ancestor by then. This script reads
the branch's tip and the commit the branch was made from, message by message
(context, source, comment), and compares both with the work tree:

  restored   the branch changed the translation and finished it, and the work
             tree still has the one of the merge base: it gets the branch's
  there      the work tree has the branch's translation already
  changed    the work tree has a third text, a later change: it stays
  gone       the work tree has no such message any more

A message that is new on the branch is not looked at: the refresh brings it
in unfinished, and it is no text that was lost. Everything but the restored
translations stays as it is, byte for byte.

  restore-texts.py WORKTREE TIP BASE [--write] [--list]
      TIP is the branch's tip, BASE its merge base with the target before the
      merge (after it `git merge-base` gives the tip itself:
      `git merge-base <merge>^1 <tip>` gives the right one). Without --write
      nothing is written, and the exit code is 1 when a text is lost, so the
      same command counts again after a merge. --list prints each lost and
      each changed text.
  restore-texts.py --self-test
      planted catalogues (the ctest repo.translation-restore-self-test).

Exit codes: 0 nothing is lost, or it was written; 1 texts are lost; 2 a wrong
call. Run with `python3 -I`; only git and Python are needed.
"""

import argparse
import collections
import concurrent.futures
import os
import re
import subprocess
import sys

FOLDER = "app/translations"
CONTEXT = re.compile(r"<context>.*?</context>", re.S)
NAME = re.compile(r"<name>(.*?)</name>", re.S)
MESSAGE = re.compile(r"<message\b[^>]*>.*?</message>", re.S)
SOURCE = re.compile(r"<source>(.*?)</source>", re.S)
COMMENT = re.compile(r"<comment>(.*?)</comment>", re.S)
TRANSLATION = re.compile(r"<translation\b[^>]*?(?:/>|>.*?</translation>)", re.S)
# An entry that is not done: unfinished, or the leftover of a message that is gone.
NOT_FINISHED = re.compile(r'<translation\b[^>]*\btype="')

Result = collections.namedtuple("Result", "text restored there changed gone was_unfinished")


def messages(text):
    """Each message with a translation: its key, the translation element, and where that starts."""
    for context in CONTEXT.finditer(text):
        name = NAME.search(context[0])
        for message in MESSAGE.finditer(context[0]):
            source = SOURCE.search(message[0])
            comment = COMMENT.search(message[0])
            translation = TRANSLATION.search(message[0])
            if name and source and translation:
                key = (name[1], source[1], comment[1] if comment else "")
                yield key, translation[0], context.start() + message.start() + translation.start()


def catalogue(text):
    return {key: translation for key, translation, _ in messages(text)}


def finished(translation):
    return not NOT_FINISHED.match(translation) and re.sub(r"<[^>]*>", "", translation).strip() != ""


def restore(base_text, tip_text, tree_text):
    """The work tree's catalogue with the branch's lost translations, and what was found."""
    base = catalogue(base_text)
    wanted = {key: translation for key, translation in catalogue(tip_text).items()
              if key in base and translation != base[key] and finished(translation)}
    restored, changed, seen, pieces = [], [], set(), []
    there = was_unfinished = position = 0
    for key, translation, start in messages(tree_text):
        if key not in wanted:
            continue
        seen.add(key)
        if translation == wanted[key]:
            there += 1
        elif translation == base[key]:
            restored.append((key, translation, wanted[key]))
            was_unfinished += not finished(translation)
            pieces += [tree_text[position:start], wanted[key]]
            position = start + len(translation)
        else:
            changed.append((key, translation, wanted[key]))
    pieces.append(tree_text[position:])
    return Result("".join(pieces), restored, there, changed, len(wanted) - len(seen), was_unfinished)


def git(worktree, *args):
    return subprocess.run(["git", "-C", worktree, *args], check=True, stdout=subprocess.PIPE).stdout.decode("utf-8")


def restore_file(job):
    """One catalogue of the work tree; None when the work tree or the merge base has no such file."""
    worktree, tip, base, name, write = job
    path = os.path.join(worktree, *name.split("/"))
    if not os.path.exists(path) or not git(worktree, "ls-tree", "--name-only", base, "--", name).strip():
        return name, None
    # newline="": the file keeps its line endings.
    with open(path, encoding="utf-8", newline="") as file:
        tree = file.read()
    result = restore(git(worktree, "show", f"{base}:{name}"), git(worktree, "show", f"{tip}:{name}"), tree)
    if write and result.restored:
        with open(path, "w", encoding="utf-8", newline="") as file:
            file.write(result.text)
    return name, result._replace(text="")


def run(worktree, tip, base, write, listed):
    worktree = git(worktree, "rev-parse", "--show-toplevel").strip()
    tip, base = (git(worktree, "rev-parse", "--verify", f"{commit}^{{commit}}").strip() for commit in (tip, base))
    if tip == base or subprocess.run(["git", "-C", worktree, "merge-base", "--is-ancestor", base, tip]).returncode:
        print("BASE is not a commit the branch was made from; after the merge it is "
              "`git merge-base <merge>^1 <tip>`", file=sys.stderr)
        return 2
    names = [name for name in git(worktree, "diff", "--name-only", base, tip, "--", FOLDER).splitlines()
             if name.endswith(".ts")]
    lost = unfinished = 0
    with concurrent.futures.ProcessPoolExecutor(max_workers=min(4, os.cpu_count() or 1)) as pool:
        for name, result in pool.map(restore_file, [(worktree, tip, base, name, write) for name in names]):
            if result is None:
                print(f"{name}: not in the work tree or not at the merge base, left alone")
                continue
            lost += len(result.restored)
            unfinished += result.was_unfinished
            print(f"{name}: {len(result.restored)} {'restored' if write else 'lost'}, {result.there} there, "
                  f"{len(result.changed)} changed since, {result.gone} gone")
            if listed:
                for what, texts in (("lost", result.restored), ("changed since", result.changed)):
                    for (context, source, comment), now, then in texts:
                        print(f"  {what}: {context} | {source}" + (f" | {comment}" if comment else "")
                              + f"\n    now:    {now}\n    branch: {then}")
    print(f"{lost} texts {'restored' if write else 'lost'} in {len(names)} catalogues")
    if write and unfinished:
        print(f"{unfinished} of them were unfinished: write the new counts with "
              f"`mitcad-translations baseline {FOLDER}/languages.txt`")
    return 1 if lost and not write else 0


def planted(entries):
    """A catalogue of (source, comment, translation element) in one context."""
    body = "".join(
        f"    <message>\n        <source>{source}</source>\n"
        + (f"        <comment>{comment}</comment>\n" if comment else "")
        + f"        {translation}\n    </message>\n" for source, comment, translation in entries)
    return f"<TS>\n<context>\n    <name>Test</name>\n{body}</context>\n</TS>\n"


def self_test():
    def done(text):
        return f"<translation>{text}</translation>"

    empty = '<translation type="unfinished"></translation>'
    counted = "<translation>\n            <numerusform>{}</numerusform>\n        </translation>"
    # source, comment, at the merge base, on the branch, in the work tree, in the work tree afterwards
    rows = [
        ("Lost", "", done("old"), done("new"), done("old"), done("new")),
        ("Lost", "another comment", done("old"), done("old"), done("old"), done("old")),
        ("Lost count", "", counted.format("old"), counted.format("new"), counted.format("old"), counted.format("new")),
        ("Lost, was unfinished", "", empty, done("new"), empty, done("new")),
        ("There", "", done("old"), done("new"), done("new"), done("new")),
        ("Changed since", "", done("old"), done("new"), done("third"), done("third")),
        ("Not the branch's", "", done("old"), done("old"), done("third"), done("third")),
        ("Unfinished on the branch", "", done("old"), empty, done("old"), done("old")),
    ]
    base, tip, tree, expected = (planted([(row[0], row[1], row[column]) for row in rows]) for column in (2, 3, 4, 5))
    result = restore(base, tip, tree)
    again = restore(base, tip, result.text)
    failures = []
    if result.text != expected:
        failures.append(f"the catalogue is not the expected one:\n{result.text}")
    counts = (len(result.restored), result.there, len(result.changed), result.gone, result.was_unfinished)
    if counts != (3, 1, 1, 0, 1):
        failures.append(f"counts (restored, there, changed, gone, were unfinished): {counts}")
    if again.restored or again.text != result.text:
        failures.append("a second run restores something again")
    for failure in failures:
        print(failure, file=sys.stderr)
    print("restore-texts self-test: " + ("FAILED" if failures else "ok"))
    return 1 if failures else 0


def main():
    parser = argparse.ArgumentParser(description="Restore the translations a merge dropped.")
    parser.add_argument("worktree", nargs="?")
    parser.add_argument("tip", nargs="?")
    parser.add_argument("base", nargs="?")
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--list", action="store_true", dest="listed")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if not args.base:
        parser.error("WORKTREE, TIP and BASE are needed")
    # The texts are not ASCII, and a Windows console's code page may lack them.
    sys.stdout.reconfigure(encoding="utf-8")
    return run(args.worktree, args.tip, args.base, args.write, args.listed)


if __name__ == "__main__":
    sys.exit(main())

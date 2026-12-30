#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""UI tests make their work folders outside the build folder (mitcad#7593, mitcad#7805).

A check node has the build folder over the network: with a UI test's work
folder there, each design it makes, copies and opens waits whenever the file
server stalls, and mitcad-cli flushes each file of a project or a component
library to disk, so that every one of them waits (mitcad#7444, mitcad#7534).
A UI test therefore has its work folder in the test's own temporary folder,
`mktemp -d "${TMPDIR:-$root/build}/ui-<name>.XXXXXX"`
(tools/testrun/README.md, "Temporary folders"). This check reads the scripts
as text and names a folder in the build folder that is

- a work folder: made by `mktemp -d`, given to a variable `work` (or
  directly to a `..._WORK`), or the one a `--save` writes to;
- where `library init|add|index|fetch` and `project
  create|init|new-design|mkdir|add-files` make a project or a component
  library, or the cache that `library fetch` fills (`--libraries`, else
  MITCAD_LIBRARIES_DIR).

It follows the folder

- through variables, `for` lists and the arguments of the script's functions;
- into the files it sources and the scripts it runs, as a look, with their
  arguments and the variables it exports;
- `${TMPDIR:-...}` is the temporary folder, whatever stands behind `:-`.

A work folder that has to stay in the build folder says why in the comment
right above the line that names it, which begins with one of

  # Work folder in the build tree, large files: <why>
  # Work folder in the build tree, read after the run: <why>

(a node's temporary folder is in its memory, and is removed when the test
ends). Only large files excuse a project or a library there. A comment whose
line names no such folder any more is a finding.

  ui-work-folders.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed tools/ui-*.sh and every one that sources or runs a
changed one, whole, or with --all every one; not those of macOS and Windows.
Not seen: a folder reached by `cd` alone, a script named only by a variable,
a project that another program makes, a fixed folder under another name than
`work` that no `--save` writes to. Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ui-work-folders"
SCRIPT = re.compile(r"tools/ui-(?!macos-|windows-)[\w-]+\.sh")
# What every test sources: long, and it makes no work folder in the build folder.
LIBRARY = "tools/ui-test-lib.sh"
# Why a work folder stays in the build folder: the first line of the comment above it.
LARGE = "large files"
STAYS = re.compile(rf"\s*# Work folder in the build tree, ({LARGE}|read after the run): \S")
# A variable that is the script's work folder, and one that hands it on.
WORK = re.compile(r"(?i)work(?:_?dir)?")
WORK_GIVEN = re.compile(r"\w+_WORK")
# The place of what the library gives: UI_APP, in the build folder.
GIVEN = ("", 0)
MAKES = {"library": {"init", "add", "index", "fetch"},
         "project": {"create", "init", "new-design", "mkdir", "add-files"}}
# A script without these words makes neither: it is not read further.
MAKES_AT_ALL = re.compile(r"\b(?:library|project)[\"']?\s+(?:\\\n\s*)?[\"']?(?:"
                          + "|".join(sorted(set().union(*MAKES.values()))) + r")\b")
# A script without these makes no work folder in the build folder: comments and the temporary folder's form left
# out, a path into `build` that is not a program's, or the folder of UI_APP.
COMMENTS = re.compile(r"^\s*#.*$", re.M)
TEMPORARY = re.compile(r"\$\{TMPDIR:-[^}]*\}|mkdir -p \"\$\{?(?:root|ROOT)\}?/build\"")
BUILD_AT_ALL = re.compile(r"/build\b(?!/dev/)"
                          r"|^\s*(?:\w+ )?\w+=\"?\$\(cd \"?\$\(dirname \"\$\{?UI_APP\}?\"\)[^)]*\)\"?\s*$", re.M)
SAYS = {"echo", "printf", "ui_fail", "ui_step", "ui_finish", "fail"}
DECLARES = {"export", "local", "declare", "typeset", "readonly"}
# Words before a command that are none of it.
LEADING = {"if", "then", "else", "elif", "while", "until", "do", "!", "{", "}", "time", "fi", "done", "esac"}
# The commands whose output is a folder made of their arguments.
GIVES_FOLDER = {"cd", "mktemp", "realpath", "readlink", "dirname", "echo", "printf"}
ASSIGNMENT = re.compile(r"(\w+)\+?=(.*)", re.DOTALL)
OTHER_SCRIPT = re.compile(r"(?:^|/)(ui-[\w-]+\.sh)[\"']?$")
NAMED_SCRIPT = re.compile(r"/(ui-[\w-]+\.sh)\b")
BUILD = re.compile(r"(?:^|/)build(?:/|$)")
EXPANSION = re.compile(r"(\w+|[@*#?])(?:\[[^\]]*\])?(.*)", re.DOTALL)
HERE_DOCUMENT = re.compile(r"<<(-?)\s*\\?['\"]?([A-Za-z_][\w.-]*)['\"]?")
FUNCTION = re.compile(r"\(\s*\)\s*\{")
# Characters that mean nothing to the shell, and those without a meaning in double quotes.
PLAIN = re.compile(r"[\w./:,%+@~^*?-]+")
PLAIN_QUOTED = re.compile(r"[^\"\\$\n]+")


def closing(text, at, opening, close):
    """The place behind the bracket that closes the one at `at`; quotes
    count."""
    depth, quote = 0, ""
    while at < len(text):
        c = text[at]
        if c == "\\" and quote != "'":
            at += 2
            continue
        if quote:
            if c == quote:
                quote = ""
            elif quote == '"' and text.startswith("$(", at):
                at = closing(text, at + 1, "(", ")")
                continue
        elif c in "'\"":
            quote = c
        elif c == opening:
            depth += 1
        elif c == close:
            depth -= 1
            if not depth:
                return at + 1
        at += 1
    return at


class Command:
    """A simple command: its words as written, without redirections, the
    line it starts at and the function it stands in ("": none)."""

    def __init__(self, line, function):
        self.line, self.function, self.words = line, function, []


class Parsed:
    """The simple commands of a script, those in `$(...)` included."""

    def __init__(self, text):
        self.commands, self.functions = [], set()
        self.read(text, 1, "")

    def read(self, text, line, function):
        at, depth, ends = 0, 0, []      # ends: the brace depths at which a function ends
        functions, documents = [function], []
        command, word, target = Command(line, function), "", False    # target: a redirection's

        def end_word():
            nonlocal word, target
            if word and not target:
                command.words.append(word)
            if word:
                target = False
            word = ""

        def end_command():
            nonlocal command, depth
            end_word()
            words = command.words
            while words and words[0] in LEADING:
                first = words.pop(0)
                if first == "{":
                    depth += 1
                elif first == "}":
                    depth -= 1
                    if ends and ends[-1] == depth:
                        ends.pop()
                        functions.pop()
            if words:
                command.function = functions[-1]
                self.commands.append(command)
            command = Command(line, functions[-1])

        while at < len(text):
            c = text[at]
            if c == "\n":
                end_command()
                line += 1
                at += 1
                for dash, name in documents:
                    while at < len(text):
                        stop = text.find("\n", at)
                        stop = len(text) if stop < 0 else stop
                        body = text[at:stop]
                        at, line = stop + 1, line + 1
                        if (body.lstrip("\t") if dash else body) == name:
                            break
                documents = []
                command.line = line
                continue
            if not word and not command.words:
                command.line = line
            if text.startswith("\\\n", at):
                end_word()
                line, at = line + 1, at + 2
                continue
            if c == "#" and not word:
                stop = text.find("\n", at)
                at = len(text) if stop < 0 else stop
                continue
            if c in " \t":
                end_word()
                at += 1
                continue
            document = HERE_DOCUMENT.match(text, at) if c == "<" else None
            # Not a shift in `((...))`: its last line is there.
            if document and re.compile(rf"^\t*{re.escape(document.group(2))}$", re.M).search(text, document.end()):
                end_word()
                documents.append(document.groups())
                at = document.end()
                continue
            start, plain = at, PLAIN.match(text, at)
            if plain:
                at = plain.end()
            elif c == "\\":
                at += 2
            elif c == "'":
                stop = text.find("'", at + 1)
                at = len(text) if stop < 0 else stop + 1
            elif c == '"':
                at = self.quoted(text, at, line, functions[-1])
            elif text.startswith(("$(", "<(", ">("), at):
                at = self.substituted(text, at, line, functions[-1])
            elif text.startswith("${", at):
                at = closing(text, at + 1, "{", "}")
            elif c == "(" and re.fullmatch(r"\w+\+?=", word):
                at = closing(text, at, "(", ")")        # an array
            elif c in "<>" or text.startswith("&>", at):
                if word.isdigit():
                    word = ""           # `2>`: the stream's number
                end_word()
                at += 1
                while at < len(text) and text[at] in "<>&|":
                    at += 1
                target = True
                continue
            elif c in ";|&()":
                named = command.words + ([word] if word else [])
                made = FUNCTION.match(text, at)
                if made and named and re.fullmatch(r"[\w-]+", named[-1]):
                    word, command.words = "", []
                    self.functions.add(named[-1])
                    line += made.group().count("\n")
                    ends.append(depth)
                    functions.append(named[-1])
                    depth += 1
                    at = made.end()
                    command = Command(line, functions[-1])
                    continue
                end_command()
                at += 1
                continue
            else:
                at += 1
            word += text[start:at]
            line += text.count("\n", start, at)
        end_command()

    def quoted(self, text, at, line, function):
        """The place behind the double-quoted text at `at`, the commands of
        its substitutions read."""
        at += 1
        while at < len(text) and text[at] != '"':
            if text[at] == "\\":
                at += 2
            elif text.startswith("$(", at):
                stop = self.substituted(text, at, line, function)
                line += text.count("\n", at, stop)
                at = stop
            elif text.startswith("${", at):
                at = closing(text, at + 1, "{", "}")
            else:
                line += text[at] == "\n"
                plain = PLAIN_QUOTED.match(text, at)
                at = plain.end() if plain else at + 1
        return at + 1

    def substituted(self, text, at, line, function):
        """The same for `$(...)`, `<(...)` and `>(...)`."""
        stop = closing(text, at + 1, "(", ")")
        if not text.startswith("$((", at):
            self.read(text[at + 2:stop - 1], line, function)
        return stop


def script_names(root):
    """The Linux shell scripts of the UI tests: all of them stand in tools/ itself."""
    folder = os.path.join(root, "tools")
    names = os.listdir(folder) if os.path.isdir(folder) else []
    return sorted(name for name in map("tools/".__add__, names) if SCRIPT.fullmatch(name))


def named_scripts(text):
    """The UI scripts a script names, its comments left out."""
    return {"tools/" + match.group(1) for match in NAMED_SCRIPT.finditer(text)
            if not text[text.rfind("\n", 0, match.start()) + 1:match.start()].lstrip().startswith("#")}


class Scripts:
    """The worktree's Linux shell scripts of the UI tests."""

    def __init__(self, root):
        self.texts = {name: lclib.read_text(root, name) for name in script_names(root)}
        self.parses = {}
        self.uses = {name: named_scripts(text) & set(self.texts) - {name, LIBRARY} for name, text in self.texts.items()}

    def parsed(self, name):
        if name not in self.parses:
            self.parses[name] = Parsed(self.texts[name])
        return self.parses[name]

    def with_used(self, name):
        """The script and those it sources or runs, and theirs."""
        found, waiting = {name}, [name]
        while waiting:
            for used in self.uses[waiting.pop()] - found:
                found.add(used)
                waiting.append(used)
        return found


class Run:
    """One script as it runs: which of its variables are folders in the
    build folder. `given`: the variables and arguments ("1", "2") it starts
    with, each with the place that names the build folder, or None.
    A place is (script, line)."""

    def __init__(self, scripts, name, given, above=()):
        self.scripts, self.name, self.given, self.above = scripts, name, given, above
        self.places = {("", key): place for key, place in given.items() if place}
        self.local, self.exported, self.callers = set(), set(given), {}
        self.commands, self.functions = [], set()
        self.found = {}                 # place: (script, line, what mitcad-cli makes)
        self.work = {}                  # place: (script, line) that makes or uses the work folder
        self.load(name, set())
        while True:
            before = dict(self.places)
            for script, command in self.commands:
                self.follow(script, command)
            if self.places == before:
                break
        for script, command in self.commands:
            self.judge(script, command)
            self.judge_work(script, command)

    @staticmethod
    def note(found, place, what):
        if place:
            found.setdefault(place, what)

    def load(self, name, loaded):
        loaded.add(name)
        parsed = self.scripts.parsed(name)
        self.functions |= parsed.functions
        for command in parsed.commands:
            self.commands.append((name, command))
            used = self.other(command)
            if used and used[0] and used[1] not in loaded:
                self.load(used[1], loaded)

    def other(self, command):
        """(sourced, script, its arguments) when the command sources or runs
        another script."""
        words = self.split(command)[1]
        for at, word in enumerate(words[:5]):
            match = OTHER_SCRIPT.search(word)
            if match and "tools/" + match.group(1) in self.scripts.texts:
                name = "tools/" + match.group(1)
                if name != LIBRARY and (at == 0 or words[0] in (".", "source", "bash", "sh", "exec", "env", "timeout")):
                    return words[0] in (".", "source"), name, words[at + 1:]
        return None

    @staticmethod
    def split(command):
        """The assignments before a command, and the command."""
        at, before = 0, []
        for at, word in enumerate(command.words):
            match = ASSIGNMENT.fullmatch(word)
            if not match:
                return before, command.words[at:]
            before.append(match.groups())
        return before, []

    def seen(self, function, name, asked=()):
        """The place of a variable as a function sees it: its own, else the
        script's or that of what calls it."""
        if (function, name) in self.local or name.isdigit():
            return self.places.get((function, name))
        place = self.places.get(("", name))
        for caller in sorted(self.callers.get(function, ())):
            if not place and caller not in asked:
                place = self.seen(caller, name, (*asked, function))
        return place

    def place(self, value, script, line, function):
        """The place that puts a word's folder into the build folder, or
        None."""
        found, literal, at, quote = None, "", 0, False
        while at < len(value):
            c = value[at]
            if c == "\\":
                literal += value[at + 1:at + 2]
                at += 2
            elif c == '"':
                quote = not quote
                at += 1
            elif c == "'" and not quote:
                stop = value.find("'", at + 1)
                stop = len(value) if stop < 0 else stop
                literal += value[at + 1:stop]
                at = stop + 1
            elif value.startswith("$(", at):
                stop = closing(value, at + 1, "(", ")")
                if value[at + 2:stop].split(maxsplit=1)[:1] and value[at + 2:stop].split()[0] in GIVES_FOLDER:
                    for command in Parsed(value[at + 2:stop - 1]).commands:
                        for word in command.words:
                            found = found or self.place(word, script, line, function)
                literal, at = literal + "$", stop
            elif value.startswith("${", at):
                stop = closing(value, at + 1, "{", "}")
                found = found or self.expanded(value[at + 2:stop - 1], script, line, function)
                literal, at = literal + "$", stop
            elif c == "$" and re.match(r"\w", value[at + 1:at + 2]):
                name = re.match(r"\d|\w+", value[at + 1:]).group()
                found = found or self.seen(function, name)
                literal, at = literal + "$", at + 1 + len(name)
            elif c in "() \t\n":
                literal, at = literal + "\n", at + 1    # an array's words
            else:
                plain = PLAIN.match(value, at)
                stop = plain.end() if plain else at + 1
                literal, at = literal + value[at:stop], stop
        if found:
            return (script, line) if found == GIVEN else found
        return (script, line) if any(BUILD.search(part) for part in literal.split("\n")) else None

    def expanded(self, inside, script, line, function):
        """The same for the inside of `${...}`."""
        match = EXPANSION.fullmatch(inside)
        if not match or match.group(1) == "TMPDIR":
            return None
        name, rest = match.groups()
        place = self.seen(function, name)
        default = re.match(r":?[-=]", rest)
        if not place and default and name not in self.given:
            return self.place(rest[default.end():], script, line, function)
        return place

    def set(self, function, name, place):
        if place:
            self.places.setdefault((function, name), place)

    def follow(self, script, command):
        """What a command gives to variables and to a function's arguments."""
        before, words = self.split(command)
        function, line = command.function, command.line
        if not words:
            for name, value in before:
                self.set(function if (function, name) in self.local else "", name,
                         self.place(value, script, line, function))
            return
        if words[0] in DECLARES:
            for word in words[1:]:
                match = ASSIGNMENT.fullmatch(word)
                name = match.group(1) if match else word
                own = words[0] in ("local", "declare", "typeset") and function
                if own:
                    self.local.add((function, name))
                if words[0] == "export" or "-x" in words[1:]:
                    self.exported.add(name)
                if match:
                    self.set(function if own or (function, name) in self.local else "", name,
                             self.place(match.group(2), script, line, function))
        elif words[0] == "for" and words[2:3] == ["in"]:
            for word in words[3:]:
                self.set(function if (function, words[1]) in self.local else "", words[1],
                         self.place(word, script, line, function))
        elif words[:2] == ["set", "--"]:
            self.arguments(function, words[2:], script, line, function)
        elif words[0] in self.functions:
            self.callers.setdefault(words[0], set()).add(function)
            self.arguments(words[0], words[1:], script, line, function)

    def arguments(self, called, words, script, line, function):
        for number, word in enumerate(words, 1):
            self.set(called, str(number), self.place(word, script, line, function))

    def judge(self, script, command):
        """A project or a library made in the build folder, by this command
        or in the script it runs."""
        before, words = self.split(command)
        function, line = command.function, command.line
        used = self.other(command)
        if used and not used[0] and used[1] not in self.above and used[1] != self.name:
            given = {name: self.seen("", name) for name in self.exported if not name.isdigit()}
            passed = before + [match.groups() for match in map(ASSIGNMENT.fullmatch, words) if match]
            given.update({name: self.place(value, script, line, function) for name, value in passed})
            given.update({str(number): self.place(word, script, line, function)
                          for number, word in enumerate(used[2], 1)})
            run = Run(self.scripts, used[1], given, (*self.above, self.name))
            for place, made in run.found.items():
                self.note(self.found, place, made)
            for place, made in run.work.items():
                self.note(self.work, place, made)
        if not words or words[0] in SAYS:
            return
        plain = [word.strip("'\"") for word in words]
        for at, what in enumerate(plain[:-1]):
            if plain[at + 1] not in MAKES.get(what, ()):
                continue
            rest = words[at + 2:]
            folders = [word for word in rest if not word.startswith("-")][:1]
            caches = [rest[i + 1] for i, word in enumerate(rest[:-1]) if word == "--libraries"]
            places = [self.place(word, script, line, function) for word in folders + caches]
            if plain[at + 1] == "fetch" and not caches:
                own = dict(before)
                places.append(self.place(own["MITCAD_LIBRARIES_DIR"], script, line, function)
                              if "MITCAD_LIBRARIES_DIR" in own else self.seen(function, "MITCAD_LIBRARIES_DIR"))
            for place in places:
                self.note(self.found, place, (script, line, f"{what} {plain[at + 1]}"))
            return

    def judge_work(self, script, command):
        """A work folder in the build folder: made, named or saved to by
        this command."""
        before, words = self.split(command)
        function, line = command.function, command.line
        if not words or words[0] in DECLARES:
            for name, value in before + [match.groups() for match in map(ASSIGNMENT.fullmatch, words) if match]:
                place = self.place(value, script, line, function)
                if WORK.fullmatch(name) or WORK_GIVEN.fullmatch(name) and place == (script, line):
                    self.note(self.work, place, (script, line))
        elif words[0] == "mktemp":
            if any(re.fullmatch(r"--directory|-[a-z]*d[a-z]*", word) for word in words):
                for word in words[1:]:
                    self.note(self.work, self.place(word, script, line, function), (script, line))
        elif words[0] not in SAYS:
            for word, after in zip(words, words[1:] + [""]):
                if word == "--save" or word.startswith("--save="):
                    self.note(self.work, self.place(word[7:] or after, script, line, function), (script, line))


def stays(lines, line):
    """Why the folder named at a line stays in the build folder, by the
    comment right above it (None: it says nothing)."""
    at = line - 2
    while at >= 0 and lines[at].lstrip().startswith("#"):
        match = STAYS.match(lines[at])
        if match:
            return match.group(1)
        at -= 1
    return None


def stays_for(lines, number):
    """The line that the comment at a line stands above."""
    while number <= len(lines) and lines[number - 1].lstrip().startswith("#"):
        number += 1
    return number


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    changed = set(selection.files(lambda name: bool(SCRIPT.fullmatch(name)),
                                  lambda: script_names(selection.root)))
    if not changed:
        print(f"{CHECK}: no Linux shell UI test to check")
        return 0
    scripts = Scripts(selection.root)
    lines = {name: text.split("\n") for name, text in scripts.texts.items()}
    in_build = {name for name, text in scripts.texts.items()
                if BUILD_AT_ALL.search(TEMPORARY.sub("", COMMENTS.sub("", text)))}
    made, work = {}, {}
    for name in sorted(scripts.texts):
        used = scripts.with_used(name)
        if name == LIBRARY or not used & changed:
            continue
        if used & in_build or any(MAKES_AT_ALL.search(scripts.texts[script]) for script in used):
            run = Run(scripts, name, {"UI_APP": GIVEN})
            made.update((place, what) for place, what in run.found.items() if place not in made)
            work.update((place, where) for place, where in run.work.items() if place not in work)
    form = "mktemp -d \"${TMPDIR:-$root/build}/ui-<name>.XXXXXX\" (tools/testrun/README.md, \"Temporary folders\")"
    findings = set()
    for (script, line), (maker, at, what) in made.items():
        if stays(lines[script], line) != LARGE:
            findings.add(f"{script}:{line}: a folder in the build folder, where mitcad-cli {what} ({maker}:{at}) waits "
                         f"for the file server at each file: {form}")
    for (script, line), (user, at) in work.items():
        if (script, line) not in made and not stays(lines[script], line):
            seen = "" if (user, at) == (script, line) else f" ({user}:{at})"
            findings.add(f"{script}:{line}: a work folder in the build folder{seen}, where each step waits when the file "
                         f"server stalls: {form}; one with large files, or read after the run, says so in the "
                         f"comment above it: # Work folder in the build tree, {LARGE}: <why>")
    for name in sorted(changed):
        for number, line in enumerate(lines.get(name, ()), 1):
            if STAYS.match(line) and not {(name, stays_for(lines[name], number))} & (made.keys() | work.keys()):
                findings.add(f"{name}:{number}: the line below names no work folder in the build folder: take this "
                             f"comment out")
    return lclib.report(CHECK, sorted(findings), "work folders that UI tests make in the build folder")


if __name__ == "__main__":
    lclib.run(CHECK, main)

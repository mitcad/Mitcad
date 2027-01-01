#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every text the interface looks up is translated in that context (mitcad#2755).

The command walk (tools/ui-command-walk.sh, its Windows and macOS twins)
records every translation lookup MitCad makes while it walks the interface
(MITCAD_RECORD_LOOKUPS, app/framework/Language.cpp): the context, the source
text, the disambiguation and whether the language's catalogue found it in
its context (`found`), only in its context-free copy (`without-context`),
not at all (`missing`), or that no catalogue was loaded (`-`, English). The
list of the last walk is kept in the repository, app/translations/lookups.tsv,
so this check needs neither a build nor a walk.

The check reads that list and every catalogue of languages.txt
(mitcad_<code>.ts; not `en`, English's plural forms) and fails on each
looked-up text that a catalogue does not translate in that exact context (a
finished translation of the same context, source and disambiguation),
naming the languages, the context and the text, and on each lookup the walk
found only without its context. A translation of the same text in another
context does not count: the interface would show it through the
context-free copy, or not at all where a language spells the text as the
English (French "Horizontal" as a choice's label, mitcad#2737). Not checked:
the lookups in Qt's own contexts (Qt's catalogue of the language translates
them; the list of the start test, tools/ui-language-start-log.sh, and a
few more), the model's messages (ModelMessage: a message of no template
stays English by design, app/tests/model_messages.cpp checks the templates)
and texts without a letter. A listed lookup whose text no catalogue has in
any context and no source of app/ or core/ writes as a whole string literal
(a comment or a longer literal that holds the text does not count) is stale: a text of a branch the tree does not have, or one taken
out of the code. It is named in a note and not counted; the walk's next
refresh drops it. A text the sources write that no catalogue has (marked
nowhere) fails.

  check-lookups.py TRANSLATIONS [--lookups FILE]
      the check (the ctest repo.translation-lookups): TRANSLATIONS is
      app/translations, FILE its lookups.tsv unless given.
  check-lookups.py TRANSLATIONS --refresh RECORDED [--lookups FILE]
      the walk's step: writes the list from the lookups the walk recorded
      (RECORDED, the app's lines in any order and repeated) and those of
      the list the walk did not reach whose text the catalogues still have;
      the lookups that are not checked are not written. Exits 3
      (LIST_CHANGED) naming the lookups new to the list when the list
      changed: the list is written and the change commits it; 1 on an error
      (no lookup recorded, a file it cannot read), the list then unwritten.
  check-lookups.py --self-test
      the check and the refresh on planted catalogues and lists (the ctest
      repo.translation-lookups-self-test).

Run with `python3 -I`.
"""

import argparse
import concurrent.futures
import os
import sys
import tempfile
import xml.etree.ElementTree as ET

# Qt's own contexts: Qt's catalogue of the language translates them (the
# list of the language start test, tools/ui-language-start-log.sh and
# tools/ui-windows-language-test.ps1, and those Qt asks beyond it).
QT_CONTEXTS = frozenset((
    "QShortcut", "QKeySequence", "QFileDialog", "QFileSystemModel", "QAbstractFileIconProvider",
    "QProgressBar", "QGuiApplication", "QPlatformTheme", "QDialogButtonBox", "QMessageBox",
    "QLineEdit", "QWidgetTextControl", "QUnicodeControlCharacterMenu", "QScrollBar", "QColorDialog",
    "QInputDialog", "QSpinBox", "QAbstractSpinBox", "QCalendarWidget", "QToolButton", "QDockWidget",
    "QMdiSubWindow", "QTabBar", "QComboBox", "QErrorMessage", "QSystemTrayIcon", "QAccessibleButton",
    "QAccessibleActionInterface", "QPlainTextEdit", "QTextControl", "QMenuBar", "QCocoaMenuBar",
    # Asked by Qt in the command walk in English (mitcad#2755), where the
    # start test's list does not leave them out: a tab's close button,
    # file and image errors, a socket's.
    "CloseButton", "QIODevice", "QImageWriter", "QLocalSocket", "QNativeSocketEngine", "QTgaFile",
))
# A library's own contexts (the keychain's, QtKeychain, mitcad#3145): its
# texts are not MitCad's, as in the language start test.
LIBRARY_CONTEXT_PREFIXES = ("QKeychain::",)
# The model's messages: matched to their templates as they are shown
# (app/framework/ModelMessages.hpp); a text of no template stays English.
MODEL_CONTEXT = "ModelMessage"
FOUND = ("found", "without-context", "missing", "-")
# The refresh's exit status when the list changed and is written (mitcad#3036):
# the command walk tells it from an error (1), so that check-all can take the
# written list over instead of failing the walk.
LIST_CHANGED = 3
HEADER = (
    "# SPDX-License-Identifier: MIT\n"
    "# The translation lookups of the command walk (mitcad#2755, docs/translations.md,\n"
    "# \"The lookup check\"), written by tools/translations/check-lookups.py --refresh:\n"
    "# context, source, disambiguation, found (in the walk's language: found,\n"
    "# without-context, missing, - for none loaded); \\t \\n \\r \\\\ escaped. The ctest\n"
    "# repo.translation-lookups checks every catalogue against it.\n"
)


def unescape(field):
    out = []
    i = 0
    while i < len(field):
        c = field[i]
        if c == "\\" and i + 1 < len(field):
            out.append({"t": "\t", "n": "\n", "r": "\r", "\\": "\\"}.get(field[i + 1], "\\" + field[i + 1]))
            i += 2
            continue
        out.append(c)
        i += 1
    return "".join(out)


def escape(field):
    return field.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")


def parse_lookups(text, name):
    """The lookups of a list or of a walk's record: {(context, source,
    disambiguation): found}. Raises ValueError on a line that is no lookup."""
    lookups = {}
    for number, line in enumerate(text.split("\n"), 1):
        if line.endswith("\r"):
            line = line[:-1]
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 4 or fields[3] not in FOUND:
            raise ValueError("%s:%d: not a lookup (context, source, disambiguation, found): %r" % (name, number, line))
        key = (unescape(fields[0]), unescape(fields[1]), unescape(fields[2]))
        # A text found in one record and not in another (two walks merged)
        # keeps the worse: without-context is what the check reports.
        if lookups.get(key) != "without-context":
            lookups[key] = fields[3]
    return lookups


def format_lookups(lookups):
    lines = sorted("\t".join((escape(c), escape(s), escape(d), found)) for (c, s, d), found in lookups.items())
    return HEADER + "".join(line + "\n" for line in lines)


def checked(key):
    context, source, _ = key
    return (context not in QT_CONTEXTS and not context.startswith(LIBRARY_CONTEXT_PREFIXES) and context != MODEL_CONTEXT
            and any(ch.isalpha() for ch in source))


def parse_languages(text):
    """The codes of languages.txt but en (English's plural forms)."""
    codes = []
    for line in text.split("\n"):
        entry = line.split("#", 1)[0].split()
        if entry and entry[0] != "en":
            codes.append(entry[0])
    return codes


def parse_catalogue(text):
    """{(context, source, disambiguation): finished} of a Qt Linguist file."""
    messages = {}
    root = ET.fromstring(text)
    for context in root.iter("context"):
        name = context.findtext("name") or ""
        for message in context.findall("message"):
            source = message.findtext("source") or ""
            comment = message.findtext("comment") or ""
            translation = message.find("translation")
            finished = (translation is not None and
                        translation.get("type") not in ("unfinished", "vanished", "obsolete") and
                        (bool(translation.text) or any(form.text for form in translation.findall("numerusform"))))
            messages[(name, source, comment)] = messages.get((name, source, comment), False) or finished
    return messages


def quoted(text):
    return '"%s"' % escape(text)


def check(lookups, catalogues, written=None):
    """(problems, stale) of `lookups` against `catalogues` ({code: messages}):
    each problem a line to print; stale the lookups whose text no catalogue
    has in any context and `written` (a text -> whether the sources write it;
    None: every text) says the sources do not write, which are not counted."""
    problems = []
    stale = []
    codes = sorted(catalogues)
    # The contexts each (source, disambiguation) is translated in, for the
    # hint, and every (source, disambiguation) the catalogues have at all.
    elsewhere = {}
    anywhere = set()
    for messages in catalogues.values():
        for (context, source, comment), finished in messages.items():
            anywhere.add((source, comment))
            if finished:
                elsewhere.setdefault((source, comment), set()).add(context)
    for key in sorted(lookups):
        if not checked(key):
            continue
        context, source, comment = key
        if (source, comment) not in anywhere and written is not None and not written(source):
            stale.append(key)
            continue
        text = quoted(source) + (" (%s)" % quoted(comment) if comment else "")
        if lookups[key] == "without-context":
            problems.append("%s: %s: the walk found it only without its context: it is translated in another "
                            "context than the one the code looks it up in; mark it for lupdate in %s"
                            % (context, text, context))
        missing = [code for code in codes if not catalogues[code].get(key)]
        if not missing:
            continue
        where = "every language" if len(missing) == len(codes) else ", ".join(missing)
        known = any(key in catalogues[code] for code in codes)
        others = sorted(elsewhere.get((source, comment), set()) - {context})
        if not known and others:
            hint = ("the catalogues have it only in the context %s, while the code looks it up in %s: mark it "
                    "for lupdate in %s (QT_TRANSLATE_NOOP(\"%s\", ...))"
                    % (", ".join(others), context, context, context))
        elif not known:
            hint = "no catalogue has it: mark it for lupdate in %s and translate it" % context
        else:
            hint = "translate it there"
        problems.append("%s: %s: not translated in this context in %s; %s" % (context, text, where, hint))
    return problems, stale


# The sources whose texts the application may look up: MitCad's own (app/,
# the model's names in core/), not the catalogues, builds or caches, nor the
# tests' sources (app/tests, each crate's tests/, the model's test crates):
# a text only a test writes is never looked up, and they are a third of the
# files (mitcad#7683).
SOURCE_SUFFIXES = (".cpp", ".hpp", ".h", ".mm", ".rs", ".json")
SKIPPED_FOLDERS = frozenset(("build", "target", ".git", "__pycache__", "translations",
                             "tests", "model-tests", "model-testkit"))
# How many source files are read at a time. The time goes to waiting for the
# file system, not to computing, so this is not a count of cores.
SOURCE_READERS = 16


def source_folder(folder):
    """(source files, folders to go on in) of one folder, each a path."""
    files = []
    folders = []
    with os.scandir(folder) as entries:
        for entry in entries:
            if entry.is_dir(follow_symlinks=False):
                if entry.name not in SKIPPED_FOLDERS:
                    folders.append(entry.path)
            elif entry.name.endswith(SOURCE_SUFFIXES):
                files.append(entry.path)
    return files, folders


def read_source(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def source_texts(root):
    """Every source file under root/app and root/core, each one text, in the
    order of their paths.

    The folders are listed and the files read side by side (mitcad#7683): on
    a node that reads the tree over the network and has not read it yet, each
    of the thousands of files waits for the server a few times. Read one after
    the other, the check took 39 and 49 s there for 8 s of computing."""
    files = []
    folders = [path for path in (os.path.join(root, top) for top in ("app", "core")) if os.path.isdir(path)]
    with concurrent.futures.ThreadPoolExecutor(max_workers=SOURCE_READERS) as pool:
        while folders:
            level = list(pool.map(source_folder, folders))
            files.extend(path for found, _ in level for path in found)
            folders = [path for _, deeper in level for path in deeper]
        return list(pool.map(read_source, sorted(files)))


def literal(text):
    """A text as a C++ or Rust string literal writes it, without its quotes."""
    return text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")


def writer(texts_of):
    """written() for check(): whether the sources write a text as a whole
    string literal, between its quotes (escaped, or as it is in a raw
    literal); `texts_of` gives the sources' texts, read once when first
    asked. The text met elsewhere does not count: a comment that quotes a
    tooltip the code no longer writes, or a longer literal that holds it,
    would keep a stale lookup failing (mitcad#3978).

    The pieces of each source between two quotes are kept as a set, read
    once (mitcad#6038): a text without a quote and a line end is written
    exactly when it is one of them. Searched for in the sources' 140 MB
    instead, twice for each stale lookup (about 50 of them), the search
    was most of the check's time after mitcad#5990. A text with a quote or
    a line end (a raw literal's) is still searched for in the sources
    joined, as before."""
    pieces = set()
    texts = []

    def written(text):
        if not texts:
            texts.append(texts_of())
            for source in texts[0]:
                pieces.update(source.split('"')[1:-1])
        for form in (literal(text), text):
            if '"' in form or "\n" in form:
                if len(texts) == 1:
                    texts.append("\n".join(texts[0]))
                if '"%s"' % form in texts[1]:
                    return True
            elif form in pieces:
                return True
        return False
    return written


def refresh(recorded, listed, catalogues):
    """The list a walk writes: (lookups, the keys new to the list)."""
    known = set()
    for messages in catalogues.values():
        known.update(messages)
    lookups = {key: found for key, found in recorded.items() if checked(key)}
    for key, found in listed.items():
        if key not in lookups and checked(key) and key in known:
            lookups[key] = found
    new = sorted(key for key in lookups if key not in listed)
    return lookups, new


def refresh_outcome(recorded, listed, catalogues, path):
    """The refresh's list, lines and exit status: 0 when the list stays as
    listed, LIST_CHANGED when the walk looked up a text new to it or a listed
    text is gone (the list is then written to be committed), 1 when the walk
    recorded no lookup (nothing is written)."""
    if not recorded:
        return None, ["translation lookups: the walk recorded no lookup"], 1
    written, new = refresh(recorded, listed, catalogues)
    dropped = sorted(key for key in listed if checked(key) and key not in written)
    lines = ["new lookup: %s: %s%s" % (context, quoted(source), " (%s)" % quoted(comment) if comment else "")
             for context, source, comment in new]
    if new or dropped:
        # Also for a lookup dropped (a text taken out, or a list a walk of
        # another tree wrote): the check reads the list as committed, so a
        # list that changed is committed.
        lines.append("translation lookups: the walk looked up %d texts the list did not have, and %d listed "
                     "texts are gone from the catalogues; %s is written: commit it (docs/translations.md, "
                     "\"The lookup check\")" % (len(new), len(dropped), path))
        return written, lines, LIST_CHANGED
    lines.append("translation lookups: %d checked lookups in %s, as listed" % (len(written), path))
    return written, lines, 0


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def read_catalogue(path):
    return parse_catalogue(read(path))


def read_catalogues(folder):
    """Each catalogue read once. The files are parsed side by side, one
    process each (mitcad#5990: parsing the languages' 40 MB one after the
    other was most of the check's time)."""
    codes = parse_languages(read(os.path.join(folder, "languages.txt")))
    paths = [os.path.join(folder, "mitcad_%s.ts" % code) for code in codes]
    if len(codes) < 2:
        return {code: read_catalogue(path) for code, path in zip(codes, paths)}
    with concurrent.futures.ProcessPoolExecutor(max_workers=min(8, os.cpu_count() or 1)) as pool:
        return dict(zip(codes, pool.map(read_catalogue, paths)))


# The planted catalogues of the self-test: fi and de translate every text of
# their own; the Choice label "Horizontal" is marked in another context only
# (the reported case of mitcad#2755), "Open" is unfinished in de.
PLANTED_TS = '''<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE TS>
<TS version="2.1" language="%s">
<context>
    <name>QObject</name>
    <message>
        <source>Horizontal</source>
        <translation>%s</translation>
    </message>
</context>
<context>
    <name>MainWindow</name>
    <message>
        <source>Open</source>
        <translation%s>%s</translation>
    </message>
    <message>
        <source>Two&#9;parts
on two lines</source>
        <translation>%s</translation>
    </message>
    <message>
        <source>Side</source>
        <comment>a body's side</comment>
        <translation>%s</translation>
    </message>
    <message numerus="yes">
        <source>%%n faces</source>
        <translation>
            <numerusform>%s</numerusform>
        </translation>
    </message>
</context>
</TS>
'''


def planted(code):
    if code == "fi":
        return PLANTED_TS % ("fi", "Vaaka", "", "Avaa", "Kaksi osaa", "Puoli", "%n tahkoa")
    return PLANTED_TS % ("de", "Horizontal", ' type="unfinished"', "", "Zwei Teile", "Seite", "%n Fl\u00e4chen")


PLANTED_LIST = HEADER + "\n".join((
    "MainWindow\tOpen\t\t-",
    "MainWindow\tTwo\\tparts\\non two lines\t\t-",
    "MainWindow\tSide\ta body's side\t-",
    "MainWindow\t%n faces\t\t-",
    "QFileDialog\tLook in:\t\t-",
    "QLocalSocket\t%1: Invalid name\t\tmissing",
    "ModelMessage\tfeature %1 does not exist\t\tmissing",
    "MainWindow\t%1 / %2\t\tmissing",
)) + "\n"


def self_test():
    failures = []

    def expect(condition, what):
        if not condition:
            failures.append(what)

    catalogues = {code: parse_catalogue(planted(code)) for code in ("fi", "de")}
    expect(parse_languages("# a comment\nfi 0\nen 0\nde 3  # note\n") == ["fi", "de"], "languages.txt read wrong")
    listed = parse_lookups(PLANTED_LIST, "planted")
    expect(("MainWindow", "Two\tparts\non two lines", "") in listed, "an escaped lookup was read wrong")
    expect(parse_lookups(format_lookups(listed), "written") == listed, "the list does not read back as written")
    try:
        parse_lookups("MainWindow\tOpen\n", "short")
        failures.append("a line of two fields was taken as a lookup")
    except ValueError:
        pass

    # The planted list: "Open" unfinished in de only; the Qt context, the
    # model's message and the text without a letter are not checked.
    problems, _ = check(listed, catalogues)
    expect(len(problems) == 1, "the planted list: %d problems, 1 expected: %r" % (len(problems), problems))
    expect(problems and problems[0].startswith('MainWindow: "Open": not translated in this context in de;'),
           "the unfinished text in de was not reported by its language: %r" % problems)

    # Every catalogue complete: no problem.
    complete = {code: dict(messages) for code, messages in catalogues.items()}
    complete["de"][("MainWindow", "Open", "")] = True
    expect(check(listed, complete) == ([], []), "complete catalogues were reported: %r" % (check(listed, complete),))

    # The reported case: a label looked up in Choice, marked only in QObject:
    # every language misses it, and the hint names the other context.
    choice = dict(listed)
    choice[("Choice", "Horizontal", "")] = "-"
    problems, _ = check(choice, complete)
    expect(len(problems) == 1 and "in every language" in problems[0] and "only in the context QObject" in problems[0],
           "a text translated only in another context was not reported so: %r" % problems)

    # A text with the wrong disambiguation is another text.
    other_side = {("MainWindow", "Side", "a sketch's side"): "-"}
    expect(len(check(other_side, complete)[0]) == 1, "a text with another disambiguation was taken as translated")

    # A lookup the walk found only without its context.
    without = {("MainWindow", "Open", ""): "without-context"}
    problems, _ = check(without, complete)
    expect(len(problems) == 1 and "only without its context" in problems[0],
           "a lookup found without its context was not reported: %r" % problems)

    # A text no catalogue has in any context: stale when the sources do not
    # write it (a branch the tree does not have; not counted), a gap when
    # they do (marked nowhere). The sources are planted, one literal with an
    # escaped line end and a raw one; "Gone text" only in a comment and
    # inside a longer literal, which do not write it (mitcad#3978: a doc
    # comment kept a replaced tooltip's lookup failing).
    sources = ('tr("Marked nowhere");\nconst char* kTwo = "Two\\nlines";\nlet raw = r#"Raw "quoted" text"#;\n'
               '/// Gone text of an old tooltip\ntr("Gone text, now longer");\n')
    written = writer(lambda: [sources])
    expect(written("Marked nowhere") and written("Two\nlines") and written('Raw "quoted" text'),
           "the sources' literals were not found")
    expect(not written("Gone text") and not written("Marked"),
           "a text met in a comment or inside a longer literal was taken as written")
    # The sources as several files (mitcad#6038): each file's literals are
    # found, a line of the second file's that continues the first file's
    # open quote too (as in the sources joined), code before a quote not.
    several = writer(lambda: ['tr("First file");\nauto open = "', 'Continued";\ntr("Second file");\n'])
    expect(several("First file") and several("Second file") and several("\nContinued") and
           not several("tr("), "the literals of several source files were not told apart")
    # The sources read from a tree (mitcad#7683): every folder of app/ and
    # core/ at any depth, but no test's source, catalogue or other file.
    with tempfile.TemporaryDirectory() as root:
        for path, text in (("app/Top.cpp", "top"), ("app/a/b/Deep.hpp", "deep"), ("core/model/src/lib.rs", "model"),
                           ("app/tests/unit/Test.cpp", "test"), ("core/model/tests/it.rs", "test"),
                           ("core/model-tests/api/it.rs", "test"), ("app/translations/old.cpp", "catalogue"),
                           ("app/a/notes.md", "notes"), ("tools/Tool.cpp", "tool")):
            os.makedirs(os.path.dirname(os.path.join(root, path)), exist_ok=True)
            with open(os.path.join(root, path), "w", encoding="utf-8") as f:
                f.write(text)
        texts = source_texts(root)
        expect(texts == ["top", "deep", "model"], "the sources read from a tree were %r" % texts)

    gone = {("MainWindow", "Gone text", ""): "-", ("MainWindow", "Marked nowhere", ""): "-",
            ("MainWindow", "Two\nlines", ""): "-", ("MainWindow", "Open", ""): "-"}
    problems, stale = check(gone, complete, written)
    expect(stale == [("MainWindow", "Gone text", "")], "the stale lookups were %r" % stale)
    expect(len(problems) == 2 and all("no catalogue has it" in problem for problem in problems),
           "the texts the sources write and no catalogue has were not reported: %r" % problems)

    # The refresh: the walk's new lookup is written and named; a listed one
    # the walk did not reach stays while the catalogues have its text, goes
    # when they do not; the lookups that are not checked are not written.
    recorded = parse_lookups("MainWindow\tOpen\t\t-\nMainWindow\tNew text\t\t-\nQFileDialog\tLook in:\t\t-\n"
                             "MainWindow\tOpen\t\t-\n", "recorded")
    stale = dict(listed)
    stale[("MainWindow", "Removed text", "")] = "-"
    written, new = refresh(recorded, stale, catalogues)
    expect(new == [("MainWindow", "New text", "")], "the refresh named %r as new" % new)
    expect(("MainWindow", "Side", "a body's side") in written, "the refresh dropped a listed text the catalogues have")
    expect(("MainWindow", "Removed text", "") not in written, "the refresh kept a text the catalogues lack")
    expect(not any(key[0] in QT_CONTEXTS or key[0] == MODEL_CONTEXT for key in written),
           "the refresh wrote a lookup that is not checked")
    written, new = refresh(parse_lookups("MainWindow\tOpen\t\t-\n", "again"), written, catalogues)
    expect(new == [], "a refresh with nothing new named %r" % new)

    # The refresh's exit status (mitcad#3036): a list that changed is told
    # from an error, so that the walk under check-all hands the written list
    # over instead of failing; a list as listed is 0.
    _, lines, status = refresh_outcome(recorded, stale, catalogues, "lookups.tsv")
    expect(status == LIST_CHANGED and 'new lookup: MainWindow: "New text"' in lines,
           "a refresh with a new lookup: status %r, lines %r" % (status, lines))
    gone_only = dict(written)
    gone_only[("MainWindow", "Removed text", "")] = "-"
    _, lines, status = refresh_outcome(written, gone_only, catalogues, "lookups.tsv")
    expect(status == LIST_CHANGED and not any(line.startswith("new lookup:") for line in lines),
           "a refresh that only dropped a listed text: status %r, lines %r" % (status, lines))
    again, lines, status = refresh_outcome(written, written, catalogues, "lookups.tsv")
    expect(status == 0 and again == written, "a refresh as listed: status %r, lines %r" % (status, lines))
    again, lines, status = refresh_outcome({}, written, catalogues, "lookups.tsv")
    expect(status == 1 and again is None and status != LIST_CHANGED,
           "a refresh of no recorded lookup: status %r, lines %r" % (status, lines))

    if failures:
        for failure in failures:
            print("translation lookups self-test failed: %s" % failure)
        return 1
    print("translation lookups self-test: the planted gaps reported, and only those")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("translations", nargs="?", help="app/translations")
    parser.add_argument("--lookups", help="the list (default: TRANSLATIONS/lookups.tsv)")
    parser.add_argument("--refresh", metavar="RECORDED", help="write the list from a walk's recorded lookups")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if not args.translations or not os.path.isdir(args.translations):
        parser.error("give the folder app/translations")
    path = args.lookups or os.path.join(args.translations, "lookups.tsv")
    try:
        catalogues = read_catalogues(args.translations)
        listed = parse_lookups(read(path), path) if os.path.exists(path) else {}
        if args.refresh:
            recorded = parse_lookups(read(args.refresh), args.refresh)
            written, lines, status = refresh_outcome(recorded, listed, catalogues, path)
            if written is not None and (written != listed or not os.path.exists(path)):
                with open(path, "w", encoding="utf-8", newline="\n") as f:
                    f.write(format_lookups(written))
            for line in lines:
                print(line if written is not None else "%s (%s)" % (line, args.refresh))
            return status
    except (OSError, ValueError, ET.ParseError) as error:
        print("translation lookups: %s" % error)
        return 1
    if not listed:
        print("translation lookups: %s holds no lookup: run the command walk (tools/ui-command-walk.sh), "
              "which writes it, and commit it" % path)
        return 1
    root = os.path.dirname(os.path.dirname(os.path.abspath(args.translations)))
    problems, stale = check(listed, catalogues, writer(lambda: source_texts(root)))
    for problem in problems:
        print(problem)
    if stale:
        print("translation lookups: note: %d listed lookups are of texts no catalogue has and no source writes "
              "(a branch this tree does not have, or a text taken out); not counted, the walk's next refresh "
              "drops them" % len(stale))
    if problems:
        print("translation lookups: %d of the looked-up texts are not translated in the context they are looked "
              "up in, in %d languages (docs/translations.md, \"The lookup check\")" % (len(problems), len(catalogues)))
        return 1
    count = sum(1 for key in listed if checked(key)) - len(stale)
    print("translation lookups: each of %d looked-up texts is translated in its context in %d languages"
          % (count, len(catalogues)))
    return 0


if __name__ == "__main__":
    sys.exit(main())

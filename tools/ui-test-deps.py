#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What each Linux UI test uses of the test library and of the UI test driver.

The scoped check (tools/check-all.sh, `--ui auto`) reruns a UI test when a
file it depends on changed (docs/development.md, "UI tests by what
changed"). Two of those files are shared by hundreds of tests and change in
most bundles; this helper narrows them to what each test uses (mitcad#2173):

- The test library (tools/ui-test-lib.sh): a test depends on the library's
  top-level code and on the functions it calls, directly or through other
  functions. A function counts when its name appears as a word in the test's
  material (below), in the top-level code or in a function that counts, so a
  function passed by name (`ui_step "..." ui_key l`) counts too. The other
  library files (ui-image-stats.py, xwd2png.py, ui-visible-text-allow.txt)
  count when that text names them.
- The UI test driver: a test that declares app/framework/TestDriver.cpp
  depends on TestDriver.cpp (the parser, the input, the common steps),
  TestDriverSupport.hpp, and the area files (app/framework/TestDriver*.cpp)
  whose steps its material names. An area file's steps are the names of its
  spec table (`{"step-name", min, max, TestDriver::k...}`). A step name
  written with a variable (`expect-view-$kind`) counts every step it can
  stand for.

A test's material is its script and the files it names, followed through
the files they name: the scripts and fixtures under tools/ui-scripts/
(`ui-scripts/<name>`, a $variable in the name standing for any text and every
name taken as a prefix) and the files of tools/ named by their name
(`ui-timber-lib.sh`, `ui-chat-test.py`, other tests' scripts). The library
itself is not material: its functions count as above.

Usage:
  ui-test-deps.py plan [--root DIR]   one line per Linux UI test:
                                      name, library digest, driver files
                                      (with --reference: the same lines from
                                      the slow first implementation, to
                                      compare with; mitcad#5181)
  ui-test-deps.py --self-test [--work DIR] [--repo DIR]
                                      checks itself on a small tree it writes
                                      in DIR (default build/ui-test-deps-self-test;
                                      overwritten, never removed), and with
                                      --repo a checkout's driver files
                                      (repo_check; the ctest repo.ui-test-deps)
"""
import argparse
import bisect
import fnmatch
import glob
import hashlib
import os
import re
import sys

LIBRARY = 'tools/ui-test-lib.sh'
LIBRARY_FILES = ['tools/ui-image-stats.py', 'tools/xwd2png.py', 'tools/ui-visible-text-allow.txt']
DRIVER = 'app/framework/TestDriver.cpp'
DRIVER_CORE = ['app/framework/TestDriver.cpp', 'app/framework/TestDriverSupport.hpp']
DRIVER_AREAS = 'app/framework/TestDriver?*.cpp'

FUNCTION_START = re.compile(r'^([A-Za-z_][A-Za-z0-9_]*)\(\)\s*\{')
SPEC = re.compile(r'^\s*\{"([a-z0-9-]+)",\s*-?\d+,\s*-?\d+,\s*TestDriver::k', re.M)
WORD = re.compile(r'[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)*')
# A step name's start before a variable ("expect-view-$kind") and its end
# after one ("$kind-pixel").
PREFIX = re.compile(r'(?<![A-Za-z0-9_-])([a-z][a-z0-9]*(?:-[a-z0-9]+)*-)\$')
SUFFIX = re.compile(r'\$\{?[A-Za-z0-9_]+\}?(-[a-z0-9]+(?:-[a-z0-9]+)*)(?![A-Za-z0-9_-])')
SCRIPT_REF = re.compile(r'ui-scripts/([A-Za-z0-9_.${}*/-]+)')
# The folder itself named (a path made of it later): all of it.
FOLDER_REF = re.compile(r'ui-scripts(?!/?[A-Za-z0-9_.${*-])')
TOOL_REF = re.compile(r'([A-Za-z0-9_.${}-]+\.(?:sh|py))(?![A-Za-z0-9_])')
VARIABLE = re.compile(r'\$\{[^}]*\}|\$[A-Za-z0-9_]+')


def parse_library(text):
    """The library's top-level code and its functions: (top, {name: text}).
    The comment lines right above a function belong to it."""
    top = []
    functions = {}
    comments = []
    lines = text.split('\n')
    i = 0
    while i < len(lines):
        line = lines[i]
        match = FUNCTION_START.match(line)
        if match:
            body = [line]
            if line.rstrip().endswith('{'):
                i += 1
                while i < len(lines) and not lines[i].startswith('}'):
                    body.append(lines[i])
                    i += 1
                if i < len(lines):
                    body.append(lines[i])
            functions[match.group(1)] = '\n'.join(comments + body)
            comments = []
        elif line.startswith('#'):
            comments.append(line)
        else:
            top.extend(comments)
            comments = []
            top.append(line)
        i += 1
    top.extend(comments)
    return '\n'.join(top), functions


MAGIC = re.compile(r'[*?[]')


class Tree:
    """The files of a checkout, read once. `glob` lists each folder once and
    matches the patterns against that listing; with `plain` it asks the
    system's glob every time (the reference implementation, `plan_reference`)."""

    def __init__(self, root, plain=False):
        self.root = root
        self.plain = plain
        self.texts = {}
        self.words = {}
        self.refs = {}
        self.listings = {}
        self.globs = {}

    def path(self, rel):
        return os.path.join(self.root, rel)

    def text(self, rel):
        if rel not in self.texts:
            try:
                with open(self.path(rel), encoding='utf-8', errors='replace') as f:
                    self.texts[rel] = f.read()
            except OSError:
                self.texts[rel] = ''
        return self.texts[rel]

    def word_set(self, rel):
        if rel not in self.words:
            self.words[rel] = set(WORD.findall(self.text(rel)))
        return self.words[rel]

    def glob_plain(self, pattern):
        """The files matching, as paths relative to the root with "/" on
        every system (the names the rest compares with, such as DRIVER)."""
        found = []
        for path in glob.glob(self.path(pattern)):
            if os.path.isfile(path):
                found.append(os.path.relpath(path, self.root).replace(os.sep, '/'))
        return found

    def listing(self, folder):
        """The entries of a folder, read once: their names sorted by the
        system's case rule, those names and whether each is a file."""
        if folder not in self.listings:
            entries = []
            try:
                with os.scandir(self.path(folder)) as it:
                    for entry in it:
                        try:
                            is_file = entry.is_file()
                        except OSError:
                            is_file = False
                        entries.append((os.path.normcase(entry.name), entry.name, is_file))
            except OSError:
                pass
            entries.sort()
            self.listings[folder] = ([entry[0] for entry in entries], entries)
        return self.listings[folder]

    def glob(self, pattern):
        """What `glob_plain` finds, from the folder listings: a pattern whose
        last part alone has wildcards is matched against its folder's listing
        (only the names that start with its text before the first wildcard;
        a hidden name only for a pattern starting with a dot, as the
        system's glob does). Any other pattern, such as one with a wildcard
        in a folder's name, goes to the system's glob once."""
        if self.plain:
            return self.glob_plain(pattern)
        if pattern in self.globs:
            return list(self.globs[pattern])
        folder, _, name = pattern.rpartition('/')
        parts = folder.split('/')
        if not folder or MAGIC.search(folder) or any(part in ('', '.', '..') for part in parts) or not name:
            found = self.glob_plain(pattern)
        elif not MAGIC.search(name):
            found = [pattern] if os.path.isfile(self.path(pattern)) else []
        else:
            keys, entries = self.listing(folder)
            start = os.path.normcase(name[:MAGIC.search(name).start()])
            hidden = name.startswith('.')
            found = []
            for i in range(bisect.bisect_left(keys, start), len(keys)):
                if not keys[i].startswith(start):
                    break
                _, entry, is_file = entries[i]
                if is_file and (hidden or not entry.startswith('.')) and fnmatch.fnmatch(entry, name):
                    found.append(folder + '/' + entry)
        self.globs[pattern] = found
        return list(found)


def references(tree, rel):
    """The files of tools/ that the file `rel` names."""
    if rel in tree.refs:
        return tree.refs[rel]
    text = tree.text(rel)
    found = set()
    refs = SCRIPT_REF.findall(text)
    if FOLDER_REF.search(text):
        refs.append('*')
    for ref in refs:
        pattern = VARIABLE.sub('*', ref).rstrip('.')
        for path in tree.glob('tools/ui-scripts/' + pattern + '*'):
            if not path.endswith('.json'):
                found.add(path)
    for ref in TOOL_REF.findall(text):
        pattern = VARIABLE.sub('*', ref)
        if pattern.strip('*.') in ('sh', 'py', ''):
            continue
        found.update(tree.glob('tools/' + pattern))
    found.discard(LIBRARY)
    tree.refs[rel] = found
    return found


def material(tree, test):
    """The test's script and the files it names, followed through them."""
    start = 'tools/ui-%s-test.sh' % test
    seen = {start}
    todo = [start]
    while todo:
        rel = todo.pop()
        for path in sorted(references(tree, rel)):
            if path not in seen:
                seen.add(path)
                todo.append(path)
    return sorted(seen)


class Library:
    def __init__(self, tree):
        self.tree = tree
        self.top, self.functions = parse_library(tree.text(LIBRARY))
        self.top_words = set(WORD.findall(self.top))
        self.function_words = {name: set(WORD.findall(text)) for name, text in self.functions.items()}

    def reachable(self, words):
        """The functions the words name, and those they name in turn."""
        names = set(self.functions)
        found = (words | self.top_words) & names
        todo = list(found)
        while todo:
            name = todo.pop()
            for other in self.function_words[name] & names:
                if other not in found:
                    found.add(other)
                    todo.append(other)
        return found

    def digest(self, words, texts):
        functions = sorted(self.reachable(words))
        digest = hashlib.md5()
        digest.update(b'top\n' + self.top.encode())
        for name in functions:
            digest.update(('\nfunction %s\n' % name).encode() + self.functions[name].encode())
        named = '\n'.join([self.top] + [self.functions[name] for name in functions] + texts)
        for rel in LIBRARY_FILES:
            if os.path.basename(rel) in named and os.path.exists(self.tree.path(rel)):
                with open(self.tree.path(rel), 'rb') as f:
                    digest.update(('\nfile %s\n' % rel).encode() + f.read())
        return digest.hexdigest(), functions


class Driver:
    def __init__(self, tree):
        self.steps = {}  # step name -> area file
        for rel in sorted(tree.glob(DRIVER_AREAS)):
            if rel == DRIVER:
                continue
            for name in SPEC.findall(tree.text(rel)):
                self.steps.setdefault(name, rel)

    def files(self, words, text):
        used = set()
        for word in words:
            if word in self.steps:
                used.add(self.steps[word])
        for prefix in PREFIX.findall(text):
            used.update(rel for name, rel in self.steps.items() if name.startswith(prefix))
        for suffix in SUFFIX.findall(text):
            used.update(rel for name, rel in self.steps.items() if name.endswith(suffix))
        return DRIVER_CORE + sorted(used)


def text_facts(text, wanted):
    """What the plan needs of a text: its words that name a library function
    or a driver step, the step-name prefixes and suffixes written around a
    variable, and the library files it names. None of these spans a line
    break, so a text joined of several (with line breaks between them) has
    the union of their facts."""
    return (frozenset(WORD.findall(text)) & wanted, frozenset(PREFIX.findall(text)),
            frozenset(SUFFIX.findall(text)),
            frozenset(rel for rel in LIBRARY_FILES if os.path.basename(rel) in text))


def union_facts(parts):
    words, prefixes, suffixes, named = set(), set(), set(), set()
    for part in parts:
        words |= part[0]
        prefixes |= part[1]
        suffixes |= part[2]
        named |= part[3]
    return frozenset(words), frozenset(prefixes), frozenset(suffixes), frozenset(named)


def closure_facts(tree, starts, own):
    """The facts of each start's material (`material`: the file and the files
    it names, followed through them): the strongly connected parts of the
    reference graph (Tarjan's algorithm, without recursion), each part's
    facts its files' own and those of the parts it names, which are done
    before it. Each file and each reference is visited once, whatever the
    number of tests that reach it."""
    index, low, result = {}, {}, {}
    stack, on_stack = [], set()
    for start in starts:
        if start in index:
            continue
        index[start] = low[start] = len(index)
        stack.append(start)
        on_stack.add(start)
        work = [(start, iter(sorted(references(tree, start))))]
        while work:
            node, children = work[-1]
            descended = False
            for child in children:
                if child not in index:
                    index[child] = low[child] = len(index)
                    stack.append(child)
                    on_stack.add(child)
                    work.append((child, iter(sorted(references(tree, child)))))
                    descended = True
                    break
                if child in on_stack:
                    low[node] = min(low[node], index[child])
            if descended:
                continue
            work.pop()
            if work:
                parent = work[-1][0]
                low[parent] = min(low[parent], low[node])
            if low[node] != index[node]:
                continue
            members = []
            while True:
                member = stack.pop()
                on_stack.discard(member)
                members.append(member)
                if member == node:
                    break
            inside = set(members)
            parts = [own(member) for member in members]
            seen = set()
            for member in members:
                for child in references(tree, member):
                    if child not in inside and id(result[child]) not in seen:
                        seen.add(id(result[child]))
                        parts.append(result[child])
            facts = union_facts(parts)
            for member in members:
                result[member] = facts
    return result


def plan(root, out):
    """One line per Linux UI test (name, library digest, driver files), the
    same lines as `plan_reference` in time linear in the tree (mitcad#5181):
    folders are listed once, each file's facts are read once and each
    test's material is summed up once per strongly connected part of the
    reference graph, not once per test that reaches it."""
    tree = Tree(root)
    library = Library(tree)
    driver = Driver(tree)
    steps = set(driver.steps)
    wanted = frozenset(set(library.functions) | steps)
    own = {}

    def file_facts(rel):
        if rel not in own:
            own[rel] = text_facts(tree.text(rel), wanted)
        return own[rel]

    top_facts = text_facts(library.top, wanted)
    function_facts = {name: text_facts(text, wanted) for name, text in library.functions.items()}
    # The driver's steps the library's code names: all its words, not only
    # those of `wanted` (the same set for the steps).
    top_steps = library.top_words & steps
    function_steps = {name: words & steps for name, words in library.function_words.items()}
    library_bytes = {}
    for rel in LIBRARY_FILES:
        if os.path.exists(tree.path(rel)):
            with open(tree.path(rel), 'rb') as f:
                library_bytes[rel] = f.read()
    prefix_files, suffix_files, reachable = {}, {}, {}
    tests = []
    for script in sorted(tree.glob('tools/ui-*-test.sh')):
        test = os.path.basename(script)[len('ui-'):-len('-test.sh')]
        if not test.startswith('macos'):
            tests.append((test, 'tools/ui-%s-test.sh' % test))
    closure = closure_facts(tree, [start for _, start in tests], file_facts)
    for test, start in tests:
        words, prefixes, suffixes, named = closure[start]
        if words not in reachable:
            reachable[words] = sorted(library.reachable(set(words)))
        functions = reachable[words]
        digest = hashlib.md5()
        digest.update(b'top\n' + library.top.encode())
        for name in functions:
            digest.update(('\nfunction %s\n' % name).encode() + library.functions[name].encode())
        lib_facts = union_facts([top_facts] + [function_facts[name] for name in functions])
        named = named | lib_facts[3]
        for rel in LIBRARY_FILES:
            if rel in named and rel in library_bytes:
                digest.update(('\nfile %s\n' % rel).encode() + library_bytes[rel])
        # The driver's steps in the material and in the library code it runs.
        used = set()
        driver_words = (words & steps) | top_steps
        for name in functions:
            driver_words = driver_words | function_steps[name]
        for word in driver_words:
            used.add(driver.steps[word])
        for prefix in prefixes | lib_facts[1]:
            if prefix not in prefix_files:
                prefix_files[prefix] = {rel for name, rel in driver.steps.items() if name.startswith(prefix)}
            used |= prefix_files[prefix]
        for suffix in suffixes | lib_facts[2]:
            if suffix not in suffix_files:
                suffix_files[suffix] = {rel for name, rel in driver.steps.items() if name.endswith(suffix)}
            used |= suffix_files[suffix]
        out.write('%s\t%s\t%s\n' % (test, digest.hexdigest(), ' '.join(DRIVER_CORE + sorted(used))))


def plan_reference(root, out):
    """The plan as first written (mitcad#2173): each test's material read
    and joined anew and the system's glob asked for every name. Slow on a
    large tree (its time grows with the tests times the scripts); kept as
    the reference `plan` must agree with (the self-test, `plan --reference`)."""
    tree = Tree(root, plain=True)
    library = Library(tree)
    driver = Driver(tree)
    for script in sorted(tree.glob('tools/ui-*-test.sh')):
        test = os.path.basename(script)[len('ui-'):-len('-test.sh')]
        if test.startswith('macos'):
            continue
        files = material(tree, test)
        words = set()
        for rel in files:
            words |= tree.word_set(rel)
        texts = [tree.text(rel) for rel in files]
        digest, functions = library.digest(words, texts)
        # The driver's steps in the material and in the library code it runs.
        lib_text = '\n'.join([library.top] + [library.functions[name] for name in functions])
        driver_words = words | set(WORD.findall(lib_text))
        driver_files = driver.files(driver_words, '\n'.join(texts + [lib_text]))
        out.write('%s\t%s\t%s\n' % (test, digest, ' '.join(driver_files)))


def write(root, rel, text):
    path = os.path.join(root, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w', encoding='utf-8') as f:
        f.write(text)


def self_test(root):
    root = os.path.abspath(root)
    for rel in ('tools/ui-test-lib.sh', 'tools/xwd2png.py', 'tools/ui-image-stats.py',
                'tools/ui-visible-text-allow.txt', 'tools/ui-helper-lib.sh', 'tools/ui-scripts/a.mitcad-ui',
                'tools/ui-scripts/b.mitcad-ui', 'tools/ui-scripts/b.json', 'tools/ui-one-test.sh',
                'tools/ui-two-test.sh', 'tools/ui-three-test.sh', 'tools/ui-macos-four-test.sh',
                'app/framework/TestDriver.cpp', 'app/framework/TestDriverSupport.hpp',
                'app/framework/TestDriverSketch.cpp', 'app/framework/TestDriverViewPixels.cpp',
                'app/framework/TestDriverModel.cpp', 'tools/ui-five-test.sh', 'tools/ui-cycle-a.sh',
                'tools/ui-cycle-b.sh', 'tools/ui-scripts/.c.mitcad-ui', 'tools/ui-scripts/sub/c.mitcad-ui',
                'tools/ui-scripts/sub/d.mitcad-ui'):
        write(root, rel, '')
    write(root, 'tools/ui-test-lib.sh', '\n'.join([
        '# The library.',
        'UI_LOG=x',
        'trap ui_cleanup EXIT',
        '# ui_cleanup: at the exit.',
        'ui_cleanup() {',
        '  :',
        '}',
        'ui_at() { echo 1; }',
        '# ui_key key: a key.',
        'ui_key() {',
        '  ui_at 1 2',
        '}',
        'ui_shot() {',
        '  python3 "$here/xwd2png.py"',
        '}',
        'ui_drive() {',
        '  echo "expect-model-busy no" > "$UI_DIR/s"',
        '}',
        '']))
    write(root, 'app/framework/TestDriver.cpp', '{"key", 1, -1, TestDriver::kInputOfTarget},\n')
    write(root, 'app/framework/TestDriverSketch.cpp',
          '    {"sketch-click", 2, 2, TestDriver::kInputOfMain},\n'
          '    {"expect-sketch-text", 1, 1, TestDriver::kIdle},\n'
          '      {"sideways", 0, 30, 0},\n')
    write(root, 'app/framework/TestDriverViewPixels.cpp',
          '    {"capture-view-pixel", 3, 3, TestDriver::kIdle},\n'
          '    {"expect-view-pixel", 3, 4, TestDriver::kIdle},\n')
    write(root, 'app/framework/TestDriverModel.cpp', '    {"expect-model-busy", 1, 1, TestDriver::kPlain},\n')
    write(root, 'tools/ui-scripts/a.mitcad-ui', 'sketch-click 0 0\nkey Return\n')
    write(root, 'tools/ui-scripts/b.mitcad-ui', '# sideways\nexpect-view-pixel 1 2 #fff\n')
    write(root, 'tools/ui-helper-lib.sh', 'helper() { ui_key a; }\n')
    write(root, 'tools/ui-one-test.sh',
          '# check-all sources: app/framework/TestDriver.cpp\n'
          'source "$(dirname "$0")/ui-test-lib.sh"\n'
          'export MITCAD_TEST_INPUT=$here/ui-scripts/a.mitcad-ui\n')
    write(root, 'tools/ui-two-test.sh',
          'source "$here/ui-test-lib.sh"\n'
          '. "$here/ui-helper-lib.sh"\n'
          'run() { MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui ui_shot; }\n')
    write(root, 'tools/ui-three-test.sh',
          'source "$here/ui-test-lib.sh"\n'
          'for what in pixel; do echo "capture-view-$what 1 2 x"; done\n'
          'ui_drive\n')
    # Five: scripts in a subfolder, named directly and through a variable
    # folder, and two helpers that name each other.
    write(root, 'tools/ui-five-test.sh',
          'source "$here/ui-test-lib.sh"\n'
          'MITCAD_TEST_INPUT=$here/ui-scripts/sub/c.mitcad-ui\n'
          'for d in sub; do cat "$here/ui-scripts/${d}/d.mitcad-ui"; done\n'
          '. "$here/ui-cycle-a.sh"\n')
    write(root, 'tools/ui-cycle-a.sh', '. "$here/ui-cycle-b.sh"\n')
    write(root, 'tools/ui-cycle-b.sh', '. "$here/ui-cycle-a.sh"\necho "expect-model-$what"\n')
    write(root, 'tools/ui-scripts/sub/c.mitcad-ui', 'sketch-click 1 1\n')
    write(root, 'tools/ui-scripts/sub/d.mitcad-ui', 'capture-view-$v 1 1\n')
    # A hidden script: no wildcard name takes it (two's ui-scripts/$1 does not).
    write(root, 'tools/ui-scripts/.c.mitcad-ui', 'expect-model-busy no\n# xwd2png.py\n')
    import io
    failures = []

    def expect(what, condition):
        if not condition:
            failures.append(what)

    def run_plan(what):
        """The plan, checked against the reference implementation."""
        out = io.StringIO()
        plan(root, out)
        reference = io.StringIO()
        plan_reference(root, reference)
        expect('the plan agrees with plan_reference ' + what, out.getvalue() == reference.getvalue())
        return out.getvalue()

    rows = {}
    for line in run_plan('at first').splitlines():
        name, digest, files = line.split('\t')
        rows[name] = (digest, files.split())

    expect('the macOS tests are left out', 'macos-four' not in rows)
    expect('four Linux tests', sorted(rows) == ['five', 'one', 'three', 'two'])
    core = ['app/framework/TestDriver.cpp', 'app/framework/TestDriverSupport.hpp']
    expect('one: its script\'s sketch step\'s area (its key step is the core\'s)',
           rows['one'][1] == core + ['app/framework/TestDriverSketch.cpp'])
    expect('two: every script of ui-scripts/$1 (a and b), not the other table\'s "sideways"',
           rows['two'][1] == core + ['app/framework/TestDriverSketch.cpp', 'app/framework/TestDriverViewPixels.cpp'])
    expect('three: capture-view-$what stands for capture-view-pixel; the library function\'s step counts',
           rows['three'][1] == core + ['app/framework/TestDriverModel.cpp', 'app/framework/TestDriverViewPixels.cpp'])
    expect('five: the subfolder\'s scripts and the helpers\' cycle',
           rows['five'][1] == core + ['app/framework/TestDriverModel.cpp', 'app/framework/TestDriverSketch.cpp',
                                      'app/framework/TestDriverViewPixels.cpp'])
    expect('five and one: the same library digest (no library file named, only the top-level code)',
           rows['five'][0] == rows['one'][0])
    tree = Tree(root)
    library = Library(tree)
    expect('the library\'s functions', sorted(library.functions) == ['ui_at', 'ui_cleanup', 'ui_drive', 'ui_key',
                                                                      'ui_shot'])
    expect('a comment above a function is the function\'s', '# ui_key key' in library.functions['ui_key'])
    expect('the top-level code', 'UI_LOG=x' in library.top and 'ui_key()' not in library.top)
    one = set(WORD.findall(tree.text('tools/ui-one-test.sh')))
    expect('one reaches ui_cleanup through the trap only', library.reachable(one) == {'ui_cleanup'})
    two = set()
    for rel in material(tree, 'two'):
        two |= tree.word_set(rel)
    expect('two reaches ui_key and ui_at through its helper library, ui_shot directly',
           library.reachable(two) == {'ui_cleanup', 'ui_key', 'ui_at', 'ui_shot'})
    expect('the material of two', material(tree, 'two') == [
        'tools/ui-helper-lib.sh', 'tools/ui-scripts/a.mitcad-ui', 'tools/ui-scripts/b.mitcad-ui',
        'tools/ui-two-test.sh'])
    expect('the material of five', material(tree, 'five') == [
        'tools/ui-cycle-a.sh', 'tools/ui-cycle-b.sh', 'tools/ui-five-test.sh', 'tools/ui-scripts/sub/c.mitcad-ui',
        'tools/ui-scripts/sub/d.mitcad-ui'])
    expect('the listing glob and the system\'s glob agree',
           all(sorted(tree.glob(pattern)) == sorted(tree.glob_plain(pattern)) for pattern in (
               'tools/ui-scripts/*', 'tools/ui-scripts/.*', 'tools/ui-scripts/b*', 'tools/ui-scripts/sub/*',
               'tools/ui-scripts/*/d*', 'tools/ui-scripts/../ui-one-test.sh', 'tools/ui-*-test.sh',
               'tools/ui-helper-lib.sh', 'tools/missing.sh', 'tools/missing/*', 'app/framework/TestDriver?*.cpp')))
    # A change in a function only the second test reaches changes only its digest.
    before = {name: row[0] for name, row in rows.items()}
    write(root, 'tools/ui-test-lib.sh', tree.text('tools/ui-test-lib.sh').replace('ui_at 1 2', 'ui_at 1 3'))
    write(root, 'tools/xwd2png.py', '# changed\n')
    after = {line.split('\t')[0]: line.split('\t')[1] for line in run_plan('after a change').splitlines()}
    expect('a change in ui_key and xwd2png.py changes two only',
           after['one'] == before['one'] and after['three'] == before['three'] and after['two'] != before['two'])
    write(root, 'tools/ui-test-lib.sh', Tree(root).text('tools/ui-test-lib.sh').replace('UI_LOG=x', 'UI_LOG=y'))
    changed = {line.split('\t')[0]: line.split('\t')[1] for line in run_plan('after a top-level change').splitlines()}
    expect('a change in the top-level code changes all',
           all(changed[name] != after[name] for name in ('one', 'two', 'three')))
    for failure in failures:
        print('FAIL ' + failure)
    print('ui-test-deps self-test: %s' % ('FAILED' if failures else 'ok'))
    return 1 if failures else 0


def repo_check(root):
    """The checkout's driver files: each step in one file's spec table, every
    area file's step a name with a hyphen (a plain word such as `workspace`
    is in most scripts' text, so it would count that area for nearly every
    test: such a step stays in TestDriver.cpp), and a plan for every test."""
    tree = Tree(root)
    failures = []
    owner = {}
    for rel in sorted(tree.glob(DRIVER_AREAS)) + [DRIVER]:
        for name in SPEC.findall(tree.text(rel)):
            if name in owner and owner[name] != rel:
                failures.append('step %s is in %s and %s' % (name, owner[name], rel))
            owner.setdefault(name, rel)
            if rel != DRIVER and '-' not in name:
                failures.append('step %s of %s is a plain word: keep it in %s' % (name, rel, DRIVER))
    if not any(rel == DRIVER for rel in owner.values()):
        failures.append('no step spec found in %s' % DRIVER)
    import io
    out = io.StringIO()
    plan(root, out)
    rows = out.getvalue().splitlines()
    if not rows or any(len(row.split('\t')) != 3 for row in rows):
        failures.append('the plan of %s has no rows or a row without its three fields' % root)
    for failure in failures:
        print('FAIL ' + failure)
    print('ui-test-deps repo check: %s (%d steps, %d tests)' % ('FAILED' if failures else 'ok', len(owner), len(rows)))
    return 1 if failures else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('command', nargs='?', choices=['plan'])
    parser.add_argument('--root', default='.')
    parser.add_argument('--reference', action='store_true',
                        help='with plan: the first, slow implementation (plan_reference), to compare with')
    parser.add_argument('--self-test', action='store_true')
    parser.add_argument('--work', default=os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'build',
                                                       'ui-test-deps-self-test'),
                        help='the folder the self-test writes its tree in (overwritten, never removed)')
    parser.add_argument('--repo', help='with --self-test: also check this checkout (repo_check)')
    args = parser.parse_args()
    if args.self_test:
        status = self_test(args.work)
        if args.repo:
            status |= repo_check(os.path.abspath(args.repo))
        return status
    if args.command != 'plan':
        parser.error('plan or --self-test')
    (plan_reference if args.reference else plan)(os.path.abspath(args.root), sys.stdout)
    return 0


if __name__ == '__main__':
    sys.exit(main())

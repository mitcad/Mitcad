#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Splits the Docked passes of the Linux UI tests into tests of their own
(mitcad#5991; docs/development.md, "Linux UI tests").

The UI tests start the app in the app's own default layout, Floating
(tools/ui-test-lib.sh, ui_start_app). A test script that also runs a Docked
pass keeps that pass, but runs it only as the test ui-<name>-docked: a
generated twin, tools/ui-<name>-docked-test.sh, that sources the script.
The test library tells the two runs apart by the test's name
(UI_LAYOUT_PASS: docked when the name has the word "docked"). The plain run
leaves the Docked passes out. The twin runs the script as it ran before
(the default layout Docked, every part), but for the Floating pass of a loop
over the layouts alone, so that a Docked pass that builds on an earlier
part (presets saved, a place kept for the next start) still has it. The
twins are in the twice-daily category of tools/test-categories.tsv (owner
22.12.2026).

What this tool changes in a tools/ui-<name>-test.sh (not the macOS ones,
nor a test whose name already says "docked", which is a Docked test as a
whole):

- A loop over the layouts alone (`for layout in floating docked; do`, or a
  loop named chrome or layout over a variable) gets
  `ui_layout_pass "$layout" || continue` at the head of its body: one pass
  in each run. A loop whose items name a layout among other things
  ("docked light", reverse-pan-restored:docked) gets
  `ui_layout_part "$run" || continue`: the plain run leaves its Docked
  items out, the twin makes them all.
- A top-level call that runs a Docked pass (a function of the script, or
  ui_start_app, given --chrome=docked, chrome=docked before it, or Docked
  as its first argument: `hole_on_top "Docked" --chrome=docked`) is
  wrapped, with the top-level steps that follow it (the steps in its app,
  the checks of its log after the app ended; up to the next start, pass,
  function or ui_finish, the trailing steps that do not use the app left
  out), in `if ui_layout_part docked; then ... fi`. A pass whose app the
  script goes on using after a function defined in between, or which sets a
  variable that later steps read, is left as it is (a warning names it).
- A test whose Docked passes were found gets its twin, as does one that
  calls a library function with a Docked run of its own (LIBRARY_PASSES:
  ui_language_part, but for a language whose script is marked
  "# Layouts: Floating", which runs once, Floating). So does a test of
  the chrome (its name names the Browser, Timeline, panels, cards,
  toolbars, tabs, docks or menus) that leaves a start's layout to the
  default, also beside a --chrome=floating start (mitcad#7356): its twin
  makes those starts Docked. A test that sets UI_DEFAULT_CHROME is about
  the default itself and gets none. A test listed in DOCKED_ONLY (its subject is
  the Docked layout itself) gets `ui_layout_only docked` after the test
  library: its plain run passes at once, its twin runs it.
- Each twin, and each test whose name says "docked", gets a line in
  tools/test-categories.tsv (twice-daily, since 2026-12-22) unless it has
  one.

The changes are idempotent: a second run changes nothing, and a run on a
newer tree changes only what new tests add. Fixed work folders of a split
script (`$root/build/ui-<name>`) get ${UI_PASS_SUFFIX-} so that the test and
its twin can run at the same time.

Usage:
  ui-docked-split.py [--root DIR] [--write]   what would change (each file,
                                              each pass), and with --write
                                              writes it; warnings name the
                                              places it could not judge
  ui-docked-split.py --check [--root DIR]     exit 1 when a run would
                                              rewrite a twin or add a
                                              written twin's category line
                                              (the ctest
                                              repo.ui-docked-split); a split
                                              not made yet (another branch's
                                              new Docked pass) is named as
                                              pending, not a failure
  ui-docked-split.py --self-test [--work DIR] checks itself on a small tree
                                              it writes in DIR (default
                                              build/ui-docked-split-self-test;
                                              overwritten, never removed),
                                              and with --check the tree too
"""
import argparse
import os
import re
import shlex
import stat
import sys

TWIN_MARK = '# check-all docked pass of: '
CATEGORY = 'twice-daily'
SINCE = '2026-12-22'
REASON = 'Docked layout, owner 22.12.2026'
# Tests of the chrome by their name: what the user sees or clicks around the
# view (panels, cards, the Browser, the Timeline, toolbars, tabs, menus).
CHROME_NAME = re.compile(r'(^|-)(browser|timeline|panels?|cards?|toolbars?|ribbon|tabs?|docks?|chrome|'
                         r'palette|nav-bar|status|quick-access|menus?|workspaces?)(-|$)')
# Names that say so of something else: wood panels, a drawing's title
# block, a toolpath's holding tabs, the Tab key.
NOT_CHROME = re.compile(r'(^|-)(panel-grain|wood-joint-panels|frame-plate-panel|title-block|placed-tabs|'
                        r'value-editor-tab)(-|$)')
# Tests whose subject is the Docked layout itself, though their name does
# not say so: name -> why. Their plain run passes at once; the twin runs them.
DOCKED_ONLY = {
    'dock-state': "the Docked layout's docks kept between starts",
    'floating-panel-owner': "panels floated from the Docked layout's docks",
    'panel-layouts': 'captured Docked panel layouts',
    'update-keeps-panels': "the Docked layout's floating panels over an update",
}
# Functions of the UI test libraries that run a Docked part of their own
# (ui_layout_pass, UI_LAYOUT_PASS): a test that calls one gets its twin.
LIBRARY_PASSES = re.compile(r'^\s*ui_language_part\b', re.M)
# A language test whose script runs only in the Floating layout (its
# "# Layouts: Floating" line, mitcad#5990) has no Docked run: no twin.
LANGUAGE_PART = re.compile(r'^\s*ui_language_part\s+([A-Za-z_]+)\s*$', re.M)


def floating_only_language(root, text):
    m = LANGUAGE_PART.search(text)
    if not m:
        return False
    path = os.path.join(root, 'tools', 'ui-scripts', 'language-%s.mitcad-ui' % m.group(1))
    try:
        with open(path, encoding='utf-8') as f:
            return re.search(r'^# Layouts: Floating$', f.read(), re.M) is not None
    except OSError:
        return False
# Scripts the split leaves alone: name -> why.
LEAVE = {
    # A later Floating part checks what the Docked part left: left out,
    # the plain run would test another thing.
    'body-edge-look': "the Floating wireframe run checks the edge color and width the Docked run saved",
    'sketch-offset-construction': "the last Floating run starts from the check the Docked run turned off",
}
# Families whose members check-all finds by their name's start (the
# command walk's parts, tools/ui-command-walk-*-test.sh): a twin would join
# them.
LEAVE_FAMILIES = ('command-walk-',)
# Scripts that choose their Docked work by the run's name themselves, with
# the twin this tool writes: name -> what the twin runs. Not split.
OWN_TWIN = {
    'gridfinity-review-pictures': ("the look's Docked narrow pictures (REVIEW_VARIANTS by UI_PASS_SUFFIX, "
                                   'mitcad#5989); the plain run takes the Floating ones'),
}
# A script that reads UI_LAYOUT_PASS itself made its own split, with a
# Docked twin of its own that sets UI_LAYOUT_PASS=docked (mitcad#6063,
# mitcad#6235): left as it is.
OWN_SPLIT = re.compile(r'\$\{?UI_LAYOUT_PASS\b')

CLOSERS = {'}', 'fi', 'done', 'esac', ')', 'then', 'else', 'elif', 'do', ';;', 'in'}
FUNCTION = re.compile(r'^(?:function\s+)?([A-Za-z_][A-Za-z0-9_-]*)\s*\(\)\s*(\{|\(|$)')
HEREDOC = re.compile(r'(?<!<)<<(-?)\s*(["\']?)([A-Za-z_][A-Za-z0-9_]*)\2')
LOOP = re.compile(r'^(\s*)for ([A-Za-z_][A-Za-z0-9_]*) in (.*); do\s*$')
CLOSE_MARKS = re.compile(r'\bui_stop_app\b|TestDriver: done|TestDriver: quit|UI_RUNNER=""')
START = re.compile(r'\bui_start_app\b')
FINISH = re.compile(r'\bui_finish\b')
# The test library's functions that drive or read the app, but for the end,
# the display and the settings written before a start.
APP_USE = re.compile(r'\bui_(?!finish\b|start_display\b|cleanup\b|icons_only\b|open_in_current_window\b|'
                     r'origin_in_millimeters\b|fail[a-z_]*\b)[a-z0-9_]+|\$\{?UI_(LOG|RUNNER|WINDOW|MARK)\b|'
                     r'\bUI_RUNNER=')


def word_re(name):
    return re.compile(r'(?<![A-Za-z0-9_-])' + re.escape(name) + r'(?![A-Za-z0-9_-])')


def shell_words(line):
    """The line's words as the shell splits them, roughly: at blanks outside
    quotes and $( ), up to a comment; the words keep their quotes."""
    words = []
    word = ''
    stack = []
    i = 0
    while i < len(line):
        c = line[i]
        top = stack[-1] if stack else None
        if top == "'":
            if c == "'":
                stack.pop()
        elif c == '\\' and i + 1 < len(line):
            word += line[i:i + 2]
            i += 2
            continue
        elif top == '"' and c == '"':
            stack.pop()
        elif c == '$' and line[i + 1:i + 2] == '(':
            stack.append('(')
            word += '$('
            i += 2
            continue
        elif top in (None, '(') and c in '\'"':
            stack.append(c)
        elif top == '(' and c == '(':
            stack.append('(')
        elif top == '(' and c == ')':
            stack.pop()
        elif top is None and c == '#' and not word:
            break
        elif top is None and c in ' \t':
            if word:
                words.append(word)
            word = ''
            i += 1
            continue
        word += c
        i += 1
    if word:
        words.append(word)
    return words


def leaves_layout(lines, bodies):
    """Whether the script starts the app somewhere without choosing the
    layout: a ui_start_app without one, or a call without one of a function
    that passes its arguments on to ui_start_app. Comments and
    here-documents say nothing."""
    code = []
    joined = ''
    for i, line in enumerate(lines.lines):
        text = line.strip()
        if lines.heredoc[i] or (not joined and text.startswith('#')):
            continue
        if text.endswith('\\'):
            joined += text[:-1] + ' '
            continue
        code.append(joined + text)
        joined = ''
    if any('UI_DEFAULT_CHROME' in line for line in code):
        return False
    given = re.compile(r'"?\$(?:@|\*|[1-9]|\{[@*1-9])')
    names_layout = re.compile(r'chrome|layout|docked|floating', re.I)
    passing = [name for name, body in bodies.items()
               if any(given.search(line.split('ui_start_app', 1)[1]) and not names_layout.search(line)
                      for line in body.replace('\\\n', ' ').split('\n') if 'ui_start_app' in line)]
    for line in code:
        if FUNCTION.match(line) or names_layout.search(line):
            continue
        if START.search(line) and not given.search(line.split('ui_start_app', 1)[1]):
            return True
        if any(word_re(name).search(line) for name in passing):
            return True
    return False


def layout_of(text):
    """'docked' for a text that names the Docked layout, 'floating' for one
    that names the Floating one, else None."""
    low = text.lower()
    if 'docked' in low:
        return 'docked'
    if 'floating' in low:
        return 'floating'
    return None


class Lines:
    """A script's lines with what the shell makes of them: the lines inside
    a here-document (body and end), the lines that start inside a quoted
    string, and the lines that continue the one before (\\, |, &&, ||)."""

    def __init__(self, text):
        self.lines = text.split('\n')
        n = len(self.lines)
        self.heredoc = [False] * n
        self.in_quote = [False] * n
        self.continues = [False] * n
        self.balanced = True
        quote = None
        pending = []
        ends_open = False
        i = 0
        while i < n:
            line = self.lines[i]
            if pending:
                self.heredoc[i] = True
                strip, word = pending[0]
                if (line.lstrip('\t') if strip else line) == word:
                    pending.pop(0)
                i += 1
                continue
            self.in_quote[i] = quote is not None
            self.continues[i] = ends_open
            quote, code = self._scan(line, quote)
            if quote is None:
                # The code keeps the line's columns: the word after a << that
                # is code, read from the line itself (it may be quoted).
                for m in re.finditer(r'(?<!<)<<(?!<)', code):
                    word = HEREDOC.match(line, m.start())
                    if word:
                        pending.append((word.group(1) == '-', word.group(3)))
                stripped = code.rstrip()
                ends_open = (stripped.endswith('\\') or stripped.endswith('|') or stripped.endswith('&&')
                             or stripped.endswith('||'))
            else:
                ends_open = False
            i += 1
        if quote is not None or pending:
            self.balanced = False

    @staticmethod
    def _scan(line, quote):
        """(the quoting open at the line's end, None when none, and the
        line's code outside quotes and comments, quoted parts blanked).
        The quoting is a stack: ' and " strings and $( ) command
        substitutions, which have quotes of their own inside a string."""
        stack = list(quote or ())
        out = []
        i = 0
        n = len(line)
        while i < n:
            c = line[i]
            top = stack[-1] if stack else None
            if top == "'":
                if c == "'":
                    stack.pop()
                out.append(' ')
            elif top == '"':
                if c == '\\' and i + 1 < n:
                    out.append('  ')
                    i += 2
                    continue
                if c == '"':
                    stack.pop()
                elif c == '$' and line[i + 1:i + 2] == '(':
                    stack.append('(')
                    out.append('  ')
                    i += 2
                    continue
                out.append(' ')
            else:
                if c == '\\' and i + 1 < n:
                    out.append(line[i:i + 2])
                    i += 2
                    continue
                if c in '\'"':
                    stack.append(c)
                    out.append(' ')
                elif c == '#' and (i == 0 or line[i - 1] in ' \t;&|('):
                    break
                elif top == '(' and c == '(':
                    stack.append('(')
                    out.append(c)
                elif top == '(' and c == ')':
                    stack.pop()
                    out.append(c)
                elif c == '$' and line[i + 1:i + 2] == '(':
                    stack.append('(')
                    out.append('$(')
                    i += 2
                    continue
                else:
                    out.append(c)
            i += 1
        # A $( ) open at the line's end goes on as code; only quotes carry.
        return (tuple(stack) if any(q in '\'"' for q in stack) else None), ''.join(out)

    def starts_statement(self, i):
        line = self.lines[i]
        if self.heredoc[i] or self.in_quote[i] or self.continues[i]:
            return False
        if not line or line[0] in ' \t#':
            return False
        first = line.split()[0]
        if first in CLOSERS or first.startswith('}') or first.startswith(')') or first.startswith(';;'):
            return False
        return True


class Statement:
    def __init__(self, lines, first, end):
        self.first = first
        self.end = end  # exclusive, trailing blank and comment lines left out
        self.text = '\n'.join(lines.lines[first:end])
        m = FUNCTION.match(lines.lines[first])
        self.function = m.group(1) if m else None

    def words(self):
        try:
            return shlex.split(self.text.replace('\\\n', ' '), comments=True, posix=True)
        except ValueError:
            return None


def statements(lines):
    starts = [i for i in range(len(lines.lines)) if lines.starts_statement(i)]
    result = []
    for k, first in enumerate(starts):
        end = starts[k + 1] if k + 1 < len(starts) else len(lines.lines)
        while end > first + 1 and (not lines.lines[end - 1].strip() or
                                   (lines.lines[end - 1].lstrip().startswith('#') and not lines.heredoc[end - 1]
                                    and not lines.in_quote[end - 1])):
            end -= 1
        result.append(Statement(lines, first, end))
    return result


class Functions:
    """The functions a script can call (its own and those of the UI test
    libraries it names): whether each starts the app and whether it leaves
    the app it started closed (stopped, or its input script ended it)."""

    def __init__(self, bodies):
        self.bodies = bodies
        self._starts = {}
        self._closes = {}

    def calls(self, text):
        return [name for name in self.bodies if word_re(name).search(text)]

    def is_start(self, statement):
        """The top-level statement starts an app (a pass's call too)."""
        return bool(START.search(statement.text)) or any(self.starts(f) for f in self.calls(statement.text))

    def stops(self, text, seen=()):
        """The text stops the app: ui_stop_app, its input script's end, or a
        function that does (one that starts no app of its own)."""
        if CLOSE_MARKS.search(text):
            return True
        return any(f not in seen and not self.starts(f) and self.stops(self.bodies[f], seen + (f,))
                   for f in self.calls(text))

    def uses_app(self, text, seen=()):
        """The text drives or reads the app: a function of the test library
        (but for ui_finish and the display's), or one of the script's that
        does."""
        if APP_USE.search(text):
            return True
        return any(f not in seen and self.uses_app(self.bodies[f], seen + (f,)) for f in self.calls(text))

    def starts(self, name, seen=()):
        if name not in self._starts:
            if name in seen:
                return False
            body = self.bodies[name]
            self._starts[name] = bool(START.search(body)) or any(
                self.starts(other, seen + (name,)) for other in self.calls(body) if other != name)
        return self._starts[name]

    def closes(self, name):
        """The function starts the app and leaves it closed: after its last
        start (its own or a starting function's) comes a stop or the end of
        its input script."""
        if name not in self._closes:
            self._closes[name] = False  # a recursion reads it as open
            body = self.bodies[name]
            last = -1
            closed_there = False
            for m in START.finditer(body):
                if m.end() > last:
                    last, closed_there = m.end(), False
            for other in self.calls(body):
                if other != name and self.starts(other):
                    for m in word_re(other).finditer(body):
                        if m.end() > last:
                            last, closed_there = m.end(), self.closes(other)
            self._closes[name] = last >= 0 and (closed_there or bool(CLOSE_MARKS.search(body[last:])))
        return self._closes[name]


def function_bodies(text):
    lines = Lines(text)
    bodies = {}
    for st in statements(lines):
        if st.function:
            bodies[st.function] = st.text
    return bodies


def library_functions(root, text):
    bodies = {}
    tools = os.path.join(root, 'tools')
    for name in sorted(os.listdir(tools)):
        if not (name.startswith('ui-') and name.endswith('-lib.sh')) or name in ('ui-test-lib.sh', 'ui-macos-lib.sh'):
            continue
        if name not in text:
            continue
        with open(os.path.join(tools, name), encoding='utf-8') as f:
            bodies.update(function_bodies(f.read()))
    return bodies


def pass_layout(words, functions):
    """The layout a top-level call's pass runs in, or None when the call is
    no pass: a call of ui_start_app or of a function of the script that
    starts the app, given --chrome=<layout> or the layout as its first
    argument."""
    chosen = None
    while words and re.match(r'^[A-Za-z_][A-Za-z0-9_]*=', words[0]):
        # chrome=docked run_script ...: the layout in the function's variable.
        m = re.match(r'^(?:chrome|layout)=(.*)$', words[0], re.I)
        if m:
            chosen = layout_of(m.group(1))
        words = words[1:]
    if not words:
        return None
    command = words[0]
    if chosen and command in functions.bodies and functions.starts(command):
        return chosen
    if command != 'ui_start_app' and not (command in functions.bodies and functions.starts(command)):
        return None
    for k, word in enumerate(words[1:], 1):
        if word.startswith('--chrome='):
            return layout_of(word[len('--chrome='):])
        if word == '--chrome' and k + 1 < len(words):
            return layout_of(words[k + 1])
    if len(words) > 1 and re.match(r'^(docked|floating)\b', words[1], re.I):
        return layout_of(words[1])
    return None


class Split:
    """What the split makes of one script."""

    def __init__(self, root, name, text):
        self.root = root
        self.name = name
        self.text = text
        self.new_text = text
        self.passes = []     # (line, layout, what)
        self.warnings = []
        self.twin = False
        self.docked_only = name in DOCKED_ONLY

    def run(self):
        lines = Lines(self.text)
        if not lines.balanced:
            self.warnings.append('quotes or here-documents not closed as this tool reads them: left alone')
            return self
        own = function_bodies(self.text)
        bodies = library_functions(self.root, self.text)
        bodies.update(own)
        functions = Functions(bodies)
        inserts = {}   # line index -> lines inserted before it
        wraps = []     # (first, last inclusive, layout)
        out = lines.lines
        # Loops over layouts.
        for i, line in enumerate(out):
            if lines.heredoc[i] or lines.in_quote[i]:
                continue
            m = LOOP.match(line)
            if not m:
                continue
            try:
                items = shlex.split(m.group(3), posix=True)
            except ValueError:
                continue
            kinds = [layout_of(item) for item in items]
            # A loop over a variable's layouts: by the loop's name.
            by_name = m.group(2).lower() in ('chrome', 'layout') and any('$' in item for item in items)
            if 'docked' not in kinds and not by_name:
                continue
            if any('$' in item for item in items) and not by_name:
                self.warnings.append('line %d: a loop over layouts with a variable item: left alone' % (i + 1))
                continue
            # A loop over the layouts alone makes one pass in each run; any
            # other (light:floating dark:docked, reverse-pan-restored:docked)
            # may build on an earlier item, and the Docked run makes them all.
            pure = by_name or all(item.lower() in ('floating', 'docked') for item in items)
            guard = 'ui_layout_%s "$%s" || continue' % ('pass' if pure else 'part', m.group(2))
            j = i + 1
            while j < len(out) and not out[j].strip():
                j += 1
            if j < len(out) and re.match(r'^ui_layout_(pass|part) "\$%s" \|\| continue$' % m.group(2),
                                         out[j].strip()):
                self.passes.append((i + 1, 'both', 'loop (split before)'))
                continue
            body_indent = re.match(r'\s*', out[j]).group(0) if j < len(out) else m.group(1) + '  '
            if len(body_indent) <= len(m.group(1)):
                body_indent = m.group(1) + '  '
            inserts.setdefault(i + 1, []).append(body_indent + guard)
            self.passes.append((i + 1, 'both', 'loop over ' + ' '.join(items)))
        # Top-level Docked passes. The Floating ones stay in both runs: a
        # Docked pass may build on the one before it (presets saved, a place
        # kept for the next start).
        sts = statements(lines)
        k = 0
        while k < len(sts):
            st = sts[k]
            words = None if st.function else st.words()
            layout = pass_layout(words, functions) if words else None
            if layout != 'docked':
                k += 1
                continue
            last = self._region(sts, k, words, functions)
            if last is None:
                self.warnings.append('line %d: the %s pass goes on in later parts of the script (its app is not '
                                     'stopped before them): left in the test as it is' % (st.first + 1, layout))
                k += 1
                continue
            needed = self._assigned_later(sts, k, last)
            if needed:
                self.warnings.append('line %d: the %s pass sets %s, which the script reads after it: left in the '
                                     'test as it is' % (st.first + 1, layout, ', '.join(needed)))
                k = last + 1
                continue
            wraps.append((st.first, sts[last].end - 1, layout))
            self.passes.append((st.first + 1, layout, 'lines %d-%d' % (st.first + 1, sts[last].end)))
            k = last + 1
        # Parts split by an earlier run.
        split_before = []
        for i, line in enumerate(out):
            if re.match(r'^if ui_layout_part docked; then$', line) and not lines.heredoc[i]:
                self.passes.append((i + 1, 'docked', 'part (split before)'))
                end = i + 1
                while end < len(out) and (out[end] != 'fi' or lines.heredoc[end]):
                    end += 1
                split_before.append((i, end))
        if re.search(r'^ui_layout_only docked\b', self.text, re.M) and not self.docked_only:
            self.warnings.append('ui_layout_only docked, but not in DOCKED_ONLY: left alone')
        has_docked = any(layout in ('docked', 'both') for _, layout, _ in self.passes)
        if self.docked_only:
            self.twin = True
            inserts, wraps = {}, []
            self.passes = [(0, 'docked', 'all of it (%s)' % DOCKED_ONLY[self.name])]
        elif has_docked:
            self.twin = True
        elif LIBRARY_PASSES.search(self.text) and not floating_only_language(self.root, self.text):
            self.twin = True
            self.passes.append((0, 'docked', "the test library's Docked run"))
        elif (not self.passes and CHROME_NAME.search(self.name) and not NOT_CHROME.search(self.name)
              and leaves_layout(lines, own)):
            self.twin = True
            self.passes.append((0, 'docked', 'a test of the chrome with the default layout: all of it'))
        if not self.twin:
            self.passes = []
            return self
        if not self._uses_library():
            self.warnings.append('no tools/ui-test-lib.sh: left alone')
            self.twin = False
            return self
        # Unsplit Docked words left in the code: the places to look at.
        covered = set()
        for first, last, _ in wraps:
            covered.update(range(first, last + 1))
        for first, last in split_before:
            covered.update(range(first, last + 1))
        for i, line in enumerate(out):
            if self.docked_only or lines.heredoc[i] or i in covered or LOOP.match(line):
                continue
            code = Lines._scan(line, None)[1] if not lines.in_quote[i] else ''
            if re.search(r'--chrome[= ]docked', code):
                self.warnings.append('line %d: a Docked start outside the passes this tool found' % (i + 1))
        self.new_text = self._apply(lines, inserts, wraps)
        return self

    @staticmethod
    def _region(sts, k, words, functions):
        """The last top-level statement of the pass that sts[k] starts, or
        None when the script goes on in that pass's app after it. The pass
        goes on through the steps that follow (the checks of its log after a
        call whose app ended), up to a stop of the app (included), or up to
        the next start, pass, function or ui_finish (left out). Before a
        start, pass or function the trailing steps that do not use the app
        (setup for what follows) are left out too; before ui_finish they
        stay in: they check what the pass made (its files, the profile)."""
        command = [w for w in words if not re.match(r'^[A-Za-z_][A-Za-z0-9_]*=', w)][0]
        stopped = command != 'ui_start_app' and functions.closes(command)
        last = k
        j = k + 1
        while j < len(sts):
            nxt = sts[j]
            if nxt.function or FINISH.search(nxt.text) or functions.is_start(nxt):
                break
            last = j
            if functions.stops(nxt.text):
                stopped = True
            j += 1
        at_finish = j >= len(sts) or (not sts[j].function and FINISH.search(sts[j].text)
                                      and not functions.is_start(sts[j]))
        while last > k and not at_finish and not functions.uses_app(sts[last].text):
            last -= 1
        if stopped:
            return last
        # The steps after a function defined in between still use this app.
        while j < len(sts) and sts[j].function:
            j += 1
        while j < len(sts):
            nxt = sts[j]
            if functions.is_start(nxt) or FINISH.search(nxt.text):
                return last
            if not nxt.function and functions.uses_app(nxt.text):
                return None
            j += 1
        return last

    @staticmethod
    def _assigned_later(sts, k, last):
        """The variables the statements k..last set at the top level (an
        assignment, export, read, a for loop's) that a later statement reads,
        in its own text or in a function's: a run that leaves the pass out
        would read them unset."""
        assigned = set()
        for st in sts[k:last + 1]:
            for line in st.text.split('\n'):
                # NAME=value alone (or exported); NAME=value before a command
                # is that command's environment only.
                words = shell_words(line)
                if words and words[0] in ('export', 'declare', 'readonly', 'typeset'):
                    words = [w for w in words[1:] if not w.startswith('-')]
                if words and all(re.match(r'^[A-Za-z_][A-Za-z0-9_]*\+?=', w) for w in words):
                    assigned.update(re.match(r'^([A-Za-z_][A-Za-z0-9_]*)', w).group(1) for w in words)
                for m in re.finditer(r'\bread\s+((?:-\S+\s+)*)([A-Za-z_][A-Za-z0-9_ ]*)', line):
                    assigned.update(m.group(2).split())
                assigned.update(re.findall(r'^\s*for\s+([A-Za-z_][A-Za-z0-9_]*)\s+in\b', line))
        later = '\n'.join(st.text for st in sts[last + 1:]) + '\n' + '\n'.join(
            st.text for st in sts[:k] if st.function)
        # UI_MARK is the test library's place in the log, which each part
        # sets for its own start (ui_mark, UI_MARK=0 for a new log).
        assigned.discard('UI_MARK')
        return sorted(name for name in assigned
                      if re.search(r'\$\{?' + re.escape(name) + r'(?![A-Za-z0-9_])', later))

    def _uses_library(self):
        if 'ui-test-lib.sh' in self.text:
            return True
        for name in re.findall(r'ui-[a-z0-9-]+-lib\.sh', self.text):
            path = os.path.join(self.root, 'tools', name)
            if os.path.exists(path):
                with open(path, encoding='utf-8') as f:
                    if 'ui-test-lib.sh' in f.read():
                        return True
        return False

    def _apply(self, lines, inserts, wraps):
        out = []
        starts = {first: (last, layout) for first, last, layout in wraps}
        i = 0
        src = lines.lines
        while i < len(src):
            for extra in inserts.get(i, []):
                out.append(extra)
            if i in starts:
                last, layout = starts[i]
                out.append('if ui_layout_part %s; then' % layout)
                for j in range(i, last + 1):
                    line = src[j]
                    if lines.heredoc[j] or lines.in_quote[j] or not line.strip():
                        out.append(line)
                    else:
                        out.append('  ' + line)
                out.append('fi')
                i = last + 1
                continue
            out.append(src[i])
            i += 1
        text = '\n'.join(out)
        if self.docked_only and 'ui_layout_only docked' not in text:
            text = re.sub(r'^((?:source|\.) [^\n]*ui-test-lib\.sh"?\n)',
                          r'\1ui_layout_only docked "%s"\n' % DOCKED_ONLY[self.name].replace('"', "'"),
                          text, count=1, flags=re.M)
        # Fixed work folders: one for each of the test and its twin.
        text = re.sub(r'(build/ui-' + re.escape(self.name) + r')(?![A-Za-z0-9_.${-])', r'\1${UI_PASS_SUFFIX-}', text)
        return text


def twin_text(name):
    return '\n'.join([
        '#!/usr/bin/env bash',
        '# SPDX-License-Identifier: MIT',
        TWIN_MARK + name,
        '# The Docked passes of tools/ui-%s-test.sh (mitcad#5991), a test of' % name,
        '# their own in the twice-daily category (tools/test-categories.tsv): the',
        '# script run as ui-%s-docked, which makes its Docked passes' % name,
        '# and starts the app Docked where the script leaves the layout to the',
        '# default (tools/ui-test-lib.sh, UI_LAYOUT_PASS, ui_layout_pass and',
        '# ui_layout_part). Written by tools/ui-docked-split.py: change the',
        '# script, not this file. check-all takes the script\'s sources and time',
        '# limit for it.',
        'UI_PASS_SUFFIX=-docked',
        'UI_PASS_OF=$(dirname "$0")/ui-%s-test.sh' % name,
        '# shellcheck source=tools/ui-%s-test.sh' % name,
        'source "$UI_PASS_OF"',
        '',
    ])


def retired_text(name):
    """A twin whose script has no Docked pass any more: run, it would only
    run the plain test once more (every failure of that test under load
    twice), so it says why it is skipped (exit 77, a passing skipped row)
    until it is deleted with its line in the categories."""
    message = ('skipped: tools/ui-%s-test.sh has no Docked pass any more (mitcad#5991): delete this twin '
               'and its line in tools/test-categories.tsv' % name)
    return '\n'.join([
        '#!/usr/bin/env bash',
        '# SPDX-License-Identifier: MIT',
        TWIN_MARK + name,
        '# A retired twin (mitcad#5991): tools/ui-%s-test.sh has no Docked pass' % name,
        '# any more. Written by tools/ui-docked-split.py; to be deleted with its',
        '# line in tools/test-categories.tsv.',
        'echo "%s"' % message,
        'exit 77',
        '',
    ])


def ui_tests(root):
    tools = os.path.join(root, 'tools')
    for entry in sorted(os.listdir(tools)):
        path = os.path.join(tools, entry)
        # An empty file is no test: the self-test blanks the twins an earlier
        # run left in its work folder instead of removing them.
        if entry.startswith('ui-') and entry.endswith('-test.sh') and os.path.getsize(path) > 0:
            yield entry[len('ui-'):-len('-test.sh')], path


def is_executable(path):
    """The file's executable bit. Windows files have none (git keeps it in its
    index), so every script counts as executable there."""
    return os.name == 'nt' or bool(os.stat(path).st_mode & stat.S_IXUSR)


def is_twin(path):
    with open(path, encoding='utf-8') as f:
        return TWIN_MARK in f.read()


def has_docked_word(name):
    return 'docked' in name.split('-')


def plan(root):
    """(splits, twins wanted {name: text}, category names wanted)."""
    splits = []
    twins = {}
    docked_tests = []
    for name, path in ui_tests(root):
        if name.startswith('macos'):
            continue
        if is_twin(path):
            continue
        if has_docked_word(name):
            docked_tests.append(name)
            continue
        if name in LEAVE or name.startswith(LEAVE_FAMILIES):
            continue
        if name in OWN_TWIN:
            twins[name + '-docked'] = twin_text(name)
            continue
        with open(path, encoding='utf-8') as f:
            text = f.read()
        if OWN_SPLIT.search(text):
            continue
        split = Split(root, name, text).run()
        splits.append(split)
        if split.twin:
            twins[name + '-docked'] = twin_text(name)
    return splits, twins, sorted(set(twins) | set(docked_tests))


def category_lines(root, wanted):
    path = os.path.join(root, 'tools', 'test-categories.tsv')
    with open(path, encoding='utf-8') as f:
        text = f.read()
    listed = {line.split('\t')[0] for line in text.split('\n') if line and not line.startswith('#')}
    missing = ['ui-' + name for name in wanted if 'ui-' + name not in listed]
    return path, text, ['%s\t%s\t%s\t%s' % (name, CATEGORY, SINCE, REASON) for name in missing]


def run(root, write, out=sys.stdout):
    """(broken, pending): what a run changes (written with write). Broken is
    a twin this tool wrote that is no longer its text, or has no line in the
    categories; pending is a split not made yet (a script's Docked passes,
    its new twin and that twin's line), which a branch that adds or changes
    a test with Docked passes leaves to the next run of this tool."""
    splits, twins, wanted = plan(root)
    broken = 0
    pending = 0
    written_twins = set()
    for split in splits:
        for warning in split.warnings:
            print('warning: tools/ui-%s-test.sh: %s' % (split.name, warning), file=out)
        if split.new_text != split.text:
            pending += 1
            print('tools/ui-%s-test.sh: %s' % (split.name, '; '.join(
                '%s %s' % (layout, what) for _, layout, what in split.passes)), file=out)
            if write:
                with open(os.path.join(root, 'tools', 'ui-%s-test.sh' % split.name), 'w', encoding='utf-8') as f:
                    f.write(split.new_text)
    for name, text in sorted(twins.items()):
        path = os.path.join(root, 'tools', 'ui-%s-test.sh' % name)
        old = None
        if os.path.exists(path):
            with open(path, encoding='utf-8') as f:
                old = f.read()
        executable = os.path.exists(path) and is_executable(path)
        if old:
            written_twins.add(name)
        if old != text or not executable:
            if old:
                broken += 1
            else:
                pending += 1
            print('tools/ui-%s-test.sh: %s' % (name, 'rewritten' if old else 'written'), file=out)
            if write:
                with open(path, 'w', encoding='utf-8') as f:
                    f.write(text)
                os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    # A twin whose script no longer has Docked passes: retired (it skips)
    # until it is deleted.
    for name, path in ui_tests(root):
        if is_twin(path) and name not in twins and name.endswith('-docked'):
            print('warning: tools/ui-%s-test.sh: its script has no Docked pass any more: delete it and its '
                  'line in tools/test-categories.tsv' % name, file=out)
            retired = retired_text(name[:-len('-docked')])
            with open(path, encoding='utf-8') as f:
                old = f.read()
            if old != retired:
                pending += 1
                print('tools/ui-%s-test.sh: retired' % name, file=out)
                if write:
                    with open(path, 'w', encoding='utf-8') as f:
                        f.write(retired)
    path, text, missing = category_lines(root, wanted)
    if missing:
        unlisted = [line.split('\t')[0][len('ui-'):] for line in missing]
        if any(name in written_twins for name in unlisted):
            broken += 1
        else:
            pending += 1
        print('tools/test-categories.tsv: %d lines added (%s)' % (len(missing), ', '.join(unlisted)), file=out)
        if write:
            with open(path, 'w', encoding='utf-8') as f:
                f.write(text.rstrip('\n') + '\n' + '\n'.join(missing) + '\n')
    print('%d scripts split, %d twins, %d tests of the Docked layout in the categories; %d changes%s' % (
        sum(1 for s in splits if s.twin), len(twins), len(wanted), broken + pending,
        ' written' if write and broken + pending else ''), file=out)
    return broken, pending


SELF_TEST_LIB = '#!/usr/bin/env bash\nui_start_app() { :; }\nui_stop_app() { :; }\n'
SELF_TEST_TESTS = {
    'loop': ('. "$here/ui-test-lib.sh"\n'
             'for layout in floating docked; do\n'
             '  ui_start_app --chrome=$layout\n'
             '  ui_stop_app\n'
             'done\n'
             'for run in light:floating dark:docked; do\n'
             '  ui_start_app --chrome=${run#*:}\n'
             '  ui_stop_app\n'
             'done\n'),
    'calls': ('. "$here/ui-test-lib.sh"\n'
              'work=$root/build/ui-calls\n'
              'part() {\n'
              '  ui_start_app "$@"\n'
              '}\n'
              'closed() {\n'
              '  ui_start_app "$@"\n'
              '  ui_stop_app\n'
              '}\n'
              'part "Floating" --chrome=floating\n'
              'ui_step "a step" ui_key a\n'
              'ui_stop_app\n'
              '\n'
              'part "Docked" --chrome=docked\n'
              'ui_step "b step" ui_key b\n'
              'cat > "$work/x" << \'EOF\'\n'
              'text\n'
              'EOF\n'
              'ui_stop_app\n'
              'ui_expect_log "Docked ended" "the Docked run\'s log"\n'
              'echo "--- the next part"\n'
              'closed docked\n'
              'ui_expect_log "Done" "the Docked run ended"\n'
              'export NEXT=1\n'
              'ui_start_app --demo\n'
              'ui_stop_app\n'),
    'kept': ('. "$here/ui-test-lib.sh"\n'
             'ui_start_app --chrome=docked\n'
             'size=$(ui_window_size)\n'
             'ui_stop_app\n'
             'ui_start_app --demo --size "$size"\n'
             'ui_stop_app\n'),
    'checks': ('. "$here/ui-test-lib.sh"\n'
               'ui_start_app --demo\n'
               'ui_stop_app\n'
               'ui_start_app --chrome=docked\n'
               'ui_stop_app\n'
               '[ -f "$work/x" ] || ui_fail "no x"\n'
               'echo "ok   x"\n'
               'ui_finish "checks"\n'),
    'plain': ('. "$here/ui-test-lib.sh"\n'
              'ui_start_app --demo\n'),
    # The default beside a Floating start, a comment naming the layouts.
    'browser-rows': ('. "$here/ui-test-lib.sh"\n'
                     '# Docked, then Floating.\n'
                     'ui_start_app --demo\n'
                     'ui_stop_app\n'
                     'ui_start_app --chrome=floating\n'),
    # Every start chooses Floating, through a function too: no twin.
    'browser-floating': ('. "$here/ui-test-lib.sh"\n'
                         'part() {\n'
                         '  ui_start_app "$@"\n'
                         '}\n'
                         'part --demo --chrome=floating\n'),
    'docked-thing': ('. "$here/ui-test-lib.sh"\n'
                     'ui_start_app --demo\n'),
}
SELF_TEST_EXPECT = {
    'loop': ('. "$here/ui-test-lib.sh"\n'
             'for layout in floating docked; do\n'
             '  ui_layout_pass "$layout" || continue\n'
             '  ui_start_app --chrome=$layout\n'
             '  ui_stop_app\n'
             'done\n'
             'for run in light:floating dark:docked; do\n'
             '  ui_layout_part "$run" || continue\n'
             '  ui_start_app --chrome=${run#*:}\n'
             '  ui_stop_app\n'
             'done\n'),
    'calls': ('. "$here/ui-test-lib.sh"\n'
              'work=$root/build/ui-calls${UI_PASS_SUFFIX-}\n'
              'part() {\n'
              '  ui_start_app "$@"\n'
              '}\n'
              'closed() {\n'
              '  ui_start_app "$@"\n'
              '  ui_stop_app\n'
              '}\n'
              'part "Floating" --chrome=floating\n'
              'ui_step "a step" ui_key a\n'
              'ui_stop_app\n'
              '\n'
              'if ui_layout_part docked; then\n'
              '  part "Docked" --chrome=docked\n'
              '  ui_step "b step" ui_key b\n'
              '  cat > "$work/x" << \'EOF\'\n'
              'text\n'
              'EOF\n'
              '  ui_stop_app\n'
              '  ui_expect_log "Docked ended" "the Docked run\'s log"\n'
              'fi\n'
              'echo "--- the next part"\n'
              'if ui_layout_part docked; then\n'
              '  closed docked\n'
              '  ui_expect_log "Done" "the Docked run ended"\n'
              'fi\n'
              'export NEXT=1\n'
              'ui_start_app --demo\n'
              'ui_stop_app\n'),
    'kept': ('. "$here/ui-test-lib.sh"\n'
             'ui_start_app --chrome=docked\n'
             'size=$(ui_window_size)\n'
             'ui_stop_app\n'
             'ui_start_app --demo --size "$size"\n'
             'ui_stop_app\n'),
    # The checks of the last Docked part's files before ui_finish stay in it.
    'checks': ('. "$here/ui-test-lib.sh"\n'
               'ui_start_app --demo\n'
               'ui_stop_app\n'
               'if ui_layout_part docked; then\n'
               '  ui_start_app --chrome=docked\n'
               '  ui_stop_app\n'
               '  [ -f "$work/x" ] || ui_fail "no x"\n'
               '  echo "ok   x"\n'
               'fi\n'
               'ui_finish "checks"\n'),
}


def self_test(work):
    failures = []
    tools = os.path.join(work, 'tools')
    os.makedirs(tools, exist_ok=True)
    for entry in os.listdir(tools):
        path = os.path.join(tools, entry)
        stray = entry.endswith('-test.sh') and entry[len('ui-'):-len('-test.sh')] not in SELF_TEST_TESTS
        if entry.startswith('ui-') and (entry.endswith('-docked-test.sh') or stray):
            # Overwritten below or left as an empty stray, never removed.
            with open(path, 'w', encoding='utf-8') as f:
                f.write('')
    with open(os.path.join(tools, 'ui-test-lib.sh'), 'w', encoding='utf-8') as f:
        f.write(SELF_TEST_LIB)
    for name, text in SELF_TEST_TESTS.items():
        with open(os.path.join(tools, 'ui-%s-test.sh' % name), 'w', encoding='utf-8') as f:
            f.write(text)
    with open(os.path.join(tools, 'test-categories.tsv'), 'w', encoding='utf-8') as f:
        f.write('# header\nui-loop-docked\ttwice-daily\t2026-12-22\tlisted before\n')
    # The twin of a script that has no Docked pass any more is retired.
    gone_twin = os.path.join(tools, 'ui-gone-docked-test.sh')
    with open(gone_twin, 'w', encoding='utf-8') as f:
        f.write(twin_text('gone'))

    class Sink:
        def __init__(self):
            self.text = ''

        def write(self, s):
            self.text += s

    sink = Sink()
    run(work, True, sink)
    for name, want in SELF_TEST_EXPECT.items():
        with open(os.path.join(tools, 'ui-%s-test.sh' % name), encoding='utf-8') as f:
            got = f.read()
        if got != want:
            failures.append('ui-%s-test.sh split as\n%s\nnot as\n%s' % (name, got, want))
    for name, wanted in (('loop', True), ('calls', True), ('kept', False), ('checks', True), ('plain', False),
                         ('browser-rows', True), ('browser-floating', False)):
        path = os.path.join(tools, 'ui-%s-docked-test.sh' % name)
        exists = os.path.exists(path) and os.path.getsize(path) > 0
        if exists != wanted:
            failures.append('ui-%s-docked-test.sh %s' % (name, 'missing' if wanted else 'written'))
        elif wanted:
            with open(path, encoding='utf-8') as f:
                if f.read() != twin_text(name):
                    failures.append('ui-%s-docked-test.sh is not the twin' % name)
            if not is_executable(path):
                failures.append('ui-%s-docked-test.sh is not executable' % name)
    if os.path.exists(os.path.join(tools, 'ui-docked-thing-docked-test.sh')):
        failures.append('a test named docked got a twin')
    with open(gone_twin, encoding='utf-8') as f:
        if f.read() != retired_text('gone'):
            failures.append('ui-gone-docked-test.sh (its script gone) is not retired')
    with open(os.path.join(tools, 'test-categories.tsv'), encoding='utf-8') as f:
        lines = f.read().split('\n')
    want_lines = ['ui-%s\t%s\t%s\t%s' % (n, CATEGORY, SINCE, REASON)
                  for n in ('browser-rows-docked', 'calls-docked', 'checks-docked', 'docked-thing')]
    if lines[2:6] != want_lines or lines.count('ui-loop-docked\ttwice-daily\t2026-12-22\tlisted before') != 1:
        failures.append('test-categories.tsv:\n' + '\n'.join(lines))
    again = Sink()
    if sum(run(work, True, again)):
        failures.append('a second run changes:\n' + again.text)
    # A twin changed by hand is broken; a script not split yet is pending.
    calls_twin = os.path.join(tools, 'ui-calls-docked-test.sh')
    with open(calls_twin, 'a', encoding='utf-8') as f:
        f.write('# changed by hand\n')
    with open(os.path.join(tools, 'ui-later-test.sh'), 'w', encoding='utf-8') as f:
        f.write(SELF_TEST_TESTS['calls'])
    sink = Sink()
    broken, pending = run(work, False, sink)
    if broken != 1 or pending != 3:
        failures.append('a twin changed by hand and a new script: %d broken, %d pending, not 1 and 3:\n%s' % (
            broken, pending, sink.text))
    run(work, True, Sink())
    for failure in failures:
        print('FAIL: ' + failure)
    if not failures:
        print('ui-docked-split self-test: ok')
    return 1 if failures else 0


def main(argv=None):
    here = os.path.dirname(os.path.abspath(__file__))
    p = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    p.add_argument('--root', default=os.path.dirname(here))
    p.add_argument('--write', action='store_true')
    p.add_argument('--check', action='store_true')
    p.add_argument('--self-test', action='store_true')
    p.add_argument('--work', default=os.path.join(os.path.dirname(here), 'build', 'ui-docked-split-self-test'))
    args = p.parse_args(argv)
    if args.self_test:
        failed = self_test(args.work)
        if failed or not args.check:
            return failed
    broken, pending = run(args.root, args.write and not args.check)
    if args.check and broken:
        print('FAIL: tools/ui-docked-split.py --write would rewrite the twins above or add their lines to '
              'tools/test-categories.tsv (mitcad#5991: a test\'s Docked pass runs as its own test '
              'ui-<name>-docked; a twin is never changed by hand)')
        return 1
    if args.check and pending:
        # Another branch's new or changed test: its Docked passes run in the
        # plain test, as before the split, until the tool's next run.
        print('pending: tools/ui-docked-split.py --write splits the scripts above (their Docked passes run '
              'in the plain test until then)')
    return 0


if __name__ == '__main__':
    sys.exit(main())

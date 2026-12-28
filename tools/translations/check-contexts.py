#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Translated texts are looked up in the context lupdate files them under (mitcad#5342).

Qt finds a translation by its context and its source. The context a text is
looked up in at run time is not always the one lupdate files it under in the
catalogues (docs/translations.md, "Contexts"): a file's own `tr()` helper
with a fixed context (`QCoreApplication::translate("MovementLevels", text)`
called from code that lupdate files under `mitcad` or
`mitcad::MovementLevels`), a class without `Q_OBJECT` whose `tr()` is its Qt
base class's (`QDialog`), a struct declared inside a function whose
`Q_DECLARE_TR_FUNCTIONS` lupdate does not follow. Such a text is found only
through the catalogues' context-free copy, and the language start tests fail
on it once the catalogues are refreshed. This check sees it in the sources,
without a build and without the refresh.

For the C++ files a branch changed (git diff against the base, the
uncommitted and untracked files too; of the files lupdate reads, as
tools/translations-update.cmake lists them, and the .cpp beside each changed
header), it runs lupdate itself on just those files (milliseconds; Qt's
classic parser, as the refresh runs it, with `-I app`) for the context each
text is filed under, and reads the same files with a small C++ scanner for
the context the text is looked up in at run time: name lookup of `tr()`
through local helpers (a lambda named `tr`), the class (`Q_OBJECT`: its name
with its namespaces and outer classes; `Q_DECLARE_TR_FUNCTIONS(X)`: X as
written; neither: its base class's `tr()`, a Qt base's name such as
`QDialog`), then the enclosing namespaces' free `tr()` helpers (their own
`QCoreApplication::translate("<context>", text)` or `X::tr(text)`); `X::tr()`
through class X (also a struct declared in the function);
`QCoreApplication::translate("<context>", ...)` as written. The class
declarations come from the file and the project headers it includes. A text
whose run-time context the scanner cannot tell (a base class it does not
find) is counted and skipped, never reported.

It fails (exit 1) on:
  - each text whose run-time context is not the one lupdate files it under:
    file:line, both contexts and the text;
  - each literal run-time context (`translate("<context>", <not a literal>)`
    and `Q_DECLARE_TR_FUNCTIONS(<context>)`) that no catalogue
    (app/translations/*.ts) has, that lupdate files nothing of the changed
    files under, and that is not one of Qt's own contexts (a class name
    Q<Name>, CloseButton) or the model's messages: a typo'd context can
    never find a translation.

  check-contexts.py ROOT [--base REV] [--lupdate PATH] [--work DIR] [-v]
      the branch's check: ROOT is the worktree, REV the base (origin/dev);
      the files are those changed since the merge base, uncommitted and
      untracked ones included.
  check-contexts.py ROOT --files FILE... | --all  [...]
      the given files (relative to ROOT), or every file lupdate reads.
  check-contexts.py --self-test [--lupdate PATH] [--work DIR]
      the check on the fixture sources of context-fixtures/ (the ctest
      repo.translation-contexts): each finding is the one a comment
      `// expect: mismatch <run time> | <lupdate>` or
      `// expect: unknown <context>` plants on its line, and no other.

lupdate: --lupdate, else $MITCAD_LUPDATE or $LUPDATE, else lupdate on PATH,
else the Qt of a build tree's CMakeCache.txt under ROOT/build. lupdate's
output goes to DIR (default ROOT/build/check-contexts), overwritten on each
run. Exit 2 when lupdate is not found or git or lupdate fails. Run with
`python3 -I`.
"""

import argparse
import glob
import os
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

# ---------------------------------------------------------------------------
# The files lupdate reads (tools/translations-update.cmake).

SOURCE_EXTENSIONS = (".cpp", ".hpp", ".h", ".mm")
EXCLUDED = re.compile(
    r"^app/(tests|platform/macos)/"
    r"|^app/render/Mac(RenderService|FrameXpcProbeService)\.mm$"
    r"|^app/framework/ModelMessage(Templates\.cpp|PluralTemplates\.h)$")


def is_lupdate_source(path):
    """Whether lupdate reads the file (a path relative to the root, with /)."""
    return path.startswith("app/") and path.endswith(SOURCE_EXTENSIONS) and not EXCLUDED.search(path)


# Qt's own contexts, which Qt's catalogue of the language translates, and the
# model's messages (tools/translations/check-lookups.py).
QT_CONTEXT = re.compile(r"^Q[A-Z]\w*$")
OTHER_KNOWN_CONTEXTS = frozenset(("CloseButton", "ModelMessage"))
LIBRARY_CONTEXT_PREFIXES = ("QKeychain::",)
# Qt classes a class may derive from that have no tr() of their own: the
# lookup goes on past them.
QT_WITHOUT_TR = re.compile(
    r"^(QRunnable|Q(List|Tree|Table)WidgetItem|QStandardItem|QGraphics\w*Item|QSharedData|QEvent|"
    r"QStyleOption\w*|QAccessible\w*|QTextObjectInterface|QSG\w*|QRhi\w*|QOpenGLFunctions\w*|"
    r"QEnableSharedFromThis|QPaintDevice)$")

UNKNOWN = object()  # a run-time context the scanner cannot tell
NONE = object()  # a class without a tr() of its own: the lookup goes on

# ---------------------------------------------------------------------------
# Tokens.

TOKEN = re.compile(r"""
    (?P<nl>\n)
  | (?P<ws>[ \t\r\f\v]+|\\\n)
  | (?P<lc>//[^\n]*)
  | (?P<bc>/\*.*?\*/)
  | (?P<raw>(?:u8|[uUL])?R"(?P<d>[^()\\\s"]{0,16})\((?P<rawtext>.*?)\)(?P=d)")
  | (?P<str>(?:u8|[uUL])?"(?:\\.|[^"\\\n])*")
  | (?P<chr>(?:u8|[uUL])?'(?:\\.|[^'\\\n])*')
  | (?P<id>[A-Za-z_][\w$]*)
  | (?P<num>\.?[0-9](?:[eEpP][+-]|[\w.'])*)
  | (?P<op>::|->|\.\.\.|==|!=|<=|>=|&&|\|\||\+\+|--|\+=|-=|\*=|/=|%=|&=|\|=|\^=|<<|[{}()\[\];,<>=:.~!&*|+\-/%^?\#@\\])
""", re.S | re.X)
INCLUDE = re.compile(r'^\s*#\s*include\s*"([^"]+)"')
DIRECTIVE = re.compile(r"[ \t]*#")


class Token:
    __slots__ = ("kind", "value", "line")

    def __init__(self, kind, value, line):
        self.kind = kind
        self.value = value
        self.line = line

    def __repr__(self):
        return "%s:%r@%d" % (self.kind, self.value, self.line)


def decode_string(literal):
    """The text of a C++ string literal token (its quotes and prefix off)."""
    body = literal[literal.index('"') + 1:-1]
    out = bytearray()
    i = 0
    simple = {"n": 10, "t": 9, "r": 13, "a": 7, "b": 8, "f": 12, "v": 11, "\\": 92, '"': 34, "'": 39, "?": 63}
    while i < len(body):
        c = body[i]
        if c != "\\" or i + 1 >= len(body):
            out += c.encode("utf-8")
            i += 1
            continue
        e = body[i + 1]
        if e in simple:
            out.append(simple[e])
            i += 2
        elif e == "x":
            m = re.match(r"[0-9A-Fa-f]+", body[i + 2:])
            out.append(int(m.group(0), 16) & 0xFF if m else 0)
            i += 2 + (len(m.group(0)) if m else 0)
        elif e in "uU":
            n = 4 if e == "u" else 8
            out += chr(int(body[i + 2:i + 2 + n], 16)).encode("utf-8")
            i += 2 + n
        elif e in "01234567":
            m = re.match(r"[0-7]{1,3}", body[i + 1:])
            out.append(int(m.group(0), 8) & 0xFF)
            i += 1 + len(m.group(0))
        else:
            out += e.encode("utf-8")
            i += 2
    return out.decode("utf-8", "replace")


def tokenize(text):
    """The tokens of a source, comments and preprocessor lines left out, and
    the names of its quoted includes."""
    tokens = []
    includes = []
    line = 1
    pos = 0
    n = len(text)
    at_line_start = True
    while pos < n:
        if at_line_start:
            m = DIRECTIVE.match(text, pos)
            if m:
                end = pos
                while True:
                    nl = text.find("\n", end)
                    if nl < 0:
                        end = n
                        break
                    if nl > 0 and text[nl - 1] == "\\":
                        end = nl + 1
                        continue
                    end = nl
                    break
                directive = text[pos:end]
                inc = INCLUDE.match(directive)
                if inc:
                    includes.append(inc.group(1))
                line += directive.count("\n")
                pos = end
                continue
        m = TOKEN.match(text, pos)
        if not m:
            pos += 1  # a character outside the grammar
            at_line_start = False
            continue
        kind = m.lastgroup
        value = m.group(0)
        if kind == "nl":
            line += 1
            at_line_start = True
        elif kind in ("ws",):
            line += value.count("\n")
        elif kind in ("lc",):
            pass
        elif kind == "bc":
            line += value.count("\n")
            at_line_start = False
        else:
            at_line_start = False
            if kind == "raw":
                tokens.append(Token("str", m.group("rawtext"), line))
                line += value.count("\n")
            elif kind == "str":
                tokens.append(Token("str", decode_string(value), line))
            else:
                tokens.append(Token(kind if kind != "chr" else "num", value, line))
        pos = m.end()
    return tokens, includes


# ---------------------------------------------------------------------------
# Scopes and declarations.


class ClassInfo:
    __slots__ = ("qname", "qobject", "declare", "bases", "prefixes", "line")

    def __init__(self, qname, prefixes, line):
        self.qname = qname  # its name with its namespaces and outer classes (a tuple)
        self.qobject = False
        self.declare = None  # the context of Q_DECLARE_TR_FUNCTIONS
        self.bases = []  # name tuples as written
        self.prefixes = prefixes  # where its base names are looked up (tuples, innermost first)
        self.line = line


class Helper:
    """A tr() of the file's own: a free function or a lambda named tr."""
    __slots__ = ("target", "line")

    def __init__(self, line):
        self.target = None  # the first translation call in its body
        self.line = line


class Scope:
    __slots__ = ("kind", "ns", "info", "owner", "helpers", "classes", "helper", "saved_head")

    def __init__(self, kind, ns=(), info=None, owner=None):
        self.kind = kind  # ns, class, func, block
        self.ns = ns  # the namespace path (anonymous namespaces left out)
        self.info = info  # a class's ClassInfo
        self.owner = owner  # an out-of-line member function's class, as written
        self.helpers = []  # (token index, Helper): lambdas named tr in a block
        self.classes = {}  # name: ClassInfo, classes declared in a block
        self.helper = None  # the Helper whose body this is
        self.saved_head = None  # an expression's braces: the statement goes on after them


class Call:
    __slots__ = ("path", "kind", "qualifier", "context", "text", "line", "end_line", "chain", "pos")

    def __init__(self, path, kind, qualifier, context, text, line, end_line, chain, pos):
        self.path = path
        self.kind = kind  # tr, qtr (X::tr), translate, noop
        self.qualifier = qualifier
        self.context = context  # translate's literal context
        self.text = text  # the literal text, or None
        self.line = line
        self.end_line = end_line
        self.chain = chain
        self.pos = pos


class FileScan:
    def __init__(self, path):
        self.path = path
        self.classes = {}  # qname: ClassInfo (not those of blocks)
        self.ns_helpers = {}  # namespace path: [(token index, Helper)]
        self.calls = []
        self.declares = []  # (context, line) of Q_DECLARE_TR_FUNCTIONS
        self.includes = []


ACCESS = frozenset(("public", "protected", "private", "signals", "slots", "Q_SIGNALS", "Q_SLOTS"))
CLASS_KEYS = frozenset(("class", "struct", "union"))
NOOPS = frozenset(("QT_TR_NOOP", "QT_TRANSLATE_NOOP", "QT_TR_N_NOOP", "QT_TRANSLATE_N_NOOP",
                   "QT_TRANSLATE_NOOP3", "QT_TRANSLATE_N_NOOP3"))
BRACED = Token("op", "{}", 0)  # an expression's braces in a statement's head


def is_op(tok, value):
    return tok is not None and tok.kind == "op" and tok.value == value


def depth0(head):
    """The indices of the head's tokens outside parentheses and brackets."""
    depth = 0
    for i, t in enumerate(head):
        if t.kind == "op" and t.value in "([":
            if depth == 0:
                yield i
            depth += 1
        elif t.kind == "op" and t.value in ")]":
            depth = max(0, depth - 1)
            if depth == 0:
                yield i
        elif depth == 0:
            yield i


def skip_template_back(head, j):
    """From the index of a closing '>', the index before its '<'."""
    depth = 0
    while j >= 0:
        v = head[j].value if head[j].kind == "op" else None
        if v == ">":
            depth += 1
        elif v == "<":
            depth -= 1
            if depth == 0:
                return j - 1
        j -= 1
    return j


def qualified_name_back(tokens, j):
    """The qualified name ending at index j (A::B<T>::c): (parts, start)."""
    parts = []
    while j >= 0 and tokens[j].kind == "id":
        parts.insert(0, tokens[j].value)
        j -= 1
        if j >= 0 and is_op(tokens[j], "::"):
            j -= 1
            if j >= 0 and is_op(tokens[j], ">"):
                j = skip_template_back(tokens, j)
            continue
        break
    return parts, j


def strip_prefixes(head):
    """The head without leading template<...>, [[...]] and MACRO(...)."""
    i = 0
    n = len(head)
    while i < n:
        t = head[i]
        if t.kind == "id" and t.value == "template" and i + 1 < n and is_op(head[i + 1], "<"):
            depth = 0
            i += 1
            while i < n:
                if is_op(head[i], "<"):
                    depth += 1
                elif is_op(head[i], ">"):
                    depth -= 1
                    if depth == 0:
                        i += 1
                        break
                i += 1
            continue
        if is_op(t, "[") and i + 1 < n and is_op(head[i + 1], "["):
            depth = 0
            while i < n:
                if is_op(head[i], "["):
                    depth += 1
                elif is_op(head[i], "]"):
                    depth -= 1
                    if depth == 0:
                        i += 1
                        break
                i += 1
            continue
        if t.kind == "id" and re.match(r"^[A-Z][A-Z0-9_]+$", t.value) and i + 1 < n and is_op(head[i + 1], "("):
            depth = 0
            i += 1
            while i < n:
                if is_op(head[i], "("):
                    depth += 1
                elif is_op(head[i], ")"):
                    depth -= 1
                    if depth == 0:
                        i += 1
                        break
                i += 1
            continue
        break
    return head[i:]


def class_head(head):
    """(name parts, bases) when the head opens a class, struct or union."""
    for k in range(len(head) - 1, -1, -1):
        t = head[k]
        if t.kind != "id" or t.value not in CLASS_KEYS:
            continue
        if k > 0 and head[k - 1].kind == "id" and head[k - 1].value in ("enum", "friend"):
            return None
        rest = head[k + 1:]
        i = 0
        if i + 1 < len(rest) and is_op(rest[i], "[") and is_op(rest[i + 1], "["):
            while i < len(rest) and not (is_op(rest[i], "]") and i + 1 < len(rest) and is_op(rest[i + 1], "]")):
                i += 1
            i += 2
        names = []
        while i < len(rest):
            r = rest[i]
            if r.kind == "id" and r.value != "final":
                names.append(r.value)
            elif is_op(r, "::"):
                names.append("::")
            elif r.kind == "id" and r.value == "final":
                pass
            else:
                break
            i += 1
        if i < len(rest) and not is_op(rest[i], ":"):
            return None  # struct X* p = ..., a variable of a class type
        # The name is the last qualified run (an export macro may come first).
        run = []
        for idx in range(len(names) - 1, -1, -1):
            if names[idx] == "::":
                continue
            run.insert(0, names[idx])
            if idx == 0 or names[idx - 1] != "::":
                break
        bases = []
        if i < len(rest):  # ':' and the bases
            current = []
            depth = 0
            for r in rest[i + 1:] + [Token("op", ",", 0)]:
                if is_op(r, "<"):
                    depth += 1
                elif is_op(r, ">"):
                    depth -= 1
                elif is_op(r, ",") and depth == 0:
                    words = [x for x in current if not (x.kind == "id" and x.value in (
                        "public", "protected", "private", "virtual"))]
                    base = []
                    for x in words:
                        if x.kind == "id":
                            base.append(x.value)
                        elif is_op(x, "::"):
                            continue
                        else:
                            break
                    if base:
                        bases.append(tuple(base))
                    current = []
                    continue
                if depth == 0:
                    current.append(r)
        return tuple(run), bases
    return None


def function_head(head):
    """(name parts, init list) when the head at namespace or class scope
    opens a function's body; 'init' for a member initializer's braces; None
    for an expression or another brace."""
    h = strip_prefixes(head)
    open_parens = 0
    for t in h:
        if t.kind == "op" and t.value in "([":
            open_parens += 1
        elif t.kind == "op" and t.value in ")]":
            open_parens -= 1
    if open_parens > 0:
        return "init"  # braces inside an argument list (a lambda in an initializer)
    idx = list(depth0(h))
    for i in idx:
        t = h[i]
        if is_op(t, "=") and not (i > 0 and h[i - 1].kind == "id" and h[i - 1].value == "operator"):
            return None
    paren = next((i for i in idx if is_op(h[i], "(")), None)
    if paren is None or paren == 0:
        return None
    j = paren - 1
    op_at = next((k for k in range(max(0, paren - 3), paren) if h[k].kind == "id" and h[k].value == "operator"), None)
    if op_at is not None:
        parts, _ = qualified_name_back(h, op_at)
    elif h[j].kind == "id":
        parts, _ = qualified_name_back(h, j)
    else:
        return None
    if not parts:
        return None
    # The parameter list's closing parenthesis, then a ':' of an init list.
    depth = 0
    close = None
    for k in range(paren, len(h)):
        if is_op(h[k], "("):
            depth += 1
        elif is_op(h[k], ")"):
            depth -= 1
            if depth == 0:
                close = k
                break
    if close is None:
        return None
    init = any(is_op(h[k], ":") for k in idx if k > close)
    last = h[-1]
    if init and (last.kind == "id" or is_op(last, ">")):
        return "init"
    return tuple(parts), init


def init_list_function(head):
    """The function's name parts when the head is a constructor's signature
    and its member initializer list (a call in it is looked up in the
    constructor's class), else None."""
    h = strip_prefixes(head)
    paren = None
    depth = 0
    for k, t in enumerate(h):
        if is_op(t, "(") or is_op(t, "["):
            if depth == 0 and is_op(t, "(") and paren is None:
                paren = k
            depth += 1
        elif is_op(t, ")") or is_op(t, "]"):
            depth -= 1
            if depth == 0 and paren is not None:
                rest = h[k + 1:]
                colon = next((j for j, x in enumerate(rest) if is_op(x, ":")), None)
                if colon is None or any(is_op(x, "=") for x in rest[:colon]):
                    return None
                if paren == 0 or h[paren - 1].kind != "id":
                    return None
                parts, _ = qualified_name_back(h, paren - 1)
                return tuple(parts) or None
    return None


def scan(path, text):
    """The classes, helpers, translation calls and declared contexts of a source."""
    tokens, includes = tokenize(text)
    result = FileScan(path)
    result.includes = includes
    stack = [Scope("ns")]
    head = []
    i = 0
    n = len(tokens)

    def prefixes_of_chain(chain):
        out = []
        for s in reversed(chain):
            if s.kind == "class":
                out.append(s.info.qname)
            elif s.kind == "func" and s.owner:
                ns = s.ns
                out.append(ns + s.owner)
        ns = ()
        for s in reversed(chain):
            if s.kind == "ns":
                ns = s.ns
                break
        for k in range(len(ns), -1, -1):
            out.append(ns[:k])
        return out

    def args_of(open_index):
        """The arguments' token lists of the call whose '(' is at open_index,
        and the index of its ')'."""
        args = [[]]
        depth = 0
        k = open_index
        while k < n:
            t = tokens[k]
            if t.kind == "op" and t.value in "([{":
                depth += 1
                if depth > 1:
                    args[-1].append(t)
            elif t.kind == "op" and t.value in ")]}":
                depth -= 1
                if depth == 0:
                    return args, k
                args[-1].append(t)
            elif is_op(t, ",") and depth == 1:
                args.append([])
            else:
                args[-1].append(t)
            k += 1
        return args, n - 1

    def literal(arg):
        if arg and all(t.kind == "str" for t in arg):
            return "".join(t.value for t in arg)
        return None

    while i < n:
        t = tokens[i]
        top = stack[-1]
        if t.kind == "op" and t.value == "{":
            new = None
            ch = class_head(head)
            if ch is not None:
                parts, bases = ch
                if top.kind == "ns":
                    qname = top.ns + parts
                    prefixes = [top.ns[:k] for k in range(len(top.ns), -1, -1)]
                elif top.kind == "class":
                    qname = top.info.qname + parts
                    prefixes = [top.info.qname] + top.info.prefixes
                else:
                    qname = parts
                    prefixes = prefixes_of_chain(stack)
                info = ClassInfo(qname, prefixes, t.line)
                info.bases = bases
                new = Scope("class", ns=top.ns, info=info)
                if top.kind in ("ns", "class"):
                    if qname:
                        result.classes[qname] = info
                elif parts:
                    top.classes[parts[-1]] = info
            elif top.kind == "ns" and any(x.kind == "id" and x.value == "namespace" for x in head):
                k = max(idx for idx, x in enumerate(head) if x.kind == "id" and x.value == "namespace")
                parts = tuple(x.value for x in head[k + 1:] if x.kind == "id" and x.value != "inline")
                new = Scope("ns", ns=top.ns + parts)
            elif top.kind == "ns" and len(head) == 2 and head[0].value == "extern" and head[1].kind == "str":
                new = Scope("ns", ns=top.ns)
            elif top.kind in ("ns", "class"):
                fh = function_head(head)
                if fh == "init" or fh is None:
                    parts = init_list_function(head) if top.kind == "ns" else None
                    if parts is not None and len(parts) > 1:
                        # A lambda or braces in a constructor's initializer list.
                        new = Scope("func", ns=top.ns, owner=parts[:-1])
                    else:
                        new = Scope("block", ns=top.ns)
                    new.saved_head = head
                else:
                    parts, _ = fh
                    owner = parts[:-1] if top.kind == "ns" and len(parts) > 1 else None
                    new = Scope("func", ns=top.ns, owner=owner)
                    if parts == ("tr",) and top.kind == "ns":
                        helper = Helper(t.line)
                        new.helper = helper
                        result.ns_helpers.setdefault(top.ns, []).append((i, helper))
            else:
                new = Scope("block", ns=top.ns)
                new.saved_head = head
                # auto tr = [...](...) { ... }: a helper of the block.
                for k in range(1, len(head) - 1):
                    if (is_op(head[k], "=") and head[k - 1].kind == "id" and head[k - 1].value == "tr"
                            and is_op(head[k + 1], "[")):
                        helper = Helper(t.line)
                        new.helper = helper
                        top.helpers.append((i, helper))
                        new.saved_head = None
                        break
            stack.append(new)
            head = []
            i += 1
            continue
        if t.kind == "op" and t.value == "}":
            if len(stack) > 1:
                done = stack.pop()
                head = done.saved_head + [BRACED] if done.saved_head is not None else []
            else:
                head = []
            i += 1
            continue
        if t.kind == "op" and t.value == ";":
            head = []
            i += 1
            continue
        if t.kind == "id":
            nxt = tokens[i + 1] if i + 1 < n else None
            if t.value == "Q_OBJECT":
                if top.kind == "class":
                    top.info.qobject = True
                head = []
                i += 1
                continue
            if t.value == "Q_DECLARE_TR_FUNCTIONS" and is_op(nxt, "("):
                args, close = args_of(i + 1)
                context = "".join(x.value for x in args[0])
                if top.kind == "class":
                    top.info.declare = context
                result.declares.append((context, t.line))
                head = []
                i = close + 1
                continue
            if top.kind == "class" and t.value in ACCESS:
                k = i + 1
                if k < n and tokens[k].kind == "id" and tokens[k].value in ACCESS:
                    k += 1
                if k < n and is_op(tokens[k], ":"):
                    head = []
                    i = k + 1
                    continue
            prev = tokens[i - 1] if i > 0 else None
            call = None
            if t.value in ("tr", "translate") and is_op(nxt, "(") and not is_op(prev, "."):
                args, close = args_of(i + 1)
                qualifier = None
                if is_op(prev, "::"):
                    qualifier, _ = qualified_name_back(tokens, i - 2)
                if t.value == "tr" and not is_op(prev, "->"):
                    kind = "qtr" if qualifier else "tr"
                    call = Call(path, kind, tuple(qualifier or ()), None, literal(args[0]), t.line,
                                tokens[close].line, tuple(stack), i)
                elif t.value == "translate" and len(args) >= 2 and literal(args[0]) is not None:
                    call = Call(path, "translate", (), literal(args[0]), literal(args[1]), t.line,
                                tokens[close].line, tuple(stack), i)
            elif t.value in NOOPS and is_op(nxt, "("):
                args, close = args_of(i + 1)
                textarg = args[0] if t.value in ("QT_TR_NOOP", "QT_TR_N_NOOP") else (args[1] if len(args) > 1 else [])
                call = Call(path, "noop", (), None, literal(textarg), t.line, tokens[close].line, tuple(stack), i)
            if call is not None:
                if top.kind == "ns" and head:
                    parts = init_list_function(head)
                    if parts is not None and len(parts) > 1:
                        call.chain = call.chain + (Scope("func", ns=top.ns, owner=parts[:-1]),)
                result.calls.append(call)
                if call.kind != "noop":
                    for s in reversed(stack):
                        if s.helper is not None:
                            if s.helper.target is None:
                                s.helper.target = call
                            break
        head.append(t)
        i += 1
    return result


# ---------------------------------------------------------------------------
# Run-time contexts.


class Resolver:
    """The run-time context of the calls of one file, with the classes of
    the file and of the project headers it includes."""

    def __init__(self, scan_result, classes):
        self.scan = scan_result
        self.classes = classes

    def find_class(self, parts, prefixes, chain=()):
        for s in reversed(chain):
            if s.kind in ("block", "func") and parts[0] in s.classes:
                info = s.classes[parts[0]]
                if len(parts) == 1:
                    return info
                return self.classes.get(info.qname + parts[1:])
        for prefix in prefixes:
            info = self.classes.get(tuple(prefix) + tuple(parts))
            if info is not None:
                return info
        return None

    def class_context(self, info, depth=0):
        if info.declare:
            return info.declare
        if info.qobject:
            return "::".join(info.qname)
        if depth > 20:
            return UNKNOWN
        for base in info.bases:
            found = self.find_class(base, info.prefixes)
            if found is not None and found is not info:
                context = self.class_context(found, depth + 1)
                if context is NONE:
                    continue
                return context
            if QT_CONTEXT.match(base[-1]) and len(base) == 1:
                if QT_WITHOUT_TR.match(base[-1]):
                    continue
                return base[-1]
            return UNKNOWN
        return NONE

    def chain_prefixes(self, chain):
        out = []
        for s in reversed(chain):
            if s.kind == "class":
                out.append(s.info.qname)
            elif s.kind == "func" and s.owner:
                info = self.find_class(s.owner, [s.ns[:k] for k in range(len(s.ns), -1, -1)])
                if info is not None:
                    out.append(info.qname)
        ns = next((s.ns for s in reversed(chain) if s.kind == "ns"), ())
        out.extend(ns[:k] for k in range(len(ns), -1, -1))
        return out

    def helper_context(self, helper, depth):
        if helper.target is None or depth > 10:
            return UNKNOWN
        return self.runtime(helper.target, depth + 1)

    def runtime(self, call, depth=0):
        if call.kind == "translate":
            return call.context
        if call.kind == "noop":
            return UNKNOWN
        chain = call.chain
        if call.kind == "qtr":
            info = self.find_class(call.qualifier, self.chain_prefixes(chain), chain)
            if info is not None:
                context = self.class_context(info)
                return UNKNOWN if context is NONE else context
            if len(call.qualifier) == 1 and QT_CONTEXT.match(call.qualifier[0]):
                return call.qualifier[0]
            return UNKNOWN
        for index in range(len(chain) - 1, -1, -1):
            s = chain[index]
            if s.kind in ("block", "func"):
                before = [h for pos, h in s.helpers if pos < call.pos]
                if before:
                    return self.helper_context(before[-1], depth)
                if s.kind == "func" and s.owner:
                    info = self.find_class(s.owner, [s.ns[:k] for k in range(len(s.ns), -1, -1)])
                    if info is None:
                        return UNKNOWN
                    context = self.class_context(info)
                    # A nested class's member also finds its outer classes' tr().
                    for k in range(len(info.qname) - 1, 0, -1):
                        if context is not NONE:
                            break
                        outer = self.classes.get(info.qname[:k])
                        if outer is not None:
                            context = self.class_context(outer)
                    if context is not NONE:
                        return context
            elif s.kind == "class":
                context = self.class_context(s.info)
                if context is not NONE:
                    return context
            elif s.kind == "ns":
                before = [h for pos, h in self.scan.ns_helpers.get(s.ns, []) if pos < call.pos]
                if before:
                    return self.helper_context(before[-1], depth)
        return UNKNOWN


# ---------------------------------------------------------------------------
# The check.


class Sources:
    """The scanned sources, each once."""

    def __init__(self, root):
        self.root = root
        self.scans = {}

    def scan(self, path):
        path = os.path.normpath(path)
        if path not in self.scans:
            try:
                with open(path, encoding="utf-8", errors="replace") as f:
                    text = f.read()
            except OSError:
                self.scans[path] = None
                return None
            self.scans[path] = scan(path, text)
        return self.scans[path]

    def classes_of(self, path):
        """The classes of a file and of the project headers it includes."""
        classes = {}
        seen = set()
        todo = [os.path.normpath(path)]
        while todo:
            p = todo.pop()
            if p in seen:
                continue
            seen.add(p)
            result = self.scan(p)
            if result is None:
                continue
            for qname, info in result.classes.items():
                classes.setdefault(qname, info)
            for name in result.includes:
                for base in (os.path.dirname(p), os.path.join(self.root, "app"), self.root):
                    candidate = os.path.normpath(os.path.join(base, name))
                    if os.path.isfile(candidate):
                        todo.append(candidate)
                        break
        # The file's own classes come first.
        own = self.scan(path)
        if own is not None:
            classes.update(own.classes)
        return classes


def find_lupdate(given, root):
    candidates = []
    if given:
        candidates.append(given)
    for name in ("MITCAD_LUPDATE", "LUPDATE"):
        if os.environ.get(name):
            candidates.append(os.environ[name])
    for name in ("lupdate", "lupdate-qt6", "lupdate6"):
        found = shutil.which(name)
        if found:
            candidates.append(found)
    exe = ".exe" if os.name == "nt" else ""
    caches = glob.glob(os.path.join(root, "build", "CMakeCache.txt")) + \
        sorted(glob.glob(os.path.join(root, "build", "*", "CMakeCache.txt")))
    for cache in caches:
        try:
            with open(cache, encoding="utf-8", errors="replace") as f:
                for line in f:
                    m = re.match(r"^(Qt6_DIR|Qt6LinguistTools_DIR):[A-Z]+=(.+)$", line.strip())
                    if m:
                        prefix = os.path.normpath(os.path.join(m.group(2), "..", "..", ".."))
                        candidates.append(os.path.join(prefix, "bin", "lupdate" + exe))
                        candidates.append(os.path.join(prefix, "libexec", "lupdate" + exe))
        except OSError:
            continue
    for c in candidates:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


def run_lupdate(lupdate, root, files, work):
    """lupdate's messages of the files: [(context, source, path, line)] and
    the set of its contexts."""
    os.makedirs(work, exist_ok=True)
    ts = os.path.join(work, "contexts.ts")
    listing = os.path.join(work, "sources.lst")
    with open(ts, "w", encoding="utf-8") as f:
        f.write('<?xml version="1.0" encoding="utf-8"?>\n<!DOCTYPE TS>\n<TS version="2.1" language="fi"></TS>\n')
    with open(listing, "w", encoding="utf-8") as f:
        f.write("\n".join(files) + "\n")
    command = [lupdate, "@" + listing, "-I", os.path.join(root, "app"), "-no-obsolete", "-locations", "absolute",
               "-source-language", "en", "-target-language", "fi", "-silent", "-ts", ts]
    done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    if done.returncode != 0:
        raise RuntimeError("lupdate failed (%d): %s" % (done.returncode, done.stdout.decode("utf-8", "replace")[-2000:]))
    messages = []
    contexts = set()
    tree = ET.parse(ts)
    for context in tree.getroot().iter("context"):
        name = context.findtext("name") or ""
        contexts.add(name)
        for message in context.iter("message"):
            source = message.findtext("source") or ""
            for location in message.iter("location"):
                where = os.path.normpath(os.path.join(work, location.get("filename", "")))
                messages.append((name, source, where, int(location.get("line", "0"))))
    return messages, contexts


CATALOGUE_CONTEXT = re.compile(r"<context>\s*<name>([^<]*)</name>")


def catalogue_contexts(folder):
    contexts = set()
    for path in sorted(glob.glob(os.path.join(folder, "*.ts"))):
        with open(path, encoding="utf-8", errors="replace") as f:
            for m in CATALOGUE_CONTEXT.finditer(f.read()):
                contexts.add(m.group(1).replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", '"')
                             .replace("&apos;", "'").replace("&amp;", "&"))
    return contexts


def known_context(context, catalogue, lupdated):
    return (context in catalogue or context in lupdated or context in OTHER_KNOWN_CONTEXTS
            or bool(QT_CONTEXT.match(context)) or context.startswith(LIBRARY_CONTEXT_PREFIXES))


def check(root, files, lupdate, work, catalogues):
    """The findings for the files (absolute paths): [(path, line, kind, a, b,
    text)], kind mismatch (a run time, b lupdate) or unknown (a the
    context), and the counts."""
    messages, lupdated = run_lupdate(lupdate, root, files, work)
    catalogue = catalogue_contexts(catalogues)
    sources = Sources(root)
    findings = []
    counts = {"files": len(files), "texts": 0, "unknown": 0, "unmatched": 0}
    wanted = {os.path.normpath(f) for f in files}
    by_file = {}
    for context, source, where, line in messages:
        if where in wanted:
            by_file.setdefault(where, []).append((context, source, line))
    for path in sorted(wanted):
        result = sources.scan(path)
        if result is None:
            continue
        resolver = Resolver(result, sources.classes_of(path))
        used = set()
        for context, source, line in sorted(by_file.get(path, []), key=lambda m: m[2]):
            candidates = [c for c in result.calls
                          if c.line <= line <= c.end_line and id(c) not in used]
            call = next((c for c in candidates if c.text == source), None)
            if call is None and len(candidates) == 1:
                call = candidates[0]
            if call is None:
                counts["unmatched"] += 1
                continue
            used.add(id(call))
            if call.kind == "noop":
                continue
            counts["texts"] += 1
            runtime = Resolver.runtime(resolver, call)
            if runtime is UNKNOWN:
                counts["unknown"] += 1
                counts.setdefault("skipped", []).append((path, call.line, source))
                continue
            if runtime != context:
                findings.append((path, call.line, "mismatch", runtime, context, source))
        for call in result.calls:
            if call.kind == "translate" and call.text is None \
                    and not known_context(call.context, catalogue, lupdated):
                findings.append((path, call.line, "unknown", call.context, None, None))
        for context, line in result.declares:
            if not known_context(context, catalogue, lupdated):
                findings.append((path, line, "unknown", context, None, None))
    findings.sort(key=lambda f: (f[0], f[1], f[2]))
    return findings, counts


def changed_files(root, base):
    def git(*args):
        done = subprocess.run(["git", "-C", root] + list(args), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              check=False)
        if done.returncode != 0:
            raise RuntimeError("git %s failed: %s" % (" ".join(args), done.stderr.decode("utf-8", "replace").strip()))
        return done.stdout.decode("utf-8", "replace").splitlines()

    # The light checks' own: a branch of another line that merged dev, a merge not committed yet.
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, "light-checks"))
    import lclib
    names = set(git("diff", "--name-only", "--diff-filter=d", lclib.merge_base(root, base)))
    names.update(git("ls-files", "--others", "--exclude-standard", "--", "app"))
    chosen = set()
    for name in names:
        name = name.strip()
        if not is_lupdate_source(name) or not os.path.isfile(os.path.join(root, name)):
            continue
        chosen.add(name)
        stem, ext = os.path.splitext(name)
        if ext in (".hpp", ".h") and is_lupdate_source(stem + ".cpp") and os.path.isfile(os.path.join(root, stem + ".cpp")):
            chosen.add(stem + ".cpp")
    return sorted(chosen)


def all_files(root):
    out = []
    for folder, _dirs, names in os.walk(os.path.join(root, "app")):
        for name in names:
            rel = os.path.relpath(os.path.join(folder, name), root).replace(os.sep, "/")
            if is_lupdate_source(rel):
                out.append(rel)
    return sorted(out)


def describe(root, finding):
    path, line, kind, a, b, text = finding
    rel = os.path.relpath(path, root).replace(os.sep, "/")
    if kind == "mismatch":
        return '%s:%d: looked up in the context "%s" at run time, lupdate files it under "%s": "%s"' % (
            rel, line, a, b, text)
    return '%s:%d: the context "%s" is in no catalogue and lupdate files nothing under it' % (rel, line, a)


HINT = ("check-contexts: fix: look each text up in the context lupdate files it under, or file it under the one "
        "it is looked up in (docs/translations.md, \"Contexts\"): a struct with "
        "Q_DECLARE_TR_FUNCTIONS(<context>) at namespace scope and Text::tr(\"...\"), a call that names its "
        "context, QCoreApplication::translate(\"<context>\", \"...\"), or Q_DECLARE_TR_FUNCTIONS with the "
        "class's namespaces")


def report(root, findings, counts, verbose):
    for finding in findings:
        print("check-contexts: " + describe(root, finding))
    if verbose:
        for path, line, text in counts.get("skipped", []):
            print('check-contexts: %s:%d: run-time context not told, skipped: "%s"' % (
                os.path.relpath(path, root).replace(os.sep, "/"), line, text))
    summary = "%d translated text(s) in %d file(s) checked" % (counts["texts"], counts["files"])
    if counts["unknown"]:
        summary += ", %d with a run-time context the check cannot tell (skipped)" % counts["unknown"]
    if verbose and counts["unmatched"]:
        summary += ", %d lupdate message(s) not matched to a call" % counts["unmatched"]
    if findings:
        print("check-contexts: %d problem(s); %s" % (len(findings), summary))
        print(HINT)
        return 1
    print("check-contexts: no problems; " + summary)
    return 0


# ---------------------------------------------------------------------------
# The self-test.

EXPECT = re.compile(r"//\s*expect:\s*(mismatch|unknown)\s+(.*?)\s*$")


def self_test(lupdate, work):
    here = os.path.dirname(os.path.abspath(__file__))
    root = os.path.join(here, "context-fixtures")
    files = sorted(glob.glob(os.path.join(root, "app", "**", "*.fixture"), recursive=True))
    expected = set()
    for path in files:
        with open(path, encoding="utf-8") as f:
            for number, line in enumerate(f, 1):
                m = EXPECT.search(line)
                if not m:
                    continue
                if m.group(1) == "mismatch":
                    runtime, filed = (x.strip() for x in m.group(2).split("|"))
                    expected.add((os.path.normpath(path), number, "mismatch", runtime, filed))
                else:
                    expected.add((os.path.normpath(path), number, "unknown", m.group(2).strip(), None))
    failures = 0
    findings, counts = check(root, files, lupdate, work, os.path.join(root, "app", "translations"))
    found = {(f[0], f[1], f[2], f[3], f[4]) for f in findings}
    for item in sorted(expected - found, key=str):
        print("self-test: expected but not found: %s:%d %s %s | %s" % (
            os.path.relpath(item[0], root), item[1], item[2], item[3], item[4]))
        failures += 1
    for item in sorted(found - expected, key=str):
        print("self-test: found but not expected: %s:%d %s %s | %s" % (
            os.path.relpath(item[0], root), item[1], item[2], item[3], item[4]))
        failures += 1
    if counts["texts"] < len(expected):
        print("self-test: only %d texts checked" % counts["texts"])
        failures += 1
    # Which changed files are read: lupdate's sources and nothing else.
    for path, wanted in (("app/motion/MovementLevels.cpp", True), ("app/a/B.hpp", True), ("app/c/D.mm", True),
                         ("app/tests/x.cpp", False), ("app/platform/macos/M.mm", False),
                         ("app/render/MacRenderService.mm", False), ("app/framework/ModelMessageTemplates.cpp", False),
                         ("core/x.cpp", False), ("app/x.py", False)):
        if is_lupdate_source(path) != wanted:
            print("self-test: %s is %sread" % (path, "not " if wanted else ""))
            failures += 1
    if failures:
        print("self-test: %d failure(s)" % failures)
        return 1
    print("self-test: %d planted finding(s) found, no other; %d text(s) checked" % (len(expected), counts["texts"]))
    return 0


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("root", nargs="?")
    parser.add_argument("--base", default="origin/dev")
    parser.add_argument("--files", nargs="+")
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--lupdate")
    parser.add_argument("--work")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("-v", "--verbose", action="store_true")
    args = parser.parse_args(argv)
    if args.self_test:
        here = os.path.dirname(os.path.abspath(__file__))
        repo = os.path.normpath(os.path.join(here, "..", ".."))
        lupdate = find_lupdate(args.lupdate, repo)
        if not lupdate:
            print("check-contexts: lupdate not found (give --lupdate)")
            return 2
        work = args.work or os.path.join(repo, "build", "check-contexts-self-test")
        try:
            return self_test(lupdate, work)
        except RuntimeError as e:
            print("check-contexts: %s" % e)
            return 2
    if not args.root:
        parser.error("ROOT is needed")
    root = os.path.abspath(args.root)
    lupdate = find_lupdate(args.lupdate, root)
    if not lupdate:
        print("check-contexts: lupdate not found (give --lupdate, or set MITCAD_LUPDATE)")
        return 2
    try:
        if args.files:
            names = [f.replace(os.sep, "/") for f in args.files]
            names = [f for f in names if is_lupdate_source(f) and os.path.isfile(os.path.join(root, f))]
        elif args.all:
            names = all_files(root)
        else:
            names = changed_files(root, args.base)
        if not names:
            print("check-contexts: no changed file lupdate reads")
            return 0
        files = [os.path.normpath(os.path.join(root, f)) for f in names]
        findings, counts = check(root, files, lupdate, args.work or os.path.join(root, "build", "check-contexts"),
                                 os.path.join(root, "app", "translations"))
    except RuntimeError as e:
        print("check-contexts: %s" % e)
        return 2
    return report(root, findings, counts, args.verbose)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

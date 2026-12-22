#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reproduce the UI reference split at integration, without rewriting the standard.

Run python3 tools/move-ui-reference.py --from-ref origin/dev [--check] in
the migration branch. Use the pre-migration parent after integration.
The ranges below cover the reviewed input exactly once. A changed input
requires review and remapping before regeneration. The hand-written main
page, appendices and contributor instructions travel with the branch.
"""
import argparse
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'docs/ui-reference'
SOURCE = 'docs/ui-conventions.md'
BLOB = '90e0c0fb09a7c1a9b662d425d867d16d233cbe29'

# First line, chapter, destination and lookup title. Keep numeric chapter
# keys for earlier citations in code and test descriptions.
INDEX = """1 0 - Entry point and contents replaced by the standard
53 1 terms Design hierarchy and terminology
191 1 notes Annotations and comments
215 1 drawings Sheets, views and drawing tools
261 1 drafting-input Drafting command line and input history
358 1 layers Layers and drawing panel
519 1 model-space Model space, views and backgrounds
625 1 drafting-selection Drafting selection, grips and modification
740 1 drafting-entities Text, hatches, regions and blocks
845 1 references External references, underlays, clipboard and constraints
987 1 plotting Plotting, cleanup, recovery and curve editing
1118 1 sketches Sketches and palettes
1245 1 configurations Configurations and parameter terminology
1332 1 surfaces UI names, states, navigation and movement modes
1461 2 text Text style and localization
1594 2 mixed-values Totals and editing several items
1616 3 preview Preview activity and scrolling
1689 3 diagnostics User text, places and diagnostic detail
1806 3 severity Severity, confirmations, imports and repair
2007 3 band Message band and actions
2125 3 gestures Modifiers, drag, placement and keyboard ownership
2253 3 history Message history, hints and dismissal
2350 3 arrivals Incoming work and sign-in
2406 4 colors Color semantics and exceptions
2557 4 roles Color role meanings
2632 4 highlights Highlights, pick markers and toolpaths
2777 4 pointers Pointers, snap markers and previews
2949 5 checks Automated checks and their limits
3043 6 lists Indentation, columns and labels
3159 6 browser Browser rows, links and markers
3345 6 components Component controls, variants and row appearance
3508 6 timeline Dragging, History and Timeline
3638 6 tables Editing rows, printed lists and grids
3799 7 principles Layout stability and pick lists
3879 7 menus Context menus
3924 8 spacing Spacing and fit
3948 9 corners Corner geometry
3994 10 type Typography
4061 11 icons Icon rendering and exceptions
4238 12 top-bar Top bar and quick access
4344 13 workspace Toolbar and workspace layout
4400 13 cube Orientation cube and navigation
4504 13 groups Groups, overflow and customization
4667 14 cards Cards, columns and selection
4806 14 inputs Inputs, choices and narrow tabs
4941 14 services Drawing, Chat and service cards
5092 15 bottom-bar Bottom bar and Timeline placement
5142 16 actions Buttons, acceptance and repetition
5211 16 choices Windows, toggles, tiles and chips
5293 16 handles View controls, previews and handles
5345 16 forms Parameter forms
5572 16 field-actions Preference links, field actions and Help
5663 16 dialogs Presets, projects and save dialogs
5714 17 states Interaction states, focus and wheel handling
5825 18 alignment Alignment and numeric results
5868 19 - Duplicate prohibitions folded into the standard and appendices"""

# Explicit editorial decisions. Preserve the remaining feature-specific
# paragraphs. Values and platform mappings are maintained in code.
EDITS = {
    (1510, 1510): "   follow the same rule once they reach the user. A visible name of a",
    (1591, 1593): """    program's layout. Report a conflict with a shared term separately.""",
    (1726, 1728): "**Diagnostic data** (mitcad#1612). Keep these out of visible text.",
    (1735, 1735): "- diagnostic coordinates such as `(28.28, -28.28, 202)`.",
    (2483, 2486): """10. **Shared Qt** uses the shared accent on every platform, including
    macOS. The 3D view keeps its selection role.
11. **The accent** (`Action`, `accentColor`) marks the current action or
    choice in the chrome, including the shown tab's""",
    (2559, 2564): """See [Theme.cpp](../app/framework/Theme.cpp) for the actual values and
[Theme.hpp](../app/framework/Theme.hpp) for role definitions.

| Family | Role | Meaning |
|---|---|---|""",
    (2626, 2630): """The role test compares the implementation table's length with
`ColorRole::Count`. Add roles before this marker in the enum and at the
end of the implementation table. The code lists roles and their partners
through `allColorRoles`, `colorRoleName`, `colorRoleUse` and `colorRolePartner`.""",
    (3801, 3808): """Floating and Docked share visual language and keep their own panels.""",
    (3813, 3814): """  one bottom bar, one corner radius for every card and bar. Avoid
  competing duplicates. Commands can have secondary entry points.""",
    (3821, 3824): "",
    (5730, 5730): "| Focus | Show keyboard focus independently of flat styling. Keep a preference link in the Tab order. |",
    (5750, 5751): """filled part use the shared accent on all platforms. A table drawn""",
    (5845, 5845): "- Switching modes keeps bars stable. An expanding form may reflow.",
}


def slug(title):
    return re.sub(r'[^\w -]', '', title.lower()).replace(' ', '-')


def render(rev):
    spec = rev + ':' + SOURCE
    if subprocess.check_output(['git', 'rev-parse', '--verify', spec], cwd=ROOT).decode().strip() != BLOB:
        raise SystemExit('Unreviewed source. Compare with the migration parent and review every new block.')
    lines = subprocess.check_output(['git', 'show', spec], cwd=ROOT).decode().splitlines()
    rows = [r.split(' ', 3) for r in INDEX.splitlines()]
    starts = [int(r[0]) for r in rows] + [len(lines) + 1]
    if starts != sorted(set(starts)) or starts[0] != 1:
        raise ValueError('Invalid source intervals')
    edits = dict(EDITS)
    for n in range(2565, 2625):
        _, family, role, values, meaning, native, _ = lines[n - 1].split('|')
        if role.strip() == "`Action`":
            meaning = " the shared accent of the Qt chrome "
        if values.strip() and '#' not in values:
            meaning = meaning.rstrip() + ' (' + values.strip() + ') '
        edits[n, n] = f'|{family}|{role}|{meaning}|'
    topics = {}
    anchors = {}
    index = ['# UI behavior index', '',
             'Start with the [UI standard](../ui-conventions.md). Look up one topic here',
             'when preserving existing behavior or following an older chapter citation.',
             'The chapter numbers below are lookup keys. Examples, implementation notes',
             'and pending decisions do not create rules. AppKit details are historical.',
             'The standard takes precedence. Document new features in their own references.',
             '', '| Chapter | Topic |', '|---|---|']
    for i, (_, chapter, name, title) in enumerate(rows):
        if name == '-':
            if chapter != '0':
                index.append(f'| {chapter} | [{title}](../ui-conventions.md) |')
            continue
        file = name + '.md'
        index.append(f'| {chapter} | [{title}]({file}) |')
        chunk = lines[starts[i]-1:starts[i+1]-1]
        for (start, end), text in sorted(list(edits.items()), reverse=True):
            if starts[i] <= start < starts[i+1]:
                if end >= starts[i+1]:
                    raise ValueError('Edit spans topics')
                chunk[start-starts[i]:end-starts[i]+1] = text.splitlines()
                del edits[start, end]
        body = '\n'.join(chunk).strip()
        for heading in re.findall(r'^##+ (.+)$', body, re.M):
            anchors[slug(heading)] = file
        topics[file] = (title, body)
    if edits:
        raise ValueError('Unmapped edits')
    # The outcome table and mouse modifiers used to be buried in the
    # preview and message-band chapters.
    topics['severity.md'] = ('Severity, confirmations, imports and repair',
                             '## Outcomes\n\n' + topics['severity.md'][1])
    topics['gestures.md'] = (topics['gestures.md'][0], '## Selection keys\n\n' + topics['gestures.md'][1])
    result = {OUT / 'README.md': '\n'.join(index) + '\n'}

    def relocate(match):
        link = match[1]
        if link.startswith('#'):
            if link == '#3-messages-and-severity':
                return '](severity.md#outcomes)'
            return '](' + anchors[link[1:]] + link + ')'
        return '](../' + link + ')'

    for file, (title, body) in topics.items():
        body = re.sub(r'\]\(([^)]+)\)', relocate, body)
        if file == 'drafting-selection.md':
            body = body.replace('[The message band](band.md#the-message-band)',
                                '[Selection keys](gestures.md#selection-keys)')
        note = '[Behavior index](README.md) · [UI standard](../ui-conventions.md)'
        if 'proposed for' in body or 'not settled' in body:
            note += '\n\n> Proposed or unsettled choices here are local observations pending review.'
        result[OUT / file] = f'# {title}\n\n{note}\n\n{body}\n'

    def point(match):
        anchor = match[1]
        return 'ui-reference/' + anchors[anchor] + '#' + anchor

    for folder in ('docs', 'app'):
        for path in (ROOT / folder).glob('*.md'):
            old = path.read_text(encoding='utf-8')
            new = re.sub(r'ui-conventions\.md#([\w-]+)', point, old)
            new = re.sub(r'\[(?:docs/)?ui-conventions\.md\]\(((?:\.\./docs/)?ui-reference/[^)]+)\)',
                         r'[UI behavior](\1)', new)
            new = new.replace('ui-reference/text.md#2-text-style) rule 16',
                              'ui-reference/mixed-values.md)')
            if new != old:
                result[path] = new
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--from-ref', required=True)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    outputs = render(args.from_ref)
    stale = set(OUT.glob('*.md')) - set(outputs)
    if stale:
        raise SystemExit(f'Unmapped reference files: {stale}')
    for path, content in outputs.items():
        if path.exists() and path.read_text(encoding='utf-8') == content:
            continue
        if args.check:
            raise SystemExit(f'Stale output: {path.name}')
        if path.parent == OUT and path.exists():
            raise SystemExit(f'Review existing changes to {path.name} before regenerating')
        path.parent.mkdir(exist_ok=True)
        path.write_text(content, encoding='utf-8')


if __name__ == '__main__':
    main()

<!-- SPDX-License-Identifier: MIT -->
# MitCad tutorials

Short lessons for [MitCad](https://github.com/mitcad/Mitcad), shown beside
the design in MitCad's tutorial pane. Each step points at what to use
next, and MitCad holds back other input until the step is done.

This repository is MitCad's default tutorials source: MitCad shows its
tutorials as cards on its Start page (Tutorials, or Help › Tutorials…) and
installs the one you start.

## Layout

```
mitcad-tutorials.json      the repository's manifest
tutorials/
  sketch-extrude/          one folder per tutorial, named by its id
    tutorial.json          the tutorial's manifest
    index.html             its first page
    images/result.png      the picture of its result on its card
  sketch-extrude-ko/       the same lesson in Korean ("language": "ko")
  drafting-2d/             2D drafting: the Model tab, layers, snaps, edits,
                           dimensions, Plot to Sheet, Model Space View, a PDF
  drawing-part/            a drawing of a supplied design (designs/bracket.mitcad):
                           views, a section, a detail, center marks, dimensions,
                           a title block, a change of the bracket, a PDF
  assembly-bottom-up/      Bottom up (Component-Assembly): designs of their own
                           in a project, Linked and Copy, Update Link, versions
  assembly-hybrid/         Hybrid: New Component and activation in one design,
                           occurrences, versions, Bottom up or Hybrid
tools/check-tutorials.py   checks every manifest (run by the CI)
```

## The lessons

| Lesson | What it teaches | Checked by the page |
|---|---|---|
| `sketch-extrude` | A sketch and an extrude | Each step, and the block |
| `drafting-2d` | A plate drawn at full size on a drawing's Model tab, put on sheets at 1:1 and 1:2, exported as a PDF | The Drawing workspace, the Model tab (the Drafting tab shown), Plot to Sheet and PDF… as guide steps; the rest as checkpoints with pictures of the plate and the sheet |
| `drawing-part` | A drawing of a supplied design, a bracket, followed through a change of the bracket, exported as a PDF | The bracket opened, each view's and annotation's tool as a guide step, the change of the bracket by its volume; a picture of the expected sheet |
| `assembly-bottom-up` | Component designs in a project, Insert Component Linked and Copy, Update Link, versions and releases | The assembly's name and saved state, the plate and the pins by their volumes, the revised pin linked and the copy unchanged; a picture of the expected project and Browser to check after reopening |
| `assembly-hybrid` | New Component and activation in one Hybrid design, occurrences sharing an edit, versions, and Bottom up or Hybrid | The design's name and saved state, each body in its component, both occurrences changed; a picture of the expected project and Browser to check after reopening |

The four later lessons share `lesson.js` and `lesson.css`, a copy in each
lesson's folder (a tutorial holds only its own files). A lesson's page
gives its parts as `window.LESSON`; each part is guide steps (MitCad
outlines the target and waits for it) and checkpoints (free work, then
**Done**, which reads the design where the page can). A guide step that a
MitCad or a layout refuses becomes a checkpoint with the same text, so the
lesson goes on. Work the guide cannot see (typing on the drafting command
line, a dialog's fields, a design in another tab) is a checkpoint with
the steps written out and, where it helps, a picture of the result.

A lesson in another language is a tutorial of its own, with its own id
and its `language`: MitCad's Start page shows the tutorials in its
interface language first and offers the choice of language. Its page and
its guide steps' texts (the callouts beside the controls) are in that
language; its steps name the same command ids and inputs.

The format of the manifests, the pages, the bridge `window.mitcad` and
the guide steps is described in MitCad's
[docs/tutorials.md](https://github.com/mitcad/Mitcad/blob/main/docs/tutorials.md).

## Contributing a tutorial

1. Fork this repository and add a folder `tutorials/<id>/`, with lower
   case letters, digits and hyphens in the id. Put `tutorial.json` and
   the pages in it; `tutorials/sketch-extrude/` is a small example to
   start from.
2. Name the steps' targets by MitCad's command ids and input keys, never
   by places on the screen.
3. Try it: in MitCad, the Start page's Tutorials › Sources › Add Source…
   with your clone's folder (commit your changes first: MitCad reads the
   committed version), then start your tutorial from its card and take
   every step to its end.
4. Check the manifests: `python3 tools/check-tutorials.py` (Python 3.9 or
   newer, nothing to install).
5. Open a pull request. The CI runs the same check.

A tutorial's text and media carry the licence its `tutorial.json` names
(an SPDX id, such as `CC0-1.0` or `CC-BY-4.0`). The repository's own
files, such as the check, are under the MIT licence in [LICENSE](LICENSE).

# In-app tutorials

A MitCad tutorial is a set of web pages shown beside the design. Its steps
point at what to use next. The tutorial pane outlines a button, an input,
a Browser row or a place of the toolbar, and a callout says what to do. MitCad holds back other
input until the user does the step. Tutorials are packages in git
repositories, as [component libraries](libraries.md) are, or courses
published in MitCad Cloud ([Publishing a course in MitCad
Cloud](#publishing-a-course-in-mitcad-cloud)). Users choose them on the
Start page: its Tutorials button (under User Guide) and Help › Tutorials…
show a card of each in the page's center, the lessons of the courses
installed from MitCad Cloud after the sources' tutorials; a course's
**Open in MitCad** link installs its course and starts a lesson. Nothing
ships in the installers.

This page gives the formats, so that you can write a tutorial and publish
it. The user's side is in the [user guide](user-guide/tutorials.md#tutorials). The
same guide steps are open to AI assistants through live MCP's `ui_guide`
([mcp.md](mcp.md#guided-tutorials)).

## A tutorials repository

```
my-course/                         a git repository
  mitcad-tutorials.json            the repository's manifest (required)
  LICENSE
  README.md
  tutorials/
    sketch-extrude/                one folder per tutorial, named by its id
      tutorial.json                the tutorial's manifest (required)
      index.html                   its first page
      step2.html, style.css, …     its other pages and their assets
      images/, audio/, video/      pictures, sound and video, as files
      designs/start.mitcad         its starting designs
```

`mitcad-tutorials.json`:

```json
{
  "format": "mitcad-tutorials",
  "version": 1,
  "name": "MitCad tutorials",
  "description": "Short lessons on sketches, features and assemblies"
}
```

`tutorials/<id>/tutorial.json`:

```json
{
  "id": "sketch-extrude",
  "title": "Your first part: a sketch and an extrude",
  "language": "en",
  "version": "1.0",
  "min_mitcad": "0.68.0",
  "license": "CC-BY-4.0",
  "description": "Draw a rectangle and extrude it into a block.",
  "start": "index.html",
  "designs": ["designs/start.mitcad"],
  "duration": 10,
  "level": "beginner",
  "picture": "images/result.png",
  "order": 1
}
```

| Field | Meaning |
|---|---|
| `id` | Lower case letters, digits and hyphens, at most 64 characters. The same as the tutorial's folder name. |
| `title` | Shown on its card on the Start page and above the pane. |
| `language` | The language of its pages (`en`, `fi`, `pt-BR`, …). The Start page shows the tutorials in MitCad's language first, and offers a choice of language when the tutorials are in several. |
| `version` | Its own version, in the card's details. |
| `min_mitcad` | The oldest MitCad it works with. An older MitCad refuses to start it. |
| `license` | An SPDX license id for its text and media, in the card's details. |
| `description` | Optional. What it teaches, in one line on its card (the whole text in the line's tooltip). |
| `start` | The page shown first, a path in its folder. Default `index.html`. |
| `designs` | Its starting designs, paths in its folder. A page opens them with `window.mitcad.openDesign`. |
| `duration` | Optional. How long it takes, in whole minutes; the card shows "10 min". |
| `level` | Optional. `beginner`, `intermediate` or `advanced`; the card shows it. |
| `picture` | Optional. A picture of its result, a PNG or JPEG file in its folder of at most 4 MB; the card shows it at 168 × 112 (a picture of 336 × 224 stays sharp on HiDPI screens). |
| `order` | Optional. Its place in the recommended order of its repository, from 1 (the first part first). The cards are in this order, those without one after them, each by title; the sources in the order they were added. |

The card shows only the optional fields a tutorial gives.

A tutorial with a wrong manifest is left out of the list, and the log
says why. The paths stay inside the tutorial's folder. Symbolic links and
submodules are refused. One tutorial has at most 2000 files and 100 MB.
A tutorials repository is fetched as a library is, at most 500 MB.

## Pages

The pages are plain HTML, CSS and JavaScript, with pictures, audio and
video as files of the folder. They are shown by MitCad's web browser
component (the Chromium Embedded Framework). The pages refer to each
other and to their assets by relative paths. A page may link to the web:
the pane does not follow the link, but MitCad asks the user, naming the
site, and opens it in the user's own web browser. The pane shows only
the tutorial's own pages; a link to a page outside the tutorial's folder
is not followed ([What a page cannot do](#what-a-page-cannot-do)).

MitCad writes what a page logs as `console.log("mitcad:tutorial:<text>")`
into its own log as `Tutorial page says: <text>`, at most 300 characters,
with line breaks and other control characters written as escapes (`\n`).
Use it for your own checks and for the tests. What the page logged before
a call of `window.mitcad` is in the log before the call is answered, also
when the call leaves the tutorial (`leave`, `show_tutorials`).

## The strict policy

Every tutorial's pages, whatever their source, are shown under a strict
content security policy (mitcad#2401), the same as MitCad Cloud serves a
course's pages with (mitcad-cloud#60):

```
default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline';
img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data:; connect-src 'self';
object-src 'none'; frame-src 'none'; worker-src 'none'; manifest-src 'none'; base-uri 'none';
form-action 'none'
```

Scripts, styles, pictures, sound, video and fonts come from the
tutorial's own folder or inline in its pages, never from an address:
a `<script src="https://…">`, a font or a picture from the web is
refused. `eval` and `new Function` are refused. No frames, objects,
workers, forms or `<base>`. MitCad gives the folder's files itself with
this policy, and it refuses a page's request for anything outside the
tutorial's folder, the web or another local file (MitCad Cloud's own
check refuses such a package before it is published); `data:` and
`blob:` addresses are the page's own and allowed for pictures, media and
fonts. The page itself never leaves the folder: links to the web are
offered to the user's own browser ([What a page cannot
do](#what-a-page-cannot-do)). A page hears of what the policy refused
through the `securitypolicyviolation` event.

## What a page cannot do

Anyone can publish a tutorial or a course in MitCad Cloud, so MitCad
treats every page as someone else's (mitcad#2615), on top of the strict
policy above:

- **It stays in its folder.** A navigation to anything outside the
  tutorial's folder is refused, whether a script or a link asks; the
  page opens no window or tab. A link to the web (`http`, `https`) the
  user clicks is offered to the user's own browser after a question that
  names its site; nothing else leaves the pane.
- **No dialogs or permissions.** No file dialog, no `alert`, `confirm`
  or `prompt`, no camera, microphone, location or other permission. A
  page that asks to be kept open (`beforeunload`) is left anyway.
- **No WebGL and no WebRTC**, and a browsing profile of its own in
  memory: no cookies, storage or cache shared with Component from Web,
  with another tutorial or with a later start; no prefetching.
- **Its own design only.** A tutorial starts in an empty design of its
  own, never in the user's design, whether it is opened from the Start
  page or from a MitCad Cloud link. `mitcad.query` and
  `mitcad.state().design` read only that design, or the starting design
  `mitcad.openDesign` opened in its place; when another design is opened
  in the tutorial's window, the tutorial ends and its pane closes.
  `mitcad.state().panel` ([The open panel](#the-open-panel)) is the open
  panel's inputs in that design only, and only what a lesson compares:
  quantities, the command's own choices, checks and how many picks; no
  text typed, expression, name, file or path.
- **Limited calls.** At most 20 bridge calls a second, at most 4 of the
  same call waiting for their answers (a `Promise.all` of two queries is
  fine), none larger than 4 MB, one events
  listener per page; `mitcad.openDesign` opens only a design the manifest
  lists in `designs`, at most 100 MB, one at a time and at most 20 times
  while the tutorial is open.
- **Pictures over the target only.** A demonstration's pictures are drawn
  only over the step's target and 64 pixels around it.
- **No outward commands from other sources.** A step of a tutorial from
  another source than MitCad's public repository, a course from MitCad
  Cloud included, cannot show or allow a command that sends the design or
  data out of MitCad, changes MitCad's settings or account, or runs code
  (export, publish, cloud, feedback, account, settings and preferences,
  orders, sync and remote designs, scripts and macros, the web,
  quitting); the step is refused with the reason.
- **Its source is shown.** The pane names where the tutorial comes from
  under its title: *From github.com/mitcad/tutorials* for a source's
  tutorial, *By &lt;author&gt;, from MitCad Cloud at &lt;service&gt;* for a
  lesson of a course from MitCad Cloud (told apart by where MitCad
  installed it, never by a file of its package).
- **Other sources in the sandbox or trusted** (mitcad#2679, [Trusted
  sources](#trusted-sources)). The browser runs its pages in Chromium's
  sandbox where the system allows it: on Linux with user namespaces or
  the setuid helper ([The web browser component](development.md#the-web-browser-component)).
  On Windows, on macOS and on a Linux system that allows neither (the
  AppImage on many systems) it runs without the sandbox. A tutorial from
  another source than MitCad's public repository (a lesson of a course
  from MitCad Cloud too) opens in the sandbox, or without it when the
  user trusts its source; a source that is not trusted is refused there
  in words, before any design is made for it. Trust lifts no other
  refusal: such a tutorial never opens with a web browser component
  older than the minimum, nor in a run whose browser was started for
  Component from Web (which may draw 3D previews in software,
  SwiftShader). A browser started for a tutorial draws nothing in
  software for the rest of the run. MitCad's own tutorials open
  everywhere.
- **No clicks in its name.** MitCad clicks in a page only for the UI
  tests (a test run, for the one link or button the test asked about); a
  page's own console lines in MitCad's form do nothing.

The web browser component keeps these rules from the version that has
them; a MitCad with an older component shows no tutorials (and, with a
component from before the sandbox, only MitCad's own). Opening a
tutorial with such a component starts the component's verified update
at once (mitcad#2842): the newer package, asked for with its size, is
installed for the next start and a restart offered; when none is
published, or the check or download fails, the message says so
([app/COMMANDS.md](../app/COMMANDS.md), the tutorial pane).

### Trusted sources

What a page can do is limited as above wherever it runs: the bridge
gives no file access, pictures load only from the tutorial's folder,
pages stay in it, WebGL and WebRTC are off and the profile is in memory.
What is left without the sandbox is a flaw in the browser itself,
reached from the page's script. So where the browser runs without the
sandbox, a tutorial of another source opens only when the user chose to
trust its source after a warning (mitcad#2679). The warning says that a
tutorial runs its author's scripts in MitCad's web browser, that a flaw
in the browser could let a harmful tutorial reach the computer, and that
only sources whose authors the user trusts should be added.

A trusted source is one of these:

- **MitCad's public repository**, in any form of its address, always.
- **A source added through Help › Tutorials… › Sources › Add Source…**:
  the warning comes before it is added, and adding it trusts it. Trust is
  kept in the settings (`tutorials/trusted_sources`) per source, by its
  repository's key as the user entered the address; the address after
  redirects is not checked. A source added before this rule is listed but
  not trusted: the first of its tutorials opened without the sandbox asks
  with the warning once (*Trust and Open* or Cancel). Removing a source
  removes its trust; added again, it is asked about again.
- **A course from MitCad Cloud the user confirmed**: its link's question
  carries the warning while the course is not trusted, also after *Don't
  ask again for MitCad Cloud links*, and Open trusts it. Trust is kept in
  the settings (`tutorials/trusted_courses`) per MitCad Cloud service and
  publication id, never in the course's folder. New versions of a trusted
  course install without asking, as before; a course's record keeps no
  stable author id, so a change of its author is not noticed. A course
  installed before this rule asks once, as an older source does, when one
  of its lessons opens without the sandbox. A course that Update removes
  (the service no longer serves it) loses its trust.

A tutorial whose source is neither (its source removed from the list) is
refused without the sandbox with a message that says how to add its
source. Where the sandbox is on, tutorials of every source open as
before, trusted or not. Trust only lets a tutorial open without the
sandbox: the outward commands stay refused for every source but MitCad's
public repository.

## The bridge

The tutorial's own pages get `window.mitcad`. Its calls return promises.

| Call | What it does |
|---|---|
| `mitcad.startStep(step)` | Shows a guide step ([Guide steps](#guide-steps)), replacing one shown. Resolves to the guide's state; rejects with the reason when the step is not valid or names a command MitCad does not have. |
| `mitcad.endStep()` | Ends the step shown, or releases the hold after a step done with `hold`. |
| `mitcad.releaseHold()` | Releases the hold after a step done with `hold` ([After a step with hold](#after-a-step-with-hold)), or, during a step with `holdCommit`, lets the open panel's next OK through ([Holding OK](#holding-ok)); nothing happens when none holds. Resolves to the guide's state. |
| `mitcad.state()` | `{"guide", "mode", "command", "panel", "tool", "picked", "selection", "design", "modified", "version", "progress", "place", "theme"}`: the guide's state, the window's mode (`idle`, `sketch`, `command`, `pick_plane`), the open command's id, the open panel's inputs (`{"command", "inputs"}`, null without a panel; [The open panel](#the-open-panel)), the interactive tool on by its command id or `selection` ([Tool steps](#tool-steps)), the kinds picked, the curves, points, profiles, faces, edges, vertices and bodies picked as references a step can name ([Exact entity steps](#exact-entity-steps); of the tutorial's own design only), the design's name, whether it has unsaved changes, MitCad's version, the tutorial's progress ([Progress](#progress)), where the pane is (`left`, `right`, `centre`; [Placement](#placement)) and MitCad's theme as the window shows it now (`light`, `dark`; [Light and dark pages](#light-and-dark-pages)). |
| `mitcad.query(request)` | Reads the design: `{"query": "sketch"}`, `{"query": "feature", "name": "Extrude1"}` or `{"query": "bodies"}` ([Reading the design](#reading-the-design)). Resolves to the answer; rejects with the reason in words. |
| `mitcad.setProgress(progress)` | Records where the user is: `{"step": 3, "steps": 8}` (`steps` may be left out) or `{"done": true}` ([Progress](#progress)). Resolves to the progress recorded. |
| `mitcad.place(side)` | Moves the pane: `"left"`, `"right"` or `"centre"` (`"center"` too) ([Placement](#placement)). Resolves to `{"place": <side>}` as the move starts; rejects any other side. |
| `mitcad.openDesign(path)` | Opens a starting design of the tutorial (a `.mitcad` path in its folder that its manifest lists in `designs`) as a copy of its own in the local data folder's `tutorial-designs` (a folder per course and tutorial), in the tutorial's window in place of its design. The user's unsaved changes are asked about first, as File › Open asks. One at a time, at most 20 times while the tutorial is open. |
| `mitcad.leave()` | Leaves the tutorial, as Leave Tutorial does. |
| `mitcad.call("show_tutorials")` | Leaves the tutorial, as Leave Tutorial does, and shows the tutorials list (Help › Tutorials…), where its card shows its progress: a lesson's Back to Tutorials at its end ([Progress](#progress)). Only by name, so it works with every web browser component; a MitCad without it rejects the call. |
| `mitcad.demonstrate(demonstration)` | Plays the page's input demonstration over the step's target ([Demonstrations](#demonstrations)), replacing one playing. Resolves to the guide's state; rejects with the reason when no step is shown or the demonstration is not valid. |
| `mitcad.stopDemonstration()` | Stops the demonstration playing. Resolves to `{"stopped": true}`, or `false` when none played. |
| `mitcad.shortcut(command)` | A command's keys as the user has them now ([The user's keys and gestures](#the-users-keys-and-gestures)). Rejects when MitCad has no such command. |
| `mitcad.navigation()` | The view's orbit, pan and zoom gestures of the user's navigation scheme, for the mouse and the trackpad each on its own ([The user's keys and gestures](#the-users-keys-and-gestures)). |
| `mitcad.on(event, listener)`, `mitcad.off(event, listener)` | Listens to the guide's events ([Events](#events)); `"*"` listens to all. |
| `mitcad.call(name, args)` | The calls above by name (`start_step`, `end_step`, `release_hold`, `state`, `query`, `set_progress`, `place` with `{"side": <side>}`, `open_design`, `leave`, `show_tutorials`, `demonstrate`, `stop_demonstration`, `shortcut` with `{"command": <id>}`, `navigation`). |

The bridge gives no file access and makes no model edits. The user makes
every change in MitCad. A page cannot run a command; it shows a step, and
the user takes it. It reads only the tutorial's own design: the empty
design it started in, or the starting design it opened there; once
another design is opened in its window, the tutorial ends
([What a page cannot do](#what-a-page-cannot-do)).

```html
<script>
const steps = [
  {id: "sketch", text: "Start a sketch: click Create Sketch.",
   target: {command: "sketch.create"}, done: {started: "sketch.create"}},
  {id: "extrude", text: "Extrude the profile 20 mm.",
   target: {input: "distance"}, done: {input: "distance", value: "20 mm"}}
];
let next = 0;
mitcad.on("step_done", () => { if (++next < steps.length) mitcad.startStep(steps[next]); });
mitcad.on("step_left", event => console.log("mitcad:tutorial:left " + event.reason));
mitcad.openDesign("designs/start.mitcad").then(() => mitcad.startStep(steps[0]));
</script>
```

### Light and dark pages

`mitcad.state().theme` is `light` or `dark`: MitCad's theme as its
window shows it at that moment, whatever Preferences › Appearance › Theme
says (System follows the desktop's light or dark appearance; Light and
Dark hold whatever the desktop's is). A page reads it when it loads and
styles itself to match. Each call answers anew, so a page that is
already open sees a change of the Theme setting the next time it asks
(at its next step, say). The 3D view's background is a setting of its
own and does not change the answer. A MitCad without the field gives
no `theme`; a page then keeps its default look.

```html
<style>
  body { background: #ffffff; color: #1f2024; }
  body.dark { background: #1f2024; color: #e8e9eb; }
</style>
<script>
function matchTheme() {
  return mitcad.state().then(state => {
    document.body.classList.toggle("dark", state.theme === "dark");
  });
}
matchTheme();                                // on load
mitcad.on("step_done", () => matchTheme());  // and again at each step
</script>
```

## Reading the design

A step's `done` says that the user did something: opened a command,
typed a value, finished a sketch. To check what the user made, a page
reads the design with `mitcad.query`: the sketch before the user
finishes it, the feature after the user commits it, the bodies. It reads
the design of the tutorial's window only, and only these three queries:

| Request | Answer |
|---|---|
| `{"query": "sketch"}`, `{"query": "sketch", "name": "Sketch1"}` | The open sketch, or the one named (its name in the Browser): `uid`, `name`, `open` (whether it is the open one), `plane` (`"xy"`, `"xz"`, `"yz"`, a construction plane's uid, or `{"face", "body"}` for a sketch on a face), `origin` and `normal` (where its plane is in the design, in mm; `normal` `[0, 0, 1]` for a sketch facing up), `solved`, `error`, `dof` (the degrees of freedom left), `fully_constrained` (true when it solved with none left), `dimensions` (each one's `id`, `type`: `length`, `distance`, `diameter`, `angle`, …, `value` in mm or radians, `driven`, `parameter`: its name such as `d1`), `curves` (the curves that make profiles, counted by type: `{"line": 4}`), `construction_curves` (how many), `entities` (each point and curve: `id`, `type`, a point's `at` and a curve's `construction` and `geometry` as solved, in mm and radians: a line's `start` and `end`, a circle's `center` and `radius`, an arc's also `start_angle`, `end_angle`, `start`, `end`; mitcad#3254, for [Exact entity steps](#exact-entity-steps)), `profiles` (each closed region's `area` in mm², `centroid` and `perimeter` in mm, and its `key`). |
| `{"query": "feature", "name": "Extrude1"}`, `{"query": "feature", "type": "extrude"}`, `{"query": "feature"}` | The feature named (in the timeline), or the last one before the timeline marker, of the `type` when given (`extrude`, `revolve`, `hole`, `fillet`, `sketch`, …): `uid`, `name`, `type`, `suppressed`, `status` (`ok`, `warning`, `error`, `suppressed`, `rolled_back`), `error`, `rolled_back` (after the marker), `operation` (`new_body`, `join`, `cut`, `intersect`, …) and `extent` (an extrude's `{"type": "distance", "distance": 10}`, `{"type": "through_all"}`, …) where the feature has them, and `def`: its definition ([reference/core.md](../core/model-api/src/reference/core.md#feature-definitions)) with the values in mm and radians, cut to what a lesson checks (mitcad#2615): numbers, `true` and `false`, short words without spaces or path separators (an operation, an extent's type, a plane, a face's reference) and the objects and lists of them, four levels deep at most; no field of a name, path, file, address, source, link or text. |
| `{"query": "bodies"}` | The bodies at the timeline marker: `count`, `solids` (how many of them are solids), and `bodies`, each one's `uid`, `name`, `kind` (`solid`, `sheet`, `mesh` or `empty`), `solid`, `volume` (mm³), `visible`, and `component` for a component's body. |

A request may say which design it means, `"design": "<name>"`; it must
be the window's (the `design` that `mitcad.state()` gives). A command, a
query other than these, a field a query does not take, another design, a
sketch or feature the design does not have, and `{"query": "sketch"}`
with no sketch open are refused: the promise rejects with the reason in
words. A query while the design computes is refused too; ask again after
a moment or at the next event.

An example: a 30 × 30 mm square that is fully constrained, checked while
the sketch is still open; then a cut through the block, told apart from
a blind pocket and from a new body.

```js
const near = (a, b) => Math.abs(a - b) < 1e-6;

async function checkSquare() {
  const sketch = await mitcad.query({query: "sketch"});
  const lengths = sketch.dimensions.filter(d => !d.driven && near(d.value, 30));
  if (sketch.curves.line !== 4 || lengths.length < 2) {
    return "Draw a square and give two sides 30 mm.";
  }
  if (!sketch.fully_constrained) {
    return "The square can still move (" + sketch.dof + " degrees of freedom): fix a corner at the origin.";
  }
  return null;  // ready: show the step that finishes the sketch
}

async function checkCut() {
  const cut = await mitcad.query({query: "feature", type: "extrude"});
  const bodies = await mitcad.query({query: "bodies"});
  if (cut.operation !== "cut" || bodies.count !== 1) {
    return "That made a new body. Undo, and choose Cut as the operation.";
  }
  if (cut.extent.type !== "through_all") {
    return "That is a blind pocket. Edit the extrude and choose Through All.";
  }
  return null;
}

mitcad.on("step_done", async event => {
  if (event.step === "square") {
    const problem = await checkSquare();
    // … show the problem, or the next step
  }
});
```

`mitcad.query` came after the Start page's tutorials; `mitcad.call("query",
…)` does the same with a web browser component installed before it, and a
MitCad without it rejects the call.

## Progress

A tutorial's card on the Start page says *Not started*, *In progress (step
3 of 8)* or *Done*, as the tutorial's pages report it with
`mitcad.setProgress`. MitCad keeps it per course and tutorial id, so two
courses with a lesson of the same id never share it, until the user
starts the tutorial from the beginning again. Progress recorded by MitCad
0.95 or earlier is kept. The card's action is
*Start*, *Continue* while the tutorial is in progress and *Start Again*
once it is done; Start Again, and *Start Over* in the card's context menu,
forget the progress first. Every start opens the tutorial's first page
(`start`) in an empty design of its own. Continue opens it in the design
it was left in when a window still shows that design (the window brought
forward, its Start page left; the pane is opened again there), so that
what the user made is there; when the tutorial is still open in a window,
Continue brings that window forward. Otherwise Continue, too, opens the
first page in an empty design of its own.

The page then finds the progress in `mitcad.state().progress`:
`{"state": "not_started"}`, `{"state": "in_progress", "step": 3,
"steps": 8}` or `{"state": "done"}`. A page that continues uses it, and
goes on at a step the design is ready for, not only at the step number:
leaving ends the step shown, a panel or a sketch the user had open may be
closed since, and the design may be a new one. The example tutorial
(`docs/examples/tutorials`, its `sketch-extrude`) reads the window's mode
and the design ([Reading the design](#reading-the-design)): with the
Extrude panel open it goes on at the distance, in an open sketch at the
rectangle, with a sketch that has a closed profile at Extrude (and says
that a panel open when the user left was closed), with neither from the
sketch; it says which and why, marks the steps before it done, and
offers Continue at that step or Start over. A tutorial whose steps need
what the user built earlier can also open a starting design of that point
with `mitcad.openDesign`.

```js
mitcad.state().then(state => {
  const saved = state.progress;
  if (saved && saved.state === "in_progress") {
    offerToContinue(saved.step);   // the page's own: reads the design first
  } else {
    show(0);
  }
});
// Each step shown, and the end:
mitcad.setProgress({step: index + 1, steps: steps.length});
mitcad.setProgress({done: true});
```

At its end a page says that the lesson is complete and shows the way
back: the example's *Back to Tutorials* calls `mitcad.call("show_tutorials")`,
which leaves the tutorial and shows the tutorials list, where its card
says Done (a MitCad without it rejects the call; the page then leaves as
Leave Tutorial does, and Help › Tutorials… shows the list).

`mitcad.setProgress` came with MitCad's Start page tutorials;
`mitcad.call("set_progress", …)` does the same, and a MitCad without it
rejects the call, so a page that catches the rejection works with both.

## Placement

The pane opens at the left. A page moves it where its step needs it with
`mitcad.place(side)`:

| Side | Floating layout | Docked layout |
|---|---|---|
| `"centre"` | A large card centered over the view, most of the room between the toolbar and the timeline, over the other cards. | A floating pane centered over the window, most of it. |
| `"left"` | The left column, under the Browser. | A dock at the left, beside the Browser. |
| `"right"` | The right column, from the toolbar to the timeline; the Browser at the left stays in sight and takes clicks. | A dock at the right. |

While a drawing is open the pane stays in its place beside it. In the
Floating layout it stands under the Drawings card at the left, or at the
right, and in a small window it is narrower than its usual 360 px, so that
the sheet and the drawing's bar keep clear of it; where the pane at the right
would leave the drawing too little room, it stands under the Drawings card
too.

Centre suits an introduction, an illustration or a step's review; left a
sketch or a modeling step worked in the view; right a step in the
Browser. While the pane is centered, clicks in the view are held back as a
step holds them (the view's navigation stays free). A step started there
holds what it holds anyway.

The pane moves to its new place in about 250 ms, or at once when the
system's reduced-motion setting is on (Windows: Animation effects off;
macOS: Reduce motion; Linux: KDE's animation speed at Instant, else
GNOME's animations off). The page is not loaded again: its scripts, its
audio and its video go on across the move. Leave Tutorial is in the
pane's header in every place. Leaving the tutorial puts the pane back at
the left, hidden, and the window as it was; the next tutorial opens there.

```js
mitcad.place("centre");                       // the introduction
start.onclick = () => mitcad.place("left").then(() => mitcad.startStep(sketchStep));
mitcad.on("step_done", () => mitcad.place("centre"));   // the review
```

`mitcad.place` came with the pane's placement; with an older web browser
component `mitcad.call("place", {side: "left"})` does the same, and an
older MitCad rejects the call, so a page that catches the rejection works
with every version. MitCad's UI test `app.ui-*-tutorials-placement`
(`tools/ui-tutorials-test.py placement`) moves a pane through these
places in both layouts, with and without reduced motion.

## Guide steps

A step names its target as the UI names it, never by pixels. MitCad
finds the target and outlines it, and places the callout beside it:
right of it, below, above or left, the first place in the window that
leaves the target uncovered (above a timeline at the bottom of the window).

The user may move the callout out of the way (mitcad#3133): a drag on it,
anywhere but its Leave Tutorial, puts it elsewhere in the window, and the
step goes on. It stays where it was put for that step, while the target
moves, a note shows or the window is resized, always whole inside the
window. A double-click on it places it beside the target again, and so does
the next step. The log has `Guide: step <id> callout moved by hand to x,y`
and `Guide: step <id> callout placed beside its target again`.

```json
{
  "id": "extrude",
  "text": "Extrude the profile 20 mm.",
  "target": {"command": "solid.extrude"},
  "done": {"command": "solid.extrude"},
  "allow": ["view.fit"],
  "navigation": true
}
```

| Field | Meaning |
|---|---|
| `id` | The step's name, echoed in its events. Default `step`. |
| `text` | The callout's text, at most 400 characters. Required. |
| `target` | One of: `{"command": <id>}` (its button where one is shown; the ids are in [app/COMMANDS.md](../app/COMMANDS.md)), `{"input": <key>}` (an input of the open command's panel, by the key ui_state lists), `{"browser": <name>}` (a Browser row by its name), `{"view": true}` or `{"view": <kind or kinds>}` (the 3D view, picks of those kinds), `{"workspace_selector": true}` (the toolbar's workspace selector), `{"workspace": <name>}` (a workspace by its name: its entry in the selector's list while the list is open, else the selector), `{"tab": <name>}` (a toolbar tab by its name; another workspace's tab: the selector), `{"timeline": true}` (the timeline, a place to point at), `{"plane": <plane>}` (the view, where the plane to sketch on is picked; only that plane takes a sketch during the step, [Sketch input steps](#sketch-input-steps)), `{"field": <key>}` (a drawing tool's value box, such as a rectangle's `width`, while the tool shows it), `{"entity": <reference>}` (one exact curve, point, profile, face, edge, vertex or body of the design, outlined where the view shows it; [Exact entity steps](#exact-entity-steps)), `{"panel_button": "ok"}` (the open panel's OK, Close in a panel that only shows something, where the layout shown has it; [Holding OK](#holding-ok)). |
| `done` | What completes the step, one of: `{"command": <id>}` (the command finished with OK, or an action ran), `{"started": <id>}` (its panel opened), `{"input": <key>, "value": <text>}` (the value typed into the open panel's input, and left for a moment; a length's "mm" may be left out), `{"pick": true}` or `{"pick": <kind or kinds>}` (a new pick of those kinds; with an `entity` target, a fresh pick of that entity), `{"pick": <reference>}` (a fresh pick of that exact entity; [Exact entity steps](#exact-entity-steps)), `{"mode": <mode>}` (the window is in that mode: `idle`, `pick_plane`, `sketch`, `command`; a sketch opened is `sketch`, a sketch finished `idle`), `{"navigate": <action>}` (the user orbited, panned or zoomed the view: `orbit`, `pan`, `zoom`; see [Navigation steps](#navigation-steps)), `{"opened": "workspace_selector"}` (the selector's list opened), `{"chosen": <workspace>}` (the workspace shown, with the selector's list closed: at once when it is shown already as the step starts, else once the user chose it), `{"activated": <tab>}` (the tab shown: at once when it is shown already), `{"plane": <plane>}` (a sketch made on that plane), `{"point": <place or places, or [x, y]>}` (the next point of a sketch's drawing tool placed there), `{"field": <key>, "value": <text>}` (the value typed into the drawing tool's value box); the last three are in [Sketch input steps](#sketch-input-steps). `{"tool_entered": <id>}` (that interactive tool on, by its command id, or `selection`: none on) and `{"tool_left": <id>, "outcome": <outcome>, "in": <mode>}` (that tool off; `outcome` and `in` are optional) are in [Tool steps](#tool-steps). Optional: a step without `done` stays until the page ends it (`mitcad.endStep()`, a page's Continue), Escape or Leave Tutorial. |
| `allow` | More command ids the step allows. A tutorial from another source than MitCad's public repository cannot name an outward command here or as its target ([What a page cannot do](#what-a-page-cannot-do)). |
| `navigation` | View navigation: the wheel, the mouse buttons and keys the navigation scheme binds, the orientation cube, and the camera commands (`view.home`, `view.fit`, the standard views, the projection, the arrow keys' turns `view.turn_left`, `view.turn_right`, `view.turn_up`, `view.turn_down`). Default `true`; a `navigate` step needs it. |
| `hold` | `true`: once the step is done, the input stays held while the page shows what comes next ([After a step with hold](#after-a-step-with-hold)). Default `false`. |
| `holdCommit` | `true`: while the step is shown, the open panel's OK and Enter are held until the page has checked the panel and releases them ([Holding OK](#holding-ok)). Default `false`. |

The kinds of picks are `face`, `edge`, `vertex`, `body`, `profile`,
`sketch_curve`, `sketch_point`, `plane`, `axis`, `point`, `component`,
`sketch`, `feature`.

### A panel's input out of view

An `input` target is the input's own control as the panel's page shows it
(mitcad#3801), a choice's icon button too: the outline and a
demonstration are on the part of the control in view, and while the
control is scrolled out of the page's view, hidden by the panel (a field
of another choice) or not in the panel at all, the step has no target:
the outline and a demonstration wait, and the callout with the step's
text stays. They never land on what lies under the input's place, such as
the timeline below a long panel in a low window.

When the step starts, or the first moment after that the panel shows the
input, MitCad scrolls the panel's page once, as little as it takes, to
bring the input into view (logged `Panel <command> input <key> scrolled
into view`). After that the learner's own scrolling stands: scrolled away
again, the outline goes (`Guide: step <id> target not shown`) and comes
back when the input is in view again. An input the panel hides or does
not have never scrolls the page. MitCad's UI test
`tools/ui-guide-input-view-test.sh` checks this on Extrude's Operation in
the Floating and the Docked layout, and the ctest
`app.ui-<platform>-tutorials-input-hint` (`tools/ui-tutorials-test.py
input-hint`, mitcad#3841) checks a tutorial page's demonstration there in
both layouts: it plays on Operation once the step has brought the field
into view, waits with no frame drawn (and does not end) while the learner
has scrolled the field out of the page's view, and plays on the field again
when it is scrolled back.

### The toolbar's places

A step can introduce the toolbar to a beginner (mitcad#2370): the
workspace selector, a workspace of its list, a tab and the timeline.
MitCad finds each in the layout shown (Floating, Docked, and the Docked
toolbar of macOS) and outlines it; a workspace's entry is outlined in the
selector's list itself, which lies over the window. The workspaces are
`Design`, `Make`, `Render` and `Drawing`; the tabs `Start`, `Solid`,
`Surface`, `Sheet Parts`, `Build`, `3D Print`, `Laser`, `CNC`, `Manage`
and the modes' `Sketch`, `Drawing`, `Cut Sheet` and `Render`. A name is
written as the toolbar shows it in English or in MitCad's language, or as
the toolbar's key (`DESIGN`, `SHEET PARTS`, `MAKE_PRINT`); case does not
matter. A name MitCad does not have is refused with the list. The step's
state and its events carry the toolbar's key (`{"chosen": "DESIGN"}`). A
layout without a workspace selector (the title bar's tabs of the macOS
Floating layout) refuses a selector or workspace step with the reason.

```js
const steps = [
  {id: "selector", text: "This is the workspace selector. Click it.",
   target: {workspace_selector: true}, done: {opened: "workspace_selector"}},
  {id: "design", text: "Choose Design, the workspace for modeling.",
   target: {workspace: "Design"}, done: {chosen: "Design"}},
  {id: "surface", text: "Open the Surface tab.",
   target: {tab: "Surface"}, done: {activated: "Surface"}},
  {id: "timeline", text: "The timeline lists your features in order. Click Continue.",
   target: {timeline: true}}   // no done: the page's Continue calls mitcad.endStep()
];
```

The selector and the tab row are free during every step: opening the list,
choosing a workspace and clicking a tab are no commands, so a step never
refuses them. Escape in the selector's list (or in a menu) closes the list
and leaves the step shown. A timeline step only points at the timeline:
its clicks stay held back, as in every step.

While a step is shown:

- The step's commands (its target's, its done command's, `allow`) run.
  Other commands are refused, from a key, a button, a menu or the
  command search alike; a sketch's drawing tools too, unless the step
  allows them. The callout says so, and the log has
  `Guide: command <id> refused during step <id>`.
- Clicks in the Browser, the timeline, the Projects and Configuration
  panels are held back, and so are picks in the view, unless the step
  takes picks, a command's panel is open, a plane is being picked or a
  sketch is open. A left press that navigates (Alt + left where the
  navigation scheme orbits so, the orientation cube's drag) is navigation,
  free while the step allows it. The callout says so briefly, and the page
  hears it (`held`, [Events](#events)).
  The toolbars, the menus, the open panel, dialogs and the tutorial pane
  stay free, in each of the pane's places.
- A step that asks to select a Browser row (`{"browser": <name>}` with a
  `pick` done) holds back a left press or double-click on that row's
  **Show** eye, in either of its places (Classic or Right), with no panel
  open, in a sketch and with a command's panel open alike: the eye would
  hide what the step asks for. The row stays as shown and selected as it
  was, the step stays, the callout says so and the page hears `held` with
  the place `browser`. A click on the row's name, a pick in the view and
  the other rows' eyes stay free.
- Escape with no command open ends the step (`step_left`, reason
  `escape`); Escape in a popup (a menu, the workspace selector's list)
  closes the popup. The callout's Leave Tutorial, the pane's and Help › Leave
  Tutorial end it and close the tutorial (reason `leave`).

### After a step with hold

A step is done and the input is free again at once: a click in the view
with a drawing tool still open starts another shape while the page plays
its explanation. A step with `"hold": true` keeps the input held after it
is done:

- `step_done` comes at once, once, as for any step.
- The callout and the outline go. No command runs but Leave Tutorial and,
  while the step allows navigation, the camera's: a key, a button, a menu
  or the command search alike (the log has `Guide: command <id> refused
  during the hold after step <id>`, the page a `refused` event). Picks in
  the view are held back, a drawing tool's points too, and so are clicks
  in the Browser, the timeline, the Projects and Configuration panels.
- The tutorial pane, Leave Tutorial, view navigation, the toolbars, the
  menus, an open command's panel and dialogs stay free; Escape is the
  window's own (it ends a drawing tool, it does not release the hold).
- The hold ends when the page starts the next step (`mitcad.startStep`,
  whose own commands and picks then run), calls `mitcad.releaseHold()` or
  `mitcad.endStep()`, or when the tutorial is left or closed. Always:
  Leave Tutorial frees all input.

`mitcad.state().guide.holding` says whether a hold is on.

```js
const steps = [
  {id: "tool", text: "Pick the 2-Point Rectangle tool.", target: {command: "sketch.rectangle"},
   done: {command: "sketch.rectangle"}, hold: true},
  {id: "draw", text: "Draw a rectangle, then click Finish Sketch.", target: {command: "sketch.finish"},
   done: {mode: "idle"}}
];
mitcad.on("step_done", event => {
  if (event.step === "tool") {
    explain().then(() => mitcad.startStep(steps[1]));   // the page's own
  }
});
```

A MitCad without `hold` refuses a step with it ("A step has no field
\"hold\""), and one without `releaseHold` has no such function on
`window.mitcad`: a page that catches the refusal shows the step again
without it and works with both.

### The open panel

`mitcad.state().panel` (mitcad#3862, GitHub mitcad/Mitcad#1316) is the
open command panel's inputs, so that a page can check a whole setup at
once rather than one input a step:

```js
// Extrude with Extent Distance (some of its inputs):
{command: "solid.extrude", inputs: {profiles: 1, direction: "one_side", extent: "distance", distance: "30 mm", operation: "cut"}}
```

- Each input the panel shows now, by the key `ui_state` lists (as an
  `input` target names it). An input the panel hides is left out:
  Extrude's `distance` is there while Extent is Distance and goes with
  Extent All, where it has no effect.
- A value is its quantity: a length in mm whatever the design's unit
  (`"30 mm"`), an angle in degrees (`"45 deg"`), a plain number for a
  count or a factor; null while the value does not evaluate. It is the
  value the panel computes with, also for a value typed as an expression.
- A choice is the choice's id, as the command's own list has it
  (`operation`: `new_body`, `join`, `cut`, `intersect`; `extent`:
  `distance`, `through_all`, ...); a list made from the design or from
  files (a parameter's, a component's or a material's name) is left
  out. The labels the panel shows (Join, Cut, All) are in
  [app/COMMANDS.md](../app/COMMANDS.md).
- A check or a flip is `true` or `false`, a selection how many items it
  holds. A text input, a list of rows and a note are left out.

`panel` is null with no panel open, once its panel closed, and while the
window does not hold the tutorial's own design. The values are those the
panel has taken: a value typed is taken at once, or once the model is
free while a preview computes; a held OK's `commit_held` event
([Holding OK](#holding-ok)) waits for a value typed just before it, so
that it carries what the learner saw.

### Holding OK

A step with `"holdCommit": true` (mitcad#3862) holds the open panel's
confirmation while the step is shown, so that a wrong setup never makes
a feature that the learner then has to undo:

- OK, Enter (Return), a Shift-click on OK and Ctrl+Enter in a text box
  are held, in the Floating and the Docked layout and in the macOS
  native panel alike; nothing is made and nothing waits to be made after
  a preview or a value still being taken. The design and its undo
  history stay as they were. The callout says that OK waits while the
  tutorial checks the panel, and the page gets a `commit_held` event with
  the panel's inputs (`panel`, as `mitcad.state().panel`), the command
  and the attempt's number in the step ([Events](#events)): it can say
  what is still wrong ("Choose Cut as the Operation").
- The panel's inputs, its preview, Cancel and Esc stay free. A panel
  that only shows something (Measure's Close) closes as before.
- `mitcad.releaseHold()` lets that panel's next OK through: the attempts
  held before are dropped (none of them is made now), and the next OK or
  Enter goes through the command's own checks as always. The release is
  for the panel open now; nothing is made by the release itself.
- The hold is the step's and its panel's. Cancel or OK closing the panel
  clears a held attempt and a release (a `commit_hold_cleared` event); a
  panel opened again during the step is held again. The step's end
  (done, `mitcad.endStep()`, another step, Escape, Leave Tutorial, the
  tutorial closed) ends the hold.
- `mitcad.state().guide` has `commit_hold` during such a step:
  `holding` (OK held, no attempt yet), `held` (an attempt held since),
  `released`, and `commit_attempts`.

A step's target may be the panel's OK itself: `{"panel_button": "ok"}`
outlines OK where the layout shown has it, following the panel as the
window is resized, and places the callout beside the whole panel, so
that it covers neither OK nor the inputs and Cancel the learner still
uses.

One step that asks for a whole Extrude setup:

```js
const step = {id: "cut", text: "Set Distance to 30 mm, Operation to Cut and Extent to All, then click OK.",
              target: {panel_button: "ok"}, holdCommit: true, done: {command: "solid.extrude"}};
let distanceChecked = false, released = false;
mitcad.startStep(step);
// Distance is shown only while Extent is Distance: note it then.
setInterval(() => mitcad.state().then(({panel}) => {
  if (!panel || panel.command !== "solid.extrude") return;
  const inputs = panel.inputs;
  if (inputs.extent === "distance" && inputs.distance === "30 mm") distanceChecked = true;
  if (distanceChecked && inputs.extent === "through_all" && inputs.operation === "cut" && !released) {
    released = true;
    mitcad.releaseHold();          // the learner's next OK makes the cut
  }
}), 400);
mitcad.on("commit_held", event => {
  if (event.panel.inputs.operation !== "cut") showHint("Choose Cut as the Operation, then click OK.");
});
mitcad.on("commit_hold_cleared", () => { distanceChecked = false; released = false; });
```

The log has `Guide: step <id> OK of <command> held (attempt <n>)`,
`Guide: step <id> OK released (released)` and `Guide: step <id> OK hold
cleared (cancel)` (or `(ok)`). The ctest
`app.ui-<platform>-tutorials-hold-commit` (`tools/ui-tutorials-test.py
hold-commit`) checks this example's case in the Floating and the Docked
layout. A MitCad without it refuses the step ("A step has no field
\"holdCommit\"").

### Navigation steps

A step with `"done": {"navigate": "orbit"}` (or `"pan"`, `"zoom"`) is done
when the user moves the view with that action, as the navigation scheme
chosen in Settings binds it, so the same tutorial works whichever scheme
the learner uses:

```json
{"id": "orbit", "text": "Orbit the view: drag with the orbit gesture of your navigation scheme.",
 "target": {"view": true}, "done": {"navigate": "orbit"}}
```

- What counts: a mouse drag bound to the action, the wheel and a pinch
  (zoom), a trackpad scroll bound to it (pan, orbit or zoom), the
  orientation cube's drag (orbit), and the arrow keys, whose turns are
  orbits.
- It is done once, when the camera has moved: a press of the gesture
  without a move leaves the step open, and so does another action (a
  zoom during an orbit step; the log has
  `Guide: step <id> view zoomed, not its orbit` once a step). The camera
  commands (Home, Fit, the standard views, a click on the orientation
  cube's face) and the 3D mouse are none of the three.
- The event is `step_done` with `done` `{"navigate": "orbit"}`; the log has
  `Guide: step <id> done: the view orbited` (`panned`, `zoomed`).

### Sketch input steps

A step can check the learner's sketch input one interaction at a time
(mitcad#2440): the plane a sketch goes on, where a drawing tool's next
point lands, and a value typed into a drawing tool's value box. Input that
misses is held back: nothing is made, the callout says *Not this plane.*,
*Not this place.* or *Not this value.*, the page hears a `mismatch` event
([Events](#events)) and the learner can try again.

```js
const steps = [
  {id: "plane", text: "Click Create Sketch, then the XY plane.",
   target: {plane: "XY"}, done: {plane: "XY"}, allow: ["sketch.create"]},
  {id: "corner", text: "Pick 2-Point Rectangle, then click the origin for the first corner.",
   target: {view: true}, done: {point: "origin"}, allow: ["sketch.rectangle"]},
  {id: "width", text: "Type 40 for the width.",
   target: {field: "width"}, done: {field: "width", value: "40 mm"}, allow: ["sketch.rectangle"]}
];
mitcad.on("mismatch", event => showHint(event.got));   // the page's own
```

- **A plane**: `{"plane": <plane>}` as the target, the done or both (the
  same plane). The plane is `XY`, `XZ` or `YZ` (the origin's planes),
  `face` (any face), a construction plane's name as the Browser shows it
  (`Plane1`), or a face by its reference, as `mitcad.query({query:
  "sketch"})` gives it in `plane.face` (`F2:top`); case does not matter.
  A step names a plane the design has; another one is refused with the
  reason. During the step a sketch goes only on that plane, however it is
  started (a pick in the view or the Browser while Create Sketch waits for
  a plane, Create Sketch with a plane selected, a Browser row's Create
  Sketch); the done is met when the sketch is made on it, 2D or 3D. A
  plane target outlines the view and takes its picks. The log has `Guide:
  step <id> plane xz, not its XY` for a plane held back and `Guide: step
  <id> done: a sketch on XY`.
- **A point**: `{"point": <place>}`, a list of places (any of them) or the
  coordinates `[x, y]` in the sketch, in mm (within 0.001 mm). It is the
  next point of a 2D sketch's drawing tool (Line, 2-Point Rectangle,
  Circle, …) placed with a click: a click where the point does not snap to
  the place is held back and the tool keeps what it has; the click at the
  place completes the step and goes on to the tool. Enter, which places
  no point where the pointer snapped, is left to the tool. The places:
  `origin`, `x_axis`, `y_axis` (on the sketch's axis; the origin is on
  both), `point` (a point of the sketch, the origin's too), `center` (a
  circle's or an arc's), `midpoint`, `quadrant`, `intersection`, `curve`
  (along a curve of the sketch), `extension` (on a line's extension),
  `alignment` (level or plumb with a point the pointer rested on,
  mitcad#4282), `body_vertex`, `body_midpoint`, `body_edge`, `body_center`,
  `body_section` (where the sketch plane cuts a body), `grid` and `free`
  (no snap). The log has `Guide: step <id> point at grid (10, 5), not its
  origin` and `Guide: step <id> done: a point at origin (0, 0)`.
- **A value**: `{"field": <key>, "value": <text>}`, the value typed into a
  drawing tool's value box, by its key: `width` and `height` (the
  rectangles), `radius` (a rounded rectangle's corners, an arc's),
  `diameter` (a circle's), `length` and `angle` (a line's), `sides` (a
  polygon's). It is matched as an input's value is (`"40"` is `"40 mm"`).
  The step is done once the value typed stays a moment, or at the click or
  Enter that uses the box while it holds that value. While the tool shows
  the box, a click or Enter that would use another value (another typed
  one, or the value under the pointer when nothing is typed) is held back.
  The log has `Guide: step <id> value 25 in width, not its 40` (`not
  typed`) and `Guide: step <id> done: 40 typed into width`.

The events: `step_done` with `done` `{"plane": "XY"}`, `{"point":
"origin", "at": [0, 0]}` (the place the step waited for, or for
coordinates the one it snapped to) or `{"field": "width", "value": "40"}`;
`mismatch` with `got` the same shapes for the input held back (`"value":
""` when nothing was typed). MitCad's UI test `app.ui-*-guide-sketch-input`
(`tools/ui-scripts/guide-sketch-input.mitcad-ui`) takes each of them.

A MitCad without these refuses such a step ("A step's target takes exactly
one of …"): a page that catches the refusal can show the step with a
`mode` done instead.

### Exact entity steps

A pick step on a kind (`{"pick": "sketch_curve"}`) takes any curve: each
side of a rectangle is a sketch curve. A step can name one exact entity of
the design instead (mitcad#3254), as its target, its done pick or both: the
right side of a rectangle, the front face of a cube, the centre point of a
circle, a body. MitCad outlines it where the view shows it, and the
outline follows it while the learner orbits, pans or zooms and while the
model changes; the step is done by a fresh pick of it.

```js
const sketch = await mitcad.query({query: "sketch"});
// The rectangle's right side: of its vertical lines, the one farthest right.
const vertical = sketch.entities.filter(e => e.type === "line" && !e.construction &&
  Math.abs(e.geometry.start[0] - e.geometry.end[0]) < 1e-6);
const right = vertical.reduce((a, b) => (b.geometry.start[0] > a.geometry.start[0] ? b : a));
mitcad.startStep({id: "right", text: "Select the rectangle's right side.",
                  target: {entity: {sketch: sketch.uid, curve: right.id}}, done: {pick: true}});
mitcad.on("mismatch", event => showHint(event.got));   // another side picked
mitcad.on("target_missing", () => offerUndo());        // the side is gone
```

- **The reference** is the entity's as the model refers to it
  ([References to geometry](../core/model-api/src/reference/core.md#references-to-geometry)):
  `{"sketch": <sketch>, "curve": <id>}`, `{"sketch": <sketch>, "point":
  <id>}`, `{"sketch": <sketch>, "region": <key>}` (a profile), `{"body":
  <body>, "face": <name>}`, `{"body": <body>, "edge": <name>}`, `{"body":
  <body>, "vertex": <name>}` or `{"body": <body>}`, each with
  `"occurrence": "O1/O4"` for an entity of a component placed in the design
  (each place of a component placed twice is an entity of its own; without
  `occurrence`, the place where the design shows the sketch or the body:
  a new design's sketches and bodies are in a component the design places
  once, `O1`, and a pick of them says so). The sketch is its uid or its name as the
  Browser shows it (`Sketch1`), the body its uid (`F2.b0`) or its name
  (`Body1`); a name is looked up in the occurrence's component first, case
  does not matter. A page finds the ids with `mitcad.query`: a sketch's
  `entities` (each point and curve by its id, with where it is) and its
  profiles' `key`s, a body's `uid` ([Reading the design](#reading-the-design)),
  face and edge names in a feature's `def`; or from what the learner picked,
  `mitcad.state().selection`.
- **Done** with `{"pick": true}` (or the entity's kind) beside an `entity`
  target, or `{"pick": <reference>}`: a pick of the entity that was not
  picked as the step started, with a click in the view or the Browser,
  alone or added to others. A pick of any other entity, of the same kind
  too, is held as a pick but is a `mismatch` event: the callout says *Not
  this one. Pick the one the step points at.*, the step stays, and a
  fresh pick of the entity then completes it. An entity picked already as
  the step starts is picked again to count (a click elsewhere first).
- **A missing entity** (never made, deleted, or gone with an undo or an
  edit) is a `target_missing` event with the step's `entity`, and the
  guide's state has `"target_missing": true`; the step stays, its callout
  at the top of the view saying *What this step points at is not in the
  design.*, so that the page can guide the learner back (an undo, the
  geometry made again) or show another step. When the design has it again
  (an undo), `target_found` follows and the outline is back.
- **Only the tutorial's design.** An entity step is refused once another
  design is open in the tutorial's window ([What a page cannot
  do](#what-a-page-cannot-do)); `mitcad.state().selection` lists the
  picks of the tutorial's own design only.

The log has `Guide: step <id> started: target sketch curve c3 of
Sketch1, …`, `Guide: step <id> entity at x,y` (the middle of the outline,
in the top window's coordinates, as it follows the camera), `Guide: step <id>
pick sketch curve c2 of F1, not its sketch curve c3 of Sketch1`, `Guide:
step <id> done: sketch curve c3 of Sketch1 picked` and `Guide: step <id>
target missing: …`. A MitCad
without exact entities refuses such a step ("A step's target takes
exactly one of …"); a page that catches the refusal can show a kind's pick
step instead.

### Tool steps

A step can wait for the interactive tool the learner has on (mitcad#3253,
GitHub mitcad/Mitcad#940): a named tool coming on, or going off. The tool
on is named by the command id that started it, and `mitcad.state()`'s
`tool` (and the guide's state, MCP's `ui_guide`) says which it is now:

- a command's panel open: the command's id (`solid.extrude`,
  `make.split_for_bed`, any workspace's), also over a sketch or over
  another command (Measure);
- Create Sketch waiting for its plane: `sketch.create` (`sketch.create_3d`
  for a 3D sketch), or the curve chosen in the 3D Curves menus
  (`sketch.arc_3d`, `sketch.spline_3d`), whose sketch tool
  (`sketch.arc`, `sketch.spline`) is on once the plane is picked; Line
  there (`sketch.line_3d`) waits for no plane, so `sketch.line` is on at
  once;
- a sketch's drawing or editing tool: its command's id (`sketch.rectangle`,
  `sketch.circle`, `sketch.dimension`, a 3D sketch's too); an empty text
  for a tool no command started (one an edit's double-click started,
  Paste's placement);
- a drawing's tool: its id (`drawing.base_view`);
- none of these: `selection`, ordinary selection.

```js
const steps = [
  {id: "rectangle", text: "Draw a rectangle.", target: {command: "sketch.rectangle"},
   done: {tool_entered: "sketch.rectangle"}},
  {id: "esc", text: "Press Esc to leave the Rectangle tool.", target: {view: true},
   done: {tool_left: "sketch.rectangle", in: "sketch"}}
];
```

- **On**: `{"tool_entered": <id>}` is done when that tool is on: at once
  when it is on already as the step starts, as a `started` step's panel.
  `{"tool_entered": "selection"}` waits until no tool is on.
- **Off**: `{"tool_left": <id>}` is done when that tool goes off: Esc that
  ends it, a right-click that does, another tool started, a panel's OK or
  Cancel. Esc that only steps back inside the tool (a rectangle's first
  corner taken back, a dimension's value box closed) leaves it on, and
  the step waits. Starting the same tool again from its button is no
  change. Optional:
  - `"outcome"`: how it must end: `commit` (a panel's OK), `cancel` (a
    panel's Cancel or Esc) or `ended` (a tool with no OK and Cancel of its
    own: a sketch's drawing tools, Create Sketch's wait, a drawing's
    tools). A tool that ends otherwise (Cancel where the step wants OK) is
    a `mismatch` event with `got` `{"tool_left": <id>, "outcome":
    <outcome>}`, the callout says *Canceled. Start it again and finish it
    with OK.*, and the step waits for the tool to come on and end again.
    `selection` takes no outcome.
  - `"in"`: the window's mode once the tool is off (`idle`, `sketch`,
    `command`, `pick_plane`), checked once the window has settled: `"in":
    "sketch"` is done by Esc on Rectangle with the sketch still open, not
    by Finish Sketch (which ends the tool too). Another mode is a
    `mismatch` with `got` `{"tool_left": <id>, "outcome": <outcome>,
    "in": <mode>}`, and the step waits.
- The tool's command is the step's own: it must exist and is allowed
  during the step, as a `started` step's command.
- One-shot actions (Fit View) keep `{"command": <id>}`, done when the
  action ran; a panel's `{"command": <id>}` is still done by its OK only,
  and `{"started": <id>}` by its panel opening.

The events: `step_done` with `done` `{"tool_entered": "sketch.circle"}` or
`{"tool_left": "sketch.rectangle", "outcome": "ended", "in": "sketch"}`.
The log has `Active tool: sketch.rectangle, after selection (ended)` at
each change of the tool, `Guide: step <id> done: tool sketch.rectangle
left (ended) in sketch`, `Guide: step <id> tool solid.extrude left
(cancel), not its commit` and `Guide: step <id> tool sketch.rectangle left
(ended) in idle, not its sketch`. MitCad's UI test
`tools/ui-guide-tool-state-test.sh`
(`tools/ui-scripts/guide-tool-state.mitcad-ui`) takes each of them. A
MitCad without these refuses such a step ("A step's done takes exactly one
of …"); its `mitcad.state()` has no `tool`.

## Events

The events come to `mitcad.on` listeners and, for MCP, in the resource
`mitcad://ui-guide`'s `last_event`. Each has `event`, `step` (the step's
id) and `sequence` (one per step started).

| Event | Fields |
|---|---|
| `step_done` | `done`: `{"command": <id>, "committed": true}`, `{"started": <id>}`, `{"input": <key>, "value": <text typed>}`, `{"pick": <kind>}`, `{"pick": <kind>, "entity": <reference>}` (an exact entity, as the step gave it; [Exact entity steps](#exact-entity-steps)), `{"mode": <mode>}`, `{"navigate": <action>}` (`orbit`, `pan`, `zoom`), `{"opened": "workspace_selector"}`, `{"chosen": <workspace>}`, `{"activated": <tab>}`, `{"plane": <plane>}`, `{"point": <place>, "at": [x, y]}`, `{"field": <key>, "value": <text typed>}`, `{"tool_entered": <id>}` or `{"tool_left": <id>, "outcome": <outcome>, "in": <mode>}` ([Tool steps](#tool-steps)). |
| `mismatch` | `got`: what the user did that a sketch input step held back ([Sketch input steps](#sketch-input-steps)): `{"plane": <its name>}`, `{"point": <where it snapped>, "at": [x, y]}`, `{"field": <key>, "value": <text typed, or "">}`; or another entity picked during an exact entity step, which stays ([Exact entity steps](#exact-entity-steps)): `{"pick": <kind>, "entity": <its reference>}`; or a tool that ended otherwise than a tool step wants ([Tool steps](#tool-steps)): `{"tool_left": <id>, "outcome": <outcome>}` or `{"tool_left": <id>, "outcome": <outcome>, "in": <mode>}`. |
| `step_left` | `reason`: `escape`, `leave`, `ended` (by the page or MCP), `replaced` (by another step), `closed` (the tutorial closed). Not sent when a hold after a step done ends. |
| `refused` | `command`: the id of a command the step, or the hold after it, held back. |
| `held` | A click or the wheel the step held back: `place` (`view`, `browser`, `timeline`, `projects`, `configuration`), `input` (`click`, `double_click`, `wheel`), `button` (`left`, `middle`, `right`, `other`; not for the wheel) and `modifiers` (the keys held: `shift`, `ctrl`, `alt`, `meta`). A held drag is one `held`, at its press; a held wheel at most one a second. |
| `demonstration_ended` | `reason`: `played` (its plays ended), `stopped` (by the page), `replaced` (by another demonstration), `step` (the step was done or left; before its `step_done` or `step_left`). |
| `target_missing` | `entity`: the exact entity of the step (as the step gave it) that the design does not have now; the step stays ([Exact entity steps](#exact-entity-steps)). |
| `target_found` | `entity`: the same entity, in the design again after a `target_missing` (an undo). |
| `commit_held` | A held OK during a step with `holdCommit` ([Holding OK](#holding-ok)): `command` (the panel's command id), `attempt` (its number in the step), `panel` (the panel's inputs as `mitcad.state().panel`, null outside the tutorial's own design). |
| `commit_hold_cleared` | The panel of a held attempt or a release closed: `command`, `reason` (`cancel` or `ok`); the step stays and holds the next panel. |

`refused`, `held` and `mismatch` are when a user tried something else: a
page may show its help at once then, and after a delay of its own while
the step is not done ([Demonstrations](#demonstrations)).

## Demonstrations

A page can show the user how to do a step over MitCad's own control: a
mouse that moves to the Browser row and lights its left button, a keycap
held while the mouse drags. The page makes the pictures and their timing;
MitCad shows them over the step's target, on a layer that takes no input,
and follows the target when the window is resized or its panes move.
MitCad never moves the real pointer, and the user's own input goes
through the pictures to the control under them: only the user does the
step. The demonstration ends when its plays end, when the page stops it
or starts another, and when the step is done or left.

```js
mitcad.demonstrate({
  label: "Click Body1 with the left button",
  repeat: 1,
  frames: [
    {image: "images/mouse.svg", offset: [70, 50], ms: 500},
    {image: "images/mouse.svg", move: true, ms: 700},
    {image: "images/mouse-left.svg", ms: 500},
    {image: "images/mouse.svg", ms: 400}
  ]
});
```

| Field | Meaning |
|---|---|
| `frames` | Its frames, 1 to 64, shown one after the other. |
| `repeat` | How many times it plays: 1 by default, `0` until it is stopped or the step ends; at most 100. |
| `pause` | Milliseconds with nothing shown between two plays; default 0. |
| `label` | What it shows, in words, at most 200 characters: the layer's accessible name, and MitCad's log. |

A frame:

| Field | Meaning |
|---|---|
| `image` | Its picture: an SVG, PNG or JPEG file of the tutorial's folder by its relative path, or a `data:` address (`data:image/svg+xml,…` or base64). At most 2 MB. A page can draw an SVG of its own, such as the user's keys ([The user's keys and gestures](#the-users-keys-and-gestures)). |
| `size` | `[width, height]` in pixels (MitCad's logical pixels, drawn sharp on HiDPI screens); default the picture's own size (an SVG's `width` and `height`). At most 1024 a side. |
| `at` | `[x, y]`: where it is in the target's rectangle, as parts of its width and height; default `[0.5, 0.5]`, the middle. |
| `offset` | `[x, y]` pixels added to that place; default `[0, 0]`. |
| `anchor` | `[x, y]`: the picture's point put at that place, as parts of its size; default `[0, 0]`, its top left (a pointer's tip). `[0.5, 0.5]` centres it. |
| `ms` | How long it is shown, 1 to 20000 milliseconds; default 500. |
| `move` | `true`: it glides from the previous frame's place to its own meanwhile; default `false`. |

The pictures are drawn only over the target's rectangle and 64 pixels
around it (mitcad#2615): a picture, or the part of it, outside that is
not shown, so that a page cannot cover or relabel another control.

A target that is not shown (a Browser row scrolled away, a panel closed,
a panel's input scrolled out of the panel's view, [A panel's input out of
view](#a-panels-input-out-of-view)) hides the demonstration until it is
shown again. The guide's state
(`mitcad.state().guide`) has the target's rectangle, `target` (`x`, `y`,
`width`, `height` in pixels of the design's window), for a page that
sizes its pictures to it, and `demonstrating`.

When to show it is the page's choice: after a delay of its own while the
step is not done, or at once on `held` or `refused`. So is a still picture
for users who prefer less motion (one frame, or CSS's
`prefers-reduced-motion` in the page):

```js
let timer;
function hint() { mitcad.demonstrate(clickRow); }
mitcad.on("held", hint);
mitcad.on("refused", hint);
mitcad.on("step_done", () => clearTimeout(timer));
mitcad.startStep(step).then(() => { timer = setTimeout(hint, 8000); });
```

## The user's keys and gestures

A user may have changed a command's key or chosen another way to turn the
view. `mitcad.shortcut(command)` and `mitcad.navigation()` give the ones
that work on this user's MitCad now, so that a page says and draws those.
Both are read at each call: a key changed in Keyboard Shortcuts or a
navigation scheme or gesture changed in Preferences is in the next answer,
with no restart. Words in the page's language are the page's own: the
answers give the structure (device, button or gesture, keys held) for a
sentence and for a picture or an animation alike.

`mitcad.shortcut("view.front")`:

```json
{"command": "view.front", "name": "Front View",
 "shortcuts": [{"keys": [{"key": "1", "modifiers": []}], "text": "1"}],
 "platform": "linux"}
```

Each of `shortcuts` is one key sequence: its `keys` (a key and the
modifiers held with it: `shift`, `ctrl`, `alt`, `meta`; on macOS `ctrl` is
the Command key, `alt` the Option key and `meta` the Control key) and
`text`, as the platform writes it. `platform` is `macos`, `windows` or
`linux`, so that a page names the keys as that keyboard has them. A
command with no key has `"shortcuts": []`: name its menu command or point
at its button instead.

`mitcad.navigation()` with Alt + left to orbit (in Preferences: Alt + left
orbits, Alt + middle pans, Alt + right zooms):

```json
{"mouse": {
   "orbit": [{"device": "mouse", "input": "left", "modifiers": ["alt"]}],
   "pan": [{"device": "mouse", "input": "middle", "modifiers": []}],
   "zoom": [{"device": "mouse", "input": "right", "modifiers": ["alt"]},
            {"device": "mouse", "input": "wheel", "modifiers": []}]},
 "trackpad": {
   "orbit": [{"device": "trackpad", "input": "drag", "fingers": 1, "modifiers": ["alt"]}],
   "pan": [],
   "zoom": [{"device": "trackpad", "input": "slide", "fingers": 2, "modifiers": []},
            {"device": "trackpad", "input": "pinch", "fingers": 2, "modifiers": []}]},
 "orbit": [{"input": "left", "modifiers": ["alt"]}],
 "pan": [{"input": "middle", "modifiers": []}],
 "zoom": [{"input": "right", "modifiers": ["alt"]}, {"input": "scroll", "modifiers": []}],
 "reverse_zoom": false, "custom": false, "platform": "linux"}
```

`mouse` and `trackpad` each list what that device does for `orbit`, `pan`
and `zoom`; an empty list says the device has no gesture for it (with the
scheme above a trackpad does not pan: the page can point at the view's
other controls instead). Each gesture names its `device`, its `input` and
the keys held (`modifiers`, as above), and `"key": "F4"` for the one with
F4 held:

- The mouse: a drag with the `left`, `middle` or `right` button, then the
  `wheel`, which zooms in every scheme whatever keys are held, then
  `move`, the mouse moved with every button up and the keys held
  (mitcad#2784: in the Move without a click scheme Shift pans, Alt orbits,
  Ctrl + Shift zooms).
- The trackpad (a touchpad too, and a mouse's touch surface): `slide`,
  two fingers moved on the pad (`"fingers": 2`), as the scheme has it: in
  the Trackpad schemes it pans, orbits with one key and zooms with
  another (with the macOS default, Option and a two-finger slide orbits:
  `{"input": "slide", "modifiers": ["alt"]}`), with Custom as the user set
  it, in the other schemes every slide zooms, but in the default scheme on
  Windows and Linux the plain slide pans (`pan` lists it; MitCad pans with
  it where it recognizes the touchpad, and a slide it cannot tell from a
  wheel's zooms, mitcad#3794); then a `slide` of three
  fingers (`"fingers": 3`) where the user set the Three-finger scroll row
  and the platform delivers it (mitcad#3398; it is not in the first form
  below); `pinch`, two fingers moved apart or together, which zooms
  in every scheme whatever keys are held; `drag`, the pad (or its button)
  pressed and moved (`"fingers": 1`), which is the mouse's left button;
  `move`, one finger moved without pressing the pad (`"fingers": 1`),
  with the keys held, as the mouse's `move`. They are in that order.

A gesture that needs more keys than another one of the same input for the
same action is left out (when the plain slide zooms, so does Shift +
slide). `reverse_zoom` says the wheel and the slide zoom the other way
(the pinch follows the fingers); `custom` that the user set the gestures
one by one.

`orbit`, `pan` and `zoom` at the top are the answer's first form, kept for
the pages that read it: the same gestures as the scheme's table has them,
`input` `left`, `middle`, `right`, `scroll` (the wheel and the
two-finger slide alike), `move` (the pointer moved with every button
up), `middle+right` (the middle and the right button held together and
dragged), `middle+right-tap` (the middle button dragged after a tap of
the right one while it was held) or `left+right` (the left and the right
button held together and dragged, which only a Custom table binds), in
the order left, middle, right, scroll, move, then F4, then the two of the
middle and the right button, then the left and the right one.
In `mouse` they come after the F4 drag, before the wheel. A new page
reads `mouse` and `trackpad`: with a trackpad scheme the first form's
`scroll` is the slide, while the wheel still zooms.

`mitcad.demonstrate`, `mitcad.stopDemonstration`, `mitcad.shortcut` and
`mitcad.navigation` came with MitCad's tutorial hints; `mitcad.call` with
their names does the same, and a MitCad without them rejects the call.
`mouse`, `trackpad` and `platform` came with a later MitCad; a page that
finds them missing reads the first form.

## Sources and download

The Start page's Tutorials (and Help › Tutorials…) shows the tutorials of
the configured sources as cards in the page's center; the breadcrumb's
Recent designs leads back to the designs. The public repository
`https://github.com/mitcad/tutorials.git` is the default source; Sources ›
Add Source… adds a repository of one's own by its address or folder (a
private course), after the warning of [Trusted sources](#trusted-sources):
an added source is trusted. The sources are kept in the setting
`tutorials/sources`, the trusted ones in `tutorials/trusted_sources`.

A source is fetched as a library is: a bare clone in the libraries'
folder, made the first time the tutorials show a source never fetched,
and updated with Sources › Update
([Where libraries are kept](libraries.md#where-libraries-are-kept),
[Fetching without git](libraries.md#fetching-without-git)). A note under
the cards names each source that could not be fetched, with the reason,
and each that was fetched but has no tutorials MitCad can read. A card's
picture is read from that clone. A card's Start (Continue, Start Again)
writes the tutorial's folder, at the source's version fetched last, into
the user's data folder (`tutorials/<id>` in the local data folder,
`MITCAD_TUTORIALS_DIR` for tests), with `.mitcad-tutorial-source.json`
naming where it came from, and opens its pane in an empty design of its
own. There is no step of installing apart from starting. The pane needs
the web browser component; MitCad offers its download when it is missing
([Component from Web](architecture.md)).

The model's commands `tutorial_list`, `tutorial_install` and
`tutorial_picture` do the listing, the installing and the cards' pictures
([reference/app-and-agents.md](../core/model-api/src/reference/app-and-agents.md#in-app-tutorials)).

A course from MitCad Cloud is a source of its own kind (mitcad#2401):
installed by its **Open in MitCad** link into `tutorials/_cloud/<course
id>` from the service's package (its SHA-256 checked, unpacked only into
that folder, with `.mitcad-cloud-course.json` naming the service, the
course and its version), listed by the Start page's Tutorials after the
sources' tutorials, a card per lesson with its source "MitCad Cloud:
<course>" (the author and the service in its tooltip), also when another
course or a source has a tutorial with the lesson's id, started from its
installed folder, updated by Sources › Update when the service has a
newer version and removed when the service no longer serves it (hidden
or deleted; the note under the cards says so). The core's commands are `tutorial_courses`,
`tutorial_course_install` and `tutorial_courses_update`
([reference/documents.md](../core/model-api/src/reference/documents.md#mitcad-cloud-tutorial-courses)).

An example, a sketch and an extrude, is in
[docs/examples/tutorials](examples/tutorials/): a tutorials repository's
layout to start from, and the seed of the public repository, with its
`README.md`, `LICENSE` and a CI check (`tools/check-tutorials.py`, run by
`.github/workflows/check.yml`) that checks every `tutorial.json` against
the format above. MitCad reads only the manifests and `tutorials/`, so
these files are left alone. MitCad's UI tests `app.ui-*-tutorials` and
`app.ui-*-tutorials-start-page` (`tools/ui-tutorials-test.py`) add the
example as a source, start its tutorial from its card on the Start page
and take each step of it to its end, so a UI change that breaks the
example fails a MitCad test.

The same repository holds MitCad's longer lessons (mitcad#5930):
**Drafting** (`drafting-2d`: a plate drawn at full size on a drawing's
Model tab with layers, snaps, edits and dimensions, put on sheets with
Plot to Sheet and Model Space View, exported as a PDF), **Drawing**
(`drawing-part`: a drawing of a supplied bracket, its starting design
`designs/bracket.mitcad`, with views, a section, a detail, center marks,
dimensions and a title block, followed through a change of the bracket),
**Bottom up (Component-Assembly)** (`assembly-bottom-up`: Component designs
and an Assembly design in a project, Insert Component Linked and Copy,
Update Link, versions and releases) and **Hybrid** (`assembly-hybrid`: the
same components with New Component and activation in one design, and the
choice between both structures). Each starts on its own, from its card,
in an empty design of its own (the drawing lesson opens its bracket there).
Their pages share a small script, `lesson.js`, a copy in each lesson's
folder: a lesson is parts of guide steps, for what the guide can outline
and wait for (the workspace selector, a toolbar tab, a tool coming on, a
command), and checkpoints, for work it cannot see (the drafting command
line, a dialog's fields, a design in another tab), which the learner ends
with Done and the page checks where the bridge can read it (a body's
volume, the design's name, unsaved changes). A step that a MitCad or a
layout refuses becomes a checkpoint with its text, so a lesson goes on.
Pictures of the expected sheets and the Browser trees are in the pages.
The UI test `app.ui-*-tutorial-lessons` (`tools/ui-tutorial-lessons-test.py`)
starts each of them from its card in the Floating and the Docked layout
and takes its first steps; the drawing lesson's bracket is opened and the
lesson continued from its card. The tests `app.ui-*-tutorial-lesson-<lesson>`
(the same script's `walk <lesson>`, with the steps in
`tools/ui_tutorial_lesson_walks.py`) follow one lesson each to its last part,
in the Floating layout only, with the commands, values and names its page
tells, and check the results: the drawing's sheets and PDF, or the saved
assembly's components, sizes and joints after it is opened again. A lesson
whose steps change changes its walk with it. The pages say
`item <part>.<number> shown` once an item's card and buttons are in the
page, and a walk presses an item's button only after that line: `part N of
M` is said earlier, before MitCad has answered where the pane is. The
public tree keeps design files only in its test folders, so while the
example has no `designs/bracket.mitcad` of its own the test puts the same
design (`tools/cli/tests/v1_boss.mitcad`) into its copy of the example. On
Linux that copy, the fetched library, the installed tutorials, the
browser's profile (mitcad#7504), MitCad's settings and the projects a lesson
makes (mitcad#7810) are in a temporary folder of the run's own; the script,
the log and the PDF a lesson saves stay in the test's folder, and a walk that
fails leaves a copy of its projects there.

## Making and publishing a tutorial

1. Make a repository with `mitcad-tutorials.json` and a folder in
   `tutorials/` per tutorial.
2. Write its pages and its steps. Name targets by command ids and input
   keys: `ui_state` over live MCP lists an open panel's input keys, and
   [app/COMMANDS.md](../app/COMMANDS.md) the command ids.
3. Add your repository's folder with the Start page's Tutorials › Sources
   › Add Source…, and start the tutorial from its card to try it.
4. Push it to a git host. For the public repository, open a pull request;
   its CI runs `tools/check-tutorials.py`, which you can run first.

## Publishing a course in MitCad Cloud

To link a learner straight into a lesson from your website or a README,
publish the course in MitCad Cloud (mitcad-cloud#60) and use its
**Open in MitCad** links:

1. Make the course as above: `mitcad-tutorials.json` and a folder per
   tutorial in `tutorials/`. Each tutorial is a lesson; a `tutorial.json`
   may give an `order` (the course lists its lessons by it), a `level`,
   a `duration` in minutes and a `picture`. Keep every script, style,
   picture and font in the tutorial's folder ([The strict
   policy](#the-strict-policy)).
2. In MitCad Cloud, on a project of your own: **Publish as a Course…**
   with a zip of the course's folder, or **Import from GitHub** with your
   public repository on github.com and a branch or tag (MitCad Cloud
   fetches it; MitCad never does). MitCad Cloud checks the package before
   it publishes it: the file types, the sizes, the paths, the manifests,
   every lesson's start page, and no remote scripts, styles or media.
   **Upload New Version…** or **Update from GitHub** publishes the next
   version; a version's files never change.
3. The course's page has **Open in MitCad**, and so has each lesson. The
   link the button opens is

   ```
   mitcad://cloud/tutorial?publication=<course id>[&lesson=<tutorial id>]
   ```

   with ids only: MitCad fetches the course from the MitCad Cloud service
   it is set up with, never from an address in the link. Share the course's
   page, or its **Open in MitCad** address (`/open/t/<course id>[/l/<lesson
   id>]` on the service), which also offers MitCad's download to a visitor
   who does not have it.
4. A learner's MitCad asks once ("Open the lesson “…” from MitCad
   Cloud?", with your name as the author), installs the course and starts
   the lesson in an empty design. The Start page's Tutorials (Help ›
   Tutorials…) then list the course's lessons, and Sources › Update
   brings its newer version.

A course that moderation hides is no longer served: its links are
refused, and a learner's next Sources › Update removes the installed
copy.

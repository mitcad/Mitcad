This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Tutorials

MitCad's tutorials are short lessons shown in a pane beside your design.
**Tutorials** on the Start page (under User Guide), or **Help ›
Tutorials…** from anywhere, shows them as cards in the Start page's
center, in their recommended order: each with a picture of its result,
what it teaches, how long it takes and its level (where the tutorial
gives them), and where you are in it: *Not started*, *In progress (step
3 of 8)* or *Done*. Its version, license and source are on the card's
last line. **Recent designs** at the top leads back to your designs. A
tutorial's step outlines what to use next (a button, an input of the
open panel, a row of the Browser, the view, the workspace selector, a
workspace in its list, a toolbar tab or the timeline) and says in a callout what to
do. Until you do it, MitCad holds back other commands and clicks, with a
short note in the callout; you can still turn, pan and zoom the view. A
step may ask for one thing at a time in a sketch: a sketch on a given
plane, a drawing tool's point at a given place (such as a rectangle's
first corner at the origin) or a value typed into a drawing tool's box
(its width). A pick of another plane, a click elsewhere or another value
is held back with a note (*Not this plane.*, *Not this place.*, *Not this
value.*), and you can try again.
The pane stays in sight in the Drawing workspace too, beside the sheet, so
that you can follow a lesson on drawings from the Model tab to the sheets
and back to Design.
When the callout covers something you need, drag it by its text
elsewhere in the window; it stays there for that step. Double-click it
to put it back beside what the step outlines.
While the tutorial's page explains a step you have done, it may keep the
input held (the callout gone) until you go on to its next step; the pane
and Leave Tutorial stay free.

MitCad's own tutorials are a first body (a sketch and an extrude), then
**Drafting** (a dimensioned plate on a drawing's Model tab, put on sheets
at a known scale and exported as a PDF), **Drawing** (views, a section, a
detail, center marks, dimensions and a title block of a supplied bracket,
which you then change), **Bottom up (Component-Assembly)** (designs of
their own in a project, linked into an assembly and revised) and
**Hybrid** (the same plate and pin as components of one design, and when to
choose which). Each starts on its own. Where the tutorial cannot point at
what to do (typing on the drafting command line, a dialog's fields, a
design in another tab), its page lists the steps and shows the expected
result; click **Done** when you have done them, and the page checks what
it can read of the design. In the Bottom up lesson the tutorial's pane
stays with the assembly's tab: read the steps first, do them in the other
tab and come back.

- **Start** a tutorial on its card. The first time, MitCad fetches the
  tutorials' sources and, when it is not installed yet, offers to
  download its web browser component, which shows the tutorial's pages.
  Start installs the tutorial into your data folder (its newer version
  when its source has one) and starts it in an empty design of its own:
  your design stays as it is. A tutorial in progress has **Continue**
  instead: it goes on in the design you left it in while that design is
  still open (else in an empty design of its own), and its pages pick up
  at a step that design is ready for, saying when a panel you had open
  was closed or a step has to be done again; **Start Over** in the
  card's context menu starts it from the beginning. A finished one says
  Done and has **Start Again**. At a tutorial's end its page may offer
  **Back to Tutorials**, which leaves it and shows the tutorials list.
- The tutorials in your language show first; when they are in several
  languages, a choice at the top shows another language or all of them.
- **Sources** at the top: **Update** fetches the sources again, **Add
  Source…** adds a git repository of tutorials of your own (a course), by
  its address or its folder. The public repository of MitCad's tutorials
  is the default source. If MitCad cannot fetch a source, a note under the
  tutorials names it and gives the reason. The note also names the sources
  that have no tutorials MitCad can read.
- **Trusted sources.** A tutorial runs its author's scripts in MitCad's
  web browser. Where the browser cannot keep its pages in a sandbox (on
  Windows, on macOS, and on Linux systems that allow none, such as the
  AppImage on many of them), a flaw in the browser could let a harmful
  tutorial reach your computer. So **Add Source…** shows a warning before
  it adds a source, and adding it means you trust it: add only sources
  whose authors you trust. A source added with an older MitCad asks once,
  with the same warning, when you first open one of its tutorials
  (**Trust and Open** or **Cancel**). A course from MitCad Cloud is
  trusted when you open it from its link's question, which carries the
  warning until then, also after *Don't ask again for MitCad Cloud
  links*; its newer versions stay trusted, so trust a course only when
  you trust whoever publishes it. Removing a source, or a course that
  MitCad Cloud no longer offers, removes its trust. MitCad's own
  tutorials are always trusted. Trust only lets a tutorial open: it
  never lets it point at the commands below that send your design out of
  MitCad.
- **Courses from MitCad Cloud.** A course published in MitCad Cloud has
  **Open in MitCad** on its page and on each lesson: your browser hands
  the link (`mitcad://cloud/tutorial?…`) to MitCad, which starts, or
  comes to the front when it runs already, and asks once, "Open the lesson
  “Your first sketch” from MitCad Cloud?", with the course's author and
  the service. **Open** installs the course (or its newer version) from
  MitCad Cloud into your data folder and starts the lesson in an empty
  design of its own; your design stays as it is. MitCad offers its web
  browser component first when it is missing, and asks you to sign in
  when MitCad Cloud lets only an account download the course. The link
  names only the course and the lesson: MitCad fetches from the MitCad
  Cloud service of **Preferences › MitCad Cloud**, never from an address
  in the link, and a link never adds a git source. The course's lessons
  are then in the tutorials list, their source "MitCad Cloud: <course>";
  **Sources › Update** installs its newer version, and removes it when
  MitCad Cloud no longer offers it. **Preferences › Links** covers these
  links as the project links ([MitCad Cloud projects](files-and-projects.md#mitcad-cloud-projects)).
  To publish a course, see [docs/tutorials.md](../tutorials.md#publishing-a-course-in-mitcad-cloud).
- Every tutorial's pages, whatever their source, run under a strict
  policy: their scripts, pictures and styles come only from the
  tutorial's own folder (or the page itself), never from the web, and a
  page cannot run a command: it shows a step, and you take it.
- **Escape** (with no command open) ends the step shown; in the
  workspace selector's list or a menu it closes the list. **Leave
  Tutorial** (the callout's button, the pane's, or Help › Leave
  Tutorial) ends the tutorial and closes its pane; all input is free
  again.
- A tutorial may open a starting design: a copy of its own in your data
  folder, so the tutorial stays as it was downloaded. It opens in the
  tutorial's window, in place of the tutorial's design (MitCad asks about
  unsaved changes first).
- A tutorial reads only its own design. When you open another design in
  its window (File › Open in the current window, New, Close), the
  tutorial ends and its pane closes.
- Anyone can publish tutorials and courses, so the pane names where the
  tutorial comes from under its title (*From github.com/mitcad/tutorials*,
  or *By &lt;author&gt;, from MitCad Cloud at &lt;service&gt;*), and a
  tutorial's pages stay inside the tutorial: they cannot show other web
  pages or files, open windows, ask for files, your camera or your
  location, or send your design anywhere. A link to the web that you
  click in a tutorial asks first, naming the site, and then opens in
  your own web browser. A tutorial from another source than MitCad's
  public repository, a course from MitCad Cloud included, cannot point at
  commands that send your design or data out of MitCad (export,
  publishing, feedback), change your settings or run scripts.
- A tutorial from another source opens where MitCad's web browser keeps
  its pages in a sandbox, away from the rest of your computer (on Linux
  where the system allows it), and elsewhere when you trust its source
  (above). A tutorial whose source you do not trust, or no longer list,
  does not open there, and MitCad says why. Trusted or not, it does not
  open after Component from Web has been used in the same session: start
  MitCad again and open the tutorial first.
- The pane opens at the left. A tutorial moves it where its step needs
  it: centered over the view for an introduction or a review (clicks in
  the view wait meanwhile), at the left while you work in the view, at
  the right while you use the Browser. The pane slides there, or moves at
  once when your system's reduced-motion setting is on; its page, and
  any narration, goes on. Leave Tutorial is in its header in every
  place, and leaving puts the window back as it was.
- A tutorial may show how to do a step over the control itself: a
  picture of a mouse that moves to it and lights the button to press, or
  the keys to hold, with the keys and mouse buttons you set in
  Preferences. It is only a picture: your pointer stays where it is, your
  clicks go through it, and it goes when you do the step.

To write a tutorial of your own, see [docs/tutorials.md](../tutorials.md).

This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Command line

The application is `mitcad`, on Windows `mitcad.exe`. Its options:

- `--open file`: opens a design or a file to import at start-up. An
  invalid design gives exit code 2.
- `--set d3=35`: sets a parameter's value, as Edit Parameters does.
  The value is a number, in mm or radians. The option can be repeated.
- `--demo`: starts with a 60 × 40 × 20 mm block
- `--screenshot image.png`: saves the 3D view after start-up and quits
- `--no-recovery`: does not offer autosaved work at start-up. File ›
  Recover Designs still does. Give it when an AI assistant starts MitCad
  to work in it: the assistant cannot answer that question, and its
  changes wait until someone does.
- `file`: the same as `--open file`, as a file association passes it.
  One file, not together with `--open`.
- `--chrome=docked|floating`: puts the panels in docks, or as cards over
  the 3D view, for this run. The default is the Layout selected in
  Preferences › Appearance, else floating.
- `--debug-log [file.log]`, `--debug-log=file`: writes a debug log for
  this run ([Debug log](preferences-and-diagnostics.md#debug-log)). It goes to the file given, or to a
  new file in the log folder.
- `--language en|fi|hu`: the language of the interface for this run. The
  default is the Language selected in Preferences › General
  ([Language](preferences-and-diagnostics.md#language)).
- `--experimental`: also shows the features that are not finished yet, for
  this run. They can change, and their results can be wrong. The title of the
  window then says *Experimental*. When MitCad is already running, the new
  window has these features and the open ones stay as they are. On macOS, start
  a second MitCad for it: `open -n -a MitCad --args --experimental`.

Environment variables:

| Variable | Effect |
|---|---|
| `MITCAD_NO_UPDATE_CHECK=1` | Sets update checks to off |
| `MITCAD_DEBUG_LOG` | `1`, or a file's path: writes a debug log as `--debug-log` does |
| `MITCAD_LOG_STDERR=1` | A terminal MitCad was started from shows every line of its log, not only warnings and errors ([Debug log](preferences-and-diagnostics.md#debug-log)) |
| `MITCAD_LANGUAGE` | `en`, `fi`, `hu`: the language of the interface, over Preferences; `--language` comes first |
| `MITCAD_PROJECTS_DIR` | Where New Project puts projects, instead of Documents/Mitcad |
| `MITCAD_GIT` | The git program when it is not on `PATH`. A program chosen in Preferences › Git is used instead of it |
| `MITCAD_LIBRARIES_DIR` | Where fetched component libraries are kept |
| `MITCAD_TEXTURES_DIR` | Where the texture sources' thumbnails and fetched maps are kept |

Variables for tests: [development.md](../development.md).

**mitcad-cli.** `mitcad-cli` works without a UI. `mitcad-cli --help`
lists all commands and options, `mitcad-cli --version` prints its
version. Each command below runs as `mitcad-cli <command>`. In the Linux
AppImage, `MitCad.AppImage cli <command>` runs it.
`mitcad-cli --experimental <command>` runs a command with the features that are
not finished yet.

- `info part.mitcad [--json] [--properties]`: computes the design. Then
  it prints the timeline with its states, and the bodies with their
  volumes, areas, centers of mass and bounding boxes.
- `run script.json [--open part.mitcad] [--save result.mitcad]`: runs
  JSON commands and expectations, for example `{"expect": {"body":
  "Body1", "volume": 48000}}`. A failed expectation gives exit code 1.
  Examples: [tools/cli/tests](../../tools/cli/tests). Commands:
  [reference/README.md](../../core/model-api/src/reference/README.md).
  With `--save`, `--export-on-save` also writes the design's [Export on
  Save](files-and-projects.md#export-on-save) files, named after the saved
  file, and prints what became of each. A file that is there already stays
  and gives exit code 1, unless `--replace-exports` is given. The design is
  saved either way.
- `import part.step [--unit-mm N] [--structure components|base] [--save result.mitcad]`:
  imports STEP, IGES, BRep, STL or OBJ as a base feature, a STEP
  assembly as components unless `--structure base` ([STEP
  assemblies](import-and-export.md#step-assemblies)).
- `import-f3d part.f3d --save part.mitcad [--report report.json]`:
  imports an `.f3d` design with its history. Its options:
  - `--design` selects a document of an `.f3z`
  - `--time-limit S` imports the rest of the items as the file's bodies
    after S seconds. The S seconds count once from the start, for the
    design, the documents it refers to and any try run again after a
    hang; bringing in the stored bodies and saving come after them. If
    the file is not read by then, the import fails; it always gets at
    least 30 seconds to read the file
  - `--hang-limit S` interrupts a geometry kernel that hangs. The import
    fails if reading the file makes no progress for S seconds
  - `--no-verify` does not use the file's history at all. The history
    does more than check the replay: it also chooses the profiles, edges
    and bodies that the decoded items leave open. It also gives an item
    that fails the file's bodies at that item's place. Without it, every
    item is replayed as decoded, so the result may differ from the file.
    The report then says that the history was not used. The final bodies
    are still compared with the file's (`--no-compare` turns that off).
  - `--no-fallback` leaves out the items that fail. They are not replaced
    by the file's bodies, so the result may not have the file's geometry.
  - `--preserve-history` keeps the items that fail in the timeline, with
    their inputs and errors, and the features after them. The file's
    bodies do not take their place, so the geometry may be incomplete
    until you repair them ([Preserve geometry or Preserve parametric
    history](import-and-export.md#preserve-geometry-or-preserve-parametric-history)).
    It does not go with `--no-fallback` or `--bodies-only`. `import-ipt`,
    `import-iam`, `import-sldprt`, `import-fcstd` and
    `import-solidcraft` take it too.
  - Without these options, and with **Preserve geometry** in **File ›
    Open** and Import, the import uses the history and the fallbacks.
  - `--bodies-only` imports the bodies only, the mesh bodies with their
    materials and appearances among them
  - `--json` prints the reports as JSON
- `import-fcstd part.FCStd --save part.mitcad [--report report.json]
  [--bodies-only]`: imports a FreeCAD document. `--bodies-only` imports
  FreeCAD's results without history and sketches.
- `import-ipt part.ipt --save part.mitcad [--report report.json]
  [--reference part.stp [--max-relative X] [--deviation]]`: imports the
  bodies of an `.ipt` part. `--reference` compares its solids with a
  STEP file of the same part, by volume and area. The default limit is
  1e-6 relative. When they differ, the exit code is 1.
- `import-iam assembly.iam --save assembly.mitcad [--report report.json]
  [--history] [--search <folder>]…`: imports an `.iam` assembly as
  its parts' stored bodies. With `--history`, it replays each part's
  design. The report tells for each part if it was replayed or imported
  as its stored bodies, and why.
- `import-ifc building.ifc --save building.mitcad [--report report.json]
  [--no-openings] [--no-occurrences]`: imports an IFC building model.
  The report has a line for every product of the file.
- `import-rvt project.rvt --save project.mitcad [--report report.json]
  [--report-only] [--elements <id>,…]`: imports the building elements
  of an `.rvt` project, one component per level. For an `.rfa` family,
  it imports its metadata. `--report-only` reads and reports without an
  import. `--elements` imports only the elements listed by id.
- `import-solidcraft design.sc --save design.mitcad [--report
  report.json] [--set name=expression]… [--expected values.json]`:
  imports a SolidCraft design (`.sc` or `.solidcraft`) with its
  history. `--set` changes a parameter, by the design's name, before the
  report measures the bodies. `--expected` checks the bodies, timeline, parameters and
  sketches against given values. When they differ, the exit code is 1.
- `export part.mitcad result.step [--bodies …] [--schema ap214|ap242]
  [--unit mm|in|…] [--refinement low|medium|high] [--ascii]
  [--print-textures]`: exports a design. `--print-textures` (3MF and
  STL) writes the relief of the bodies'
  [print appearances](outputs.md#print-appearance-textures-as-relief-in-the-print);
  without it the bodies are smooth. A `.3mf` file holds the solid and mesh bodies as the parts of
  one object. A `.usdz` file holds the shown bodies with their
  appearances, with the textures relative to the design's folder. A
  `.glb` or `.gltf` file is the file File › Export writes
  ([glTF](outputs.md#gltf-for-the-web-and-3d-viewers)): the visible bodies (or
  those of `--bodies`, every placement of each) in the component tree,
  one set of triangles per body that all its placements use, with the
  appearances and textures, in meters, Y up. A `.gltf` file has its
  `.bin` file and images beside it. `--refinement` or `--deviation` and
  `--angle` work as for STL; `--unit`, `--schema`, `--ascii`,
  `--coordinates` and `--occurrence` do not apply to glTF and are
  refused. The line printed gives the bodies written (a body placed
  twice counts twice), the triangles, the files and their bytes;
  `--json` prints them as JSON.
- `export-sketch part.mitcad Sketch1 sketch.dxf [--unit in] [--r12]
  [--construction] [--no-points]`: exports a sketch, in the design's
  length unit unless `--unit` gives another. Construction curves and
  center lines are left out unless `--construction` writes them, on the
  layer `construction`. The sketch's points that stand alone are written
  as points on the layer `POINTS` unless `--no-points` leaves them out.
- `render part.mitcad -o image.png [--view Front] [--size 1920x1080]
  [--samples 128] [--time-limit 60] [--format png|png16|jpeg|exr]
  [--transparent] [--no-denoise]`: renders the visible bodies as Render
  Image does, with the design's render settings. `--view` is a named
  view, or front, back, left, right, top, bottom or iso. The default is
  the design's Home view, else iso. Components placed so far away that
  Fit leaves them out are left out of the standard views too.
- `project init folder [--author "Name <email>"] [--no-history]`: makes
  a project folder with version history. The author is `--author`, else
  git's `user.name` and `user.email`. `--no-history` makes the folder
  only.
- `convert part.mitcad out.mitcad [--format v2|v3|auto]`: writes a
  design as a single-file design (`v2`) or as a design in a project
  (`v3`). In a `v3` design, the imported bodies are in the project's
  folder.
- `convert drawing.dxf out.mitcad [--name <drawing>] [--format v2|v3|auto] [--json]`:
  makes a design of a DXF file's 2D content, as opening the file does
  ([2D drafting from the command line and
  agents](outputs.md#2d-drafting-from-the-command-line-and-agents)).
- `library fetch|list|show|search|diff|init|add|check`:
  component libraries. `mitcad-cli --help` lists them. `parts
  part.mitcad` prints the bill of materials with the library components'
  designations, versions and licenses.
- Version history:
  - `version save part.mitcad [-m "message"]` records the saved file as
    a new version. If nothing changed, it records none.
  - `history part.mitcad` lists the versions of the design
  - `version show part.mitcad <version> [--save old.mitcad]` opens an
    older version. `<version>` is an id or its first digits, or
    `HEAD~2`.
  - `version changes part.mitcad <version> [<version>]` lists the files
    that differ
  - `version restore part.mitcad <version>` makes an older version the
    newest
- `diff part.mitcad <version> [<version>]` compares two versions of a
  design. Without the second version, it compares with the file as
  saved. `diff a.mitcad b.mitcad` compares two files. The result is in
  the model's terms: parameters (`d3 (Extrude1 distance): 10 mm -> 15
  mm`), features added, deleted, moved and changed, sketches,
  components, placements and bodies. `--geometry` also compares the
  bodies' volumes and areas. `--json` answers in JSON.
- Remote repositories. Refer to [Sharing a project](files-and-projects.md#sharing-a-project)
  for the requirements and for how to sign in.
  - `remote add project-folder <url>` connects the project and sends
    its versions. A repository that holds another project's history is
    refused.
  - `push project-folder` sends new versions. It never overwrites the
    server's versions.
  - `fetch project-folder` gets newer versions without a change to the
    files
  - `remote show project-folder` tells how many versions are to send
    and how many are newer
  - `clone <url> new-folder` opens a project from a server
  - `remote remove project-folder` disconnects the project
  - `sync project-folder` gets the server's newer versions, puts yours
    after them and sends the result. When you and someone else changed
    the same file, sync stops without a change and lists the file. Then
    select per file with `--resolve part.mitcad=mine`, `=theirs` or
    `=copy`, and run sync again. `=copy` takes theirs and keeps yours as
    `part (conflict copy <you> <date>).mitcad`. `--dry-run` tells what a
    sync would do. Record your changes as versions first: unrecorded
    changes in a file that the sync would change stop it. MitCad keeps
    your history from before the sync in a backup for 30 days, the
    latest five always.
- Local and Git projects:
  - `project inspect folder` tells what a folder is, with its designs
    and settings: a Local or Git project, a repository, designs, or
    empty.
  - `project create folder --author "Name <email>" [--url <url>]` makes
    a project with its first version. With `--url`, it makes a Git
    project. An empty server repository gets its versions. A repository
    with files, such as a README, is taken in beside the project.
  - `project settings folder [--set '{"shared": {"edit_locks":
    {"enabled": false}}}']` shows or changes the project's settings. A
    change for everyone is recorded as a version.
  - `remote check <url>` tells what a server repository holds
  - `remote share project-folder <url>` connects a Local project to a
    repository that holds files but no project. Your versions go after
    its own.
  - `clone <url> new-folder --adopt` makes a repository with files a
    project
  - `host-keys <server> [--trust]` shows the server's SSH key
    fingerprints. MitCad checks them against the fingerprints that
    GitHub, GitLab and Codeberg publish. With `--trust`, it adds them to
    `~/.ssh/known_hosts`.
- Edit locks ([Edit locks](files-and-projects.md#edit-locks)). When you set edit locks to
  off, MitCad releases your locks. The locks of others stay.
  - `lock status` lists them
  - `lock release --force` removes them
- `ai-content part.mitcad` lists what AI assistants may read of a design
  and what waits for your review: its instructions and its project's,
  comments, replies and resolutions ([Work with an agent through
  comments](work-with-an-agent-through-comments.md)). With an item of the
  list, such as `comment:C1`:
  - `show comment:C1` shows it
  - `approve comment:C1` shows it, then asks you to type `approve`. It
    works only at a terminal, not from a script. An item with images also
    needs `--images folder`. MitCad writes the images there, for you to
    look at first.
  - `revoke comment:C1` takes the approval back

// SPDX-License-Identifier: MIT
// mitcad-cli: opens or builds a part without the user interface and prints
// its timeline and bodies. The kernel and import tests run through it.

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#ifdef __linux__
#include <sys/prctl.h>
#endif

#include "mitcad/geometry/guard.hpp"
#include "mitcad/io/body.hpp"
#include "mitcad/io/mesh.hpp"
#include "mitcad_bridge/appinfo.h"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
// The imports, and the helpers the commands share (import.cpp).
#include "import.hpp"
#include "render.hpp"
// Component libraries (mitcad#64, mitcad#63).
#include "library.hpp"
// Local and Cloud projects (mitcad#89).
#include "projects.hpp"
// Live updates (mitcad#89).
#include "live.hpp"
// MitCad Cloud projects (mitcad#1957).
#include "cloud.hpp"
// Headless Model Context Protocol (mitcad#124).
#include "mcp.hpp"
// AI assistant content reviewed at a terminal (mitcad#6100).
#include "ai-content.hpp"
// Drawings with views, dimensions and a hole table (mitcad#471).
#include "drawing.hpp"
// Display meshings compared face by face (mitcad#644).
#include "mesh_compare.hpp"
// glTF files written as File > Export writes them (mitcad#2210).
#include "gltf.hpp"
// Export Drawing Pack without a window (mitcad#3493).
#include "pack.hpp"
// A DXF file's 2D content converted to a design (mitcad#4751).
#include "drafting.hpp"
// A mixed installation at start-up (mitcad#1454).
#include "framework/TrialIdentity.hpp"
#include "framework/TrialIdentityFile.hpp"
#include "framework/UserText.hpp"
#include "update/InstallationCheck.hpp"
// No design open in a running MitCad replaced (mitcad#5703).
#include "write-guard.hpp"
// A hung MitCad's dump (mitcad#6553).
#include "framework/HangDumpHelper.hpp"
#include "hang-dump.hpp"

namespace {

const char* const kUsage = R"(usage:
  mitcad-cli --version
      Prints MitCad's version ("mitcad-cli <version>"). In the Linux
      AppImage, `MitCad.AppImage cli <arguments>` runs mitcad-cli.
  mitcad-cli --experimental <command> ...
      Runs a command with the features that are not finished yet;
      mitcad-cli --experimental --help tells what they add.
  mitcad-cli info <file.mitcad> [--json] [--properties [--density G_PER_CM3]] [--timings]
                  [--result-store DIR [--persist-min-ms MS]] [--diagnostics] [--names] [--keep-links]
      Opens a design, recomputes it and prints the timeline with the
      status of each feature and the bodies with volume, area, centre of
      mass, bounding box and face and edge counts. --timings adds how long
      the recompute took and its slowest features. --result-store takes
      computed results from the store in DIR and writes there those whose
      evaluation took at least MS milliseconds (default 100), and quicker
      ones whose shapes are small for their time, and prints
      "restored from store: N, evaluated: M" with the recompute's time
      (also for run --open).
      --diagnostics adds the caches' diagnostics (the cache query, JSON):
      memory and store sizes, hits, and where each result came from.
      --names adds the names of every body's faces and edges (the faces and
      edges queries, JSON), to compare the topology of two builds.
      Like every command that opens a design file (run --open, import
      --open, measure, the exports, drawing, parts, ...), it places BUILD
      connectors and their nuts and screws that the first placing rule
      placed by the current one in the opened document, as the application
      does (run --save writes them so); when that is refused, a warning
      says why and the design is used as it was loaded.
      Opening reads the files of the design's linked components again, as
      the application does, relative to the design's folder (a component
      whose file changed takes it, with a warning). --keep-links leaves
      them as the design saved them, so that the links query says
      "changed": true for a changed file.
  mitcad-cli run <script.json> [--open <file.mitcad> [--keep-links]] [--save <out.mitcad> [--force]] [--json]
                 [--properties [--density G_PER_CM3]] [--timings]
                 [--preview <command.json> <answer.json>] [--query <query.json> <answer.json>]
                 [--answers <answers.json>] [--export-on-save [--replace-exports]]
      Runs a script of JSON commands and expectations on a new document, or
      on an opened one, then prints the same report. A script is a JSON
      array of commands ({"cmd": ...}), expectations ({"expect": {...}}) and
      comments ({"comment": "..."}); see core/model-api/src/reference/README.md.
      Before the report, a line for each item a place_on_plate took off
      another plate, such as Plates: Body1 moved from one to two (count 2),
      written to stderr with --json.
      --save writes the resulting design, with a preview drawn when it has
      none (see convert). --export-on-save writes the STEP, STL and 3MF
      files the design has ticked in Export on Save too, named after it, and
      prints what became of each; without it a save writes the design alone.
      A file that is there already stays, and the run fails, unless
      --replace-exports is given.
      --preview evaluates the add_feature or edit_feature command in
      <command.json> after the script as a command panel previews it,
      nothing committed, and writes its answer (status, bodies, a
      pattern's elements and element_points, ...) to <answer.json>; the
      preview is cleared before --save and the report.
      --query asks the query in <query.json> (as the model's queries take
      it, such as {"query": "profiles", "sketch": "F1"}) of the document
      after the script and writes its answer to <answer.json>; given more
      than once, the queries are asked in turn of the same document.
      --answers writes each step's answer, in the order of the steps, to
      <answers.json> as a JSON array: a command's result (update_link's
      held and broken, ...), a query step's ({"query": {...}}) answer, null
      for a comment or an expectation. The report stays as it is.
      --keep-links opens the design with its linked components as saved
      (see info), not updated from their changed files: the queries links
      ("changed": true) and link_update_preview (the components it would
      update in "updated", the items it would leave in "broken"), and an
      update_link with "hold_if_breaking": true, which then holds an
      update that would leave items broken, see what is pending. --save
      writes the design as saved plus what the script changed.
      --timings prints how long each step of the script took first,
      "Timing steps[i] <command>: <ms> ms", and adds the last recompute's
      times to the report. With MITCAD_LOG_TIMING=1 each step also
      writes a line on standard error as it ends, with the processor
      time of all the process's threads during it, and so does each
      stage of the run ("Timing run <stage>: <ms> ms, processor <ms>
      ms"): read, links, recompute, connectors, script, query <file>,
      save, report.
      --properties adds the physical properties of each body: mass, centre
      of mass and inertia, with its material (steel by default), or with
      --density (g/cm3) for bodies without a material.
  mitcad-cli export-script <part> [<out.json>] [--upto marker|<feature>] [--check] [--json]
      Writes the design's timeline as a script that `run` replays on an
      empty design: its parameters, features (with their uids and names),
      components and occurrences, timeline groups and marker, and at the
      end expectations of its bodies' volumes and face counts. Without
      <out.json> the script is printed. --upto stops after the marker or a
      feature (uid or name). What a replay does not make again is listed
      ("Omitted: ..."). <part> is a design (.mitcad) or a script (.json)
      that builds one.
      --check replays the script on a new document and compares the two
      (features, parameters, bodies, volumes, face names): it exits with 1
      at the first difference and with 5 when the design cannot be
      replayed by itself (the script leaves imported bodies out, the
      export refuses the design, or a script given as <part> needs files
      it does not have).
  mitcad-cli measure <part> <a> [<b>] [--json]
      Measures a body, a face, edge or vertex of it, or a datum: volume,
      area, length, radius or coordinates; with two, also the distance and
      the angle between them. A selection is a body (uid like F2.b0 or name
      like Body1), a body and a topological name (Body1/F2:end(r{c5})), or
      a datum (xy, F5).
  mitcad-cli compare-step <part> <file.step> [--body <body>]... [--step-body <name|index>]
                          [--samples N] [--max-deviation MM] [--max-relative X] [--json]
      Compares the bodies (all, or those given) with the bodies of a STEP
      file (all, or one): volumes, volume differences, surface deviation
      and bounding boxes. Exits with 1 when a given limit is exceeded.
      <part> is a design (.mitcad) or a script (.json) that builds one.
  mitcad-cli simulate <part> <study> [--cache <folder>] [--vtk <file.vtu|vtm>] [--load-case <name>]
                      [--time <seconds>] [--report <file.html>] [--cpu]
                      [--range <parameter>=<first>:<last>:<steps>[,<parameter>=...]]
      Solves a simulation study of the design headless: the results in brief
      (JSON: the mesh, the solver, per load case the largest displacement and
      von Mises stress, the lowest safety factor and the reactions), the
      results kept in the cache folder (taken from it when current) and one
      load case written as a VTK file. A study that cannot be solved yet is
      refused with what it lacks.
      --time writes the VTK file of a thermal study over time at that time
      (the last one solved without it), or of a drop test (the highest
      stress of the whole time without it).
      --report writes the study's report as an HTML page: its set-up, mesh
      and results in millimetres, newtons and megapascals. --cpu keeps the
      iterative solver off the GPU, which it otherwise uses for a large
      model when one is there.
      --range solves a propeller, wind turbine, fan, pump, external flow,
      aircraft or static study over a range of one or two of the parameters it
      lists ("Pitch=120 mm:180 mm:5") on a copy of the design: the numbers and
      curves of each step, or why it has none (JSON). A static study also takes
      the angle of attack (degrees) or the speed (m/s) of an Aircraft Load, by
      the load's name: "Air.angle=0:10:5", "Air.speed=8:16:3". It goes with
      --cache and --cpu.
  mitcad-cli import <file> [--unit-mm N] [--structure components|base] [--open <file.mitcad>]
                    [--annotations all|none] [--save <out.mitcad>] [--json]
      Imports a STEP, IGES, BRep, STL, OBJ or glTF (.glb, .gltf) file as a
      base feature (bodies without history; STL, OBJ and glTF give mesh
      bodies, a glTF file's node tree components) into a new or opened
      design and prints the report. --unit-mm is the length of one STL or
      OBJ unit in millimetres (default 1). A STEP assembly comes in as a
      component per distinct part with an occurrence per instance, unless
      --structure base asks for one base feature. The annotations a STEP
      AP242 file has as data come in with it unless --annotations none; what
      came in otherwise or not is listed on standard error.
)"
                          // MSVC takes at most 16 KiB in one literal (C2026).
                          R"(  mitcad-cli import-f3d <file.f3d> [--save <out.mitcad>] [--report <report.json>] [--json]
                        [--design <name>] [--dump <dump.json>] [--no-verify]
                        [--preserve-history | --no-fallback] [--no-compare]
                        [--time-limit <seconds>] [--hang-limit <seconds>]
                        [--threads N] [--learn <dir>] [--references <dir>]... [--no-references]
                        [--geometric-tolerance <mm>] [--retry-bodies keep|replace]
                        [--accept-deviations all|none|<index>,...]
                        [--own-start-time-scale <factor>] [--count-items]
                        [--item-time <seconds>]
                        [--last-item <index>] [--replay-items <index>|<first>-<last>,...]
                        [--set <name>=<expression>]...
                        [--result-store DIR]
      Imports an .f3d or .f3z design with its timeline: parameters,
      sketches and features replayed as MitCad features, checked against
      the file's ASM history; an item that cannot be replayed becomes a
      base feature with the file's bodies after it. Prints the import report
      (per item: parametric, partial, fallback or skipped, and the final
      bodies against the file's) and the document report. --report writes
      the import report as JSON; --design picks a document of an .f3z;
      --dump replays an external dump (JSON) with the file's bodies;
      --no-verify does not use the file's history at all: besides checking
      the replay against it, the history chooses the profiles, edges and
      bodies the decoded definitions leave open, and gives a failing item
      its own state's bodies; without it every item takes its definition as
      decoded and the replay may differ from the file (the report says the
      history was not used; the final bodies are still compared, unless
      --no-compare). --no-fallback leaves out (skips) the items that fail
      instead of putting the file's bodies in their place, so the result
      need not have the file's geometry. --preserve-history (Preserve
      parametric history in File > Open and Import) keeps them instead,
      editable and with their errors, and the features after them with
      their links; an item no definition can be read for is a suppressed
      placeholder with its name and the reason. The file's bodies are only
      compared with, also after a stop or a hang, so the geometry may be
      incomplete until the features are repaired. Without these options
      (Preserve geometry) the history and the fallbacks are used.
      --time-limit is for the whole import, not for one item: after so
      many seconds the remaining items take the file's bodies; the seconds
      count once from the start, for the design, the documents it refers
      to and every try run again after a hang (bringing in the
      stored bodies and saving come after them);
      with --hang-limit the import runs again when the geometry kernel does
      not return for that long, the item it hung on taking the file's bodies.
      One item's definitions are tried for 60 s, unless --item-time gives
      other seconds; an item out of its time takes the file's bodies.
      --last-item replays the timeline up to the item with that index: the
      items after it take the file's bodies without being replayed, as
      after a stop, and the final bodies are compared by volume only.
      --replay-items replays only the items with those indices: the
      modeling items between them take the file's bodies, and each item
      replayed starts from the file's bodies before it. It uses the
      file's history, so it does not go with --no-verify.
      --own-start-time-scale multiplies the time an item is first tried
      from the state before the operations it made (half of its time:
      30 s, or half of --item-time) and a thread's offset of the faces it
      sizes (2 s), e.g. by a debug build's slowdown in the tests.
      --geometric-tolerance is how far (mm, default 0.01) the replay's
      geometry may be from the file's where it is not exact: the decoded
      edges, faces and vertices are looked for in the replay within it
      when nothing is within 0.001 mm, and an item's new faces must lie
      on the file's within it.
      --retry-bodies: an item that fails is tried again on the file's
      stored bodies before it; keep (the default) keeps the imported
      bodies that match them within the geometric tolerance, parametric,
      and replaces only those that differ; replace replaces those too.
      The report names the bodies each retry kept and replaced.
      --accept-deviations: an item whose decoded definition builds a
      result that deviates from the file's takes the file's bodies (none,
      the default); all, or the items with the timeline indices given,
      stay parametric with that result instead, and the items after them
      are replayed on it. The report lists every such result with how far
      off it is (its change of volume against the file's, the distance of
      its new faces), kept or not.
      --threads is how many threads the import uses at once: to evaluate
      an item's definitions, to read the file's bodies and to build the
      history's bodies ahead of the replay (default: the logical cores, at
      most 8; 1: one after another); the import is the same, only faster.
      --learn writes the items the history settled, with their raw records,
      to <dir> (also MITCAD_IMPORT_LEARN; core/import/docs/f3d-learning.md).
      Components of other documents (inserted designs) are imported from
      their documents' files: those of the folder next to the design
      (<design> vN.refs/, with its references.json) and of the folders
      given with --references (by references.json or by the GUID each file
      lists), each with its history and its own references, and placed
      where the design places them; documents not found leave their
      components empty, the report naming them. It never asks for them.
      --no-references leaves them all empty.
      --count-items imports nothing: it prints (JSON) how many timeline
      items the import with these options replays, the design's and those
      of each document it refers to that it imports, once each, with each
      design's count ({"items", "designs": [{"file", "design", "items"}]}),
      the total the application's progress dialog counts against.
      --set changes a parameter of the imported design (repeated: in the
      order given) and recomputes it before it is saved and reported, as
      an edit after the import does (mitcad#3358); the import report is
      the import's, the document report shows each feature that fails
      after the change.
      --result-store writes what the import evaluated to DIR, so that info
      or run --open of the saved design with the same --result-store takes
      the results from there instead of evaluating every feature again.
  mitcad-cli import-f3d <file.f3d> --bodies-only [--history] [--owners] [--save <out.mitcad>] [--json]
      Imports the bodies of an .f3d or .f3z file without their
      history: one base feature per body, built from the file's B-rep data.
      Prints each body (solid or sheet, validity, volume) and the report.
      --history also takes the bodies of the .smbh blobs (with ASM history,
      often copies), --owners also bodies of which only faces are saved.
  mitcad-cli import-fcstd <file.FCStd> [--save <out.mitcad>] [--report <report.json>]
                          [--bodies-only | --preserve-history] [--reference <dump.json>]
                          [--set <name>=<expression>]... [--json]
      Imports a FreeCAD document: the bodies FreeCAD stored (Bodies and
      the Part workbench's results) as base features in the document's
      structure: App::Part and Assembly as components, App::Link (also
      arrays and links to other files, read next to it) as occurrences,
      with visibility and colours; then (not with --bodies-only) the
      spreadsheets, VarSets and named constraints as parameters, and the
      sketches and the history's features, editable, with the expressions
      FreeCAD binds to their values. Prints the import report (per object:
      body, component, occurrence, parametric, partial or fallback,
      included or skipped, with the reason; the parameters and
      expressions) and the document report; --report writes the import
      report as JSON. --preserve-history keeps the features that do not
      build, as import-f3d's. --reference compares the import with a dump of the
      document made by tools/freecad-export/dump.py (volumes, areas and
      world centres of mass; the sketches' lengths and centres; the
      parameters' values); exits with 1 when they differ. --set changes a
      parameter after the import, before the report measures it (to
      compare with FreeCAD's document after the same change).
  mitcad-cli import-ipt <file.ipt> [--save <out.mitcad>] [--report <report.json>]
                        [--reference <file.step> [--max-relative X] [--deviation]] [--json]
                        [--bodies-only] [--no-verify] [--no-compare]
                        [--preserve-history | --no-fallback]
                        [--time-limit S] [--hang-limit S] [--last-item <index>]
                        [--dump <design.json>] [--design <design.json>]
      Imports an .ipt part file: its parameters with their expressions and
      its features, each checked against the ASM history stored with the
      bodies, those that are not translated as the bodies of their history
      state (as import-f3d does), or with --preserve-history kept as
      import-f3d's; --bodies-only imports the bodies stored in
      the file as base features, one per body. The part's length unit and,
      when MitCad's library has it, its material apply. Prints the import
      report (the features with their outcomes; each body: solid or sheet,
      validity, volume, area; the part number, material and units; the
      parameters and expressions) and the document report; --report writes
      the import report as JSON, --dump the decoded design (the dump IR);
      --design replays such a dump instead of the decoded design.
      With --hang-limit the replay runs again when the geometry kernel does
      not return for S seconds, the item it hung on taking the file's
      bodies (as import-f3d's). --last-item replays the features up to the
      item with that index, as import-f3d's.
      --reference compares the solids with the solids of a STEP file of the
      same part: volume and area of each, relatively, within --max-relative
      (default 1e-6), and every imported solid valid; --deviation also
      measures the surface deviation. Exits with 1 when they differ.
      An .iam file is imported as with import-iam.
)"
                          // MSVC takes at most 16 KiB in one literal (C2026).
                          R"(  mitcad-cli import-iam <file.iam> [--save <out.mitcad>] [--report <report.json>] [--json]
                        [--search <folder>]... [--file <saved>=<file>]... [--list-files]
                        [--locate <saved>=<file>]... [--history | --preserve-history]
                        [--no-verify] [--no-fallback] [--no-compare]
                        [--time-limit S] [--hang-limit S]
      Imports an .iam assembly: its occurrences as components and
      occurrences placed as in the file, sub-assemblies as nested
      components, each part file once with the .ipt import: its stored
      bodies, or with --history its design replayed (much slower, much
      more memory; the options after it apply to each part; with
      --hang-limit a part's replay runs again when the geometry kernel
      does not return for S seconds, as import-ipt's). With
      --preserve-history (not with --no-fallback) the parts' designs are
      replayed and their features that do not build kept, as import-ipt's;
      a part whose replay fails as a whole stays an empty component, the
      report saying why. Referenced
      files are taken from a --file chosen for them (by the saved path or
      its file name; the file may have another name), else found where
      the assembly saved them, else relative to the assembly, else by the
      saved path's tail, else by name in the assembly's folder tree, then
      in each --search folder (and below) in order; a file not found is an
      empty component. --list-files only lists the referenced files and
      how each is found. --locate fills, after the import, the empty
      component of a missing file from a file (Locate Missing File).
      Prints the import report: occurrences (placed, suppressed,
      hidden), files (found how, imported, missing, failed), and the checks
      against the file: each placement against the transform the file
      displays the occurrence with (where it keeps one), each placed part's
      bodies within the range box the file stores; exits with 1 when a
      check fails.
  mitcad-cli import-ifc <file.ifc|file.ifczip> [--save <out.mitcad>] [--report <report.json>]
                        [--json] [--no-openings] [--no-occurrences] [--memory-limit MiB]
      Imports an IFC building model (IFC2X3, IFC4, IFC4X3): sites,
      buildings, storeys and facilities as components (a storey's
      elevation a construction plane, grids construction axes), each
      element's swept solids and booleans as features, its breps as base
      features and its face sets as mesh bodies, its openings cut from it;
      a type's shape used by several elements is one component placed by
      occurrences. Prints the import report: a line for every product of
      the file (how it came in, or why it did not), and the bodies' volumes
      against the file's element quantities. --no-openings leaves the
      openings uncut, --no-occurrences copies the types' shapes into each
      element.
  mitcad-cli import-rvt <file.rvt|file.rfa> [--save <out.mitcad>] [--report <report.json>]
                        [--reference-ifc <export.ifc>] [--link-folder <dir>]
                        [--report-only] [--mesh-only] [--no-reference-ifc] [--json]
                        [--elements <id>,...]
      Imports an .rvt project's building elements: one component per level
      with its construction plane, the grids as construction axes; walls,
      floors, roofs, ceilings, columns and beams as features rebuilt from
      their parameters, checked against the IFC export given with
      --reference-ifc or found next to the project by its name (unless
      --no-reference-ifc; each element's volume within 1 % and its box
      within 5 mm, by GlobalId) or else against the geometry the file keeps
      of them (its volume within 2 %), else their stored boxes; every
      other element (and one that does not agree) a body named
      Family:Type:Id: a mesh of the geometry the file keeps of it, else
      the reference's body, the triangle mesh its record saves or its box
      (hidden unless structural). Linked models (projects or IFC files)
      found next to the project, in its folders or in --link-folder come in
      as components of their own; a link not found leaves its component
      empty. An .rfa family file gives its metadata only. Prints the import
      report and the document report; --report writes the import report as
      JSON, --report-only reads and reports without importing, --mesh-only
      builds no features, --elements imports only the elements listed (by
      id) and leaves the others out.
  mitcad-cli import-solidcraft <file.sc|file.solidcraft> [--save <out.mitcad>] [--report <report.json>]
                               [--expected <values.json>] [--set <name>=<expression>]... [--json]
                               [--preserve-history]
      Imports a SolidCraft design (any file format version, plain JSON or
      its container; a .sc file only when its format key is SolidCraft's,
      as other programs use .sc too) with its history: parameters, sketches with their
      constraints and dimensions, features, components, occurrences and
      joints, editable; features without a MitCad counterpart are named in
      the report and hold their place as suppressed placeholders. Prints
      the import report (per feature: parametric, partial, unmapped or
      failed, with the reason; the sketches' constraint counts; the
      bodies' volumes and boxes) and the document report; --report writes
      the import report as JSON. --expected checks the bodies (count,
      volume, box), the timeline, the parameters and the sketches against
      the values given (SolidCraft's own evaluation of the design, or a
      subset of it) and exits with 1 when they differ. --set changes a
      parameter after the import, before the report measures the bodies.
      --preserve-history keeps the features that do not build with their
      definitions and errors (kept in the report), and those after them.
  mitcad-cli import-dwg <file.dwg> [--save <out.mitcad>] [--report <report.json>] [--json]
                        [--expect name=value,...] [--check]
  mitcad-cli import-dwg --write-test <out.dwg> [--version R13|R14|R2000|R2004|R2007|R2010|R2013|R2018]
                        [--case empty-solid|layers|hidden|inward-corners]
      Imports a .dwg drawing's 3D content (R13 to R2018): its 3D solids,
      bodies, regions and surfaces with B-rep data as bodies, its 3D faces,
      polyface, polygon and subdivision meshes as mesh bodies; each named
      block with 3D content a component placed by an occurrence per insert
      (array inserts per cell), nested blocks nested; inserts that scale
      or mirror, and anonymous blocks, copied in place. The bodies of a
      component on one layer are one base feature named after the layer;
      entity colours are body colours. Prints the import report: the
      entities taken and those left out by type with why, the components
      with their occurrences, the bodies' box against the drawing's
      extents, the solids' volume, and its checks: every body built and
      valid, every 3D entity taken, within the extents, and the data
      sheet values given with --expect (length_mm, chord_distance_mm,
      tube_diameter_mm, tube_wall_mm, mass_kg, density_kg_m3, volume_mm3,
      solids, components); --check
      exits with 1 when a check fails. --write-test writes the reader's
      test drawing in a version; --case adds a case of an import test
      (empty-solid: a solid none of whose faces can be built; layers: a
      cube on a layer of an indexed color, of a true color and one that
      is off; hidden: bodies and blocks the drawing hides by frozen layers,
      layers that are off and invisible entities; inward-corners: meshes
      whose faces have an inward corner).
  mitcad-cli import-3dm <file.3dm> [--save <out.mitcad>] [--report <report.json>] [--json] [--check]
  mitcad-cli import-3dm --write-test <out.3dm>
                        [--case block-in-itself|plane-surfaces|block-hidden-layer|block-scaled|
                         pole-faces]
      Imports a .3dm model (format versions 5 to 8): its B-reps, extrusions and
      surfaces as bodies built by OCCT, its meshes as mesh bodies; each
      block a component placed by an occurrence per instance, instances
      that scale or mirror copied in place. The bodies of a layer are one
      base feature named after the layer. A B-rep that cannot be built
      comes in as its render mesh where the file has one. Prints the import
      report: the objects taken and those left out by kind with why, the
      components with their occurrences, the solids' volume, and its
      checks: every body built and valid, every solid, surface and mesh
      taken; --check exits with 1 when a check fails. --write-test writes
      the reader's sample model; --case writes a case of an import test
      instead (block-in-itself: a block that holds an instance of itself;
      plane-surfaces: three plane surfaces drawn facing up, each kept in
      another of the file's forms; block-hidden-layer: a block with a member
      on a switched-off layer, placed twice; block-scaled: a block placed
      once at scale 2; pole-faces: two cones to their apex and a ball with
      a flat).
)"
                          // A literal of its own again, for the same limit.
                          R"(  mitcad-cli serp-test-file <out.serp> [--case newer]
      Writes the .serp import's test file (tests): the reader's sample scene
      in centimetres around B-reps OCCT wrote in its binary format (a box, a
      B-spline surface, a block placed twice), a mesh, a hidden object, a
      text and a point cloud, layout and history record left out; --case
      newer writes it as a format version newer than the reader knows.
      .serp files themselves are imported with import_file (run, or the
      application's File > Open and Import).
)"
                          // MSVC takes at most 16 KiB in one literal (C2026).
                          R"(  mitcad-cli import-sldprt <file.sldprt|file.sldasm> [--save <out.mitcad>] [--report <report.json>]
                           [--configuration <name>] [--search <folder>] [--json] [--check]
                           [--no-history | --preserve-history]
  mitcad-cli import-sldprt <file.sldasm> --list-files [--search <folder>]
  mitcad-cli import-sldprt --write-test <folder>
      Imports a .sldprt part's bodies (its active configuration, or the one
      named) as a base feature with their colours, or a .sldasm assembly's
      components: each part file in each configuration a component with its
      bodies, sub-assemblies nested, each reference an occurrence placed as
      the file places it (suppressed ones left out, hidden ones hidden).
      Referenced files are found where the assembly saved them, beside it,
      relative to it, by name in its folders and then in the --search
      folder; a file not found is an empty component. No feature history.
      Prints the import report: per part its configuration, where its
      bodies are kept, each body built, valid, its volume and faces, and
      the checks (every body built and valid, each body's box holding its
      own geometry, each part within the box the assembly stores for it),
      and the assembly's mates: one joint per pair of mated components
      where their mates map, the others listed with why;
      --check exits with 1 when a check fails. --list-files lists the
      referenced files and how each is found, importing nothing.
      --no-history imports the stored bodies only, without replaying a
      part's feature history. --preserve-history keeps a part's features
      that do not build, as import-f3d's, instead of the stored bodies.
      --write-test writes the reader's test files into a folder.
  mitcad-cli import-xt <file.x_t|file.x_b> [--save <out.mitcad>] [--report <report.json>] [--json] [--check]
  mitcad-cli import-xt --write-test <folder>
      Imports an XT file, the text form (.x_t) or neutral binary (.x_b):
      its bodies as exact B-rep in one base feature with their colours, or
      an assembly's parts as components, each instance an occurrence at
      its transform. Names come from the file's name attributes, else the
      file's name. Prints the import report: each body built, valid, its
      volume, faces and colours, each component and occurrence, what the
      reader did not read, and the checks; --check exits with 1 when a
      check fails. --write-test writes the import's test files.
  mitcad-cli import-par <file.par|file.psm|file.asm> [--save <out.mitcad>] [--report <report.json>]
                        [--search <folder>] [--json] [--check]
  mitcad-cli import-par <file.asm> --list-files [--search <folder>]
  mitcad-cli import-par --write-test <folder>
      Imports a .par or .psm component's bodies as they were last saved, as
      exact B-rep in one base feature with their names, colours and
      material, or an .asm assembly's components: each linked file a
      component with its bodies, sub-assemblies nested, each reference an
      occurrence placed as the file places it (suppressed ones left out,
      hidden ones hidden). Linked files are found where the assembly saved
      them, from its folder, beside it, by name in its folders and then in
      the --search folder; a file not found is an empty component. No
      feature history. Prints the import report: each body built, valid,
      its volume, box and colours, each file and occurrence, what did not
      come in, and the checks; --check exits with 1 when a check fails.
      --list-files lists the linked files and how each is found, importing
      nothing. --write-test writes the import's test files.
  mitcad-cli export<file.mitcad> <out> [--bodies <b>,...] [--schema ap214|ap242]
                    [--unit mm|cm|m|in|ft] [--refinement low|medium|high]
                    [--deviation MM --angle DEG] [--ascii] [--print-textures]
                    [--coordinates design|component|<coordinate system>] [--occurrence <path>]
                    [--annotations shown|all|none]
      Writes bodies at the timeline marker (all, or the listed uids or
      names) to a .step/.stp, .iges/.igs, .stl, .obj, .brep, .3mf, .usdz,
      .glb, .gltf or .urdf file. STEP and IGES keep body names and imported colours;
      a STEP AP242 file has the design's annotations too, those it shows,
      the hidden ones as well with --annotations all or none of them;
      --refinement or --deviation and --angle set the STL, OBJ, 3MF and
      USDZ triangulation: the refinements (medium by default) bound each
      doubly curved face at about 5 000, 20 000 and 50 000 triangles (a
      face larger than about 15 cm that would get more meshes with
      a deviation that grows with its size); --deviation and --angle hold
      on every face as given. A 3MF file (for slicers) holds the solid and mesh
      bodies as the parts of one object, in their places, with names and
      imported colours. A USDZ file (for AR viewers) holds the shown
      bodies as shaded meshes in the components' hierarchy, with their
      appearances and textures (relative texture paths from the design's
      folder).
      --print-textures (STL and 3MF) gives the bodies with a print
      appearance (set_print_appearance) its relief: the height images of
      their faces' appearances; without it they are written smooth.
      A .urdf path writes a ROS 2 package folder beside it, named after
      the file: the robot description of the design's joints, its links
      and a binary STL per body, in metres (all bodies; mitcad#2100).
      A .glb or .gltf file is the file File > Export writes: the visible
      bodies (or the listed ones, every placement of each) in the
      component tree as nested nodes, one mesh per body and look that its
      placements share, appearances and textures, metres, Y up; a .gltf
      file has its .bin buffer and images beside it. --refinement or
      --deviation and --angle set its triangulation as for STL (a doubly
      curved face at about 20 000 triangles at most); --unit, --schema,
      --ascii, --coordinates and --occurrence are refused. It prints the
      body nodes (a body placed twice counts twice), triangles, files and
      bytes written.
      Every format has the bodies where the design shows them (a STEP
      file of moved components is an assembly); --coordinates component
      writes each body once in its component's coordinates, --coordinates
      with a coordinate system's name or uid writes them in its frame
      (STEP, IGES, BRep, OBJ, STL, 3MF), --occurrence (Arm:1/Pin:2) only
      what that occurrence places.
  mitcad-cli export-sketch <file.mitcad> <sketch> <out.dxf|out.iges> [--unit mm|cm|m|in|ft] [--r12]
                           [--construction] [--no-points]
      Writes the geometry of a sketch (uid or name) to a DXF file (R2000,
      or R12 with --r12), in the design's length unit unless --unit says
      otherwise. Construction curves and center lines are left out unless
      --construction writes them, on the layer construction. The sketch's
      free-standing points are written as POINT entities on the layer
      POINTS unless --no-points leaves them out. An .igs or .iges file gets
      the same curves as wire geometry in sketch coordinates (no points),
      in the design's length unit (mm when it is none of mm, cm, m, in and
      ft) unless --unit says otherwise.
  mitcad-cli export-flat <file.mitcad> <body> <out.dxf> [--unit mm|cm|m|in|ft]
                         [--back] [--tangents] [--r12]
      Writes the Flat Pattern of a sheet-metal body (uid or name) to a DXF
      file: the cut contours on CUT_OUTER and CUT_INNER, bend centre lines
      on BEND_UP and BEND_DOWN (--tangents: tangent lines on BEND_TANGENT),
      in the fixed panel's frame seen from its front (--back: the back),
      in the design's length unit unless --unit says otherwise. An invalid pattern is
      refused with its reasons.
)"
                          R"(  mitcad-cli export-drawing <file.mitcad> <out.pdf|out.svg|out.dxf|out.dwg> [--bodies <b>,...]
                    [--sheet A4|A3|A2|A1|A0|ANSI_A..ANSI_E] [--portrait] [--scale fit|1:2|2:1]
                    [--first-angle] [--views front,top,right,iso] [--hidden] [--tangent-edges]
                    [--section x,y,z --normal x,y,z | --section-analysis <name>]
                    [--no-dimensions] [--sketch-dimensions] [--no-hole-table]
                    [--unit mm|cm|m|in|ft] [--title <text>] [--date YYYY-MM-DD]
                    [--per-body] [--polygonal] [--json]
  mitcad-cli export-drawing <file.mitcad> <out.pdf|out.svg|out.dxf|out.dwg> --drawing <d>
                    [--sheet N] [--title <text>] [--json]
      Writes a drawing of the shown bodies (or the listed uids or names),
      each at every placement the design shows (a component placed many
      times: one body, many placements; prints both counts):
      the front, top and right views (third angle; --first-angle) with
      hidden lines removed (--hidden draws them dashed), an isometric
      view and a section view when asked, the overall sizes of the views,
      the diameters of round holes, a hole table with their threads, and a
      title block with the design's name (the file's, or --title), the
      bodies, the scale, the date and the unit (the design's, or --unit).
      The sheet is A4 landscape and the scale fits it unless given. A PDF
      has a page per sheet; --per-body makes a sheet per body, and an SVG,
      DXF or DWG file per sheet (<out>-2.svg, ...). --drawing <id or name>
      writes a drawing kept in the design as it is (its sheets, views and
      title block; --title only where it has no title; --sheet N only its
      Nth sheet, from 1); the options that lay out a new drawing are
      refused with it.
)"
                          // MSVC takes at most 16 KiB in one literal (C2026).
                          R"(  mitcad-cli project init <folder> [--author "Name <email>"] [--no-history]
      Makes a folder a MitCad project: writes .mitcad/project.json and the
      recommended .gitattributes and .gitignore lines, makes the folder a
      git repository (unless it is the root of one) and records these files
      as the first version, by --author or by git's configured author
      (user.name, user.email). --no-history writes the files only. Designs
      in a project (in the folder or below it) are saved in version 3: the
      B-rep data of base features goes into the project's store
      (.mitcad/brep), each body's data once, and the file refers to it.
  mitcad-cli history <file.mitcad> [--json]
      Lists the versions of a design in a project with version
      history, newest first: number, id, time, author and message (the
      commits that changed it, following renames).
  mitcad-cli version save <file.mitcad>... [-m <message>] [--author "Name <email>"] [--json]
      Records the saved files as a new version: a commit of these files and
      of the B-rep files they refer to, without the B-rep files no design
      of the version refers to (they leave the folder too). The author
      is --author, else git's configured one. Nothing changed: no version.
  mitcad-cli version show <file.mitcad> <version> [--save <out.mitcad> [--force]] [--json] [--properties]
      Opens a design as it was in a version (an id or a unique prefix
      of one, HEAD, HEAD~n), with its B-rep data read from that version,
      recomputes it and prints the report as info does; --save writes it.
  mitcad-cli version changes <file-or-folder> <version> [<version>] [--json]
      Lists the project's files that differ between two versions (the
      second defaults to the latest): A added, D deleted, M modified, R
      renamed.
  mitcad-cli version restore <file.mitcad> <version> [-m <message>] [--author "Name <email>"] [--force] [--json]
      Writes a design as it was in a version and records it as a new
      version.
  mitcad-cli diff <a.mitcad> <b.mitcad> [--json] [--geometry]
  mitcad-cli diff <file.mitcad> <version> [<version>] [--json] [--geometry]
      Compares two designs, or two versions of a design (the
      second defaults to the file as saved in the folder), in the model's
      terms: parameters, features with their changed fields and values
      ("Extrude1 (F2): distance 10 mm -> 15 mm"), features added, deleted
      and moved, sketches' entities, constraints and dimensions,
      components, occurrences, bodies, timeline groups and named views.
      Nothing is computed unless --geometry, which recomputes both (without
      following linked components) and adds the bodies' volumes and areas.
  mitcad-cli remote add <folder> <url> [--name <name>] [--author "Name <email>"] [--json]
      Connects a project with version history to a remote repository
      (default name origin): an empty one gets the project's versions, one
      that shares the project's history is fetched (and gets the versions it
      lacks when it has none of its own), another history is refused without
      changes. The project's .gitattributes gets merge=binary for design
      files, recorded as a version. <url>: https://host/owner/repo.git,
      git@host:owner/repo.git, ssh://host/path or a folder, never with a
      password or token: git signs in with SSH keys (and the SSH agent) or a
      credential helper (Git Credential Manager).
  mitcad-cli remote check <folder> <url> [--json]
      What a remote holds: reachable, empty, a MitCad project, a history in
      common with the project.
  mitcad-cli remote show <folder> [--json]
      The git program, the project's remote and branch, the versions to push
      and those newer on the remote (as the last fetch or push left them),
      the last fetch and push, and linked files outside the project.
  mitcad-cli remote remove <folder> [--name <name>] [--json]
  mitcad-cli remote follow <folder> <name> [--branch <branch>] [--json]
      The remote the project's branch follows from now on (a repository
      with several remotes and none followed): its branch of the same name,
      or <branch>. Nothing is fetched or sent.
  mitcad-cli fetch <folder> [--json]
      Fetches the remote's versions; the project's files stay as they are.
  mitcad-cli push <folder> [--json]
      Pushes the versions the remote lacks, never forced: a remote with
      versions the project lacks refuses (exit status 1). A file over
      100 MiB holds the push back (git hosts refuse it).
  mitcad-cli sync <folder> [--resolve <path>=mine|theirs|copy]... [--resolve-all mine|theirs|copy]
                  [--author "Name <email>"] [--no-push] [--dry-run] [--json]
      Fetches, then brings the project and its remote together: pushes the
      project's new versions, takes the remote's, or, when both have new
      ones, replays the project's after the remote's file by file (one line
      of history; the old one is kept in refs/mitcad/sync-backup/<time>),
      then pushes (not with --no-push). A file changed on both sides needs
      a choice for the whole file: mine (keep mine), theirs (take theirs)
      or copy (save mine next to it, as <name> (conflict copy <author>
      <date>) with its extension); without one the sync lists the files
      with their versions, changes nothing and exits with 3. Changes no
      version holds in a file the sync would change stop it. The replayed
      versions keep their authors and are recorded by --author, else git's
      configured user. --dry-run tells what a sync would do.
  mitcad-cli clone <url> <folder> [--json]
      Opens a project from a remote into a new (or empty) folder and lists
      its designs; a repository without a project is refused.
      Remote repositories need the git program (MITCAD_GIT, else PATH);
      with --json the answer's "error" is null on success.
  mitcad-cli lock status <project-or-file> [--json]
      The edit locks of a Cloud project's designs on its remote (with a
      file, that design's): who edits them since when, their requests, and
      lock or request refs that cannot be read.
  mitcad-cli lock take <file> [--author "Name <email>"] [--json]
  mitcad-cli lock release <project-or-file> [--force] [--author "Name <email>"] [--json]
      Takes or releases a design's edit lock as the command line's session
      (one per author, the same in every run); a lock someone else holds is
      the exit status 1. release --force removes any lock of the file and
      its requests; on a project folder release removes the command line's
      locks and requests, with --force every lock and request ref.
  mitcad-cli render <file.mitcad|script.json> -o <image> [--view <name>] [--size WxH] [--samples N]
                    [--time-limit SECONDS] [--format png|png16|jpeg|exr] [--quality 1-100]
                    [--transparent] [--no-denoise] [--worker <mitcad-render>]
      Renders the visible bodies to an image file with the design's render
      settings (environment, background, ground, film and output), as File >
      Render Image does, in the render worker mitcad-render (next to
      mitcad-cli, or --worker, or MITCAD_RENDER_WORKER). --view is a named
      view of the design, or a standard view
      (front, back, left, right, top, bottom, iso) fitted to the bodies; the
      default is the design's Home view, else iso. --size, --samples,
      --time-limit (stop after that long), --format (else from the file's
      extension: .png, .jpg, .exr), --quality (JPEG), --transparent and
      --no-denoise change the settings' output section for this render. PNG
      and JPEG are as the view shows the render (exposure, view transform);
      EXR is the render's linear light without them.
  mitcad-cli convert <file.mitcad> <out.mitcad> [--format v2|v3|auto] [--force]
      Writes a design again: v3 (a design in a
      project) refers to B-rep data in the project's store (the output must
      be in a project), v2 is a single-file design with the data inside,
      auto (default) is v3 in a project and v2 elsewhere. --save of the other commands writes as
      auto does.
      Every save of mitcad-cli (convert and --save) keeps the preview a
      design has, the picture file managers show as its thumbnail; a design
      without one is computed and gets one drawn: the bodies it shows from
      the isometric view, 256 x 192 pixels. A design with no body to draw
      is saved without one, with a warning.
      No write of a design (convert, --save of run, version show and the
      imports, version restore, a script's save_as_single_body, the MCP
      server's document_save) replaces a design that is open in a running
      MitCad: right before the file is replaced, the lock file MitCad keeps
      beside a design it has open (.<name>.mitcad-lock, of the file a link
      leads to) is read. When that MitCad still runs, or runs on another
      computer, nothing is written and the exit status is 6; the message
      names the file and a free file beside it to save to instead. --force
      writes over it all the same (with a warning; that MitCad then asks
      before it saves over the change); a lock file that cannot be read
      refuses the write with --force too. A lock file whose MitCad has
      ended is no obstacle, and no lock file is ever changed or removed. A
      design in a project with edit locks on its remote is written only
      when nobody else holds its lock (`lock status`; the command line's
      session is that of the author, as for lock take: version restore's
      --author, else git's configured author), --force or not. A refused
      write leaves no new file in the project's store.
  mitcad-cli convert <file.dxf|file.dwg> <out.mitcad> [--name <drawing>] [--format v2|v3|auto]
                     [--recover] [--json]
      Reads a DXF file's (or a .dwg drawing's) 2D content as the one drawing
      of a new design, as opening the file in MitCad does: the drawing's
      model space holds the file's entities, with one sheet. --name names
      the drawing (default: the file's name). Prints the entities read and
      not read by type and the defects; the warnings and each defect go to
      standard error. --recover reads a damaged file as far as it can be
      read and audits it with its defects fixed: what was mended is printed
      in words, where each fault was goes to standard error; the file
      itself is never written. --json prints the import's answer instead.
      The drafting commands run on the design with run --open
      (core/model-api/src/reference/drafting.md, "2D drafting"). To .pdf or .svg the
      file's drawing is plotted instead, as plot does, nothing saved.
  mitcad-cli convert <file.mitcad> <out.dxf> [--drawing <drawing>] [--block <name>]
                     [--version r2000|r2004|r2007|r2010|r2013|r2018] [--json]
      Writes a drawing's 2D drafting as a DXF file: its model space, and each
      sheet as a layout with its paper space and viewports. --drawing names
      it (default D1, the first); --block writes one of its blocks as a
      drawing of its own. --version writes it in that DXF version (default:
      the drawing's own); what the version has no form for is written in one
      it has or left out, each said as a note on standard error.
  mitcad-cli plot <file.mitcad|file.dxf> <out.pdf|out.svg> [--drawing <drawing>] [--sheet N]
                  [--style-table <name|file>] [--paper <size>] [--portrait] [--fit]
                  [--no-lineweights] [--json]
      Plots a drawing's sheets as Export Drawing does: each model space
      viewport at its scale, the paper space, with the sheets' plot
      settings. A .dxf file is read as a new design's drawing; a sheet of it
      with no viewport and nothing on its paper shows the whole model space.
      --sheet plots one sheet (from 1); --style-table, --paper (a named
      size, landscape unless --portrait), --fit and --no-lineweights change
      the plot settings for this plot (a .ctb or .stb file is loaded
      first); nothing is saved.
)";

// After the commands of other files (library.cpp).
const char* const kExitStatus = R"(Exit status: 0 on success, 1 on errors (also of the network, signing in and
the remote), failed expectations and exceeded limits, 2 on wrong arguments,
3 when a sync needs a choice for files changed on both sides, 4 when the installation is
incomplete (Windows: OCCT DLLs of another build, which an update could not replace while
they were in use), 5 when export-script --check cannot replay the design by itself,
6 when a design was not written because it is open in a running MitCad, its lock file
cannot be read or someone else holds its edit lock (see convert).
)";

bool read_file(const std::string& path, std::string& text) {
  std::ifstream in(path, std::ios::binary);
  if (!in) {
    return false;
  }
  std::ostringstream content;
  content << in.rdbuf();
  text = content.str();
  return true;
}

int fail(const std::string& message) {
  // The agents' text of a model's refusal (mitcad#1612): its detail with the
  // names and coordinates, not the tail it travels with.
  std::cerr << "mitcad-cli: " << mitcad::agentText(QString::fromStdString(message)).toStdString() << "\n";
  return 1;
}

// The options of the features that are not finished yet (mitcad#7998,
// core/appinfo/src/unfinished.rs), only after --experimental.
const char* const kExperimentalUsage = R"(Features that are not finished yet, with --experimental:
  mitcad-cli --experimental <command> ...
      The commands above with loudspeaker studies and the driver data of
      components too.
  mitcad-cli --experimental simulate ... [--stop-after <seconds>]
      --stop-after ends the radiation of a loudspeaker study at the first
      frequency solved after that long; with --cache the next call goes on
      from there. --range takes a loudspeaker study as well.
)";
bool experimental = false;

const char* experimental_usage() { return experimental ? kExperimentalUsage : ""; }

int usage(const std::string& problem) {
  std::cerr << "mitcad-cli: " << problem << "\n"
            << kUsage << mitcad::cli::kLibraryUsage << mitcad::cli::kProjectsUsage << mitcad::cli::kLiveUsage
            << mitcad::cli::aiContentUsage() << mitcad::cli::kMeshCompareUsage << mitcad::cli::kCloudUsage
            << mitcad::cli::kPackUsage << experimental_usage() << kExitStatus;
  return 2;
}

// The helpers in import.cpp, and the imports.
using mitcad::cli::Arguments;
using mitcad::cli::import;
using mitcad::cli::import_f3d;
using mitcad::cli::import_fcstd;
using mitcad::cli::import_ipt;
using mitcad::cli::import_iam;
using mitcad::cli::import_ifc;
using mitcad::cli::import_rvt;
using mitcad::cli::import_solidcraft;
using mitcad::cli::import_dwg;
using mitcad::cli::import_3dm;
using mitcad::cli::is_number;
using mitcad::cli::json_count;
using mitcad::cli::json_string;
using mitcad::cli::open_document;
using mitcad::cli::parse_arguments;
using mitcad::cli::save_document;
using mitcad::cli::StoreOptions;

// A JSON array of strings from a comma-separated list.
std::string string_list(const std::string& text) {
  std::string out = "[";
  std::size_t start = 0;
  while (start <= text.size()) {
    const std::size_t comma = text.find(',', start);
    const std::size_t end = comma == std::string::npos ? text.size() : comma;
    if (out.size() > 1) {
      out += ", ";
    }
    out += json_string(text.substr(start, end - start));
    start = end + 1;
  }
  return out + "]";
}

// A design, or a script (.json) run on a new document.
rust::Box<mitcad::Document> open_part(const std::string& path) {
  const std::string suffix = ".json";
  if (path.size() < suffix.size() || path.compare(path.size() - suffix.size(), suffix.size(), suffix) != 0) {
    return open_document(path);
  }
  std::string script;
  if (!read_file(path, script)) {
    throw std::runtime_error("cannot read " + path);
  }
  rust::Box<mitcad::Document> document = mitcad::new_document();
  document->run_script(script);
  return document;
}

// The design of a round trip (export-script --check): a script's without
// the solves of its simulation studies, which take minutes and which the
// export leaves out. A script that makes a feature of a result fails
// without its solve and is run whole.
rust::Box<mitcad::Document> open_round_trip_part(const std::string& path) {
  const std::string suffix = ".json";
  std::string script;
  if (path.size() >= suffix.size() && path.compare(path.size() - suffix.size(), suffix.size(), suffix) == 0 &&
      read_file(path, script)) {
    const std::string unsolved(mitcad::unsolved_script(script));
    if (!unsolved.empty()) {
      try {
        rust::Box<mitcad::Document> document = mitcad::new_document();
        document->run_script(unsolved);
        return document;
      } catch (const std::exception& error) {
        std::cout << "Without its solves the design is not built (" << error.what() << "); the whole script runs\n";
      }
    }
  }
  return open_part(path);
}

// The report, the physical properties with --properties and the times of
// the last recompute with --timings.
// The uids of the bodies, from the `bodies` query.
std::vector<std::string> body_uids(const mitcad::Document& document) {
  const std::string bodies(document.query(R"({"query": "bodies"})"));
  std::vector<std::string> uids;
  const std::string key = R"("uid":)";
  for (std::size_t at = bodies.find(key); at != std::string::npos; at = bodies.find(key, at + 1)) {
    const std::size_t open = bodies.find('"', at + key.size());
    const std::size_t close = open == std::string::npos ? open : bodies.find('"', open + 1);
    if (close != std::string::npos) {
      uids.push_back(bodies.substr(open + 1, close - open - 1));
    }
  }
  return uids;
}

// With --names: the names of every body's faces and edges (the `faces` and
// `edges` queries), to compare the topology two builds give a model.
void print_names(const mitcad::Document& document) {
  for (const std::string& uid : body_uids(document)) {
    const std::string body = R"(, "body": )" + json_string(uid) + "}";
    std::cout << "Faces of " << uid << ": " << std::string(document.query(R"({"query": "faces")" + body))
              << "\n";
    std::cout << "Edges of " << uid << ": " << std::string(document.query(R"({"query": "edges")" + body))
              << "\n";
  }
}

void print_report(const mitcad::Document& document, bool json, bool properties,
                  const std::string& density, bool timings, bool diagnostics = false, bool names = false) {
  const std::string report(document.report(json));
  if (names && !json) {
    std::cout << report;
    print_names(document);
    return;
  }
  if (!properties && !timings && !diagnostics) {
    std::cout << report;
    return;
  }
  // The caches (P7d): the `cache` query with the store's files.
  const std::string cache =
      diagnostics ? std::string(document.query(R"({"query": "cache", "disk": true})")) : std::string();
  std::string physical;
  if (properties) {
    std::string query = R"({"query": "properties")";
    if (!density.empty()) {
      query += R"(, "density": )" + density;
    }
    query += "}";
    physical = std::string(document.analysis(query, json));
  }
  std::string times;
  if (timings) {
    times = std::string(document.analysis(R"({"query": "recompute_times"})", json));
  }
  if (json) {
    std::cout << R"({"report": )" << report;
    if (properties) {
      std::cout << R"(, "properties": )" << physical;
    }
    if (timings) {
      std::cout << R"(, "recompute_times": )" << times;
    }
    if (diagnostics) {
      std::cout << R"(, "cache": )" << cache;
    }
    std::cout << "}\n";
  } else {
    std::cout << report;
    if (properties) {
      std::cout << "Physical properties:\n" << physical;
    }
    std::cout << times;
    if (diagnostics) {
      std::cout << "Cache: " << cache << "\n";
    }
  }
}

int info_or_run(const std::string& mode, const std::vector<std::string>& args) {
  std::string input;
  std::string open;
  std::string save;
  std::string density;
  // run --preview (mitcad#3152): a panel's preview after the script, its
  // answer written to a file.
  std::string preview_command;
  std::string preview_answer;
  // run --query (mitcad#3511): a query's answer after the script, written
  // to a file (a sketch's regions, which a script's results do not print).
  // Given more than once, each query is asked in turn of the same document
  // (mitcad#4858: a test's queries without opening the design again for
  // each).
  std::vector<std::pair<std::string, std::string>> queries;
  // run --answers (mitcad#4331): each step's answer, written to a file.
  std::string answers_file;
  // --keep-links (mitcad#4331): the linked components as saved.
  bool keep_links = false;
  // --export-on-save (mitcad#7241): the design's own files after --save.
  bool export_on_save = false;
  bool replace_exports = false;
  bool json = false;
  bool properties = false;
  bool timings = false;
  StoreOptions store;
  std::string min_ms;
  bool diagnostics = false;
  bool names = false;
  for (std::size_t i = 1; i < args.size(); ++i) {
    if (args[i] == "--json") {
      json = true;
    } else if (args[i] == "--names" && mode == "info") {
      names = true;
    } else if (args[i] == "--diagnostics") {
      diagnostics = true;
    } else if (args[i] == "--properties") {
      properties = true;
    } else if (args[i] == "--timings") {
      timings = true;
    } else if (args[i] == "--result-store" && i + 1 < args.size()) {
      store.dir = args[++i];
    } else if (args[i] == "--persist-min-ms" && i + 1 < args.size()) {
      min_ms = args[++i];
    } else if (args[i] == "--density" && i + 1 < args.size()) {
      density = args[++i];
    } else if (args[i] == "--open" && i + 1 < args.size() && mode == "run") {
      open = args[++i];
    } else if (args[i] == "--save" && i + 1 < args.size() && mode == "run") {
      save = args[++i];
    } else if (args[i] == "--preview" && i + 2 < args.size() && mode == "run") {
      preview_command = args[++i];
      preview_answer = args[++i];
    } else if (args[i] == "--query" && i + 2 < args.size() && mode == "run") {
      const std::string request = args[++i];
      queries.emplace_back(request, args[++i]);
    } else if (args[i] == "--answers" && i + 1 < args.size() && mode == "run") {
      answers_file = args[++i];
    } else if (args[i] == "--keep-links") {
      keep_links = true;
    } else if (args[i] == "--export-on-save" && mode == "run") {
      export_on_save = true;
    } else if (args[i] == "--replace-exports" && mode == "run") {
      replace_exports = true;
    } else if (input.empty() && !args[i].empty() && args[i][0] != '-') {
      input = args[i];
    } else {
      return usage("unexpected argument '" + args[i] + "'");
    }
  }
  if (input.empty()) {
    return usage(mode == "info" ? "no design" : "no script");
  }
  if (!density.empty() && (!properties || !is_number(density))) {
    return usage("--density needs --properties and a number");
  }
  if (export_on_save && save.empty()) {
    return usage("--export-on-save needs --save");
  }
  if (replace_exports && !export_on_save) {
    return usage("--replace-exports needs --export-on-save");
  }
  const std::string design = mode == "info" ? input : open;
  if (!min_ms.empty()) {
    if (store.dir.empty() || !is_number(min_ms)) {
      return usage("--persist-min-ms needs --result-store and a number");
    }
    store.min_ms = std::stod(min_ms);
  }
  if (!store.dir.empty() && design.empty()) {
    return usage("--result-store needs a design to open");
  }
  if (keep_links && design.empty()) {
    return usage("--keep-links needs a design to open");
  }
  // A recompute that would run the process out of memory stops with an
  // error that says so, rather than the system ending it (mitcad#1480).
  mitcad::guard_command_memory(0.0);
  rust::Box<mitcad::Document> document = mitcad::new_document();
  if (!design.empty()) {
    // The store's line goes before the report, or to stderr with --json.
    document = open_document(design, store, json ? &std::cerr : &std::cout, !keep_links);
  }
  if (mode == "run") {
    std::string script;
    if (!read_file(input, script)) {
      return fail("cannot read " + input);
    }
    // The steps' times (mitcad#670) with --timings, then the plates' moves
    // (mitcad#1595), before the report; to stderr with --json. With
    // --answers each step's answer goes to the file (mitcad#4331).
    std::string notes;
    {
      const mitcad::cli::RunStage stage("script");
      if (answers_file.empty()) {
        notes = std::string(timings ? document->run_script_timings(script) : document->run_script(script));
      } else {
        const rust::Vec<rust::String> ran = document->run_script_answers(script, timings);
        notes = std::string(ran[0]);
        std::ofstream out(answers_file, std::ios::binary);
        out << std::string(ran[1]) << "\n";
        out.close();
        if (!out) {
          return fail("cannot write " + answers_file);
        }
      }
    }
    (json ? std::cerr : std::cout) << notes;
    if (!preview_command.empty()) {
      // A command panel's preview of the command (mitcad#3152: a
      // pattern's element_points, where its panel puts the dots), nothing
      // committed; its answer goes to the file, the report stays as it is.
      std::string command;
      if (!read_file(preview_command, command)) {
        return fail("cannot read " + preview_command);
      }
      const std::string answer(document->preview(command));
      document->clear_preview();
      std::ofstream out(preview_answer, std::ios::binary);
      out << answer << "\n";
      out.close();
      if (!out) {
        return fail("cannot write " + preview_answer);
      }
    }
    for (const auto& [query_request, query_answer] : queries) {
      // A query of the document after the script (and after the preview,
      // which is cleared by then): its answer goes to the file.
      const mitcad::cli::RunStage stage("query " + std::filesystem::path(query_request).filename().string());
      std::string request;
      if (!read_file(query_request, request)) {
        return fail("cannot read " + query_request);
      }
      const std::string answer(document->query(request));
      std::ofstream out(query_answer, std::ios::binary);
      out << answer << "\n";
      out.close();
      if (!out) {
        return fail("cannot write " + query_answer);
      }
    }
  }
  if (!save.empty()) {
    const mitcad::cli::RunStage stage("save");
    save_document(*document, save);
  }
  bool exported = true;
  if (export_on_save) {
    // The design is saved whatever becomes of its files.
    const mitcad::cli::RunStage stage("export on save");
    const std::string saved = std::filesystem::absolute(std::filesystem::path(save)).string();
    const std::string answer(document->command(R"({"cmd": "write_export_on_save", "design": )" + json_string(saved) +
                                               (replace_exports ? R"(, "replace": true})" : "}")));
    (json ? std::cerr : std::cout) << "Export on Save: " << answer << "\n";
    exported = answer.find(R"("status":"failed")") == std::string::npos &&
               answer.find(R"("status":"foreign")") == std::string::npos;
  }
  const mitcad::cli::RunStage stage("report");
  print_report(*document, json, properties, density, timings, diagnostics, names);
  if (!exported) {
    return fail("the design is saved, but not every file of Export on Save was written");
  }
  return 0;
}

int measure(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {}, {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() < 2 || a.positional.size() > 3) {
    return usage("measure needs a part and one or two selections");
  }
  std::string query = R"({"query": "measure", "a": )" + json_string(a.positional[1]);
  if (a.positional.size() == 3) {
    query += R"(, "b": )" + json_string(a.positional[2]);
  }
  query += "}";
  rust::Box<mitcad::Document> document = open_part(a.positional[0]);
  std::cout << std::string(document->analysis(query, a.flag("--json")));
  return 0;
}

int compare_step(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--body", "--step-body", "--samples", "--max-deviation", "--max-relative"},
                       {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2) {
    return usage("compare-step needs a part and a STEP file");
  }
  std::string query = R"({"query": "compare_step", "file": )" + json_string(a.positional[1]);
  std::string bodies;
  for (const auto& [key, value] : a.options) {
    if (key == "--body") {
      bodies += (bodies.empty() ? "" : ", ") + json_string(value);
    }
  }
  if (!bodies.empty()) {
    query += R"(, "bodies": [)" + bodies + "]";
  }
  if (const std::string* step_body = a.option("--step-body")) {
    query += R"(, "step_body": )" + json_string(*step_body);
  }
  const std::pair<const char*, const char*> numbers[] = {
      {"--samples", "samples"}, {"--max-deviation", "max_deviation"}, {"--max-relative", "max_relative"}};
  for (const auto& [option, field] : numbers) {
    if (const std::string* value = a.option(option)) {
      if (!is_number(*value)) {
        return usage(std::string(option) + " needs a number");
      }
      query += std::string(R"(, ")") + field + R"(": )" + *value;
    }
  }
  query += "}";
  rust::Box<mitcad::Document> document = open_part(a.positional[0]);
  const std::string result(document->analysis(query, a.flag("--json")));
  std::cout << result;
  const bool exceeded = result.find("\"pass\": false") != std::string::npos ||
                        result.find("Limits exceeded") != std::string::npos;
  return exceeded ? 1 : 0;
}

// The parameters of `--range` as solve_simulation_range takes them
// (mitcad#6123): `<parameter>=<first>:<last>:<steps>`, two with a comma
// between. False when the text is not that.
bool range_parameters(const std::string& text, std::string& json) {
  json = "[";
  std::size_t from = 0;
  while (true) {
    const std::size_t end = std::min(text.find(',', from), text.size());
    const std::string part = text.substr(from, end - from);
    const std::size_t equals = part.find('=');
    if (equals == std::string::npos || equals == 0) {
      return false;
    }
    const std::size_t first_end = part.find(':', equals + 1);
    const std::size_t last_end = first_end == std::string::npos ? first_end : part.find(':', first_end + 1);
    if (last_end == std::string::npos) {
      return false;
    }
    const std::string steps = part.substr(last_end + 1);
    if (steps.empty() || steps.size() > 4 || steps.find_first_not_of("0123456789") != std::string::npos) {
      return false;
    }
    json += std::string(from == 0 ? "" : ", ") + R"({"parameter": )" + json_string(part.substr(0, equals)) +
            R"(, "first": )" + json_string(part.substr(equals + 1, first_end - equals - 1)) + R"(, "last": )" +
            json_string(part.substr(first_end + 1, last_end - first_end - 1)) + R"(, "steps": )" +
            std::to_string(std::stoi(steps)) + "}";
    if (end == text.size()) {
      json += "]";
      return true;
    }
    from = end + 1;
  }
}

// A simulation study solved headless (mitcad#1335): the command
// solve_simulation_study's answer, or with --range solve_simulation_range's.
int simulate(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  std::vector<std::string> valued = {"--cache", "--vtk", "--load-case", "--time", "--report", "--range"};
  if (experimental) {
    valued.push_back("--stop-after"); // a loudspeaker study's (mitcad#7998)
  }
  if (!parse_arguments(args, valued, {"--cpu"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2) {
    return usage("simulate needs a part and a study");
  }
  const std::string* range = a.option("--range");
  std::string command = std::string(R"({"cmd": ")") +
                        (range ? "solve_simulation_range" : "solve_simulation_study") + R"(", "name": )" +
                        json_string(a.positional[1]);
  if (range) {
    if (a.flag("--vtk") || a.flag("--load-case") || a.flag("--time") || a.flag("--report") ||
        a.flag("--stop-after")) {
      return usage("--range goes with --cache and --cpu only");
    }
    std::string parameters;
    if (!range_parameters(*range, parameters)) {
      return usage("--range needs <parameter>=<first>:<last>:<steps>");
    }
    command += R"(, "parameters": )" + parameters;
  }
  // --report: the study's report as an HTML file (mitcad#3352).
  const std::pair<const char*, const char*> fields[] = {
      {"--cache", "cache"}, {"--vtk", "vtk"}, {"--load-case", "load_case"}, {"--report", "report"}};
  for (const auto& [option, field] : fields) {
    if (const std::string* value = a.option(option)) {
      command += std::string(R"(, ")") + field + R"(": )" + json_string(*value);
    }
  }
  // The VTK file's time of a thermal study over time (mitcad#6152) or a
  // drop study (mitcad#6432).
  if (const std::string* time = a.option("--time")) {
    if (!is_number(*time)) {
      return usage("--time needs a number of seconds");
    }
    command += R"(, "time": )" + *time;
  }
  // A loudspeaker study's radiation in parts (mitcad#7998).
  if (const std::string* seconds = a.option("--stop-after")) {
    if (!is_number(*seconds)) {
      return usage("--stop-after needs a number of seconds");
    }
    command += R"(, "stop_after": )" + *seconds;
  }
  // The GPU backend off (mitcad#3282): the CPU solves.
  if (a.flag("--cpu")) {
    command += R"(, "gpu": false)";
  }
  command += "}";
  rust::Box<mitcad::Document> document = open_part(a.positional[0]);
  std::cout << std::string(document->command(command)) << "\n";
  return 0;
}

int export_bodies(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args,
                       {"--bodies", "--schema", "--unit", "--refinement", "--deviation", "--angle", "--coordinates",
                        "--occurrence", "--annotations"},
                       {"--ascii", "--print-textures", "--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2) {
    return usage("export needs a design and an output file");
  }
  // glTF (mitcad#2210): File > Export's writer, not the model's export
  // command (gltf.cpp).
  if (mitcad::cli::is_gltf_file(a.positional[1])) {
    return mitcad::cli::export_gltf(a);
  }
  std::string command = R"({"cmd": "export", "path": )" + json_string(a.positional[1]);
  if (const std::string* bodies = a.option("--bodies")) {
    command += R"(, "bodies": )" + string_list(*bodies);
  }
  if (const std::string* schema = a.option("--schema")) {
    command += R"(, "schema": )" + json_string(*schema);
  }
  if (const std::string* unit = a.option("--unit")) {
    command += R"(, "unit": )" + json_string(*unit);
  }
  const std::string* deviation = a.option("--deviation");
  const std::string* angle = a.option("--angle");
  if (deviation != nullptr || angle != nullptr) {
    if (deviation == nullptr || angle == nullptr || !is_number(*deviation) || !is_number(*angle)) {
      return usage("--deviation and --angle go together and need numbers");
    }
    if (a.flag("--refinement")) {
      return usage("give --refinement or --deviation and --angle, not both");
    }
    std::istringstream degrees(*angle);
    double value = 0.0;
    degrees >> value;
    std::ostringstream radians;
    radians.precision(17);
    radians << value * 3.14159265358979323846 / 180.0;
    command += R"(, "refinement": {"deviation": )" + *deviation + R"(, "angle": )" + radians.str() + "}";
  } else if (const std::string* refinement = a.option("--refinement")) {
    command += R"(, "refinement": )" + json_string(*refinement);
  }
  if (a.flag("--ascii")) {
    command += R"(, "ascii": true)";
  }
  // The design's annotations in a STEP AP242 file (mitcad#7236).
  if (const std::string* annotations = a.option("--annotations")) {
    if (*annotations != "shown" && *annotations != "all" && *annotations != "none") {
      return usage("--annotations is shown, all or none");
    }
    command += *annotations == "none" ? R"(, "annotations": false)" : R"(, "annotations": true)";
    if (*annotations == "all") {
      command += R"(, "hidden_annotations": true)";
    }
  }
  // The print appearances' relief (mitcad#6169).
  if (a.flag("--print-textures")) {
    command += R"(, "print_textures": true)";
  }
  if (const std::string* coordinates = a.option("--coordinates")) {
    // design, component, or a coordinate system's frame (mitcad#1775).
    if (*coordinates == "design" || *coordinates == "component") {
      command += R"(, "coordinates": )" + json_string(*coordinates);
    } else {
      command += R"(, "coordinates": {"frame": )" + json_string(*coordinates) + "}";
    }
  }
  if (const std::string* occurrence = a.option("--occurrence")) {
    command += R"(, "occurrence": )" + json_string(*occurrence);
  }
  // USDZ (mitcad#123): texture paths are relative to the design's folder.
  command += R"(, "design_folder": )" +
             json_string(std::filesystem::absolute(a.positional[0]).parent_path().string());
  command += "}";
  rust::Box<mitcad::Document> document = open_document(a.positional[0]);
  const std::string result(document->command(command));
  std::cout << (a.flag("--json") ? result : "Exported: " + result) << "\n";
  return 0;
}

int export_sketch(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--unit"}, {"--r12", "--construction", "--no-points", "--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 3) {
    return usage("export-sketch needs a design, a sketch and an output file");
  }
  std::string command = R"({"cmd": "export_sketch", "sketch": )" + json_string(a.positional[1]) +
                        R"(, "path": )" + json_string(a.positional[2]);
  // The file's length unit (mitcad#1408): the design's unless given.
  if (const std::string* unit = a.option("--unit")) {
    command += R"(, "units": )" + json_string(*unit);
  }
  if (a.flag("--r12")) {
    command += R"(, "version": "r12")";
  }
  // Construction geometry only when asked for (mitcad#1445).
  if (a.flag("--construction")) {
    command += R"(, "construction": true)";
  }
  // The free-standing points unless left out (mitcad#1963).
  if (a.flag("--no-points")) {
    command += R"(, "points": false)";
  }
  command += "}";
  rust::Box<mitcad::Document> document = open_document(a.positional[0]);
  const std::string result(document->command(command));
  std::cout << (a.flag("--json") ? result : "Exported: " + result) << "\n";
  return 0;
}

// The design's timeline as a script that `run` replays (mitcad#2245); with
// --check the script replayed on a new document and compared with the
// design. Exit status 5: the design cannot be replayed by itself.
int export_script(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--upto"}, {"--check", "--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 1 && a.positional.size() != 2) {
    return usage("export-script needs a design and optionally an output file");
  }
  const std::string* upto = a.option("--upto");
  const std::string out = a.positional.size() == 2 ? a.positional[1] : std::string();
  const bool check = a.flag("--check");
  if (check && (upto != nullptr || a.flag("--json"))) {
    return usage("--check replays every feature: no --upto or --json");
  }
  rust::Box<mitcad::Document> document = mitcad::new_document();
  try {
    document = check ? open_round_trip_part(a.positional[0]) : open_part(a.positional[0]);
  } catch (const std::exception& error) {
    if (!check) {
      throw;
    }
    std::cout << "Skipped: " << a.positional[0] << " does not build by itself: " << error.what() << "\n";
    return 5;
  }
  if (!check) {
    const std::string text(document->export_script(upto != nullptr ? *upto : std::string(), out));
    if (a.flag("--json") && !out.empty()) {
      std::cout << R"({"path": )" << json_string(out) << "}\n";
    } else {
      std::cout << text;
    }
    return 0;
  }
  if (!out.empty()) {
    std::cout << std::string(document->export_script(std::string(), out));
  }
  std::string found;
  try {
    found = std::string(document->script_round_trip());
  } catch (const std::exception& error) {
    const std::string message = error.what();
    if (message.find("cannot export the timeline as a script") != std::string::npos) {
      std::cout << "Skipped: " << message << "\n";
      return 5;
    }
    std::cerr << "mitcad-cli: " << message << "\n";
    return 1;
  }
  std::cout << found << "\n";
  return found.rfind("Skipped:", 0) == 0 ? 5 : 0;
}

// The Flat Pattern of a sheet-metal body as a DXF drawing (mitcad#210).
int export_flat(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--unit"}, {"--back", "--tangents", "--r12", "--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 3) {
    return usage("export-flat needs a design, a sheet-metal body and an output file");
  }
  std::string command = R"({"cmd": "export_flat_pattern_dxf", "body": )" + json_string(a.positional[1]) +
                        R"(, "path": )" + json_string(a.positional[2]);
  if (const std::string* unit = a.option("--unit")) {
    command += R"(, "units": )" + json_string(*unit);
  }
  if (a.flag("--back")) {
    command += R"(, "reference_side": "back")";
  }
  if (a.flag("--tangents")) {
    command += R"(, "tangents": true)";
  }
  if (a.flag("--r12")) {
    command += R"(, "version": "r12")";
  }
  command += "}";
  rust::Box<mitcad::Document> document = open_document(a.positional[0]);
  const std::string result(document->command(command));
  std::cout << (a.flag("--json") ? result : "Exported: " + result) << "\n";
  return 0;
}

// Projects (P12a): a folder with .mitcad/project.json, with version
// history (P12b) unless --no-history.
int project(const std::vector<std::string>& args) {
  // Local and Cloud projects (mitcad#89).
  if (args.size() > 1 && args[1] != "init") {
    return mitcad::cli::project(args);
  }
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--author"}, {"--no-history"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2 || a.positional[0] != "init") {
    return usage("project needs 'init' and a folder");
  }
  const std::string* author = a.option("--author");
  if (a.flag("--no-history")) {
    if (author != nullptr) {
      return usage("--author is for the first version; --no-history makes none");
    }
    std::cout << std::string(mitcad::init_project(a.positional[1])) << "\n";
    return 0;
  }
  std::cout << std::string(mitcad::init_project_history(a.positional[1], author != nullptr ? *author : ""))
            << "\n";
  return 0;
}

// Version history (P12b): the commands of a project whose folder is the
// root of a git repository, answered in text or with --json in JSON.
void print_versions(const mitcad::Project& project, const std::string& command, bool json) {
  if (json) {
    std::cout << std::string(project.command(command)) << "\n";
  } else {
    std::cout << std::string(project.command_text(command));
  }
}

int history(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {}, {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 1) {
    return usage("history needs a design");
  }
  const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[0]);
  print_versions(*project, R"({"cmd": "history", "path": )" + json_string(a.positional[0]) + "}",
                 a.flag("--json"));
  return 0;
}

int version(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"-m", "--author", "--save"}, {"--json", "--properties"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.empty()) {
    return usage("version needs save, show, changes or restore");
  }
  const std::string& what = a.positional[0];
  const std::vector<std::string> rest(a.positional.begin() + 1, a.positional.end());
  const bool json = a.flag("--json");
  const std::string* message = a.option("-m");
  std::string fields;
  if (message != nullptr) {
    fields += R"(, "message": )" + json_string(*message);
  }
  if (const std::string* author = a.option("--author")) {
    fields += R"(, "author": )" + json_string(*author);
  }
  if (what == "save" && !rest.empty()) {
    std::string paths;
    for (const std::string& file : rest) {
      paths += (paths.empty() ? "" : ", ") + json_string(file);
    }
    const rust::Box<mitcad::Project> project = mitcad::open_project(rest[0]);
    print_versions(*project, R"({"cmd": "commit", "paths": [)" + paths + "]" + fields + "}", json);
    return 0;
  }
  if (what == "show" && rest.size() == 2) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(rest[0]);
    rust::Box<mitcad::Document> document = mitcad::load_version(*project, rest[1], rest[0]);
    for (const rust::String& warning : document->load_warnings()) {
      std::cerr << "warning: " << std::string(warning) << "\n";
    }
    document->command(R"({"cmd": "recompute"})");
    if (const std::string* save = a.option("--save")) {
      save_document(*document, *save);
    }
    print_report(*document, json, a.flag("--properties"), "", false);
    return 0;
  }
  if (what == "changes" && (rest.size() == 2 || rest.size() == 3)) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(rest[0]);
    std::string command = R"({"cmd": "changes", "from": )" + json_string(rest[1]);
    if (rest.size() == 3) {
      command += R"(, "to": )" + json_string(rest[2]);
    }
    print_versions(*project, command + "}", json);
    return 0;
  }
  if (what == "restore" && rest.size() == 2) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(rest[0]);
    print_versions(*project,
                   R"({"cmd": "restore", "path": )" + json_string(rest[0]) + R"(, "rev": )" + json_string(rest[1]) +
                       fields + "}",
                   json);
    return 0;
  }
  return usage("version " + what + ": wrong arguments");
}

// The text of field "key" in compact JSON, or "".
std::string json_field(const std::string& json, const std::string& key) {
  const std::string field = "\"" + key + "\":\"";
  const std::size_t at = json.find(field);
  if (at == std::string::npos) {
    return "";
  }
  const std::size_t start = at + field.size();
  return json.substr(start, json.find('"', start) - start);
}

bool ends_with(const std::string& text, const std::string& suffix) {
  return text.size() >= suffix.size() && text.compare(text.size() - suffix.size(), suffix.size(), suffix) == 0;
}

// Comparison of versions (P12c): two designs, or two versions of a
// design (the second the file as saved when left out), in the
// model's terms; with --geometry both are computed (links not followed) and
// their bodies' volumes and areas compared too.
int diff(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {}, {"--json", "--geometry"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() < 2 || a.positional.size() > 3) {
    return usage("diff needs two designs, or a design and one or two versions");
  }
  const bool json = a.flag("--json");
  const bool geometry = a.flag("--geometry");
  const std::string& file = a.positional[0];
  const std::string& second = a.positional[1];
  const auto computed = [geometry](rust::Box<mitcad::Document> document) {
    if (geometry) {
      document->command(R"({"cmd": "recompute"})");
    }
    return document;
  };
  // The options of diff_documents; an empty name is null.
  const auto options = [json, geometry](const std::string& path, const std::string& from, const std::string& to) {
    const auto name = [](const std::string& text) { return text.empty() ? std::string("null") : json_string(text); };
    return std::string(R"({"text": )") + (json ? "false" : "true") + R"(, "geometry": )" +
           (geometry ? "true" : "false") + R"(, "path": )" + name(path) + R"(, "from": )" + name(from) +
           R"(, "to": )" + name(to) + "}";
  };
  const auto print = [json](const std::string& answer) { std::cout << answer << (json ? "\n" : ""); };
  if (a.positional.size() == 2 && (std::filesystem::is_regular_file(second) || ends_with(second, ".mitcad"))) {
    const rust::Box<mitcad::Document> from = computed(mitcad::load_design(file));
    const rust::Box<mitcad::Document> to = computed(mitcad::load_design(second));
    print(std::string(mitcad::diff_documents(*from, *to, options("", file, second))));
    return 0;
  }
  const rust::Box<mitcad::Project> project = mitcad::open_project(file);
  const bool saved = a.positional.size() == 2;
  if (!geometry) {
    std::string command = R"({"cmd": "diff", "path": )" + json_string(file) + R"(, "from": )" + json_string(second);
    if (!saved) {
      command += R"(, "to": )" + json_string(a.positional[2]);
    }
    print_versions(*project, command + "}", json);
    return 0;
  }
  // The versions by their ids (shortened in text), the file by its path in
  // the project, as the version history's diff command names them.
  const auto id = [&project, json](const std::string& rev) {
    const std::string full = json_field(std::string(project->command(R"({"cmd": "resolve", "rev": )" +
                                                                     json_string(rev) + "}")),
                                        "id");
    return json ? full : full.substr(0, 7);
  };
  const std::string path =
      json_field(std::string(project->command(R"({"cmd": "status", "path": )" + json_string(file) + "}")), "path");
  const rust::Box<mitcad::Document> from = computed(mitcad::load_version(*project, second, file));
  const rust::Box<mitcad::Document> to =
      computed(saved ? mitcad::load_design(file) : mitcad::load_version(*project, a.positional[2], file));
  print(std::string(
      mitcad::diff_documents(*from, *to, options(path, id(second), saved ? "" : id(a.positional[2])))));
  return 0;
}

// Remote repositories (P12 remote): through the system's git program, in
// text, or in JSON with --json, whose "error" is null on success. A failure
// of the network, of signing in or of the remote is the exit status 1.
int print_remote(const mitcad::Project& project, const std::string& command, bool json) {
  if (json) {
    const std::string answer(project.command(command));
    std::cout << answer << "\n";
    return answer.find("\"error\":null") == std::string::npos ? 1 : 0;
  }
  std::cout << std::string(project.command_text(command));
  return 0;
}

int remote(const std::vector<std::string>& args) {
  // A project shared onto a repository's files (mitcad#89).
  if (args.size() > 1 && args[1] == "share") {
    return mitcad::cli::remote_share(args);
  }
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--name", "--author", "--branch"}, {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.empty()) {
    return usage("remote needs add, check, share, show, remove or follow");
  }
  const std::string& what = a.positional[0];
  const bool json = a.flag("--json");
  // What a remote holds, without a project (mitcad#89).
  if (what == "check" && a.positional.size() == 2 && a.options.size() == (json ? 1U : 0U)) {
    return mitcad::cli::check_remote(a.positional[1], json);
  }
  std::string fields;
  if (const std::string* name = a.option("--name")) {
    if (what != "add" && what != "remove") {
      return usage("--name is for remote add and remote remove");
    }
    fields += R"(, "name": )" + json_string(*name);
  }
  if (const std::string* author = a.option("--author")) {
    if (what != "add") {
      return usage("--author is for remote add");
    }
    fields += R"(, "author": )" + json_string(*author);
  }
  if (const std::string* branch = a.option("--branch")) {
    if (what != "follow") {
      return usage("--branch is for remote follow");
    }
    fields += R"(, "branch": )" + json_string(*branch);
  }
  if ((what == "add" || what == "check") && a.positional.size() == 3) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[1]);
    const std::string command = what == "add" ? "connect" : "remote_check";
    return print_remote(*project,
                        R"({"cmd": ")" + command + R"(", "url": )" + json_string(a.positional[2]) + fields + "}",
                        json);
  }
  if (what == "show" && a.positional.size() == 2) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[1]);
    if (!json) {
      std::cout << std::string(mitcad::git_info(true));
    }
    return print_remote(*project, R"({"cmd": "remote_info", "links": true})", json);
  }
  if (what == "remove" && a.positional.size() == 2) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[1]);
    return print_remote(*project, R"({"cmd": "remote_remove")" + fields + "}", json);
  }
  // Several remotes, none followed (mitcad#89): the one to follow.
  if (what == "follow" && a.positional.size() == 3) {
    const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[1]);
    return print_remote(*project,
                        R"({"cmd": "remote_follow", "name": )" + json_string(a.positional[2]) + fields + "}", json);
  }
  return usage("remote " + what + ": wrong arguments");
}

// fetch and push of a project's remote.
int fetch_or_push(const std::string& mode, const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {}, {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 1) {
    return usage(mode + " needs a project's folder (or a file in it)");
  }
  const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[0]);
  return print_remote(*project, R"({"cmd": ")" + mode + R"("})", a.flag("--json"));
}

// Sync: the project and its remote brought together (fetch, then a push, a
// fast-forward or a replay), with a choice for each file changed on both
// sides; a sync that needs such choices is the exit status 3.
int sync_project(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--resolve", "--resolve-all", "--author"}, {"--json", "--no-push", "--dry-run"}, a,
                       problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 1) {
    return usage("sync needs a project's folder (or a file in it)");
  }
  const auto is_choice = [](const std::string& text) { return text == "mine" || text == "theirs" || text == "copy"; };
  std::string resolutions;
  for (const auto& [key, value] : a.options) {
    if (key != "--resolve") {
      continue;
    }
    const std::size_t equals = value.rfind('=');
    if (equals == std::string::npos || equals == 0 || !is_choice(value.substr(equals + 1))) {
      return usage("--resolve takes <path>=mine, <path>=theirs or <path>=copy");
    }
    resolutions += (resolutions.empty() ? "" : ", ") + json_string(value.substr(0, equals)) + ": " +
                   json_string(value.substr(equals + 1));
  }
  const std::string* all = a.option("--resolve-all");
  if (all != nullptr && !is_choice(*all)) {
    return usage("--resolve-all takes mine, theirs or copy");
  }
  const std::string* author = a.option("--author");
  const bool dry_run = a.flag("--dry-run");
  std::string command = R"({"cmd": "sync_plan"})";
  if (dry_run) {
    if (!resolutions.empty() || all != nullptr || author != nullptr || a.flag("--no-push")) {
      return usage("--dry-run tells what a sync would do; it takes no choices");
    }
  } else {
    command = R"({"cmd": "sync", "resolutions": {)" + resolutions + "}";
    if (all != nullptr) {
      command += R"(, "resolve_all": )" + json_string(*all);
    }
    if (author != nullptr) {
      command += R"(, "author": )" + json_string(*author);
    }
    if (a.flag("--no-push")) {
      command += R"(, "push": false)";
    }
    command += "}";
  }
  const rust::Box<mitcad::Project> project = mitcad::open_project(a.positional[0]);
  const std::string answer(project->command(command));
  if (a.flag("--json")) {
    std::cout << answer << "\n";
  } else {
    std::cout << std::string(mitcad::describe_remote(dry_run ? "sync_plan" : "sync", answer));
  }
  if (answer.find("\"error\":null") != std::string::npos) {
    return 0;
  }
  return answer.find("\"class\":\"conflict\"") != std::string::npos ? 3 : 1;
}

// A project opened from a remote into a new folder.
int clone(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--author"}, {"--json", "--adopt"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2) {
    return usage("clone needs a remote's URL and a folder");
  }
  const bool json = a.flag("--json");
  // A repository with files made a project (mitcad#89).
  if (a.flag("--adopt")) {
    return mitcad::cli::clone_adopt(a.positional[0], a.positional[1], a.option("--author"), json);
  }
  if (a.flag("--author")) {
    return usage("--author goes with --adopt");
  }
  const rust::Box<mitcad::SyncControl> control = mitcad::new_sync_control();
  const std::string answer(mitcad::clone_project(a.positional[0], a.positional[1], *control, !json));
  std::cout << answer << (json ? "\n" : "");
  return json && answer.find("\"error\":null") == std::string::npos ? 1 : 0;
}

// Edit locks (mitcad#89) of a Cloud project's designs, as the command
// line's session (made from the author's email, the same in every run). A
// lock someone else holds, or one that changed meanwhile, is the exit
// status 1, as are failures of git and the network.
int lock(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--author"}, {"--json", "--force"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2) {
    return usage("lock needs status, take or release and a project's folder or a design");
  }
  const std::string& what = a.positional[0];
  const std::string& target = a.positional[1];
  const bool folder = std::filesystem::is_directory(target);
  std::string fields = folder ? "" : R"(, "path": )" + json_string(target);
  if (const std::string* author = a.option("--author")) {
    fields += R"(, "author": )" + json_string(*author);
  }
  if (a.flag("--force") && what != "release") {
    return usage("--force is for lock release");
  }
  std::string command;
  if (what == "status") {
    command = R"({"cmd": "lock_status")" + fields + "}";
  } else if (what == "take" && !folder) {
    command = R"({"cmd": "lock_take")" + fields + "}";
  } else if (what == "release") {
    command = R"({"cmd": "lock_release")" + fields + (folder ? R"(, "all": true)" : "") +
              (a.flag("--force") ? R"(, "force": true)" : "") + "}";
  } else {
    return usage("lock " + what + ": wrong arguments");
  }
  const rust::Box<mitcad::Project> project = mitcad::open_project(target);
  const std::string answer(project->command(command));
  if (a.flag("--json")) {
    std::cout << answer << "\n";
  } else {
    std::cout << std::string(mitcad::describe_remote("lock_" + what, answer));
  }
  if (answer.find("\"error\":null") == std::string::npos) {
    return 1;
  }
  for (const char* refused : {R"("outcome":"held")", R"("outcome":"changed")", R"("outcome":"not_held")"}) {
    if (answer.find(refused) != std::string::npos) {
      return 1;
    }
  }
  return 0;
}

// Writes a design in another format without computing it: the
// B-rep data into the project's store (v3) or into the file (v2).
int convert(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--format"}, {}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2) {
    return usage("convert needs a design and an output file");
  }
  std::string format = "auto";
  if (const std::string* given = a.option("--format")) {
    if (*given == "v3") {
      format = "project";
    } else if (*given == "v2") {
      format = "single";
    } else if (*given != "auto") {
      return usage("--format is v2, v3 or auto");
    }
  }
  rust::Box<mitcad::Document> document = mitcad::load_design(a.positional[0]);
  for (const rust::String& warning : document->load_warnings()) {
    std::cerr << "warning: " << std::string(warning) << "\n";
  }
  // Through save_document: a design without a preview gets one drawn
  // (mitcad#5009).
  const std::string text(save_document(*document, a.positional[1], format));
  std::cout << "Wrote " << a.positional[1] << " (version " << json_count(text, "version") << ", "
            << text.size() << " bytes)\n";
  return 0;
}

// Ends the program with `code` when import threads that the hang watchdog
// gave up still run (their geometry kernel call has not returned): without
// running static destructors, which would tear down OCCT's and the C++
// runtime's state under them (mitcad#82: a crash at exit after an import
// that hung), and so while a face of a stopped meshing that did not end
// still runs (io::abandoned_faces, mitcad#936). Else returns `code` for
// main to return.
int finish(int code) {
  if (mitcad::abandoned_imports() > 0 || mitcad::io::abandoned_faces() > 0) {
    std::cout.flush();
    std::cerr.flush();
    std::fflush(nullptr);
    std::_Exit(code);
  }
  return code;
}

int run(int argc, char* argv[]) {
  std::vector<std::string> args(argv + 1, argv + argc);
  if (args.empty()) {
    return usage("no command");
  }
  if (args[0] == "--help" || args[0] == "-h") {
    std::cout << kUsage << mitcad::cli::kLibraryUsage << mitcad::cli::kProjectsUsage << mitcad::cli::kLiveUsage
              << mitcad::cli::kMcpUsage << mitcad::cli::aiContentUsage() << mitcad::cli::kMeshCompareUsage
              << experimental_usage() << kExitStatus;
    return 0;
  }
  // The version, as `MitCad.AppImage cli --version` shows it (mitcad#1170).
  if (args[0] == "--version") {
    std::cout << "mitcad-cli " << mitcad::runningVersion(MITCAD_VERSION).toStdString() << "\n";
    // A trial version's channel (mitcad#5973), as the application prints it.
    for (const QString& line : mitcad::trialVersionLines()) {
      std::cout << line.toStdString() << "\n";
    }
    return 0;
  }
  const std::string mode = args[0];
#ifdef _WIN32
  // Started by MitCad only and not in the help (mitcad#6553). Before the
  // check below: a hang's dump needs no OCCT.
  if (mode == MITCAD_HANG_DUMP_COMMAND) {
    return mitcad::cli::write_hang_dump(args);
  }
#endif
  // OCCT DLLs of another build beside this program (mitcad#1454): an update
  // could not replace them while they were in use. Nothing runs with them.
  if (const std::string problem = mitcad::installation::mixedInstallationProblem(MITCAD_VERSION);
      !problem.empty()) {
    std::cerr << "mitcad-cli: " << problem << '\n';
    return 4;
  }
  // OCCT's translators print statistics and warnings to stdout.
  mitcad::io::silence_occt_messages();
  // A crash inside OCCT (an access violation in a fillet of an imported
  // design) fails that operation instead of the program, as on the
  // application's model worker thread; Ctrl+C still ends the program.
  mitcad::geometry::catch_occt_crashes();
  // Every design this run writes is checked right before it is replaced
  // (mitcad#5703, write-guard.hpp): one open in a running MitCad, or held
  // by someone else's edit lock, is refused (the exit status 6). The
  // commands that write designs take --force for a MitCad's lock; the MCP
  // server leaves the decision to the person in MitCad.
  mitcad::guard_design_writes(mitcad::cli::makeDesignWriteGuard());
  if (mode == "run" || mode == "convert" || mode == "version" || mode == "import" ||
      mode.rfind("import-", 0) == 0) {
    const auto forced = std::remove(args.begin() + 1, args.end(), std::string("--force"));
    const bool force = forced != args.end();
    args.erase(forced, args.end());
    mitcad::cli::offerForcedDesignWrites(force);
  }
  // A refusal of the guard is the exit status 6, other errors 1.
  const auto failed = [](const char* message) {
    const int status = fail(message);
    return mitcad::cli::designWriteRefused() ? 6 : status;
  };
  try {
    // MCP owns its workspace and must not configure the global library
    // resolver, whose cache can read or write outside that workspace.
    if (mode == "mcp") {
      return mitcad::cli::mcp(args);
    }
    // The approvals the MCP server reads, given by a person at a terminal
    // (mitcad#6100): this argument alone runs it, nothing of MCP does.
    if (mode == "ai-content") {
      return mitcad::cli::aiContent(args);
    }
    // Library parts (mitcad#64) are read from the cache of fetched
    // libraries: MITCAD_LIBRARIES_DIR, else the user's data folder.
    mitcad::configure_libraries("");
    if (mode == "info" || mode == "run") {
      return info_or_run(mode, args);
    }
    if (mode == "import") {
      return import(args);
    }
    if (mode == "import-f3d") {
      return import_f3d(args);
    }
    if (mode == "import-fcstd") {
      return import_fcstd(args);
    }
    if (mode == "import-ipt") {
      return import_ipt(args);
    }
    if (mode == "import-iam") {
      return import_iam(args);
    }
    if (mode == "import-ifc") {
      return import_ifc(args);
    }
    if (mode == "import-rvt") {
      return import_rvt(args);
    }
    if (mode == "import-solidcraft") {
      return import_solidcraft(args);
    }
    if (mode == "import-dwg") {
      return import_dwg(args);
    }
    if (mode == "import-3dm") {
      return import_3dm(args);
    }
    if (mode == "serp-test-file") {
      return mitcad::cli::serp_test_file(args);
    }
    if (mode == "import-sldprt") {
      return mitcad::cli::import_sldprt(args);
    }
    if (mode == "import-xt") {
      return mitcad::cli::import_xt(args);
    }
    if (mode == "import-par") {
      return mitcad::cli::import_par(args);
    }
    if (mode == "export") {
      return export_bodies(args);
    }
    if (mode == "export-sketch") {
      return export_sketch(args);
    }
    // The timeline as a script (mitcad#2245).
    if (mode == "export-script") {
      return export_script(args);
    }
    if (mode == "export-flat") {
      return export_flat(args);
    }
    if (mode == "export-drawing") {
      return mitcad::cli::export_drawing(args);
    }
    if (mode == "measure") {
      return measure(args);
    }
    if (mode == "compare-step") {
      return compare_step(args);
    }
    if (mode == "project") {
      return project(args);
    }
    if (mode == "convert") {
      // A .dxf file's drawing as a design (mitcad#4751), a .dwg file's too (mitcad#5229).
      if (args.size() > 1 && (mitcad::cli::is_dxf(args[1]) || mitcad::cli::is_dwg(args[1]))) {
        return mitcad::cli::convert_dxf(args);
      }
      // A design's drawing written as a DXF file (mitcad#4748).
      if (args.size() > 2 && mitcad::cli::is_dxf(args[2])) {
        return mitcad::cli::convert_to_dxf(args);
      }
      return convert(args);
    }
    // A drawing's sheets plotted to PDF or SVG (mitcad#4749).
    if (mode == "plot") {
      return mitcad::cli::plot(args);
    }
    if (mode == "history") {
      return history(args);
    }
    if (mode == "version") {
      return version(args);
    }
    if (mode == "diff") {
      return diff(args);
    }
    // Remote repositories (P12 remote).
    if (mode == "remote") {
      return remote(args);
    }
    if (mode == "fetch" || mode == "push") {
      return fetch_or_push(mode, args);
    }
    if (mode == "clone") {
      return clone(args);
    }
    if (mode == "sync") {
      return sync_project(args);
    }
    // Edit locks (mitcad#89).
    if (mode == "lock") {
      return lock(args);
    }
    // Component libraries and parts lists (mitcad#64, mitcad#63).
    if (mode == "library") {
      return mitcad::cli::library(args);
    }
    if (mode == "parts") {
      return mitcad::cli::parts(args, [](const std::string& path) { return open_document(path); });
    }
    // SSH servers' host keys (mitcad#89).
    if (mode == "host-keys") {
      return mitcad::cli::host_keys(args);
    }
    // The final render (mitcad#48).
    if (mode == "render") {
      return mitcad::cli::render(argc, argv, [](const std::string& path) { return open_part(path); });
    }
    // Live updates (mitcad#89).
    if (mode == "live") {
      return mitcad::cli::live(args);
    }
    // Display meshings compared face by face (mitcad#644).
    if (mode == "mesh-compare") {
      return mitcad::cli::mesh_compare(args, [](const std::string& path) { return open_part(path); });
    }
    if (mode == "simulate") {
      return simulate(args);
    }
    // MitCad Cloud projects (mitcad#1957).
    if (mode == "cloud") {
      return mitcad::cli::cloud(args);
    }
    // Export Drawing Pack without a window (mitcad#3493).
    if (mode == "pack") {
      return mitcad::cli::pack(args);
    }
  } catch (const rust::Error& error) {
    return failed(error.what());
  } catch (const std::exception& error) {
    return failed(error.what());
  }
  return usage("unknown command '" + mode + "'");
}

// The file of the UI tests' slow steps (MITCAD_TEST_SLOW_LOG, which
// tools/ui-test-lib.sh sets), or "" (MSVC deprecates getenv).
std::string slowStepLog() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  if (_dupenv_s(&value, &length, "MITCAD_TEST_SLOW_LOG") != 0 || value == nullptr) {
    return {};
  }
  std::string out(value);
  std::free(value);
  return out;
#else
  const char* value = std::getenv("MITCAD_TEST_SLOW_LOG");
  return value != nullptr ? value : "";
#endif
}

// A command that took over 1 s, for the UI tests' harness (mitcad#5740):
// with MITCAD_TEST_SLOW_LOG set, a line appended to that file,
// "mitcad-cli<TAB><command><TAB><seconds><TAB><command and arguments>", the
// arguments' paths as file names. The tests make their designs with
// mitcad-cli, and that time is outside the test driver's steps. Not the
// commands that serve until they are stopped (mcp, live, the cloud's test
// server) or wait for an answer (ai-content): their time is the test's, not
// a step's.
void noteSlowCommand(int argc, char* argv[], std::chrono::steady_clock::time_point started) {
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
  if (seconds <= 1.0 || argc < 2 || argv[1] == nullptr) {
    return;
  }
  const std::string command = argv[1];
  if (command == "mcp" || command == "live" || command == "ai-content" ||
      (command == "cloud" && argc > 2 && argv[2] != nullptr && std::string(argv[2]) == "test-server")) {
    return;
  }
  const std::string path = slowStepLog();
  if (path.empty()) {
    return;
  }
  std::string text;
  for (int i = 1; i < argc; ++i) {
    std::string arg = argv[i] != nullptr ? argv[i] : "";
    const std::size_t slash = arg.find_last_of("/\\");
    if (!arg.empty() && arg[0] != '-' && slash != std::string::npos && slash + 1 < arg.size()) {
      arg = arg.substr(slash + 1);
    }
    std::replace_if(arg.begin(), arg.end(), [](char c) { return c == '\t' || c == '\n' || c == '\r'; }, ' ');
    text += (text.empty() ? "" : " ") + arg;
  }
  if (text.size() > 200) {
    text = text.substr(0, 200) + "...";
  }
  std::string mode = command;
  std::replace_if(mode.begin(), mode.end(), [](char c) { return c == '\t' || c == '\n' || c == '\r'; }, ' ');
  char shown[32];
  std::snprintf(shown, sizeof shown, "%.1f", seconds);
  std::ofstream out(path, std::ios::app | std::ios::binary);
  out << "mitcad-cli\t" << mode << '\t' << shown << '\t' << text << '\n';
}

} // namespace

// For the commands in import.cpp.
int mitcad::cli::usage(const std::string& problem) { return ::usage(problem); }

int main(int argc, char* argv[]) {
#ifdef __linux__
  // Never dumped (docs/development.md, "Core dumps"), unless
  // MITCAD_CORE_DUMPS=1: an import that runs out of the memory a corpus
  // run gives it aborts, and WSL's crash capture (a pipe in core_pattern,
  // which RLIMIT_CORE does not stop) writes gigabytes for it and takes WSL
  // down.
  const char* dumps = std::getenv("MITCAD_CORE_DUMPS");
  if (dumps == nullptr || std::string(dumps) != "1") {
    prctl(PR_SET_DUMPABLE, 0, 0, 0, 0);
  }
#endif
  const auto started = std::chrono::steady_clock::now();
  // A trial package's identity (mitcad#5973) before anything reads the
  // version or a stored folder; a file that is not valid is said on stderr
  // and MitCad runs as the release it was built as.
  mitcad::loadTrialIdentity();
  if (!mitcad::trialIdentityProblem().isEmpty()) {
    std::cerr << "mitcad-cli: warning: the trial identity file is not valid and was ignored ("
              << mitcad::trialIdentityProblem().toStdString() << ")\n";
  }
  // --experimental before the command: the unfinished features too
  // (mitcad#7998), as the application takes it. Before any design is opened
  // and any agents' server starts; the commands read their arguments as
  // without it.
  if (argc > 1 && std::string(argv[1]) == "--experimental") {
    experimental = true;
    argv[1] = argv[0];
    ++argv;
    --argc;
  }
  mitcad::appinfo::unfinished_start(experimental);
  const int code = run(argc, argv);
  noteSlowCommand(argc, argv, started);
  return finish(code);
}

# SPDX-License-Identifier: MIT
# The rows of f3d.corpus_designs (f3d-designs.cmake), one file per design in
# tools/cli/f3d-designs/ (mitcad#4252): parallel branches that add or change
# designs then touch files of their own, not one shared list. The test reads
# the folder each time it runs (a new design is checked without a
# re-configure; the configure step reads it too, for the parts' timeouts,
# and runs again by itself when a row file is added or changed), and a row
# file that cannot be read fails its own design, named by its file; the
# other designs are still checked.
#
# A row file is `<id>.txt`, <id> the design's content id (the first 8 hex
# digits of its SHA-256), or `<id>-outside.txt`: the same content checked
# from its copy outside any reference folder, where `<id>.txt` with
# `reference folder: yes` checks the folder's copy (mitcad#4243; the row's
# id is then `<id>-outside`). Lines starting with `#` are comments (what the
# design is and what its items needed, with the tickets); the others are
# `<key>: <value>`, each key at most once:
#
#   parametric: <items>         the items that come in parametric (required)
#   file size: <bytes>          the design file's size (required; `stat -c %s`):
#                               the test reads only the files of its designs'
#                               sizes for their content ids (mitcad#7556)
#   inferred: <items>           items whose modelling inputs may be inferred
#                               from the history instead of read
#   time limit: <seconds>       the import takes no longer (seconds in a
#                               release build, SLOWER times that otherwise)
#   volume tolerance: <ratio>   every body stored in the file has a body in
#                               the import within this relative volume, and
#                               every body the file hides is hidden
#   retried: <items>            items that may be parametric after a retry
#                               on the file's exact state
#   replay matches: yes         the replay's own final bodies match those
#                               the file stores, face counts included (the
#                               report's `replay_result` "matching", not
#                               "differs"; mitcad#4313)
#   surface deviation: <mm>     every body stored in the file has a body in
#                               the import whose surface lies within this
#                               distance of the stored body's (the body
#                               comparison's largest distance between the
#                               surfaces, the report's `max_deviation`;
#                               mitcad#4677); without it, every distance
#                               the comparison measured is within the
#                               import's geometric tolerance (0.01 mm,
#                               mitcad#4794), so a row gives it only for a
#                               known difference beyond, its ticket named
#   surface deviation at least: <mm>
#                               the comparison finds that known difference:
#                               every stored body measured completely
#                               (every point of both sides, none left by
#                               the comparison's time; the report's
#                               `deviation_in_part` absent) and the largest
#                               of their distances at least this; given
#                               with a `surface deviation:` it does not
#                               exceed. The test's output gives each body's
#                               reading and each side's time (mitcad#4992)
#   face difference: <faces>    the final bodies' face counts differ from
#                               those of the bodies stored in the file by
#                               at most this many faces in all (the sum
#                               over the stored bodies; mitcad#4794): a
#                               known difference, its cause and ticket
#                               named in the row's comments; 0, the
#                               file's face counts, when left out. A body
#                               with fewer faces than the file's by no
#                               more than the file's splits and slivers
#                               (the report's `file_split_faces`,
#                               mitcad#4832) has the file's faces
#   reference folder: yes     the design is checked from its copy in a
#                               reference folder (`<design> vN.refs` beside
#                               the design it was made for), whose derives
#                               find that design there; other copies of the
#                               same content are not it (mitcad#4185)
#   out of the test: <why>      the design is not checked (one line on the
#                               test's output names it); the rest of the row
#                               stays for its return
#   check time: <seconds>       the design's known-good time in a bundle
#                               check (its child's wall time in a debug
#                               build beside the other tests; whole
#                               seconds; never raised to fit a slowed
#                               design): the designs are split into the
#                               ctests f3d.corpus_designs.1 to .N by it and
#                               each part's TIMEOUT comes from it
#                               (mitcad#4782); F3D_DESIGN_DEFAULT_SECONDS
#                               when left out. Measured again on 16.12.2026
#                               (mitcad#4837): the 75th percentile of the
#                               design's runs in the bundle checks of
#                               15.-16.12.2026, which check the final
#                               bodies too, the median where it has fewer
#                               than six (docs/development.md)
#   check memory: <MiB>         the design's known-good peak memory in a
#                               check (whole MiB, no unit; the largest of
#                               the 10.12.2026 checks, never a later, grown
#                               peak), given for a design whose
#                               import needs over 2 GiB: a part's children
#                               may commit twice its designs' largest
#                               (f3d-designs.cmake), as the test runner
#                               gives a corpus test with a history; a part
#                               without its own history yet would otherwise
#                               get 4 GiB, too little for them (mitcad#4782)
#   after the replay: <seconds> the design's time after its replay, from
#                               the trace's "comparing the final bodies"
#                               to its last time stamp (the comparison of
#                               the final bodies with the stored ones and
#                               the trace's cuts of those that differ), its
#                               target on an idle machine (whole seconds),
#                               and the trace says in words why
#                               each of its cuts that stopped or failed did
#                               (mitcad#5256; f3d_design_after_replay). A
#                               cut without words fails the design; a time
#                               over the figure (SLOWER times it under a
#                               time scale) is a note with where the time
#                               went, not a failure: the comparison's and
#                               the cuts' deadlines stretch with the
#                               machine's load on the wall clock (up to
#                               four times), so a loaded check is slower
#                               without anything in the import changing
#   diagnosis: <why>          the design is imported and checked as the
#                               others, but what the check finds does not
#                               fail the test: each problem is a line of its
#                               own, and each item that is not parametric or
#                               whose inputs were not read is named with its
#                               outcome, its report note and deviation and
#                               its trace lines (mitcad#5112: with no runs
#                               of single designs, a design whose causes are
#                               not yet known is diagnosed by the bundle
#                               check); not with `out of the test`
#   carried: <items>          items, each also named `parametric:`, whose
#                               results the replay carries on (mitcad#5252,
#                               the checks of the former f3d.sweep_carried,
#                               mitcad#2921): each is verified against the
#                               file's history, and no base feature of its
#                               component follows its feature before the
#                               next item's (the design is saved for it,
#                               f3d_design_carried_checks below)
#   body trace: <why>           where the final bodies differ from the
#                               stored ones, the check prints each body's
#                               measures and the import trace's lines that
#                               tell where each leaves its history state
#                               (mitcad#5255: with no runs of single
#                               designs, a known difference whose causes
#                               are being traced is measured by the bundle
#                               check; f3d_design_body_trace below). Not a
#                               failure, and the row's checks are as
#                               without it
#   deviation trace: yes        the import traces the replay's bodies after
#                               each modelling item against the item's
#                               history state
#                               (MITCAD_IMPORT_TRACE_DEVIATION), and the
#                               test prints those lines: for a design whose
#                               final bodies lie off the stored ones where
#                               no item's check flags a face (mitcad#4868);
#                               it makes the import slower. Then the first
#                               item more than 0.01 mm off its state, with
#                               its own part of the trace, its walked
#                               faces' conversions among it (mitcad#5202;
#                               departure_trace in f3d-designs.cmake)
#   departure fails: <items>    with `deviation trace: yes`: an item more
#                               than 0.01 mm off its history state fails
#                               the test, its departure lines printed
#                               (mitcad#5353: no item's bodies may depart
#                               past the import's tolerance); the bodies of
#                               <items> (item names as the trace gives
#                               them) are written while it runs
#                               (MITCAD_IMPORT_DUMP_ITEMS) and, when it
#                               fails, kept as `<WORK>/<id>.failed.dump/`
#                               and listed, to run them again on the file's
#                               own state
#   probe: <VAR>=<value>...     after the design's own run, the design is
#                               imported once more with these environment
#                               switches (space separated, each
#                               MITCAD_<NAME>=<value>, the value letters,
#                               digits and `_.-`, or a comma separated list
#                               of such, as the items of
#                               MITCAD_IMPORT_DUMP_ITEMS, mitcad#5600; a
#                               folder is a name in the build's tools/cli,
#                               the test's working folder), as a
#                               diagnosis: the
#                               probe fails nothing, its trace, report and
#                               output are kept as `<id>.probe.trace`,
#                               `.probe.json` and `.probe.txt`, and both runs'
#                               times are printed item by item: each item's
#                               outcome and seconds, its definitions
#                               evaluated ahead, its modelled threads'
#                               phases and its face copy's steps
#                               (mitcad#5261: what a switch of the import,
#                               such as the threads' whole faces, costs a
#                               design, read from the bundle check without
#                               a run of its own). The design counts twice
#                               its check time in the deal of the parts
#                               (its row's check time stays)
#   fallback: <items>           items known to come in as the file's
#                               stored bodies, each with its open ticket in
#                               the row's comments (mitcad#5689): they may
#                               fall back without failing the test, as no
#                               other item may, and none is named
#                               `parametric:` too. With `replay matches:
#                               yes` the replay is then "matching", or
#                               "replaced" by these items alone: the
#                               report's `replaced` names no item but them
#                               and no stored body brought in at the end
#                               (f3d_design_replaced_by_fallbacks), so the
#                               replay's own final bodies past them are
#                               the stored ones. One of them that comes in
#                               parametric is a note, to move it to
#                               `parametric:` in the row
#   broken in the design: <items>
#                               items broken in the source design itself
#                               (mitcad#5112), each with its cause in the
#                               row's comments: their profile no longer
#                               closes, and the file's result of them is
#                               from before the change that broke it, so
#                               there is nothing for the import to fix.
#                               They come in as `fallback:` items do (all
#                               said there holds for them), and one that
#                               falls back without the import's note saying
#                               it is broken in the design fails. None is
#                               named `parametric:` or `fallback:` too
#   accepted deviation: <mm> mm on the stored body of <faces> faces: <why>
#                               a known deviation of one stored body,
#                               accepted by the owner with its cause
#                               (mitcad#5907): the import measures that body
#                               (the stored body of <faces> faces) by its
#                               points alone up to <mm>, with no boolean
#                               differences and no trace's cut
#                               (MITCAD_IMPORT_ACCEPTED_DEVIATION=<faces>:<mm>),
#                               so it is taken as matching and keeps its
#                               time; the other bodies keep the import's
#                               0.01 mm. <mm> is above 0.01 and not above
#                               the row's `surface deviation:`, which it
#                               needs; <why> is the cause in words
#   check script: <file>.cmake  a script of tools/cli that checks more of
#                               this design's own run (mitcad#6053: a test
#                               of its own imported the design a second
#                               time for a few items). It runs once, as a
#                               child `cmake -P` with TEXT, REPORT and TRACE
#                               (the import's text, its JSON report and its
#                               standard error) and ID; what it prints is
#                               shown, and its failure fails the design
#                               (f3d_design_check_script)
#   check traces: <VAR>=<value>...
#                               with `check script:`, the trace switches the
#                               script reads, given to the design's own run
#                               (written as `probe:`'s; only switches that
#                               change no result)
#   check saved: yes            with `check script:`, the import also saves
#                               the design, and the script gets it as SAVED
#                               (`<id>.mitcad` beside the run's files)
#   own test: <why>             the design is checked by a ctest of its own,
#                               f3d.slow_designs.<id>, and is in no part of
#                               f3d.corpus_designs (mitcad#6060): a design
#                               whose import takes over about 60 s in a
#                               bundle check, which would hold its part
#                               over 100 s. The ctest has its line in
#                               tools/test-categories.tsv (twice-daily;
#                               cli.f3d_design_rows checks that the two
#                               agree) and runs in a bundle check whose
#                               branches change this row file. Its TIMEOUT
#                               comes from the row's check time
#                               (f3d_design_own_timeout)
#
# <items> are comma separated, no spaces: an item's name or its place on the
# timeline, `#<index>` (names a user gave items stay out of the rows,
# mitcad#719). Adding a design adds its row file, changing one edits it,
# removing one removes it; nothing else names the designs.
#
#   include(f3d-design-rows.cmake)
#   f3d_design_rows_read(<folder> [<id>])
#
# reads every row file of <folder> (or only <id>'s) and sets, in the
# caller's scope:
#
#   f3d_designs              the rows read, by id: `<id>|<parametric>|
#                            <inferred>|<time limit>|<volume tolerance>|
#                            <retried>|<replay matches>|<surface
#                            deviation>|<check time>|<face difference>|
#                            <diagnosis>` (empty fields for keys not
#                            given; `yes` for replay matches and for a
#                            diagnosis), and `|<surface deviation at
#                            least>` where the row gives it
#   f3d_file_sizes           `<id>:<bytes>` of every row in f3d_designs
#   f3d_check_memory         `<id>:<MiB>` of the rows with `check memory`
#   f3d_carried              `<id>:<items>` of the rows with `carried`
#   f3d_body_traced          the ids of the rows with `body trace`
#   f3d_after_replay_limits  `<id>:<seconds>` of the rows with `after the
#                            replay`
#   f3d_probes               `<id>:<switches>` of the rows with `probe`
#                            (f3d_design_parts counts these designs twice)
#   f3d_check_scripts        `<id>:<file>` of the rows with `check script`
#   f3d_check_traces         `<id>:<switches>` of the rows with `check
#                            traces`
#   f3d_check_saved          the ids of the rows with `check saved`
#   f3d_in_reference_folder  the ids with `reference folder: yes`
#   f3d_out_of_test          the ids with `out of the test`, not in
#                            f3d_designs
#   f3d_deviation_trace      the ids with `deviation trace: yes`
#   f3d_departure_fails      `<id>:<items>` of the rows with `departure
#                            fails`
#   f3d_fallbacks            `<id>:<items>` of the rows with `fallback`
#                            or `broken in the design` (both keys' items)
#   f3d_broken_in_design     `<id>:<items>` of the rows with `broken in the
#                            design`
#   f3d_accepted_deviations  `<id>:<faces>:<mm>` of the rows with
#                            `accepted deviation`
#   f3d_own_tests            the ids of the rows with `own test`
#   f3d_row_problems        one line per row file that cannot be read,
#                            naming the file (its design is in none of the
#                            lists above)
#
#   f3d_design_parts(<parts> <rows>...)
#
# deals the rows (as f3d_designs holds them) into <parts> parts of about the
# same time by their check times (mitcad#4782): the longest design first,
# each into the part with the least time so far (the lowest number on a
# tie; designs of the same time by their ids), then gives a part left empty
# or with one design the shortest design of the part with the most (while
# one has more than two). A design that f3d_probes names (the rows read
# last by f3d_design_rows_read, a row's `probe:`, mitcad#5261) counts twice
# its check time: it is imported twice. Sets, in the caller's scope, for k
# from 1 to <parts>:
#
#   f3d_part_<k>             the rows of part k
#   f3d_part_<k>_seconds     the sum of their check times
#   f3d_part_<k>_longest     the longest of their check times
#   f3d_part_<k>_timeout     the part's ctest TIMEOUT from them
#                            (f3d_design_part_timeout)
#
#   f3d_design_deal(<parts> <rows>...)
#
# what the configure step (each part's TIMEOUT) and each part's run (its own
# designs) both call, so that they deal alike: the rows less the designs in
# the lab queue of the corpus folders the environment names (never checked,
# so not dealt; mitcad#2739) and those with a ctest of their own
# (f3d_own_tests, as the rows read last left it; mitcad#6060), dealt by
# f3d_design_parts. Sets the same variables and f3d_queued_rows, the
# lab-queued rows left out.
#
#   f3d_design_shared_rows(<out> <rows>...)
#
# the rows the parts share: those that f3d_own_tests does not name.
#
#   f3d_design_row_seconds(<out> <row>)
#
# the seconds a row counts: its check time (F3D_DESIGN_DEFAULT_SECONDS when
# left out), twice that for a design that f3d_probes names.
#
#   f3d_design_own_timeout(<out> <row>)
#
# the ctest TIMEOUT of a design's own test (`own test:`, mitcad#6060).
#
#   f3d_design_folders(<out>)
#
# the folders MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP name, with the
# reported files' folders beside them (mitcad#1175).
#
#   f3d_design_files_find(FOLDERS <folder>... WANTED <id:bytes>...
#                         [REFERENCE <id>...])
#
# finds designs by their content ids under the folders, in the folders'
# order and each folder's files by name (mitcad#7556): only a file with the
# size of an entry not found yet is read for its id, and the search ends
# when every entry is found. The first copy is an entry's file, but an
# `<id>-outside` entry takes only a copy outside any reference folder
# (`*.refs`), and an entry that REFERENCE names only one inside one. Sets,
# in the caller's scope:
#
#   f3d_found                the entries found, in the order found
#   f3d_found_path_<id>      the file of each
#   f3d_files_hashed         the number of files read
#
#   f3d_design_body_checks(<report> <id> <surface deviation> <face difference>
#                          [<surface deviation at least>])
#
# checks a design's final bodies in its import report (the JSON of
# mitcad-cli import-f3d --report) against the bodies stored in the file, as
# the row's fields give them (mitcad#4794): every distance between their
# surfaces the comparison measured (`max_deviation`) within <surface
# deviation> mm, each stored body measured but one of over the comparison's
# 300 faces on either side left without a deviation (a note names it;
# mitcad#5252; such bodies are measured by their points where the row gives
# a surface deviation, mitcad#5240); with <surface deviation> empty,
# within the report's `geometric_tolerance` (0.01 mm), bodies not measured
# left out; and their face counts (`mitcad_faces` against `file_faces`)
# apart by at most <face difference> faces in all (empty: 0), a body with
# fewer faces than the file's by no more than its `file_split_faces` (the
# file's splits and slivers, mitcad#4832) not apart. Sets, in the
# caller's scope, f3d_body_problems (one line per failure, starting with
# <id>) and f3d_body_notes (a face difference smaller than the row's, to
# lower the row; with <surface deviation> given, the bodies too large to be
# measured and the largest distance measured within it; not failures).
# With <surface deviation at least>, every stored body measured completely
# (no `deviation_in_part`) and the largest `max_deviation` at least that,
# and a note per body of its reading and each side's points and time
# (`deviation_sides`; mitcad#4992).
#
#   f3d_design_carried_checks(<report> <saved> <id> <items>)
#
# checks the items of a row's `carried:` (comma separated; mitcad#5252, the
# checks of the former f3d.sweep_carried, mitcad#2921) in a design's import
# report (<report>, its JSON text) and the design the import saved (<saved>,
# the path of mitcad-cli import-f3d --save's file): each item must be in the
# report and, where it is parametric (the row's `parametric:` names it, and
# that check fails it otherwise), verified against the file's history and
# followed by no base feature of its component between its first feature
# and the first feature of the next item that has one (a base feature there
# brought the bodies to the file's state: the replay did not carry the
# item's result on). A base feature that the report's warnings name as
# bringing the bodies to the file's state before that next item is the
# next item's start, not this item's: a note. Sets, in the caller's scope,
# f3d_carried_problems (one line per failure, starting with <id>) and
# f3d_carried_notes.
#
#   f3d_design_body_trace(<report> <trace> <id>)
#
# for a row's `body trace:` (mitcad#5255): the lines that tell where a
# design's final bodies leave the file's history states, from its import
# report (<report>, its JSON text) and its import trace (<trace>, the text
# of MITCAD_IMPORT_TRACE's output). Where the report's `replay_result` is
# `matching`, one line says the bodies are the stored ones. Otherwise a line
# per stored body (the replay's body, both face counts, the relative volume
# difference, the largest surface distance or why it was not measured),
# then the trace's lines of these kinds, in the trace's order, each item's
# line (`item <n>: <name>`, counted from 1) before the first of its own:
# an item's face counts against its state's, the faces only in the replay
# or only in the state, the measures where they are not the state's
# (at most F3D_BODY_TRACE_MEASURES of these, as nearly every item has one),
# the faces on one surface the join left apart or refused, with their
# pieces, and the final comparison's (`comparing`, the material only in
# the replay or the file). At most F3D_BODY_TRACE_LINES trace lines, each
# cut at 600 characters, the rest counted; the trace's brackets and
# semicolons shown as parentheses and commas (a CMake list would split or
# join lines at them). Sets f3d_body_trace_lines in the caller's scope,
# each line starting with <id>.
#
#   f3d_design_files_table(<out> <table> MEMORY <id:MiB>... ROWS <rows>...)
#
# the table of the designs' expected times and peaks that the parallel run
# reads (MITCAD_CORPUS_FILES: a line each, the id, seconds and peak bytes,
# tab-separated; mitcad#4837): <table>, the test runner's from the
# designs' last runs (empty without one), and for each of <rows> not in it
# a line from its row: its `check time:` (F3D_DESIGN_DEFAULT_SECONDS when
# left out) and its `check memory:` from the MEMORY entries (as
# f3d_check_memory holds them), else F3D_DESIGN_DEFAULT_PEAK_MIB, as a
# design without that key stays under 2 GiB. The runner starts the longest
# first by it and holds a child beside others back only while the memory
# available does not exceed its reserve by the child's expected peak: with
# no table every child was expected at the limit per child (4 GiB or more
# here), and on the cluster's nodes, with 2 to 5 GiB available beside their
# 2 GiB reserve, a part's designs ran one after another and the part past
# its TIMEOUT, which then counted two at once.
#
#   f3d_design_after_replay(<trace> <id> <limit>)
#
# reads a design's import trace (<trace>, the file of its MITCAD_IMPORT_TRACE
# lines) for its time after the replay (mitcad#5256): from the time stamp of
# its last "comparing the final bodies" (a try given up and run again
# starts it anew) to the trace's last time stamp. In that time the final
# bodies are compared with the stored ones (each body's "compared in"
# line, its points' time on its "deviation of" line) and the trace cuts
# the bodies that differ (mitcad#4793; their lines "material only in the
# replay ..."). Sets, in the caller's scope:
#
#   f3d_after_replay           the seconds after the replay (two decimals),
#                              empty when the trace compares no final bodies
#   f3d_after_replay_shown     where that time went, in words: the
#                              comparisons' time with the slowest two bodies
#                              (the stored body, the replay's, their faces,
#                              its points' time each way and the rest: the
#                              volumes and the boolean differences), the
#                              rest with the bodies the trace cut and the
#                              cuts that stopped or failed with their words
#   f3d_after_replay_problems  one line per failure, starting with <id>: a
#                              cut that stopped or failed without saying
#                              why in words
#   f3d_after_replay_notes     with <limit> (the row's figure in seconds;
#                              empty: none), one line, starting with <id>,
#                              when the time after the replay is over it
#                              (with where the time went) or not known; a
#                              note, not a failure (the time follows the
#                              machine's load)
#
#   f3d_design_replaced_by_fallbacks(<report> <fallen>)
#
# for a row's `fallback:` (mitcad#5689): whether a design's replay (its
# import report, <report>, the JSON text) is "replaced" by the items of
# <fallen> alone (a list of `#<index>`, the row's fallback items that fell
# back): the report's `replaced` names fallbacks, each of them in <fallen>,
# and nothing else but the first deviation (no stored body or surface body
# brought in at the end, none taken out, no item the import was cut short
# at). Sets f3d_replaced_by_fallbacks (TRUE or FALSE) in the caller's
# scope.
#
#   f3d_design_broken_note(<out> <note>)
#
# for a row's `broken in the design:` (mitcad#5112): whether the report's
# note of an item says that it is broken in the design itself (`OPENED` in
# core/import-replay/src/stale_profiles.rs). Sets <out> (TRUE or FALSE).

include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")

# One row file: sets f3d_row_id, f3d_row, f3d_row_reference, f3d_row_out,
# f3d_row_memory, f3d_row_size, f3d_row_carried, f3d_row_body_trace, f3d_row_trace, f3d_row_departure,
# f3d_row_fallback (with the broken items), f3d_row_broken,
# f3d_row_accepted (`<faces>:<mm>`), f3d_row_own and f3d_row_problem in the
# caller's scope.
function(f3d_design_row_read path shown)
  set(f3d_row_id "" PARENT_SCOPE)
  set(f3d_row "" PARENT_SCOPE)
  set(f3d_row_carried "" PARENT_SCOPE)
  set(f3d_row_fallback "" PARENT_SCOPE)
  set(f3d_row_broken "" PARENT_SCOPE)
  set(f3d_row_body_trace FALSE PARENT_SCOPE)
  set(f3d_row_reference FALSE PARENT_SCOPE)
  set(f3d_row_out FALSE PARENT_SCOPE)
  set(f3d_row_memory "" PARENT_SCOPE)
  set(f3d_row_size "" PARENT_SCOPE)
  set(f3d_row_trace FALSE PARENT_SCOPE)
  set(f3d_row_after_replay "" PARENT_SCOPE)
  set(f3d_row_probe "" PARENT_SCOPE)
  set(f3d_row_departure "" PARENT_SCOPE)
  set(f3d_row_accepted "" PARENT_SCOPE)
  set(f3d_row_script "" PARENT_SCOPE)
  set(f3d_row_script_traces "" PARENT_SCOPE)
  set(f3d_row_script_saved FALSE PARENT_SCOPE)
  set(f3d_row_own FALSE PARENT_SCOPE)
  set(f3d_row_problem "" PARENT_SCOPE)
  set(hex "[0-9a-f]")
  get_filename_component(name "${path}" NAME)
  if(IS_DIRECTORY "${path}" OR NOT name MATCHES "^(${hex}${hex}${hex}${hex}${hex}${hex}${hex}${hex}(-outside)?)\\.txt$")
    set(f3d_row_problem "${shown}: not a row file (a row file is named by its design's content id, 8 hex digits, and .txt, or -outside.txt)"
        PARENT_SCOPE)
    return()
  endif()
  set(id "${CMAKE_MATCH_1}")
  if(NOT EXISTS "${path}")
    set(f3d_row_problem "${shown}: no such row file" PARENT_SCOPE)
    return()
  endif()
  file(READ "${path}" text)
  # Semicolons, brackets and backslashes would split or join the lines of a
  # CMake list; no value holds them (a comment may).
  string(REPLACE "\r" "" text "${text}")
  string(REPLACE "\\" "<backslash>" text "${text}")
  string(REPLACE ";" "<semicolon>" text "${text}")
  string(REPLACE "[" "<bracket>" text "${text}")
  string(REPLACE "]" "<bracket>" text "${text}")
  string(REPLACE "\n" ";" lines "${text}")
  set(items_pattern "^[^ \t,|<]+(,[^ \t,|<]+)*$")
  set(seen "")
  set(number 0)
  foreach(key IN ITEMS parametric inferred limit volumes retried reference out replay deviation seconds memory faces
                       diagnosis carried body trace probe departure least fallback broken own)
    set(value_${key} "")
  endforeach()
  set(value_after "")
  set(value_size "")
  set(value_accepted_mm "")
  set(value_accepted_faces "")
  set(value_script "")
  set(value_script_traces "")
  set(value_script_saved FALSE)
  foreach(line IN LISTS lines)
    math(EXPR number "${number} + 1")
    if(line MATCHES "^[ \t]*(#|$)")
      continue()
    endif()
    set(at "${shown} line ${number}")
    if(NOT line MATCHES "^([a-z][a-z ]*[a-z]):(.*)$")
      set(f3d_row_problem "${at}: neither a comment (# ...) nor a key and its value (<key>: <value>)" PARENT_SCOPE)
      return()
    endif()
    set(key "${CMAKE_MATCH_1}")
    string(STRIP "${CMAKE_MATCH_2}" value)
    list(FIND seen "${key}" twice)
    if(twice GREATER -1)
      set(f3d_row_problem "${at}: \"${key}\" a second time" PARENT_SCOPE)
      return()
    endif()
    list(APPEND seen "${key}")
    if(key STREQUAL "parametric" OR key STREQUAL "inferred" OR key STREQUAL "retried" OR key STREQUAL "carried"
       OR key STREQUAL "fallback")
      if(NOT value MATCHES "${items_pattern}")
        set(f3d_row_problem "${at}: \"${key}\" is not a list of items separated by commas without spaces"
            PARENT_SCOPE)
        return()
      endif()
      set(value_${key} "${value}")
    elseif(key STREQUAL "broken in the design")
      if(NOT value MATCHES "${items_pattern}")
        set(f3d_row_problem "${at}: \"${key}\" is not a list of items separated by commas without spaces"
            PARENT_SCOPE)
        return()
      endif()
      set(value_broken "${value}")
    elseif(key STREQUAL "time limit")
      if(NOT value MATCHES "^[1-9][0-9]*$")
        set(f3d_row_problem "${at}: \"time limit\" is not a whole number of seconds" PARENT_SCOPE)
        return()
      endif()
      set(value_limit "${value}")
    elseif(key STREQUAL "volume tolerance")
      if(NOT value MATCHES "^[0-9]+(\\.[0-9]+)?([eE]-?[0-9]+)?$")
        set(f3d_row_problem "${at}: \"volume tolerance\" is not a number (such as 1e-6)" PARENT_SCOPE)
        return()
      endif()
      set(value_volumes "${value}")
    elseif(key STREQUAL "reference folder")
      if(NOT value STREQUAL "yes")
        set(f3d_row_problem "${at}: \"reference folder\" is \"yes\" or left out" PARENT_SCOPE)
        return()
      endif()
      set(value_reference TRUE)
    elseif(key STREQUAL "replay matches")
      if(NOT value STREQUAL "yes")
        set(f3d_row_problem "${at}: \"replay matches\" is \"yes\" or left out" PARENT_SCOPE)
        return()
      endif()
      set(value_replay "yes")
    elseif(key STREQUAL "surface deviation")
      if(NOT value MATCHES "^[0-9]+(\\.[0-9]+)?([eE]-?[0-9]+)?$")
        set(f3d_row_problem "${at}: \"surface deviation\" is not a number of millimetres (such as 0.01)"
            PARENT_SCOPE)
        return()
      endif()
      set(value_deviation "${value}")
    elseif(key STREQUAL "surface deviation at least")
      if(NOT value MATCHES "^[0-9]+(\\.[0-9]+)?([eE]-?[0-9]+)?$")
        set(f3d_row_problem "${at}: \"surface deviation at least\" is not a number of millimetres (such as 0.05)"
            PARENT_SCOPE)
        return()
      endif()
      set(value_least "${value}")
    elseif(key STREQUAL "check time")
      if(NOT value MATCHES "^[1-9][0-9]?[0-9]?[0-9]?[0-9]?[0-9]?$")
        set(f3d_row_problem "${at}: \"check time\" is not a whole number of seconds (1 to 999999)" PARENT_SCOPE)
        return()
      endif()
      set(value_seconds "${value}")
    elseif(key STREQUAL "file size")
      if(NOT value MATCHES "^[1-9][0-9]*$")
        set(f3d_row_problem "${at}: \"file size\" is not a whole number of bytes" PARENT_SCOPE)
        return()
      endif()
      set(value_size "${value}")
    elseif(key STREQUAL "check memory")
      if(NOT value MATCHES "^[1-9][0-9]?[0-9]?[0-9]?[0-9]?[0-9]?$")
        set(f3d_row_problem "${at}: \"check memory\" is not a whole number of MiB (1 to 999999)" PARENT_SCOPE)
        return()
      endif()
      set(value_memory "${value}")
    elseif(key STREQUAL "face difference")
      if(NOT value MATCHES "^(0|[1-9][0-9]?[0-9]?[0-9]?[0-9]?[0-9]?)$")
        set(f3d_row_problem "${at}: \"face difference\" is not a whole number of faces (0 to 999999)" PARENT_SCOPE)
        return()
      endif()
      set(value_faces "${value}")
    elseif(key STREQUAL "out of the test")
      if(value STREQUAL "")
        set(f3d_row_problem "${at}: \"out of the test\" says why" PARENT_SCOPE)
        return()
      endif()
      set(value_out TRUE)
    elseif(key STREQUAL "diagnosis")
      if(value STREQUAL "")
        set(f3d_row_problem "${at}: \"diagnosis\" says why" PARENT_SCOPE)
        return()
      endif()
      set(value_diagnosis "yes")
    elseif(key STREQUAL "body trace")
      if(value STREQUAL "")
        set(f3d_row_problem "${at}: \"body trace\" says why" PARENT_SCOPE)
        return()
      endif()
      set(value_body TRUE)
    elseif(key STREQUAL "deviation trace")
      if(NOT value STREQUAL "yes")
        set(f3d_row_problem "${at}: \"deviation trace\" is \"yes\" or left out" PARENT_SCOPE)
        return()
      endif()
      set(value_trace TRUE)
    elseif(key STREQUAL "after the replay")
      if(NOT value MATCHES "^[1-9][0-9]?[0-9]?[0-9]?$")
        set(f3d_row_problem "${at}: \"after the replay\" is not a whole number of seconds (1 to 9999)" PARENT_SCOPE)
        return()
      endif()
      set(value_after "${value}")
    elseif(key STREQUAL "probe")
      # (Only the import's own switches, MITCAD_<NAME>=<value>, mitcad#5261;
      # a value may list items, comma separated, mitcad#5600.)
      set(switch "MITCAD_[A-Z0-9_]+=[A-Za-z0-9_.,-]*")
      if(NOT value MATCHES "^${switch}( ${switch})*$")
        set(f3d_row_problem
            "${at}: \"probe\" is not a list of switches MITCAD_<NAME>=<value> separated by single spaces" PARENT_SCOPE)
        return()
      endif()
      set(value_probe "${value}")
    elseif(key STREQUAL "check script")
      # (A script of tools/cli, by its name, mitcad#6053.)
      if(NOT value MATCHES "^[a-z0-9][a-z0-9-]*\\.cmake$")
        set(f3d_row_problem "${at}: \"check script\" is not the name of a .cmake script in tools/cli" PARENT_SCOPE)
        return()
      endif()
      if(NOT EXISTS "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/${value}")
        set(f3d_row_problem "${at}: there is no script ${value} in tools/cli" PARENT_SCOPE)
        return()
      endif()
      set(value_script "${value}")
    elseif(key STREQUAL "check traces")
      set(switch "MITCAD_[A-Z0-9_]+=[A-Za-z0-9_.,-]*")
      if(NOT value MATCHES "^${switch}( ${switch})*$")
        set(f3d_row_problem
            "${at}: \"check traces\" is not a list of switches MITCAD_<NAME>=<value> separated by single spaces"
            PARENT_SCOPE)
        return()
      endif()
      set(value_script_traces "${value}")
    elseif(key STREQUAL "check saved")
      if(NOT value STREQUAL "yes")
        set(f3d_row_problem "${at}: \"check saved\" is \"yes\" or left out" PARENT_SCOPE)
        return()
      endif()
      set(value_script_saved TRUE)
    elseif(key STREQUAL "departure fails")
      if(NOT value MATCHES "${items_pattern}")
        set(f3d_row_problem "${at}: \"departure fails\" is not a list of items separated by commas without spaces"
            PARENT_SCOPE)
        return()
      endif()
      set(value_departure "${value}")
    elseif(key STREQUAL "own test")
      if(value STREQUAL "")
        set(f3d_row_problem "${at}: \"own test\" says why" PARENT_SCOPE)
        return()
      endif()
      set(value_own TRUE)
    elseif(key STREQUAL "accepted deviation")
      # (One stored body's known deviation, mitcad#5907.)
      if(NOT value MATCHES "^([0-9]+\\.[0-9]+) mm on the stored body of ([1-9][0-9]*) faces: (.*[^ ].*)$")
        set(f3d_row_problem
            "${at}: \"accepted deviation\" is not \"<mm> mm on the stored body of <faces> faces: <why>\" (such as 0.025 mm on the stored body of 229 faces: and its cause)"
            PARENT_SCOPE)
        return()
      endif()
      set(value_accepted_mm "${CMAKE_MATCH_1}")
      set(value_accepted_faces "${CMAKE_MATCH_2}")
      if(NOT value_accepted_mm GREATER 0.01)
        set(f3d_row_problem
            "${at}: \"accepted deviation\" (${value_accepted_mm} mm) is not above the import's 0.01 mm" PARENT_SCOPE)
        return()
      endif()
    else()
      set(f3d_row_problem "${at}: unknown key \"${key}\" (f3d-design-rows.cmake lists the keys)" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  if(value_parametric STREQUAL "")
    set(f3d_row_problem "${shown}: no \"parametric\" line" PARENT_SCOPE)
    return()
  endif()
  if(value_reference AND id MATCHES "-outside$")
    set(f3d_row_problem "${shown}: \"reference folder\" in the row of a copy outside any reference folder"
        PARENT_SCOPE)
    return()
  endif()
  if(NOT value_departure STREQUAL "" AND NOT value_trace)
    set(f3d_row_problem "${shown}: \"departure fails\" without \"deviation trace: yes\" (the departure is read from it)"
        PARENT_SCOPE)
    return()
  endif()
  if(NOT value_script_traces STREQUAL "" AND value_script STREQUAL "")
    set(f3d_row_problem "${shown}: \"check traces\" without a \"check script\" that reads them" PARENT_SCOPE)
    return()
  endif()
  if(value_script_saved AND value_script STREQUAL "")
    set(f3d_row_problem "${shown}: \"check saved\" without a \"check script\" that reads the design" PARENT_SCOPE)
    return()
  endif()
  if(value_diagnosis AND value_out)
    set(f3d_row_problem "${shown}: \"diagnosis\" and \"out of the test\" together (a diagnosed design is imported)"
        PARENT_SCOPE)
    return()
  endif()
  if(NOT value_least STREQUAL "")
    if(value_deviation STREQUAL "")
      set(f3d_row_problem "${shown}: \"surface deviation at least\" without a \"surface deviation\"" PARENT_SCOPE)
      return()
    endif()
    if(value_least GREATER value_deviation)
      set(f3d_row_problem
          "${shown}: \"surface deviation at least\" (${value_least}) above the \"surface deviation\" (${value_deviation})"
          PARENT_SCOPE)
      return()
    endif()
  endif()
  # An accepted deviation is held by the row's surface deviation
  # (mitcad#5907): the body is still measured, within both.
  if(NOT value_accepted_mm STREQUAL "")
    if(value_deviation STREQUAL "")
      set(f3d_row_problem "${shown}: \"accepted deviation\" without a \"surface deviation\"" PARENT_SCOPE)
      return()
    endif()
    if(value_accepted_mm GREATER value_deviation)
      set(f3d_row_problem
          "${shown}: \"accepted deviation\" (${value_accepted_mm} mm) above the \"surface deviation\" (${value_deviation})"
          PARENT_SCOPE)
      return()
    endif()
    set(f3d_row_accepted "${value_accepted_faces}:${value_accepted_mm}" PARENT_SCOPE)
  endif()
  # Each carried item is one the row names parametric, written alike
  # (mitcad#5252): the carried check looks only at parametric items.
  string(REPLACE "," ";" parametric_items "${value_parametric}")
  string(REPLACE "," ";" carried_items "${value_carried}")
  foreach(item IN LISTS carried_items)
    list(FIND parametric_items "${item}" named)
    if(named EQUAL -1)
      set(f3d_row_problem "${shown}: \"carried\" names ${item}, which \"parametric\" does not name" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  set(f3d_row_carried "${value_carried}" PARENT_SCOPE)
  # A fallback item is not named parametric too (mitcad#5689): an item is
  # held to one outcome.
  string(REPLACE "," ";" fallback_items "${value_fallback}")
  foreach(item IN LISTS fallback_items)
    list(FIND parametric_items "${item}" named)
    if(named GREATER -1)
      set(f3d_row_problem "${shown}: \"fallback\" names ${item}, which \"parametric\" names too" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  # Nor is an item broken in the design itself (mitcad#5112), which falls
  # back as they do.
  string(REPLACE "," ";" broken_items "${value_broken}")
  foreach(item IN LISTS broken_items)
    foreach(other IN ITEMS parametric fallback)
      list(FIND ${other}_items "${item}" named)
      if(named GREATER -1)
        set(f3d_row_problem "${shown}: \"broken in the design\" names ${item}, which \"${other}\" names too" PARENT_SCOPE)
        return()
      endif()
    endforeach()
  endforeach()
  # (Last, so that a row's other problem is named before it.)
  if(value_size STREQUAL "")
    set(f3d_row_problem "${shown}: no \"file size\" line (the design file's size in bytes, by which the test finds it)"
        PARENT_SCOPE)
    return()
  endif()
  set(f3d_row_size "${value_size}" PARENT_SCOPE)
  set(f3d_row_broken "${value_broken}" PARENT_SCOPE)
  list(APPEND fallback_items ${broken_items})
  string(REPLACE ";" "," value_fallback "${fallback_items}")
  set(f3d_row_fallback "${value_fallback}" PARENT_SCOPE)
  if(value_body)
    set(f3d_row_body_trace TRUE PARENT_SCOPE)
  endif()
  set(f3d_row_probe "${value_probe}" PARENT_SCOPE)
  set(f3d_row_script "${value_script}" PARENT_SCOPE)
  set(f3d_row_script_traces "${value_script_traces}" PARENT_SCOPE)
  if(value_script_saved)
    set(f3d_row_script_saved TRUE PARENT_SCOPE)
  endif()
  set(f3d_row_id "${id}" PARENT_SCOPE)
  set(row
      "${id}|${value_parametric}|${value_inferred}|${value_limit}|${value_volumes}|${value_retried}|${value_replay}|${value_deviation}|${value_seconds}|${value_faces}|${value_diagnosis}")
  # (The twelfth field only where the row gives it: the rows without it
  # stay as they were.)
  if(NOT value_least STREQUAL "")
    string(APPEND row "|${value_least}")
  endif()
  set(f3d_row "${row}" PARENT_SCOPE)
  if(value_reference)
    set(f3d_row_reference TRUE PARENT_SCOPE)
  endif()
  set(f3d_row_memory "${value_memory}" PARENT_SCOPE)
  set(f3d_row_after_replay "${value_after}" PARENT_SCOPE)
  if(value_out)
    set(f3d_row_out TRUE PARENT_SCOPE)
  endif()
  if(value_trace)
    set(f3d_row_trace TRUE PARENT_SCOPE)
  endif()
  if(value_own)
    set(f3d_row_own TRUE PARENT_SCOPE)
  endif()
  set(f3d_row_departure "${value_departure}" PARENT_SCOPE)
endfunction()

function(f3d_design_rows_read folder)
  set(designs "")
  set(sizes "")
  set(memory "")
  set(carried "")
  set(body_traced "")
  set(after_limits "")
  set(probes "")
  set(reference "")
  set(out "")
  set(trace "")
  set(departure "")
  set(fallbacks "")
  set(broken "")
  set(accepted "")
  set(scripts "")
  set(script_traces "")
  set(script_saved "")
  set(own "")
  set(problems "")
  get_filename_component(folder_name "${folder}" NAME)
  if(ARGC GREATER 1)
    set(paths "${folder}/${ARGV1}.txt")
  elseif(IS_DIRECTORY "${folder}")
    file(GLOB paths LIST_DIRECTORIES true "${folder}/*")
    list(SORT paths)
  else()
    set(paths "")
    list(APPEND problems "${folder}: no folder of row files")
  endif()
  foreach(path IN LISTS paths)
    get_filename_component(name "${path}" NAME)
    f3d_design_row_read("${path}" "${folder_name}/${name}")
    if(NOT f3d_row_problem STREQUAL "")
      list(APPEND problems "${f3d_row_problem}")
    elseif(f3d_row_out)
      list(APPEND out "${f3d_row_id}")
    else()
      list(APPEND designs "${f3d_row}")
      list(APPEND sizes "${f3d_row_id}:${f3d_row_size}")
      if(f3d_row_reference)
        list(APPEND reference "${f3d_row_id}")
      endif()
      if(NOT f3d_row_memory STREQUAL "")
        list(APPEND memory "${f3d_row_id}:${f3d_row_memory}")
      endif()
      if(NOT f3d_row_carried STREQUAL "")
        list(APPEND carried "${f3d_row_id}:${f3d_row_carried}")
      endif()
      if(f3d_row_body_trace)
        list(APPEND body_traced "${f3d_row_id}")
      endif()
      if(f3d_row_trace)
        list(APPEND trace "${f3d_row_id}")
      endif()
      if(NOT f3d_row_after_replay STREQUAL "")
        list(APPEND after_limits "${f3d_row_id}:${f3d_row_after_replay}")
      endif()
      if(NOT f3d_row_probe STREQUAL "")
        list(APPEND probes "${f3d_row_id}:${f3d_row_probe}")
      endif()
      if(NOT f3d_row_departure STREQUAL "")
        list(APPEND departure "${f3d_row_id}:${f3d_row_departure}")
      endif()
      if(NOT f3d_row_fallback STREQUAL "")
        list(APPEND fallbacks "${f3d_row_id}:${f3d_row_fallback}")
      endif()
      if(NOT f3d_row_broken STREQUAL "")
        list(APPEND broken "${f3d_row_id}:${f3d_row_broken}")
      endif()
      if(NOT f3d_row_accepted STREQUAL "")
        list(APPEND accepted "${f3d_row_id}:${f3d_row_accepted}")
      endif()
      if(NOT f3d_row_script STREQUAL "")
        list(APPEND scripts "${f3d_row_id}:${f3d_row_script}")
      endif()
      if(NOT f3d_row_script_traces STREQUAL "")
        list(APPEND script_traces "${f3d_row_id}:${f3d_row_script_traces}")
      endif()
      if(f3d_row_script_saved)
        list(APPEND script_saved "${f3d_row_id}")
      endif()
      if(f3d_row_own)
        list(APPEND own "${f3d_row_id}")
      endif()
    endif()
  endforeach()
  set(f3d_accepted_deviations "${accepted}" PARENT_SCOPE)
  set(f3d_check_scripts "${scripts}" PARENT_SCOPE)
  set(f3d_check_traces "${script_traces}" PARENT_SCOPE)
  set(f3d_check_saved "${script_saved}" PARENT_SCOPE)
  set(f3d_own_tests "${own}" PARENT_SCOPE)
  set(f3d_fallbacks "${fallbacks}" PARENT_SCOPE)
  set(f3d_broken_in_design "${broken}" PARENT_SCOPE)
  set(f3d_probes "${probes}" PARENT_SCOPE)
  set(f3d_file_sizes "${sizes}" PARENT_SCOPE)
  set(f3d_check_memory "${memory}" PARENT_SCOPE)
  set(f3d_carried "${carried}" PARENT_SCOPE)
  set(f3d_body_traced "${body_traced}" PARENT_SCOPE)
  set(f3d_after_replay_limits "${after_limits}" PARENT_SCOPE)
  set(f3d_designs "${designs}" PARENT_SCOPE)
  set(f3d_in_reference_folder "${reference}" PARENT_SCOPE)
  set(f3d_out_of_test "${out}" PARENT_SCOPE)
  set(f3d_deviation_trace "${trace}" PARENT_SCOPE)
  set(f3d_departure_fails "${departure}" PARENT_SCOPE)
  set(f3d_row_problems "${problems}" PARENT_SCOPE)
endfunction()

# Runs a row's `check script:` (mitcad#6053) on the design's own run in
# `work`: `script` of tools/cli as a child `cmake -P` with TEXT, REPORT and
# TRACE, the run's files, and ID. Sets f3d_script_out to what it printed
# and f3d_script_problem to the design's problem on one line, empty where
# it passed.
function(f3d_design_check_script id script work)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" "-DID=${id}" "-DTEXT=${work}/${id}.txt" "-DREPORT=${work}/${id}.json"
            "-DTRACE=${work}/${id}.trace" "-DSAVED=${work}/${id}.mitcad" -P "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  string(STRIP "${out}" out)
  set(problem "")
  if(NOT status EQUAL 0)
    set(problem "${id}: ${script} failed on its import (its lines above)")
  endif()
  set(f3d_script_out "${out}" PARENT_SCOPE)
  set(f3d_script_problem "${problem}" PARENT_SCOPE)
endfunction()

# The check time of a design whose row gives none (a design added without
# it): about that of a middling design.
set(F3D_DESIGN_DEFAULT_SECONDS 30)

function(f3d_design_row_seconds out row)
  string(REPLACE "|" ";" fields "${row}")
  list(GET fields 0 id)
  list(LENGTH fields field_count)
  set(seconds "")
  if(field_count GREATER 8)
    list(GET fields 8 seconds)
  endif()
  if(seconds STREQUAL "")
    set(seconds ${F3D_DESIGN_DEFAULT_SECONDS})
  endif()
  # A design with a probe (its row's `probe:`, as the caller's
  # f3d_design_rows_read left f3d_probes) is imported twice (mitcad#5261).
  foreach(entry IN LISTS f3d_probes)
    if(entry MATCHES "^([^:]+):" AND CMAKE_MATCH_1 STREQUAL id)
      math(EXPR seconds "2 * ${seconds}")
    endif()
  endforeach()
  set(${out} ${seconds} PARENT_SCOPE)
endfunction()

function(f3d_design_shared_rows out)
  set(shared "")
  foreach(row IN LISTS ARGN)
    string(REGEX REPLACE "\\|.*" "" id "${row}")
    list(FIND f3d_own_tests "${id}" at)
    if(at EQUAL -1)
      list(APPEND shared "${row}")
    endif()
  endforeach()
  set(${out} "${shared}" PARENT_SCOPE)
endfunction()

function(f3d_design_parts parts)
  if(NOT parts MATCHES "^[1-9][0-9]*$")
    message(FATAL_ERROR "f3d_design_parts: the parts are a whole number from 1, not \"${parts}\"")
  endif()
  # Sort keys: 2000000 less the seconds (seven digits for 1 to 999999 s, so
  # that the longest sorts first as text), then the id.
  set(keys "")
  foreach(row IN LISTS ARGN)
    string(REPLACE "|" ";" fields "${row}")
    list(GET fields 0 id)
    f3d_design_row_seconds(seconds "${row}")
    set(row_${id} "${row}")
    set(seconds_${id} ${seconds})
    math(EXPR inverted "2000000 - ${seconds}")
    list(APPEND keys "${inverted} ${id}")
  endforeach()
  list(SORT keys)
  foreach(k RANGE 1 ${parts})
    set(load_${k} 0)
    set(longest_${k} 0)
    set(part_${k} "")
  endforeach()
  foreach(key IN LISTS keys)
    string(REGEX REPLACE "^[0-9]+ " "" id "${key}")
    set(best 1)
    foreach(k RANGE 1 ${parts})
      if(load_${k} LESS load_${best})
        set(best ${k})
      endif()
    endforeach()
    math(EXPR load_${best} "${load_${best}} + ${seconds_${id}}")
    if(seconds_${id} GREATER longest_${best})
      set(longest_${best} ${seconds_${id}})
    endif()
    list(APPEND part_${best} "${row_${id}}")
  endforeach()
  # No part empty or with a single design while another has more than two:
  # such a part takes the shortest design of the part with the most designs
  # (the lowest number on a tie; a part's rows are in the order dealt, the
  # shortest last). A design longer than a part's share (6de035fa) is then
  # not alone in its part.
  foreach(k RANGE 1 ${parts})
    list(LENGTH part_${k} count)
    while(count LESS 2)
      set(donor 0)
      set(donor_count 2)
      foreach(j RANGE 1 ${parts})
        list(LENGTH part_${j} j_count)
        if(j_count GREATER donor_count)
          set(donor ${j})
          set(donor_count ${j_count})
        endif()
      endforeach()
      if(donor EQUAL 0)
        break()
      endif()
      list(POP_BACK part_${donor} moved)
      string(REGEX REPLACE "\\|.*" "" moved_id "${moved}")
      math(EXPR load_${donor} "${load_${donor}} - ${seconds_${moved_id}}")
      math(EXPR load_${k} "${load_${k}} + ${seconds_${moved_id}}")
      if(seconds_${moved_id} GREATER longest_${k})
        set(longest_${k} ${seconds_${moved_id}})
      endif()
      list(APPEND part_${k} "${moved}")
      math(EXPR count "${count} + 1")
    endwhile()
  endforeach()
  foreach(k RANGE 1 ${parts})
    set(f3d_part_${k} "${part_${k}}" PARENT_SCOPE)
    set(f3d_part_${k}_seconds ${load_${k}} PARENT_SCOPE)
    set(f3d_part_${k}_longest ${longest_${k}} PARENT_SCOPE)
    # The part's TIMEOUT: see f3d_design_part_timeout.
    f3d_design_part_timeout(timeout ${load_${k}} ${longest_${k}})
    set(f3d_part_${k}_timeout ${timeout} PARENT_SCOPE)
  endforeach()
endfunction()

# A part's ctest TIMEOUT from its designs' known-good check times
# (mitcad#4782): its longest design with half as much more for the load,
# or its designs' summed time, whichever is longer, and 60 s for the
# part's start: max(ceil(1.5 * longest), sum) + 60. In whole seconds,
# rounded up: max((3 * longest + 1) / 2, sum) + 60.
#
# At least the summed time (mitcad#4852): the limit was half the sum with
# half as much more, 0.75 times the sum, on the ground that the test
# runner gives a part at least two children; but it plans a part's
# children within the smallest node's room (`corpus::fit_children`), which
# may hold one child only, and a check with `--corpus-jobs 1` runs a
# part's designs one after another. In bundle-dev-977 parts 5 to 8 were
# dealt 310 s of check time against limits of 293 s, and part 5, whose
# first design took 216 s against its 118 s, ran out of its time with five
# designs left. A part's limit now holds its planned time.
#
# Half as much more, not a quarter (mitcad#5073): in the bundle checks of
# 14.-15.12.2026 the designs without a slowed item took a median 1.39
# times their check time (the parts share the cluster's nodes, and the
# checks of the final bodies came after the check times), and replaying
# the parts' deal with each design's measured times (about 1000 child
# times, the parts ending 5 s before their TIMEOUT) passed all eight parts
# in 27 % of the checks at a quarter more, in 88 % at half as much more,
# with the designs slowed for real out of the test (their rows name their
# tickets). Those still fail their parts at half as much more: with them
# in, half of the replays failed (part 7, whose design took 3.4 times its
# check time, 44 %), and a part out of its time names its designs with
# their times so far (f3d-designs.cmake). Since the check times were
# measured again with the final bodies' checks (16.12.2026, mitcad#4837),
# the half more covers how the runs spread about them (57d68164: 65 to
# 198 s, its check time 119 s), no longer times older than those checks.
function(f3d_design_part_timeout out sum longest)
  math(EXPR held "(3 * ${longest} + 1) / 2")
  if(held LESS sum)
    set(held ${sum})
  endif()
  math(EXPR timeout "${held} + 60")
  set(${out} ${timeout} PARENT_SCOPE)
endfunction()

# The TIMEOUT of a design's own ctest (mitcad#6060): a part's formula for
# the one design, its time with half as much more, but at least
# F3D_DESIGN_OWN_FLOOR seconds, and 60 s for the start. The floor: in a part
# a design whose check time predates what its row traces now (49ccc315:
# 111 s against 36 s) had the other designs' time to spare (limits of 634
# to 783 s); alone, its limit would be 114 s. No limit is above that of the
# part its design came from.
set(F3D_DESIGN_OWN_FLOOR 240)
function(f3d_design_own_timeout out row)
  f3d_design_row_seconds(seconds "${row}")
  math(EXPR held "(3 * ${seconds} + 1) / 2")
  if(held LESS F3D_DESIGN_OWN_FLOOR)
    set(held ${F3D_DESIGN_OWN_FLOOR})
  endif()
  math(EXPR timeout "${held} + 60")
  set(${out} ${timeout} PARENT_SCOPE)
endfunction()

function(f3d_design_folders out)
  set(folders "")
  foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
    if(DEFINED ENV{${variable}})
      string(REPLACE ";" ":" value "$ENV{${variable}}")
      string(REPLACE ":" ";" value "${value}")
      foreach(folder IN LISTS value)
        if(IS_DIRECTORY "${folder}")
          list(APPEND folders "${folder}")
          get_filename_component(parent "${folder}" DIRECTORY)
          file(GLOB reported LIST_DIRECTORIES true "${parent}/*-reported")
          foreach(r IN LISTS reported)
            if(IS_DIRECTORY "${r}")
              list(APPEND folders "${r}")
            endif()
          endforeach()
        endif()
      endforeach()
    endif()
  endforeach()
  if(folders)
    list(REMOVE_DUPLICATES folders)
  endif()
  set(${out} "${folders}" PARENT_SCOPE)
endfunction()

function(f3d_design_files_find)
  cmake_parse_arguments(PARSE_ARGV 0 find "" "" "FOLDERS;WANTED;REFERENCE")
  set(left "${find_WANTED}")
  # The sizes of the entries still looked for.
  string(REGEX REPLACE "[^:;]+:" "" sizes "${left}")
  set(found "")
  set(hashed 0)
  foreach(folder IN LISTS find_FOLDERS)
    if(NOT left)
      break()
    endif()
    file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
    list(SORT files)
    foreach(f IN LISTS files)
      if(NOT left)
        break()
      endif()
      # (A name with a semicolon falls apart in the list: not looked at.)
      if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
        continue()
      endif()
      file(SIZE "${f}" bytes)
      list(FIND sizes "${bytes}" at)
      if(at EQUAL -1)
        continue()
      endif()
      file(SHA256 "${f}" sum)
      math(EXPR hashed "${hashed} + 1")
      string(SUBSTRING "${sum}" 0 8 id)
      get_filename_component(dir "${f}" DIRECTORY)
      set(in_refs FALSE)
      if(dir MATCHES "\\.refs$")
        set(in_refs TRUE)
      endif()
      # The design's own entry and its `-outside` entry (mitcad#4243).
      foreach(entry "${id}" "${id}-outside")
        list(FIND left "${entry}:${bytes}" at)
        if(at EQUAL -1)
          continue()
        endif()
        if(entry MATCHES "-outside$")
          # (Its copy outside a reference folder only.)
          if(in_refs)
            continue()
          endif()
        else()
          # (A design checked from its reference folder's copy: another copy
          # is not it.)
          list(FIND find_REFERENCE "${id}" in_folder)
          if(in_folder GREATER -1 AND NOT in_refs)
            continue()
          endif()
        endif()
        list(APPEND found "${entry}")
        set(f3d_found_path_${entry} "${f}" PARENT_SCOPE)
        list(REMOVE_AT left ${at})
        string(REGEX REPLACE "[^:;]+:" "" sizes "${left}")
      endforeach()
    endforeach()
  endforeach()
  set(f3d_found "${found}" PARENT_SCOPE)
  set(f3d_files_hashed ${hashed} PARENT_SCOPE)
endfunction()

# The expected peak of a design whose row gives no `check memory:` (given
# for an import over 2 GiB), MiB.
set(F3D_DESIGN_DEFAULT_PEAK_MIB 2048)

# (The given table is a plain argument, not a keyword's value: an empty one
# after a keyword warned of policy CMP0174 in every part's log.)
function(f3d_design_files_table out given_table)
  cmake_parse_arguments(PARSE_ARGV 2 arg "" "" "MEMORY;ROWS")
  set(text "${given_table}")
  string(REPLACE "\r" "" given_text "${text}")
  string(REPLACE "\n" ";" given_lines "${given_text}")
  set(known "")
  foreach(line IN LISTS given_lines)
    if(line MATCHES "^([^\t]+)\t")
      list(APPEND known "${CMAKE_MATCH_1}")
    endif()
  endforeach()
  if(NOT text STREQUAL "" AND NOT text MATCHES "\n$")
    string(APPEND text "\n")
  endif()
  foreach(row IN LISTS arg_ROWS)
    string(REPLACE "|" ";" fields "${row}")
    list(GET fields 0 id)
    list(FIND known "${id}" at)
    if(at GREATER -1)
      continue()
    endif()
    list(LENGTH fields field_count)
    set(seconds "")
    if(field_count GREATER 8)
      list(GET fields 8 seconds)
    endif()
    if(seconds STREQUAL "")
      set(seconds ${F3D_DESIGN_DEFAULT_SECONDS})
    endif()
    set(mib ${F3D_DESIGN_DEFAULT_PEAK_MIB})
    foreach(entry IN LISTS arg_MEMORY)
      if(entry MATCHES "^([^:]+):([0-9]+)$")
        if(CMAKE_MATCH_1 STREQUAL id)
          set(mib ${CMAKE_MATCH_2})
        endif()
      endif()
    endforeach()
    math(EXPR bytes "${mib} * 1048576")
    string(APPEND text "${id}\t${seconds}\t${bytes}\n")
    list(APPEND known "${id}")
  endforeach()
  set(${out} "${text}" PARENT_SCOPE)
endfunction()

function(f3d_design_deal parts)
  f3d_design_folders(folders)
  lab_queue_read(queued ${folders})
  set(kept "")
  set(left_out "")
  f3d_design_shared_rows(shared ${ARGN})
  foreach(row IN LISTS shared)
    string(REGEX REPLACE "\\|.*" "" id "${row}")
    # (An `-outside` entry is queued with its content id.)
    string(REGEX REPLACE "-outside$" "" content "${id}")
    list(FIND queued "${content}" at)
    if(at GREATER -1)
      list(APPEND left_out "${row}")
    else()
      list(APPEND kept "${row}")
    endif()
  endforeach()
  f3d_design_parts(${parts} ${kept})
  foreach(k RANGE 1 ${parts})
    set(f3d_part_${k} "${f3d_part_${k}}" PARENT_SCOPE)
    set(f3d_part_${k}_seconds "${f3d_part_${k}_seconds}" PARENT_SCOPE)
    set(f3d_part_${k}_longest "${f3d_part_${k}_longest}" PARENT_SCOPE)
    set(f3d_part_${k}_timeout "${f3d_part_${k}_timeout}" PARENT_SCOPE)
  endforeach()
  set(f3d_queued_rows "${left_out}" PARENT_SCOPE)
endfunction()

function(f3d_design_body_checks report id deviation face_difference)
  set(problems "")
  set(notes "")
  # (The row's `surface deviation at least:`, mitcad#4992: every stored
  # body measured completely, the largest distance reaching it.)
  set(least "")
  if(ARGC GREATER 4)
    set(least "${ARGV4}")
  endif()
  # (Its own largest distance: the one below is of the bodies within the
  # row's surface deviation only.)
  set(least_largest "")
  set(least_file "")
  # The surfaces (mitcad#4677): within the row's `surface deviation:`, each
  # stored body measured. Without it (mitcad#4794), every distance measured
  # within the import's geometric tolerance: a body the comparison did not
  # measure (of over 300 faces, or past its minute) is not checked so. (A
  # row with one has its bodies of over 300 faces measured by their points,
  # `MITCAD_IMPORT_EVERY_BODY` in f3d-designs.cmake; mitcad#5240.)
  set(required TRUE)
  set(named "")
  if(deviation STREQUAL "")
    set(required FALSE)
    string(JSON deviation ERROR_VARIABLE tolerance_missing GET "${report}" designs 0 geometric_tolerance)
    if(tolerance_missing OR deviation STREQUAL "")
      set(deviation 0.01)
    endif()
    set(named " (the import's geometric tolerance, as the row gives no surface deviation)")
  endif()
  if(face_difference STREQUAL "")
    set(face_difference 0)
  endif()
  string(JSON body_count ERROR_VARIABLE bodies_missing LENGTH "${report}" designs 0 bodies)
  if(bodies_missing OR body_count EQUAL 0)
    if(required)
      list(APPEND problems "${id}: no stored body compared")
    endif()
    set(f3d_body_problems "${problems}" PARENT_SCOPE)
    set(f3d_body_notes "" PARENT_SCOPE)
    return()
  endif()
  math(EXPR last_body "${body_count} - 1")
  set(face_sum 0)
  set(face_bodies "")
  set(largest "")
  foreach(b RANGE ${last_body})
    string(JSON file GET "${report}" designs 0 bodies ${b} file)
    string(JSON dmax ERROR_VARIABLE dmax_missing GET "${report}" designs 0 bodies ${b} max_deviation)
    if(dmax_missing OR dmax STREQUAL "")
      # (A body of over the comparison's 300 faces on either side
      # (COMPARE_FACES in core/import-replay/src/refs.rs), measured by its
      # points only where the row gives a surface deviation (mitcad#5240),
      # left without one: a note, so that a design with one can still have
      # its other bodies held to the row's surface deviation; mitcad#5252.)
      string(JSON big_file ERROR_VARIABLE big_file_missing GET "${report}" designs 0 bodies ${b} file_faces)
      string(JSON big_own ERROR_VARIABLE big_own_missing GET "${report}" designs 0 bodies ${b} mitcad_faces)
      set(too_large FALSE)
      if((NOT big_file_missing AND big_file MATCHES "^[0-9]+$" AND big_file GREATER 300)
         OR (NOT big_own_missing AND big_own MATCHES "^[0-9]+$" AND big_own GREATER 300))
        set(too_large TRUE)
      endif()
      if(required AND too_large)
        list(APPEND notes "${id}: the stored body ${file} is not measured: over the comparison's 300 faces")
      elseif(required)
        list(APPEND problems "${id}: the stored body ${file} has no surface deviation measured")
      endif()
    elseif(dmax GREATER deviation)
      list(APPEND problems "${id}: the body of ${file} lies up to ${dmax} mm from the stored one, more than ${deviation} mm${named}")
    elseif(required)
      # (The largest within the row's, named below so that a row's value
      # well above it shows; mitcad#5252.)
      if(largest STREQUAL "" OR dmax GREATER largest)
        set(largest "${dmax}")
      endif()
      # (A body whose comparison ran out of time (mitcad#4992): measured
      # when every face of both bodies had a point measured, each side's
      # points coming one on each face first; not measured otherwise.)
      string(JSON every_face ERROR_VARIABLE part_missing GET "${report}" designs 0 bodies ${b} deviation_in_part every_face)
      if(NOT part_missing AND NOT every_face)
        string(JSON part_measured GET "${report}" designs 0 bodies ${b} deviation_in_part measured)
        string(JSON part_points GET "${report}" designs 0 bodies ${b} deviation_in_part points)
        list(APPEND problems "${id}: the stored body ${file} was measured in part only (${part_measured} of ${part_points} points, not every face) before the comparison's time ran out")
      endif()
    endif()
    if(NOT least STREQUAL "" AND NOT dmax_missing AND NOT dmax STREQUAL "")
      string(JSON part_measured ERROR_VARIABLE whole GET "${report}" designs 0 bodies ${b} deviation_in_part measured)
      if(NOT whole)
        string(JSON part_points GET "${report}" designs 0 bodies ${b} deviation_in_part points)
        list(APPEND problems "${id}: the stored body ${file} was measured in part (${part_measured} of ${part_points} points) before the comparison's time ran out: the row's surface deviation at least (${least} mm) asks every point of both sides")
      endif()
      if(least_largest STREQUAL "" OR dmax GREATER least_largest)
        set(least_largest "${dmax}")
        set(least_file "${file}")
      endif()
      # The body's reading and each side's points and time in the output.
      set(sides_shown "")
      foreach(s 0 1)
        string(JSON side_max ERROR_VARIABLE side_missing GET "${report}" designs 0 bodies ${b} deviation_sides ${s} max)
        if(side_missing)
          continue()
        endif()
        foreach(field measured points seconds searched searched_seconds free_form_seconds classified_seconds)
          string(JSON side_${field} GET "${report}" designs 0 bodies ${b} deviation_sides ${s} ${field})
        endforeach()
        if(s EQUAL 0)
          set(side_name "the replay's")
        else()
          set(side_name "the file's")
        endif()
        list(APPEND sides_shown "${side_name} ${side_measured} of ${side_points} points up to ${side_max} mm in ${side_seconds} s (${side_searched} searched through every face and edge near them in ${side_searched_seconds} s, free-form faces' searches ${side_free_form_seconds} s, whether points lie in faces ${side_classified_seconds} s)")
      endforeach()
      string(REPLACE ";" ", " sides_shown "${sides_shown}")
      if(sides_shown STREQUAL "")
        list(APPEND notes "${id}: the body of ${file} lies up to ${dmax} mm from the stored one")
      else()
        list(APPEND notes "${id}: the body of ${file} lies up to ${dmax} mm from the stored one: ${sides_shown}")
      endif()
    endif()
    # The face counts (mitcad#4794): a body with none on either side (no
    # body in the import for it) is the volume check's.
    string(JSON file_faces ERROR_VARIABLE file_faces_missing GET "${report}" designs 0 bodies ${b} file_faces)
    string(JSON own_faces ERROR_VARIABLE own_faces_missing GET "${report}" designs 0 bodies ${b} mitcad_faces)
    if(file_faces_missing OR own_faces_missing OR file_faces STREQUAL "" OR own_faces STREQUAL "")
      continue()
    endif()
    # (Fewer faces than the file's by no more than its splits and slivers,
    # `file_split_faces`, are the file's: those the replay need not make,
    # mitcad#4832. Fewer still: apart by the faces past them.)
    string(JSON splits ERROR_VARIABLE splits_missing GET "${report}" designs 0 bodies ${b} file_split_faces)
    if(splits_missing OR splits STREQUAL "")
      set(splits 0)
    endif()
    if(own_faces GREATER file_faces)
      math(EXPR apart "${own_faces} - ${file_faces}")
    else()
      math(EXPR apart "${file_faces} - ${splits} - ${own_faces}")
      if(apart LESS 0)
        set(apart 0)
      endif()
    endif()
    if(NOT apart EQUAL 0)
      math(EXPR face_sum "${face_sum} + ${apart}")
      if(splits EQUAL 0)
        list(APPEND face_bodies "${file} ${own_faces} faces, the file's ${file_faces}")
      else()
        list(APPEND face_bodies "${file} ${own_faces} faces, the file's ${file_faces} (${splits} of them its splits and slivers)")
      endif()
    endif()
  endforeach()
  if(NOT least STREQUAL "")
    if(least_largest STREQUAL "")
      list(APPEND problems "${id}: no stored body measured, and the row's surface deviation at least is ${least} mm")
    elseif(least_largest LESS least)
      list(APPEND problems "${id}: the bodies lie up to ${least_largest} mm from the stored ones (${least_file}), less than the row's surface deviation at least (${least} mm): the comparison missed the known difference, or it is gone (then lower the row)")
    endif()
  endif()
  # (Joined with commas: a semicolon would split the line in two.)
  string(REPLACE ";" ", " face_shown "${face_bodies}")
  if(face_sum GREATER face_difference)
    list(APPEND problems "${id}: the final bodies' face counts differ from the stored ones' by ${face_sum} faces in all, more than the row's face difference (${face_difference}): ${face_shown}")
  elseif(face_sum LESS face_difference)
    list(APPEND notes "${id}: the final bodies' face counts differ from the stored ones' by ${face_sum} faces in all, fewer than the row's face difference (${face_difference}): lower the row")
  endif()
  if(required AND NOT largest STREQUAL "")
    list(APPEND notes "${id}: the bodies measured lie up to ${largest} mm from the stored ones, the row's surface deviation ${deviation} mm")
  endif()
  set(f3d_body_problems "${problems}" PARENT_SCOPE)
  set(f3d_body_notes "${notes}" PARENT_SCOPE)
endfunction()

# Seconds as the trace gives them (two decimals) in hundredths; 0 for what
# is not such a number.
function(f3d_rows_hundredths seconds out)
  set(cs 0)
  if(seconds MATCHES "^([0-9]+)\\.([0-9][0-9])$")
    # (Both matches kept first: string(REGEX) sets CMAKE_MATCH_n anew.)
    set(whole "${CMAKE_MATCH_1}")
    set(fraction "${CMAKE_MATCH_2}")
    string(REGEX REPLACE "^0+([0-9])" "\\1" whole "${whole}")
    string(REGEX REPLACE "^0([0-9])$" "\\1" fraction "${fraction}")
    math(EXPR cs "${whole} * 100 + ${fraction}")
  endif()
  set(${out} "${cs}" PARENT_SCOPE)
endfunction()

# Hundredths as seconds with two decimals.
function(f3d_rows_seconds cs out)
  if(cs LESS 0)
    set(cs 0)
  endif()
  math(EXPR whole "${cs} / 100")
  math(EXPR fraction "${cs} % 100")
  if(fraction LESS 10)
    set(fraction "0${fraction}")
  endif()
  set(${out} "${whole}.${fraction}" PARENT_SCOPE)
endfunction()

function(f3d_design_after_replay trace id limit)
  set(f3d_after_replay "" PARENT_SCOPE)
  set(f3d_after_replay_shown "" PARENT_SCOPE)
  set(problems "")
  set(notes "")
  set(text "")
  if(EXISTS "${trace}")
    file(READ "${trace}" text)
  endif()
  # Semicolons, brackets and backslashes would split or join the lines of
  # a CMake list (the deviation's points and the cuts' pieces are in
  # brackets): commas, parentheses and slashes instead.
  string(REPLACE "\r" "" text "\n${text}")
  string(REPLACE ";" "," text "${text}")
  string(REPLACE "\\" "/" text "${text}")
  string(REPLACE "[" "(" text "${text}")
  string(REPLACE "]" ")" text "${text}")
  # The trace's last time stamp (the largest: workers' lines may come out
  # of order).
  string(REGEX MATCHALL "\nimport: \\([0-9]+\\.[0-9][0-9]\\)" stamps "${text}")
  set(last_cs 0)
  foreach(stamp IN LISTS stamps)
    string(REGEX REPLACE "^\nimport: \\(([0-9.]+)\\)$" "\\1" stamp "${stamp}")
    f3d_rows_hundredths("${stamp}" cs)
    if(cs GREATER last_cs)
      set(last_cs ${cs})
    endif()
  endforeach()
  # The lines of the time after the replay, in their order.
  string(REGEX MATCHALL
         "\nimport: (\\([0-9.]+\\) comparing the final bodies|comparing [^\n]*|deviation of [^\n]*|compared in [0-9.]+ s|[^ \n]+: material only in the replay[^\n]*)"
         lines "${text}")
  set(start "")
  foreach(line IN LISTS lines)
    if(line MATCHES "^\nimport: \\(([0-9.]+)\\) comparing the final bodies")
      # (The last start counts: a try given up and run again starts anew.)
      set(start_seconds "${CMAKE_MATCH_1}")
      f3d_rows_hundredths("${start_seconds}" start)
      set(compared "")
      set(compared_cs 0)
      set(compared_count 0)
      set(cut_count 0)
      set(unknown_count 0)
      set(reasons "")
      set(wordless "")
      set(body "")
      set(points "")
      set(points_cs 0)
    elseif(start STREQUAL "")
      continue()
    elseif(line MATCHES "^\nimport: comparing (.*) \\(([0-9]+) faces\\) with ([^ ]+) .*\\(([0-9]+) faces\\), volumes")
      set(body "${CMAKE_MATCH_1} against ${CMAKE_MATCH_3} (${CMAKE_MATCH_4} faces, the file's ${CMAKE_MATCH_2})")
      set(points_cs 0)
      set(points "")
    elseif(line MATCHES "^\nimport: deviation of .* in ([0-9.]+) s\\), the file's .* in ([0-9.]+) s\\)$")
      set(a_seconds "${CMAKE_MATCH_1}")
      set(b_seconds "${CMAKE_MATCH_2}")
      f3d_rows_hundredths("${a_seconds}" a_cs)
      f3d_rows_hundredths("${b_seconds}" b_cs)
      math(EXPR points_cs "${a_cs} + ${b_cs}")
      set(points "its points ${a_seconds} s and ${b_seconds} s")
    elseif(line MATCHES "^\nimport: compared in ([0-9.]+) s$")
      set(body_seconds "${CMAKE_MATCH_1}")
      f3d_rows_hundredths("${body_seconds}" cs)
      math(EXPR compared_cs "${compared_cs} + ${cs}")
      math(EXPR compared_count "${compared_count} + 1")
      if(points STREQUAL "")
        set(split "no points measured")
      else()
        math(EXPR rest_cs "${cs} - ${points_cs}")
        f3d_rows_seconds(${rest_cs} rest)
        set(split "${points}, the rest (making its points, the volumes and the boolean differences) ${rest} s")
      endif()
      if(body STREQUAL "")
        set(body "a body")
      endif()
      list(APPEND compared "${cs}:${body} in ${body_seconds} s: ${split}")
      set(body "")
      set(points "")
    elseif(line MATCHES "^\nimport: ([^ ]+): material only in the replay")
      # A cut of a body that differs (mitcad#4793): each side not known says
      # why in words.
      set(cut_body "${CMAKE_MATCH_1}")
      math(EXPR cut_count "${cut_count} + 1")
      string(REGEX MATCHALL "not known" said "${line}")
      string(REGEX MATCHALL "not known: [A-Za-z']+ [A-Za-z']+" worded "${line}")
      list(LENGTH said said_count)
      list(LENGTH worded worded_count)
      math(EXPR unknown_count "${unknown_count} + ${said_count}")
      if(NOT said_count EQUAL worded_count)
        list(APPEND wordless "${cut_body}")
      endif()
      # (The first clause of each why, to its first comma.)
      string(REGEX MATCHALL "not known: [^,]*" whys "${line}")
      foreach(why IN LISTS whys)
        string(REGEX REPLACE "^not known: " "" why "${why}")
        if(NOT why STREQUAL "")
          list(APPEND reasons "${why}")
        endif()
      endforeach()
    endif()
  endforeach()
  if(start STREQUAL "")
    if(NOT limit STREQUAL "")
      list(APPEND notes "${id}: the trace compares no final bodies, so its time after the replay (${limit} s by its row) is not known")
    endif()
    set(f3d_after_replay_problems "${problems}" PARENT_SCOPE)
    set(f3d_after_replay_notes "${notes}" PARENT_SCOPE)
    return()
  endif()
  math(EXPR after_cs "${last_cs} - ${start}")
  f3d_rows_seconds(${after_cs} after)
  f3d_rows_seconds(${compared_cs} compared_seconds)
  math(EXPR rest_cs "${after_cs} - ${compared_cs}")
  f3d_rows_seconds(${rest_cs} rest)
  # The slowest two comparisons.
  list(SORT compared COMPARE NATURAL ORDER DESCENDING)
  set(slowest "")
  foreach(entry IN LISTS compared)
    list(LENGTH slowest slowest_count)
    if(slowest_count GREATER_EQUAL 2)
      break()
    endif()
    string(REGEX REPLACE "^[0-9]+:" "" entry "${entry}")
    list(APPEND slowest "${entry}")
  endforeach()
  string(REPLACE ";" ", and " slowest "${slowest}")
  set(shown "${after} s after the replay: comparing the final bodies ${compared_seconds} s (compared: ${compared_count}")
  if(NOT slowest STREQUAL "")
    string(APPEND shown ", the slowest ${slowest}")
  endif()
  string(APPEND shown "), the rest ${rest} s (matching the bodies, the file's splits and the trace's cuts, bodies cut: ${cut_count}")
  if(unknown_count GREATER 0)
    # Each why once, with how many sides it stopped.
    set(distinct "${reasons}")
    list(REMOVE_DUPLICATES distinct)
    set(counted "")
    foreach(why IN LISTS distinct)
      set(n 0)
      foreach(other IN LISTS reasons)
        if(other STREQUAL why)
          math(EXPR n "${n} + 1")
        endif()
      endforeach()
      list(APPEND counted "${why} (${n})")
    endforeach()
    string(REPLACE ";" ", " counted "${counted}")
    string(APPEND shown ", sides not known: ${unknown_count}, ${counted}")
  endif()
  string(APPEND shown ")")
  foreach(cut_body IN LISTS wordless)
    list(APPEND problems "${id}: the trace's cut of ${cut_body} stopped or failed without saying why in words")
  endforeach()
  if(NOT limit STREQUAL "")
    math(EXPR limit_cs "${limit} * 100")
    if(after_cs GREATER limit_cs)
      list(APPEND notes "${id}: more than the row's ${limit} s after its replay: ${shown}")
    endif()
  endif()
  set(f3d_after_replay "${after}" PARENT_SCOPE)
  set(f3d_after_replay_shown "${shown}" PARENT_SCOPE)
  set(f3d_after_replay_problems "${problems}" PARENT_SCOPE)
  set(f3d_after_replay_notes "${notes}" PARENT_SCOPE)
endfunction()

# The first feature of the report's item at <at> (its place in the list),
# empty when it has none.
function(f3d_report_first_feature report at out)
  set(feature "")
  string(JSON n ERROR_VARIABLE none LENGTH "${report}" designs 0 items ${at} features)
  if(NOT none AND n GREATER 0)
    string(JSON feature GET "${report}" designs 0 items ${at} features 0)
  endif()
  set(${out} "${feature}" PARENT_SCOPE)
endfunction()

function(f3d_design_carried_checks report saved id items)
  set(problems "")
  set(notes "")
  string(REPLACE "," ";" items "${items}")
  if(NOT EXISTS "${saved}")
    set(f3d_carried_problems "${id}: the import saved no design to check its carried items in" PARENT_SCOPE)
    set(f3d_carried_notes "" PARENT_SCOPE)
    return()
  endif()
  file(READ "${saved}" design_text)
  # The saved design without the data of the bodies its base features
  # store: they are nearly all of its megabytes, and every string(JSON)
  # call below parses the whole text it is given (mitcad#4951). Each body's
  # data is one string of base64 (no quote in it), emptied here.
  set(text "")
  set(rest "${design_text}")
  set(data_key "\"data\": \"")
  string(LENGTH "${data_key}" data_key_length)
  while(TRUE)
    string(FIND "${rest}" "${data_key}" key_at)
    if(key_at LESS 0)
      string(APPEND text "${rest}")
      break()
    endif()
    math(EXPR open "${key_at} + ${data_key_length}")
    string(SUBSTRING "${rest}" 0 ${open} head)
    string(APPEND text "${head}")
    string(SUBSTRING "${rest}" ${open} -1 rest)
    string(FIND "${rest}" "\"" close)
    if(close LESS 0)
      set(f3d_carried_problems "${id}: the saved design's body data does not end" PARENT_SCOPE)
      set(f3d_carried_notes "" PARENT_SCOPE)
      return()
    endif()
    string(SUBSTRING "${rest}" ${close} -1 rest)
  endwhile()
  string(JSON feature_count ERROR_VARIABLE unreadable LENGTH "${text}" features)
  if(unreadable)
    set(f3d_carried_problems "${id}: the saved design is not JSON: ${unreadable}" PARENT_SCOPE)
    set(f3d_carried_notes "" PARENT_SCOPE)
    return()
  endif()
  # The saved features' uids in order.
  set(uids "")
  if(feature_count GREATER 0)
    math(EXPR last_feature "${feature_count} - 1")
    foreach(k RANGE ${last_feature})
      string(JSON uid GET "${text}" features ${k} uid)
      list(APPEND uids "${uid}")
    endforeach()
  endif()
  # The report's items: their timeline indices and names by place.
  string(JSON item_count LENGTH "${report}" designs 0 items)
  set(indices "")
  set(names "")
  if(item_count GREATER 0)
    math(EXPR last_item "${item_count} - 1")
    foreach(i RANGE ${last_item})
      string(JSON index GET "${report}" designs 0 items ${i} index)
      string(JSON name GET "${report}" designs 0 items ${i} name)
      # (A semicolon would split the list.)
      string(REPLACE ";" "," name "${name}")
      list(APPEND indices "${index}")
      list(APPEND names "${name}")
    endforeach()
  endif()
  # The report's warnings, for the base features that start the next item.
  set(warnings "")
  string(JSON warning_count ERROR_VARIABLE no_warnings LENGTH "${report}" designs 0 warnings)
  if(NOT no_warnings AND warning_count GREATER 0)
    math(EXPR last_warning "${warning_count} - 1")
    foreach(w RANGE ${last_warning})
      string(JSON warning GET "${report}" designs 0 warnings ${w})
      string(REPLACE ";" "," warning "${warning}")
      list(APPEND warnings "${warning}")
    endforeach()
  endif()
  foreach(item IN LISTS items)
    if(item MATCHES "^#([0-9]+)$")
      list(FIND indices "${CMAKE_MATCH_1}" at)
    else()
      list(FIND names "${item}" at)
    endif()
    if(at LESS 0)
      list(APPEND problems "${id}: ${item}, a carried item, is not in the report")
      continue()
    endif()
    list(GET indices ${at} index)
    string(JSON type GET "${report}" designs 0 items ${at} type)
    string(JSON outcome GET "${report}" designs 0 items ${at} outcome)
    # (Not parametric: the row's parametric line fails it.)
    if(NOT outcome STREQUAL "parametric")
      continue()
    endif()
    string(JSON verified ERROR_VARIABLE verified_missing GET "${report}" designs 0 items ${at} verified)
    if(verified_missing OR NOT (verified STREQUAL "ON" OR verified STREQUAL "true"))
      list(APPEND problems "${id}: #${index} ${type} is not verified against the file's history")
    endif()
    f3d_report_first_feature("${report}" ${at} own)
    if(own STREQUAL "")
      list(APPEND problems "${id}: #${index} ${type} has no feature")
      continue()
    endif()
    list(FIND uids "${own}" from)
    if(from LESS 0)
      list(APPEND problems "${id}: #${index} ${type}'s feature ${own} is not in the saved design")
      continue()
    endif()
    string(JSON component ERROR_VARIABLE no_component GET "${text}" features ${from} component)
    if(no_component)
      set(component "")
    endif()
    # The next item that has a feature, and its feature's place.
    set(next "")
    set(next_name "")
    math(EXPR after "${at} + 1")
    if(after LESS item_count)
      math(EXPR last_item "${item_count} - 1")
      foreach(j RANGE ${after} ${last_item})
        f3d_report_first_feature("${report}" ${j} next)
        if(NOT next STREQUAL "")
          list(GET names ${j} next_name)
          break()
        endif()
      endforeach()
    endif()
    if(next STREQUAL "")
      set(to ${feature_count})
    else()
      list(FIND uids "${next}" to)
      if(to LESS 0)
        set(to ${feature_count})
      endif()
    endif()
    math(EXPR k "${from} + 1")
    while(k LESS to)
      string(JSON feature_type GET "${text}" features ${k} type)
      string(JSON c ERROR_VARIABLE no_c GET "${text}" features ${k} component)
      if(no_c)
        set(c "")
      endif()
      if(feature_type STREQUAL "base" AND c STREQUAL component)
        string(JSON base GET "${text}" features ${k} name)
        list(FIND warnings "${base} brings the bodies to the file's state before ${next_name}" starts_next)
        if(NOT next_name STREQUAL "" AND starts_next GREATER_EQUAL 0)
          list(APPEND notes "${id}: #${index} ${type}: the base feature ${base} after it is the next item's start")
        else()
          list(APPEND problems "${id}: #${index} ${type}: the base feature ${base} follows it in its component (the replay did not carry its result on)")
        endif()
      endif()
      math(EXPR k "${k} + 1")
    endwhile()
  endforeach()
  set(f3d_carried_problems "${problems}" PARENT_SCOPE)
  set(f3d_carried_notes "${notes}" PARENT_SCOPE)
endfunction()

# The body trace's limits (f3d_design_body_trace, mitcad#5255).
set(F3D_BODY_TRACE_LINES 250)
set(F3D_BODY_TRACE_MEASURES 60)

function(f3d_design_body_trace report trace id)
  string(JSON replay_result ERROR_VARIABLE replay_missing GET "${report}" designs 0 replay_result)
  if(NOT replay_missing AND replay_result STREQUAL "matching")
    set(f3d_body_trace_lines "${id}: the final bodies are the stored ones" PARENT_SCOPE)
    return()
  endif()
  set(lines "")
  # Each stored body against the replay's.
  string(JSON body_count ERROR_VARIABLE bodies_missing LENGTH "${report}" designs 0 bodies)
  if(bodies_missing OR body_count EQUAL 0)
    list(APPEND lines "${id}: no stored body compared")
  else()
    math(EXPR last_body "${body_count} - 1")
    foreach(b RANGE ${last_body})
      foreach(key IN ITEMS file mitcad file_faces mitcad_faces volume_difference max_deviation)
        string(JSON value_${key} ERROR_VARIABLE missing GET "${report}" designs 0 bodies ${b} ${key})
        if(missing OR value_${key} STREQUAL "" OR value_${key} STREQUAL "null")
          set(value_${key} "-")
        endif()
      endforeach()
      if(NOT value_max_deviation STREQUAL "-")
        set(surfaces "surfaces up to ${value_max_deviation} mm apart")
      elseif((value_file_faces MATCHES "^[0-9]+$" AND value_file_faces GREATER 300)
             OR (value_mitcad_faces MATCHES "^[0-9]+$" AND value_mitcad_faces GREATER 300))
        set(surfaces "surfaces not measured (over the comparison's 300 faces)")
      else()
        set(surfaces "surfaces not measured")
      endif()
      set(body_line "${id} body: the stored ${value_file} as ${value_mitcad}: ${value_mitcad_faces} faces, the file's ${value_file_faces}, ")
      string(APPEND body_line "volume ${value_volume_difference} (relative) off, ${surfaces}")
      string(REPLACE ";" "," body_line "${body_line}")
      list(APPEND lines "${body_line}")
    endforeach()
  endif()
  # The trace's lines that tell where the bodies leave their states, with
  # the line starting each item that has one.
  string(REPLACE "[" "(" text "\n${trace}")
  string(REPLACE "]" ")" text "${text}")
  string(REPLACE ";" "," text "${text}")
  string(REPLACE "\\" "/" text "${text}")
  set(kinds ": face counts \\(|: faces only in the replay|: measures \\(|material only in the replay")
  string(APPEND kinds "|left in pieces by the merge|geometry:   piece |geometry:   edges between them")
  string(APPEND kinds "|rounding pieces apart|left apart|faces on one surface refused|import: comparing ")
  string(REGEX MATCHALL "\n(import: \\([0-9.]+\\) item [0-9]+: [^\n]*|[^\n]*(${kinds})[^\n]*)" matched "${text}")
  set(item "")
  set(shown 0)
  set(measures 0)
  set(left 0)
  foreach(line IN LISTS matched)
    string(STRIP "${line}" line)
    if(line MATCHES "^import: \\([0-9.]+\\) item [0-9]+: ")
      set(item "${line}")
      continue()
    endif()
    # (The final comparison comes after the last item: none of its own.)
    if(line MATCHES "^import: comparing ")
      set(item "")
    endif()
    if(line MATCHES ": measures \\(")
      if(measures GREATER_EQUAL F3D_BODY_TRACE_MEASURES)
        math(EXPR left "${left} + 1")
        continue()
      endif()
      math(EXPR measures "${measures} + 1")
    endif()
    if(shown GREATER_EQUAL F3D_BODY_TRACE_LINES)
      math(EXPR left "${left} + 1")
      continue()
    endif()
    if(NOT item STREQUAL "")
      list(APPEND lines "${id} trace: ${item}")
      set(item "")
    endif()
    string(LENGTH "${line}" length)
    if(length GREATER 600)
      string(SUBSTRING "${line}" 0 600 line)
      set(line "${line} ...")
    endif()
    list(APPEND lines "${id} trace: ${line}")
    math(EXPR shown "${shown} + 1")
  endforeach()
  if(left GREATER 0)
    list(APPEND lines "${id} trace: ... ${left} more lines")
  endif()
  set(f3d_body_trace_lines "${lines}" PARENT_SCOPE)
endfunction()

# Whether an item's note says it is broken in the design (mitcad#5112; the
# header).
function(f3d_design_broken_note out note)
  if("${note}" MATCHES "^the item is broken in the design itself")
    set(${out} TRUE PARENT_SCOPE)
  else()
    set(${out} FALSE PARENT_SCOPE)
  endif()
endfunction()

# A replay replaced by the row's fallback items alone (mitcad#5689; the
# header says what it sets).
function(f3d_design_replaced_by_fallbacks report fallen)
  set(f3d_replaced_by_fallbacks FALSE PARENT_SCOPE)
  string(JSON result ERROR_VARIABLE result_missing GET "${report}" designs 0 replay_result)
  if(result_missing OR NOT result STREQUAL "replaced")
    return()
  endif()
  string(JSON keys ERROR_VARIABLE keys_missing LENGTH "${report}" designs 0 replaced)
  if(keys_missing OR NOT keys MATCHES "^[1-9][0-9]*$")
    return()
  endif()
  set(named_fallbacks FALSE)
  math(EXPR last_key "${keys} - 1")
  foreach(k RANGE ${last_key})
    string(JSON key MEMBER "${report}" designs 0 replaced ${k})
    if(key STREQUAL "first_deviation")
      continue()
    endif()
    if(NOT key STREQUAL "fallbacks")
      # (Stored bodies brought in at the end, bodies taken out, or the
      # items after a stop: not the fallbacks' doing.)
      return()
    endif()
    string(JSON count ERROR_VARIABLE count_missing LENGTH "${report}" designs 0 replaced fallbacks)
    if(count_missing OR NOT count MATCHES "^[1-9][0-9]*$")
      return()
    endif()
    math(EXPR last "${count} - 1")
    foreach(i RANGE ${last})
      string(JSON index GET "${report}" designs 0 replaced fallbacks ${i})
      list(FIND fallen "#${index}" at)
      if(at EQUAL -1)
        return()
      endif()
    endforeach()
    set(named_fallbacks TRUE)
  endforeach()
  if(named_fallbacks)
    set(f3d_replaced_by_fallbacks TRUE PARENT_SCOPE)
  endif()
endfunction()

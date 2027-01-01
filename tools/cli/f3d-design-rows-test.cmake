# SPDX-License-Identifier: MIT
# The row files of f3d.corpus_designs (mitcad#4252; f3d-design-rows.cmake),
# with no corpus:
#
# - every row file in tools/cli/f3d-designs/ reads, each a row of eleven
#   fields under its own id (the tenth its `face difference`, mitcad#4794,
#   the eleventh its `diagnosis`, mitcad#5112; a twelfth with a `surface
#   deviation at least:`, mitcad#4992);
# - in a folder of good and broken row files, the good rows read exactly
#   and each broken file is one problem naming it, the others unaffected;
#   one design's row alone reads as in the whole folder;
# - every row gives its design's `file size:`, by which alone and its
#   content f3d_design_files_find finds it, reading no other file and none
#   after the last design (mitcad#7556);
# - the designs are dealt into parts by their check times (mitcad#4782):
#   the longest first into the part with the least time, every design in
#   exactly one part, a row without a check time counted at the default;
#   no part left with one design while another has more than two; the
#   lab-queued designs (and their copies outside) left out of the deal;
#   each part's limit its longest design with half as much more
#   (mitcad#5073) or its whole sum (mitcad#4852), and 60 s; the
#   repository's rows into the sixteen parts of f3d.corpus_designs.1 to .16
#   with each design once, every part's limit under the former 1500 s of
#   the whole test and holding its summed check time and 60 s;
# - a design with a test of its own (`own test:`, mitcad#6060) is in no
#   part, and has its twice-daily line in tools/test-categories.tsv as
#   f3d.slow_designs.<id>, with no such line for any other design: each of
#   the repository's designs is so in exactly one test; its limit, its time
#   with half as much more or the floor; f3d-designs.cmake with OWN checks
#   that design alone, named, and leaves the other row files (a broken one
#   among them) alone;
# - the final bodies' checks (f3d_design_body_checks, mitcad#4794) on
#   reports of a few bodies: the face counts' difference in all against
#   the row's `face difference` (0 without it; a smaller one a note, not a
#   failure; fewer faces than the file's by no more than its splits and
#   slivers, `file_split_faces`, not apart, mitcad#4832), each surface distance within the row's `surface deviation`
#   with every body measured, else within the report's geometric
#   tolerance with bodies not measured left out; with the row's surface
#   deviation, a body of over 300 faces, which the comparison never
#   measures, a note, and the largest distance measured named (mitcad#5252);
# - a row's `carried:` (mitcad#5252): read with its design's id, each item
#   one the row names parametric; f3d_design_carried_checks on a report and
#   a saved design: a base feature of the item's component before the next
#   item's feature fails it, one of another component does not, one the
#   warnings name as the next item's start is a note, an item not verified
#   or not in the report fails, one that is not parametric is left to the
#   parametric check, and a design not saved fails;
# - a row's `accepted deviation:` (mitcad#5907): read with its design's
#   id as `<faces>:<mm>`, above 0.01 mm, within the row's surface deviation
#   (which it needs) and with its why; it reaches the import as
#   MITCAD_IMPORT_ACCEPTED_DEVIATION in the design's own run and its probe's;
# - a row's `check script:`, `check traces:` and `check saved:`
#   (mitcad#6053): read with their design's id, the script one of tools/cli,
#   the traces and the saved design only with it; f3d_design_check_script
#   runs the script on a run's files (its text
#   and its trace, mitcad#6206; a trace without what the script asks of it
#   fails for that, mitcad#6346), what it prints kept, its failure the
#   design's problem;
# - a row's `fallback:` (mitcad#5689): read with its design's id, no item
#   of it named parametric too, its items without spaces;
#   f3d_design_replaced_by_fallbacks takes a "replaced" replay whose
#   fallbacks are all among the row's that fell back, nothing else replaced
#   but the first deviation, and not one with another fallback, stored
#   bodies brought in at the end, a cut short import, no fallbacks or no
#   `replaced`, nor a matching replay;
# - a row's `broken in the design:` (mitcad#5112): read with its design's
#   id, its items among the fallback items too, none of them named
#   parametric or fallback as well;
# - a row's `body trace:` (mitcad#5255): read with its design's id, saying
#   why; f3d_design_body_trace on a report and a trace: a line per stored
#   body, then the trace's lines telling where the bodies leave their
#   states, each item's line before the first of its own, the measures'
#   lines limited and the rest counted, one line for bodies that are the
#   stored ones;
# - the time after the replay (f3d_design_after_replay, mitcad#5256) on a
#   trace: from its last "comparing the final bodies" to its last stamp,
#   where it went (the slowest comparisons, the rest with the trace's cuts
#   and their words), a cut not known without words a problem, a time over
#   the row's `after the replay` a note, not a problem, a trace without a
#   comparison with no time; a row's key read into f3d_after_replay_limits;
# - the parallel run's table of the designs' expected times and peaks
#   (mitcad#4837): the test runner's lines kept, each design it lacks from
#   its row's check time and check memory, or the defaults;
# - f3d-designs.cmake with such a folder (ROWS) and a corpus folder holding
#   one design checks that design (its import is tried, with a mitcad-cli
#   that is not there) and fails with the broken files named; as part 1 of
#   two it does the same, named by its part, and as part 2 it has no design
#   and passes; told to check one design at a time it still gives it to the
#   parallel runner (mitcad#7462); a diagnosed design (`diagnosis:`,
#   mitcad#5112) whose import fails prints that as a line and passes, and one imported by a
#   stand-in for mitcad-cli prints the item that falls back with its
#   deviation on one line, the decoder's line about it and its own part
#   of the trace (not the item's before it); a design that fails keeps
#   its run's trace and output as `<id>.failed.trace` and `.failed.txt`
#   (mitcad#5233), with a mitcad-cli that writes them and fails; an item
#   the row names parametric that falls back is named with its report's
#   note on its line, a report's low memory gets a line of its own and
#   the item's own part of the trace is printed (mitcad#5233), with a
#   stand-in that falls back on low memory; a row's
#   `deviation trace: yes` names the first item more than 0.01 mm off its
#   history state (either way; 0.01 mm itself within) with its own part of
#   the trace, its walked face's line among it, none of the items' before
#   or after it, and with every item within one line says so (mitcad#5202),
#   with a stand-in of three roundings; a row's
#   `probe:` (mitcad#5261) reads as switches MITCAD_<NAME>=<value> (a
#   switch of another form is a problem; a value may be a comma separated
#   list, mitcad#5600), counts its design twice in the
#   deal, and imports the design once more with them: both runs' items,
#   threads, definitions evaluated ahead and face copy steps printed,
#   the probe's trace kept, the test passing;
#   with a stand-in whose second of three items falls back and replaces
#   the replay alone, the row that names it `fallback:` passes with
#   `replay matches: yes` (one of its items that comes in parametric a
#   note), and the row that names it parametric or not at all fails, as
#   does one whose replay also took stored bodies in at the end
#   (mitcad#5689); the same item named `broken in the design:` passes where
#   its note says so and fails where it does not (mitcad#5112); with none of
#   the designs found it fails too (a broken row is not hidden by a skip),
#   and without the corpus variables it skips as before. (Not on Windows,
#   whose corpus variables the script does not read with drive letters.)
#
#   cmake -DWORK=<dir> -P f3d-design-rows-test.cmake

cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/f3d-design-rows.cmake")

set(failures "")

# The repository's rows.
f3d_design_rows_read("${CMAKE_CURRENT_LIST_DIR}/f3d-designs")
if(f3d_row_problems)
  string(REPLACE ";" "\n    " shown "${f3d_row_problems}")
  list(APPEND failures "the repository's row files do not all read:\n    ${shown}")
endif()
list(LENGTH f3d_designs count)
list(LENGTH f3d_out_of_test out_count)
if(count EQUAL 0)
  list(APPEND failures "no design read from the repository's row files")
endif()
foreach(row IN LISTS f3d_designs)
  string(REPLACE "|" ";" fields "${row}")
  list(LENGTH fields field_count)
  list(GET fields 0 id)
  # (Twelve with a `surface deviation at least:`, mitcad#4992.)
  if((NOT field_count EQUAL 11 AND NOT field_count EQUAL 12)
     OR NOT EXISTS "${CMAKE_CURRENT_LIST_DIR}/f3d-designs/${id}.txt")
    list(APPEND failures "the row ${row} is not eleven fields (twelve with a surface deviation at least) under its own row file")
  endif()
endforeach()
message("f3d design rows: ${count} designs in the repository's row files, ${out_count} out of the test")

# The designs with a test of their own (mitcad#6060): each has its line in
# the test categories, and no line names another design.
file(STRINGS "${CMAKE_CURRENT_LIST_DIR}/../test-categories.tsv" category_lines REGEX "^f3d\\.slow_designs\\.")
set(categorised "")
foreach(line IN LISTS category_lines)
  if(line MATCHES "^f3d\\.slow_designs\\.([^\t]+)\ttwice-daily\t")
    list(APPEND categorised "${CMAKE_MATCH_1}")
  else()
    list(APPEND failures "tools/test-categories.tsv has a slow design's line that is not twice-daily: ${line}")
  endif()
endforeach()
set(own_tests "${f3d_own_tests}")
list(SORT categorised)
list(SORT own_tests)
if(NOT own_tests OR NOT categorised STREQUAL own_tests)
  list(APPEND failures "the rows with \"own test\" (${own_tests}) are not the f3d.slow_designs.<id> lines of "
                       "tools/test-categories.tsv (${categorised})")
endif()

# The repository's rows in the sixteen parts (as tools/cli/CMakeLists.txt
# deals them): each design in exactly one part or in a test of its own.
f3d_design_shared_rows(shared_rows ${f3d_designs})
f3d_design_parts(16 ${shared_rows})
set(dealt "")
set(limits "")
foreach(k RANGE 1 16)
  list(APPEND dealt ${f3d_part_${k}})
  list(APPEND limits ${f3d_part_${k}_timeout})
  # No part's limit reaches the 1500 s of the one test they replace.
  if(NOT f3d_part_${k}_timeout LESS 1500)
    list(APPEND failures "part ${k}'s limit ${f3d_part_${k}_timeout} s is not under the former 1500 s of the whole test")
  endif()
  # Its planned time within its limit, with the 60 s of its start
  # (mitcad#4852: 310 s of check time against 293 s in bundle-dev-977).
  math(EXPR planned "${f3d_part_${k}_seconds} + 60")
  if(f3d_part_${k}_timeout LESS planned)
    list(APPEND failures "part ${k}'s limit ${f3d_part_${k}_timeout} s does not hold its ${f3d_part_${k}_seconds} s "
                         "of check time and the 60 s of its start")
  endif()
endforeach()
list(JOIN limits ", " limits)
message("f3d design rows: the sixteen parts' limits ${limits} s")
foreach(row IN LISTS f3d_designs)
  string(REGEX REPLACE "\\|.*" "" id "${row}")
  list(FIND f3d_own_tests "${id}" at)
  if(at GREATER -1)
    list(APPEND dealt "${row}")
  endif()
endforeach()
list(LENGTH dealt dealt_count)
list(SORT dealt)
set(all_rows "${f3d_designs}")
list(SORT all_rows)
if(NOT dealt STREQUAL all_rows)
  list(APPEND failures "the repository's ${count} designs are not each in one of the sixteen parts or in a test of its own (${dealt_count} dealt)")
endif()

# Good and broken row files.
file(REMOVE_RECURSE "${WORK}")
set(rows "${WORK}/rows")
file(MAKE_DIRECTORY "${rows}")
file(WRITE "${rows}/0000000a.txt"
     "# SPDX-License-Identifier: MIT\n"
     "# A good row with every key.\n"
     "parametric: #0,#1,Extrude2\n"
     "inferred: #1\n"
     "time limit: 60\n"
     "check time: 120\n"
     "check memory: 3000\n"
     "volume tolerance: 1e-6\n"
     "retried: #2\n"
     "replay matches: yes\n"
     "surface deviation: 0.01\n"
     "face difference: 17\n"
     "deviation trace: yes\n"
     "departure fails: Fillet2,Fillet3\n"
     "carried: #1,Extrude2\n"
     "fallback: #3,Fillet4\n"
     "broken in the design: #5\n"
     "body trace: the final bodies' differences are being traced\n"
     "after the replay: 15\n"
     "reference folder: yes\n")
file(WRITE "${rows}/0000000b.txt"
     "# A broken time limit.\n"
     "parametric: #0\n"
     "time limit: soon\n")
file(WRITE "${rows}/0000000c.txt"
     "# Out of the test.\n"
     "parametric: #0,#1\n"
     "out of the test: two items fall back\n")
file(WRITE "${rows}/0000000d.txt"
     "parametric: #0\n"
     "parametrc: #1\n")
file(WRITE "${rows}/0000000e.txt"
     "# No parametric line.\n"
     "inferred: #1\n")
file(WRITE "${rows}/0000000f.txt"
     "# A comment with a semicolon; [brackets] and a backslash \\\n"
     "parametric: #3\r\n")
file(WRITE "${rows}/00000010.txt"
     "parametric: #0, #1\n")
file(WRITE "${rows}/00000011.txt"
     "# Replay matches is yes or left out.\n"
     "parametric: #0\n"
     "replay matches: no\n")
file(WRITE "${rows}/00000012.txt"
     "# A surface deviation is a number of millimetres.\n"
     "parametric: #0\n"
     "surface deviation: 0.01 mm\n")
file(WRITE "${rows}/00000013.txt"
     "# A check time is whole seconds.\n"
     "parametric: #0\n"
     "check time: 2.5\n")
file(WRITE "${rows}/00000014.txt"
     "# A check memory is a whole number of MiB, without a unit.\n"
     "parametric: #0\n"
     "check memory: 3000 MiB\n")
file(WRITE "${rows}/00000015.txt"
     "# A face difference is a whole number of faces, not a ratio.\n"
     "parametric: #0\n"
     "face difference: 0.5\n")
file(WRITE "${rows}/notarow.cmake" "parametric: #0\n")
# A diagnosed design (mitcad#5112): imported, its findings lines of their
# own; the key says why, and is not given with `out of the test`.
file(WRITE "${rows}/00000016.txt"
     "# Diagnosed.\n"
     "parametric: #0,#1\n"
     "diagnosis: the causes of two fallbacks are not known\n"
     "probe: MITCAD_THREAD_WHOLE=0 MITCAD_THREAD_JOIN_ARCS=1 MITCAD_IMPORT_DUMP_ITEMS=Chamfer2,Extrude4\n")
file(WRITE "${rows}/00000017.txt"
     "# A diagnosis says why.\n"
     "parametric: #0\n"
     "diagnosis:\n")
file(WRITE "${rows}/00000018.txt"
     "# A diagnosed design is imported, not out of the test.\n"
     "parametric: #0\n"
     "diagnosis: unknown causes\n"
     "out of the test: items fall back\n")
# A carried item is one the row names parametric (mitcad#5252).
file(WRITE "${rows}/00000019.txt"
     "# Carried but not named parametric.\n"
     "parametric: #0,#1\n"
     "carried: #1,#2\n")
# A body trace says why (mitcad#5255).
file(WRITE "${rows}/0000001a.txt"
     "# A body trace says why.\n"
     "parametric: #0\n"
     "body trace:\n")
file(WRITE "${rows}/0000001b.txt"
     "# The deviation trace is yes or left out.\n"
     "parametric: #0\n"
     "deviation trace: on\n")
# A probe's switches are the import's own, MITCAD_<NAME>=<value> (mitcad#5261).
file(WRITE "${rows}/0000001c.txt"
     "# A switch without its prefix.\n"
     "parametric: #0\n"
     "probe: THREAD_WHOLE=0\n")
# A failing departure reads the deviation trace and names items
# (mitcad#5353).
file(WRITE "${rows}/0000001d.txt"
     "# A failing departure without the deviation trace.\n"
     "parametric: #0\n"
     "departure fails: Fillet2\n")
file(WRITE "${rows}/0000001e.txt"
     "# A failing departure's items without spaces.\n"
     "parametric: #0\n"
     "departure fails: Fillet2, Fillet3\n"
     "deviation trace: yes\n")
# A fallback item is not named parametric too, and the items are written
# without spaces (mitcad#5689).
file(WRITE "${rows}/0000001f.txt"
     "# A fallback item named parametric too.\n"
     "parametric: #0,#1\n"
     "fallback: #1,#2\n")
file(WRITE "${rows}/00000020.txt"
     "# Fallback items with spaces.\n"
     "parametric: #0\n"
     "fallback: #1, #2\n")
# An item broken in the design is named neither parametric nor fallback too
# (mitcad#5112).
file(WRITE "${rows}/00000030.txt"
     "# A broken item named parametric too.\n"
     "parametric: #0,#1\n"
     "broken in the design: #1\n")
file(WRITE "${rows}/00000031.txt"
     "# A broken item named fallback too.\n"
     "parametric: #0\n"
     "fallback: #1\n"
     "broken in the design: #1\n")
# One stored body's accepted deviation (mitcad#5907): <mm> mm on the stored
# body of <faces> faces and why, above 0.01 mm and within the row's surface
# deviation, which it needs.
file(WRITE "${rows}/00000021.txt"
     "# An accepted deviation.\n"
     "parametric: #0\n"
     "surface deviation: 0.026\n"
     "accepted deviation: 0.025 mm on the stored body of 229 faces: the file's rounding ends otherwise at one end\n")
file(WRITE "${rows}/00000022.txt"
     "# An accepted deviation without a surface deviation.\n"
     "parametric: #0\n"
     "accepted deviation: 0.025 mm on the stored body of 229 faces: a known cause\n")
file(WRITE "${rows}/00000023.txt"
     "# An accepted deviation above the surface deviation.\n"
     "parametric: #0\n"
     "surface deviation: 0.02\n"
     "accepted deviation: 0.025 mm on the stored body of 229 faces: a known cause\n")
file(WRITE "${rows}/00000024.txt"
     "# An accepted deviation within the import's 0.01 mm.\n"
     "parametric: #0\n"
     "surface deviation: 0.02\n"
     "accepted deviation: 0.01 mm on the stored body of 229 faces: a known cause\n")
file(WRITE "${rows}/00000025.txt"
     "# An accepted deviation without its why.\n"
     "parametric: #0\n"
     "surface deviation: 0.03\n"
     "accepted deviation: 0.025 mm on the stored body of 229 faces\n")
file(WRITE "${rows}/00000026.txt"
     "# A script that checks more of the design's run, with its traces (mitcad#6053).\n"
     "parametric: #0\n"
     "check script: f3d-relationship-contexts-test.cmake\n"
     "check traces: MITCAD_PATTERN_TRACE=1 MITCAD_LOG_TIMING=1\n"
     "check saved: yes\n")
file(WRITE "${rows}/00000027.txt"
     "# A check script outside tools/cli.\n"
     "parametric: #0\n"
     "check script: ../f3d-designs.cmake\n")
file(WRITE "${rows}/00000028.txt"
     "# A check script that is not there.\n"
     "parametric: #0\n"
     "check script: no-such-check.cmake\n")
file(WRITE "${rows}/00000029.txt"
     "# Traces without the script that reads them.\n"
     "parametric: #0\n"
     "check traces: MITCAD_PATTERN_TRACE=1\n")
file(WRITE "${rows}/0000002a.txt"
     "# Traces that are not switches.\n"
     "parametric: #0\n"
     "check script: f3d-relationship-contexts-test.cmake\n"
     "check traces: PATTERN_TRACE=1\n")
# Every row above with its design's size, then one without it and one that
# is not whole bytes (mitcad#7556).
file(GLOB sized_rows "${rows}/*.txt")
foreach(path IN LISTS sized_rows)
  file(APPEND "${path}" "file size: 4711\n")
endforeach()
file(WRITE "${rows}/00000032.txt" "parametric: #0\n")
file(WRITE "${rows}/00000033.txt" "parametric: #0\nfile size: 12 kB\n")

f3d_design_rows_read("${rows}")
if(NOT f3d_file_sizes STREQUAL "0000000a:4711;0000000f:4711;00000016:4711;00000021:4711;00000026:4711")
  list(APPEND failures "the designs' file sizes read as \"${f3d_file_sizes}\", not 4711 for each good row")
endif()
if(NOT f3d_departure_fails STREQUAL "0000000a:Fillet2,Fillet3")
  list(APPEND failures "the designs whose departure fails read as \"${f3d_departure_fails}\", not 0000000a:Fillet2,Fillet3")
endif()
if(NOT f3d_accepted_deviations STREQUAL "00000021:229:0.025")
  list(APPEND failures "the designs' accepted deviations read as \"${f3d_accepted_deviations}\", not 00000021:229:0.025")
endif()
if(NOT f3d_check_scripts STREQUAL "00000026:f3d-relationship-contexts-test.cmake"
   OR NOT f3d_check_traces STREQUAL "00000026:MITCAD_PATTERN_TRACE=1 MITCAD_LOG_TIMING=1"
   OR NOT f3d_check_saved STREQUAL "00000026")
  list(APPEND failures "the designs' check scripts read as \"${f3d_check_scripts}\" with the traces \"${f3d_check_traces}\" and saved for \"${f3d_check_saved}\", not 00000026's")
endif()
set(expected_designs "0000000a|#0,#1,Extrude2|#1|60|1e-6|#2|yes|0.01|120|17|" "0000000f|#3|||||||||"
                     "00000016|#0,#1|||||||||yes" "00000021|#0||||||0.026|||" "00000026|#0|||||||||")
if(NOT f3d_designs STREQUAL expected_designs)
  list(APPEND failures "the good rows read as \"${f3d_designs}\", not \"${expected_designs}\"")
endif()
if(NOT f3d_in_reference_folder STREQUAL "0000000a")
  list(APPEND failures "the reference folder's designs read as \"${f3d_in_reference_folder}\", not 0000000a")
endif()
if(NOT f3d_out_of_test STREQUAL "0000000c")
  list(APPEND failures "the designs out of the test read as \"${f3d_out_of_test}\", not 0000000c")
endif()
if(NOT f3d_check_memory STREQUAL "0000000a:3000")
  list(APPEND failures "the designs' check memory read as \"${f3d_check_memory}\", not 0000000a:3000")
endif()
if(NOT f3d_deviation_trace STREQUAL "0000000a")
  list(APPEND failures "the designs with the deviation trace read as \"${f3d_deviation_trace}\", not 0000000a")
endif()
if(NOT f3d_carried STREQUAL "0000000a:#1,Extrude2")
  list(APPEND failures "the designs' carried items read as \"${f3d_carried}\", not 0000000a:#1,Extrude2")
endif()
if(NOT f3d_body_traced STREQUAL "0000000a")
  list(APPEND failures "the designs with a body trace read as \"${f3d_body_traced}\", not 0000000a")
endif()
if(NOT f3d_after_replay_limits STREQUAL "0000000a:15")
  list(APPEND failures "the designs' limits after the replay read as \"${f3d_after_replay_limits}\", not 0000000a:15")
endif()
# (A value may list items, comma separated, mitcad#5600.)
if(NOT f3d_probes STREQUAL
   "00000016:MITCAD_THREAD_WHOLE=0 MITCAD_THREAD_JOIN_ARCS=1 MITCAD_IMPORT_DUMP_ITEMS=Chamfer2,Extrude4")
  list(APPEND failures "the designs' probes read as \"${f3d_probes}\", not 00000016's three switches")
endif()
# (The fallback items, mitcad#5689.)
if(NOT f3d_fallbacks STREQUAL "0000000a:#3,Fillet4,#5")
  list(APPEND failures "the designs' fallback items read as \"${f3d_fallbacks}\", not 0000000a:#3,Fillet4,#5")
endif()
# (Those broken in the design, mitcad#5112.)
if(NOT f3d_broken_in_design STREQUAL "0000000a:#5")
  list(APPEND failures "the designs' broken items read as \"${f3d_broken_in_design}\", not 0000000a:#5")
endif()
list(LENGTH f3d_row_problems problem_count)
if(NOT problem_count EQUAL 32)
  list(APPEND failures "${problem_count} problems, not 32 (one per broken file): ${f3d_row_problems}")
endif()
foreach(broken IN ITEMS "0000000b.txt line 3" "0000000d.txt line 2" 0000000e.txt "00000010.txt line 1" "00000011.txt line 3"
                        "00000012.txt line 3" "00000013.txt line 3" "00000014.txt line 3" "00000015.txt line 3"
                        "00000017.txt line 3" 00000018.txt 00000019.txt "0000001a.txt line 3" "0000001b.txt line 3"
                        "0000001c.txt line 3" 0000001d.txt "0000001e.txt line 3" 0000001f.txt "00000020.txt line 3"
                        00000030.txt 00000031.txt 00000032.txt "00000033.txt line 2"
                        00000022.txt 00000023.txt "00000024.txt line 4" "00000025.txt line 4"
                        "00000027.txt line 3" "00000028.txt line 3" 00000029.txt "0000002a.txt line 4"
                        notarow.cmake)
  set(named FALSE)
  foreach(problem IN LISTS f3d_row_problems)
    if(problem MATCHES "^rows/${broken}: ")
      set(named TRUE)
    endif()
  endforeach()
  if(NOT named)
    list(APPEND failures "no problem names rows/${broken}: ${f3d_row_problems}")
  endif()
endforeach()
foreach(problem IN LISTS f3d_row_problems)
  if(problem MATCHES "0000000a|0000000c|0000000f|00000016|00000021|00000026")
    list(APPEND failures "a problem names a good row file: ${problem}")
  endif()
endforeach()

# A row's check script on a run's files (mitcad#6053): a text and a trace
# with all it asks for pass; a text with a relationship that is not
# parametric is the design's problem, with the script's own words kept, and
# so is a trace of a copy that evaluates for long and takes no results
# (mitcad#6206), a trace without a rounding of edge groups apart built in one
# go and one with such a rounding that failed in one go (mitcad#6214,
# mitcad#6346). No design is imported here, so every file of the run that the
# script reads is written here, with all that the script asks for: a line the
# script begins to ask for goes into script_copies or script_rounding too.
set(script_work "${WORK}/check-script")
file(MAKE_DIRECTORY "${script_work}")
set(script_text "documents referred to: 5 linked from their files, 0 not\n"
                "14 timeline items: 6 parametric, 0 partial, 0 fallback, 8 skipped, replay matches\n"
                "relationships: 6 constraint sets, 15 of 15 constraints as rows\n")
foreach(n RANGE 1 6)
  list(APPEND script_text "  ${n} GeometricRelationship${n} GeometricRelationship parametric\n")
endforeach()
string(JOIN "" script_text ${script_text})
string(REPLACE "skipped, replay" "skipped; replay" script_text "${script_text}")
file(WRITE "${script_work}/00000026.txt" "${script_text}")
# (The trace's lines as core/import-replay/src/references.rs and fillet_trace
# in geometry/src/dressup.cpp write them.)
string(CONCAT script_copies
     "import: [1.20] the copy in Housing: 2 features evaluated, 6.41 s of evaluation (12.82 s of the wall clock); the longest of 0.5 s or more: []\n"
     "import: [1.20] the copy in Housing: 7 results taken from its document; the first evaluated apart in each component: []\n"
     "import: [1.90] the copy in Rail: 0 features evaluated, 0.00 s of evaluation; the longest of 0.5 s or more: []\n"
     "import: [1.90] the copy in Rail: 4 results taken from its document; the first evaluated apart in each component: []\n")
set(script_rounding "dressup-trace: fillet F12: all groups together at their exact size: built in 0.84 s\n")
file(WRITE "${script_work}/00000026.trace" "${script_copies}${script_rounding}")
f3d_design_check_script(00000026 f3d-relationship-contexts-test.cmake "${script_work}")
if(NOT f3d_script_problem STREQUAL "" OR NOT f3d_script_out MATCHES "every relationship parametric"
   OR NOT f3d_script_out MATCHES "2 copies, 11 results taken from their documents"
   OR NOT f3d_script_out MATCHES "copy 1, 2 features in 6\\.41 s \\(12\\.82 s of the wall clock\\), limit "
   OR NOT f3d_script_out MATCHES "1 roundings of edge groups apart built in one go")
  list(APPEND failures "a check script on a good run gave the problem \"${f3d_script_problem}\" and printed: ${f3d_script_out}")
endif()
string(REPLACE "GeometricRelationship4 GeometricRelationship parametric"
               "GeometricRelationship4 GeometricRelationship fallback" script_bad_text "${script_text}")
file(WRITE "${script_work}/00000026.txt" "${script_bad_text}")
f3d_design_check_script(00000026 f3d-relationship-contexts-test.cmake "${script_work}")
if(NOT f3d_script_problem MATCHES "^00000026: f3d-relationship-contexts-test.cmake failed"
   OR NOT f3d_script_out MATCHES "GeometricRelationship4: ")
  list(APPEND failures "a check script on a bad run gave the problem \"${f3d_script_problem}\" and printed: ${f3d_script_out}")
endif()
file(WRITE "${script_work}/00000026.txt" "${script_text}")
file(WRITE "${script_work}/00000026.trace"
     "import: [14.10] the copy in Housing: 9 features evaluated, 12.40 s of evaluation; the longest of 0.5 s or more: []\n"
     "import: [14.10] the copy in Housing: 0 results taken from its document; the first evaluated apart in each component: []\n"
     "${script_rounding}")
# (The script's 10 s are not lengthened here: the trace is this test's.)
set(time_scale "$ENV{MITCAD_TEST_TIME_SCALE}")
set(ENV{MITCAD_TEST_TIME_SCALE} 1)
f3d_design_check_script(00000026 f3d-relationship-contexts-test.cmake "${script_work}")
set(ENV{MITCAD_TEST_TIME_SCALE} "${time_scale}")
if(NOT f3d_script_problem MATCHES "^00000026: f3d-relationship-contexts-test.cmake failed"
   OR NOT f3d_script_out MATCHES "copy 1 evaluated 9 features in 12 s, 10 s or more"
   OR NOT f3d_script_out MATCHES "the copies: 1, 0 results taken from their documents")
  list(APPEND failures "a check script on a slow copy's trace gave the problem \"${f3d_script_problem}\" and printed: ${f3d_script_out}")
endif()
# (The good run's copies without its rounding: that is the one fault.)
file(WRITE "${script_work}/00000026.trace" "${script_copies}")
f3d_design_check_script(00000026 f3d-relationship-contexts-test.cmake "${script_work}")
if(NOT f3d_script_problem MATCHES "^00000026: f3d-relationship-contexts-test.cmake failed"
   OR NOT f3d_script_out MATCHES "6de035fa:[ \n]+no rounding of edge groups apart in the trace"
   OR f3d_script_out MATCHES "the copies: |a rounding not built in one go")
  list(APPEND failures "a check script on a trace without a rounding built in one go gave the problem \"${f3d_script_problem}\" and printed: ${f3d_script_out}")
endif()
# (One rounding built in one go, another not.)
file(WRITE "${script_work}/00000026.trace"
     "${script_copies}${script_rounding}"
     "dressup-trace: fillet F15: all groups together at their exact size: failed in 2.10 s: no result\n")
f3d_design_check_script(00000026 f3d-relationship-contexts-test.cmake "${script_work}")
if(NOT f3d_script_problem MATCHES "^00000026: f3d-relationship-contexts-test.cmake failed"
   OR NOT f3d_script_out MATCHES "a rounding not built in one go: F15: all groups together at their exact size: failed"
   OR f3d_script_out MATCHES "no rounding of edge groups apart|the copies: ")
  list(APPEND failures "a check script on a trace of a rounding not built in one go gave the problem \"${f3d_script_problem}\" and printed: ${f3d_script_out}")
endif()

# One design's row alone, as a child of the parallel run reads it.
f3d_design_rows_read("${rows}" 0000000a)
if(NOT f3d_designs STREQUAL "0000000a|#0,#1,Extrude2|#1|60|1e-6|#2|yes|0.01|120|17|" OR f3d_row_problems
   OR NOT f3d_body_traced STREQUAL "0000000a")
  list(APPEND failures "0000000a alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\" (body trace \"${f3d_body_traced}\")")
endif()
if(NOT f3d_after_replay_limits STREQUAL "0000000a:15")
  list(APPEND failures "0000000a alone read its time after the replay as \"${f3d_after_replay_limits}\", not 0000000a:15")
endif()
f3d_design_rows_read("${rows}" 0000000b)
if(f3d_designs OR NOT f3d_row_problems MATCHES "^rows/0000000b.txt line 3: ")
  list(APPEND failures "0000000b alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${rows}" 00000099)
if(f3d_designs OR NOT f3d_row_problems MATCHES "^rows/00000099.txt: no such row file")
  list(APPEND failures "a design without a row file read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
# (The design is saved for a check script only: a folder of its own, so the
# shared one's count stays.)
set(saved_rows "${WORK}/saved-rows")
file(MAKE_DIRECTORY "${saved_rows}")
file(WRITE "${saved_rows}/0000002b.txt"
     "# A saved design without the script that reads it.\n"
     "parametric: #0\n"
     "check saved: yes\n")
file(WRITE "${saved_rows}/0000002c.txt"
     "# A saved design that is not yes.\n"
     "parametric: #0\n"
     "check script: f3d-relationship-contexts-test.cmake\n"
     "check saved: no\n")
f3d_design_rows_read("${saved_rows}")
if(f3d_designs OR f3d_check_saved
   OR NOT f3d_row_problems MATCHES "0000002b.txt: \"check saved\" without a \"check script\""
   OR NOT f3d_row_problems MATCHES "0000002c.txt line 4: \"check saved\" is \"yes\" or left out")
  list(APPEND failures "rows with a wrong check saved read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
# (The time after the replay is whole seconds, mitcad#5256: a folder of its
# own, so the shared one's count stays.)
set(after_rows "${WORK}/after-rows")
file(MAKE_DIRECTORY "${after_rows}")
file(WRITE "${after_rows}/0000001c.txt"
     "# The time after the replay is whole seconds (mitcad#5256).\n"
     "parametric: #0\n"
     "after the replay: 2.5\n")
f3d_design_rows_read("${after_rows}")
if(f3d_designs OR f3d_after_replay_limits
   OR NOT f3d_row_problems MATCHES "^after-rows/0000001c.txt line 3: \"after the replay\" is not a whole number")
  list(APPEND failures "a time after the replay of 2.5 s read as \"${f3d_designs}\" (\"${f3d_after_replay_limits}\") "
                       "with \"${f3d_row_problems}\"")
endif()

# The row of a copy outside any reference folder (mitcad#4243): its own id,
# in the folder and alone; with `reference folder: yes` it is a problem.
set(outside "${WORK}/outside")
file(MAKE_DIRECTORY "${outside}")
file(WRITE "${outside}/0000000a.txt" "parametric: #0\nreference folder: yes\nfile size: 9\n")
file(WRITE "${outside}/0000000a-outside.txt" "# The copy outside the folder.\nparametric: #0\nfile size: 9\n")
file(WRITE "${outside}/0000000b-outside.txt" "parametric: #0\nreference folder: yes\nfile size: 9\n")
f3d_design_rows_read("${outside}")
if(NOT f3d_designs STREQUAL "0000000a-outside|#0|||||||||;0000000a|#0|||||||||"
   OR NOT f3d_in_reference_folder STREQUAL "0000000a"
   OR NOT f3d_row_problems MATCHES "^outside/0000000b-outside.txt: ")
  list(APPEND failures "the outside rows read as \"${f3d_designs}\" (reference folder \"${f3d_in_reference_folder}\") "
                       "with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${outside}" 0000000a-outside)
if(NOT f3d_designs STREQUAL "0000000a-outside|#0|||||||||" OR f3d_row_problems)
  list(APPEND failures "0000000a-outside alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()

# The designs' files found by their sizes and contents (mitcad#7556): the
# reference folder's copy and the one outside it each for its own entry,
# only files of a size still looked for read, none after the last is found
# (the files read: another content of the size, then the two copies).
set(find "${WORK}/find")
file(WRITE "${find}/one/a.f3d" "design B")
file(WRITE "${find}/one/b.refs/d.f3d" "design A")
file(WRITE "${find}/one/c.f3d" "design A")
file(WRITE "${find}/one/d.f3d" "a longer design")
file(WRITE "${find}/one/e.f3d" "design C")
file(WRITE "${find}/two/a.f3d" "design D")
file(SHA256 "${find}/one/c.f3d" sum)
string(SUBSTRING "${sum}" 0 8 id)
f3d_design_files_find(FOLDERS "${find}/one" "${find}/two" WANTED "${id}-outside:8" "${id}:8" REFERENCE "${id}")
if(NOT f3d_found STREQUAL "${id};${id}-outside" OR NOT f3d_files_hashed EQUAL 3
   OR NOT f3d_found_path_${id} STREQUAL "${find}/one/b.refs/d.f3d"
   OR NOT f3d_found_path_${id}-outside STREQUAL "${find}/one/c.f3d")
  list(APPEND failures "a design and its copy outside were found as \"${f3d_found}\" with ${f3d_files_hashed} files read, not 3")
endif()
# (Any copy where no rule asks for one, and one that is not there: past the
# first found only the files of the other's size are read.)
f3d_design_files_find(FOLDERS "${find}/one" "${find}/two" WANTED "00000000:15" "${id}:8")
if(NOT f3d_found STREQUAL "${id}" OR NOT f3d_files_hashed EQUAL 3
   OR NOT f3d_found_path_${id} STREQUAL "${find}/one/b.refs/d.f3d")
  list(APPEND failures "a design beside one not there was found as \"${f3d_found}\" with ${f3d_files_hashed} files read, not 3")
endif()

# The designs dealt into parts by their check times (mitcad#4782): the
# longest first, each into the part with the least time so far (the lowest
# number on a tie), designs of the same time by their ids; a row without a
# check time counts F3D_DESIGN_DEFAULT_SECONDS (30).
set(timed "000000d6|#0|||||||30" "000000d1|#0|||||||100" "000000d3|#0|||||||50" "000000d5|#0|||||||"
          "000000d2|#0|||||||90" "000000d4|#0|||||||40")
f3d_design_parts(2 ${timed})
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d4|#0|||||||40;000000d5|#0|||||||"
   OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90;000000d3|#0|||||||50;000000d6|#0|||||||30"
   OR NOT f3d_part_1_seconds EQUAL 170 OR NOT f3d_part_2_seconds EQUAL 170)
  list(APPEND failures "two parts dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s) and \"${f3d_part_2}\" "
                       "(${f3d_part_2_seconds} s)")
endif()
# Their limits: the summed time decides both (170 s against 1.5 * 100 and
# 1.5 * 90 s): 170 + 60 (mitcad#4852; half the sum with half as much
# more, 128 s, left 195 s for a part planned at 170 s, mitcad#5073).
if(NOT f3d_part_1_longest EQUAL 100 OR NOT f3d_part_2_longest EQUAL 90
   OR NOT f3d_part_1_timeout EQUAL 230 OR NOT f3d_part_2_timeout EQUAL 230)
  list(APPEND failures "two parts' longest designs ${f3d_part_1_longest} and ${f3d_part_2_longest} s, "
                       "limits ${f3d_part_1_timeout} and ${f3d_part_2_timeout} s, not 100 and 90 s, 230 and 230 s")
endif()
f3d_design_parts(1 ${timed})
# One part: the sum (340 s) decides over the longest (1.5 * 100 s).
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d2|#0|||||||90;000000d3|#0|||||||50;000000d4|#0|||||||40;000000d5|#0|||||||;000000d6|#0|||||||30"
   OR NOT f3d_part_1_seconds EQUAL 340 OR NOT f3d_part_1_longest EQUAL 100 OR NOT f3d_part_1_timeout EQUAL 400)
  list(APPEND failures "one part dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s, longest ${f3d_part_1_longest} s, "
                       "limit ${f3d_part_1_timeout} s)")
endif()
# A design with a probe (mitcad#5261) counts twice its check time: 000000d6
# 60 s, after 000000d2 (90 s) and before 000000d3 (50 s); its row unchanged.
# The limits are the sums' (190 and 180 s) and 60 s.
set(f3d_probes "000000d6:MITCAD_THREAD_WHOLE=0")
f3d_design_parts(2 ${timed})
set(f3d_probes "")
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d3|#0|||||||50;000000d4|#0|||||||40"
   OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90;000000d6|#0|||||||30;000000d5|#0|||||||"
   OR NOT f3d_part_1_seconds EQUAL 190 OR NOT f3d_part_2_seconds EQUAL 180
   OR NOT f3d_part_1_timeout EQUAL 250 OR NOT f3d_part_2_timeout EQUAL 240)
  list(APPEND failures "two parts with a probed design dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s, "
                       "${f3d_part_1_timeout} s) and \"${f3d_part_2}\" (${f3d_part_2_seconds} s, ${f3d_part_2_timeout} s)")
endif()
# More parts than designs: the rest are empty, with the start time only.
f3d_design_parts(4 "000000d1|#0|||||||100" "000000d2|#0|||||||90")
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100" OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90"
   OR NOT f3d_part_3 STREQUAL "" OR NOT f3d_part_4 STREQUAL "" OR NOT f3d_part_4_seconds EQUAL 0
   OR NOT f3d_part_4_timeout EQUAL 60)
  list(APPEND failures "four parts of two designs dealt as \"${f3d_part_1}\", \"${f3d_part_2}\", \"${f3d_part_3}\", "
                       "\"${f3d_part_4}\" (the last one's limit ${f3d_part_4_timeout} s)")
endif()
# A design longer than a part's share is not left alone in its part: the
# deal gives 000000e1 (300 s) a part of its own, which then takes the
# shortest design (6 s) of the first part with the most designs.
set(long_one "000000e1|#0|||||||300" "000000e2|#0|||||||10" "000000e3|#0|||||||9" "000000e4|#0|||||||8"
             "000000e5|#0|||||||7" "000000e6|#0|||||||6" "000000e7|#0|||||||5")
f3d_design_parts(3 ${long_one})
if(NOT f3d_part_1 STREQUAL "000000e1|#0|||||||300;000000e6|#0|||||||6"
   OR NOT f3d_part_2 STREQUAL "000000e2|#0|||||||10;000000e5|#0|||||||7"
   OR NOT f3d_part_3 STREQUAL "000000e3|#0|||||||9;000000e4|#0|||||||8;000000e7|#0|||||||5"
   OR NOT f3d_part_1_seconds EQUAL 306 OR NOT f3d_part_2_seconds EQUAL 17 OR NOT f3d_part_3_seconds EQUAL 22
   OR NOT f3d_part_1_timeout EQUAL 510 OR NOT f3d_part_2_timeout EQUAL 77 OR NOT f3d_part_3_timeout EQUAL 82)
  list(APPEND failures "three parts with one long design dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s, "
                       "${f3d_part_1_timeout} s), \"${f3d_part_2}\" (${f3d_part_2_seconds} s, ${f3d_part_2_timeout} s), "
                       "\"${f3d_part_3}\" (${f3d_part_3_seconds} s, ${f3d_part_3_timeout} s)")
endif()

# The deal leaves the lab-queued designs out (their copies outside the
# reference folder too) and names them; the others are dealt as before.
set(queue_corpus "${WORK}/queue-corpus")
file(MAKE_DIRECTORY "${queue_corpus}")
file(WRITE "${queue_corpus}/lab-queue.txt" "# file\titems\tdate\twhat\n000000e1\tFillet1\t2026-12-14\tfalls back\n")
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  set(had_${variable} FALSE)
  if(DEFINED ENV{${variable}})
    set(had_${variable} TRUE)
    set(saved_${variable} "$ENV{${variable}}")
  endif()
endforeach()
set(ENV{MITCAD_F3D_CORPUS} "${queue_corpus}")
unset(ENV{MITCAD_F3D_BACKUP})
f3d_design_deal(2 "000000e1|#0|||||||300" "000000e1-outside|#0|||||||300" ${timed})
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  if(had_${variable})
    set(ENV{${variable}} "${saved_${variable}}")
  else()
    unset(ENV{${variable}})
  endif()
endforeach()
if(NOT f3d_queued_rows STREQUAL "000000e1|#0|||||||300;000000e1-outside|#0|||||||300"
   OR NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d4|#0|||||||40;000000d5|#0|||||||"
   OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90;000000d3|#0|||||||50;000000d6|#0|||||||30")
  list(APPEND failures "the deal with 000000e1 in the lab queue left out \"${f3d_queued_rows}\" and dealt \"${f3d_part_1}\" "
                       "and \"${f3d_part_2}\"")
endif()

# A design with a test of its own is in no part (mitcad#6060); its limit is
# 1.5 * 201 = 301.5 -> 302 and 60 s, twice that time with a probe, and the
# floor of 240 and 60 s for a short check time or none.
set(f3d_own_tests "000000d1;000000d5")
f3d_design_shared_rows(shared ${timed})
if(NOT shared STREQUAL "000000d6|#0|||||||30;000000d3|#0|||||||50;000000d2|#0|||||||90;000000d4|#0|||||||40")
  list(APPEND failures "the rows without 000000d1 and 000000d5 are \"${shared}\"")
endif()
set(f3d_own_tests "")
set(f3d_probes "000000f2:MITCAD_THREAD_WHOLE=0")
foreach(case IN ITEMS "000000f1 201 362" "000000f2 201 663" "000000f3 36 300")
  string(REPLACE " " ";" case "${case}")
  list(GET case 0 own_id)
  list(GET case 1 own_seconds)
  list(GET case 2 expected)
  f3d_design_own_timeout(limit "${own_id}|#0|||||||${own_seconds}")
  if(NOT limit EQUAL expected)
    list(APPEND failures "the own test of ${own_id} (${own_seconds} s) has a limit of ${limit} s, not ${expected} s")
  endif()
endforeach()
f3d_design_own_timeout(limit "000000f4|#0|||||||")
if(NOT limit EQUAL 300)
  list(APPEND failures "an own test without a check time has a limit of ${limit} s, not 300 s")
endif()
set(f3d_probes "")

# The limit itself, rounded up to whole seconds: 1.5 * 3 = 4.5 -> 5
# (mitcad#5073), the sum 16 over 1.5 * 3 (mitcad#4852), 1.5 * 1 = 1.5 -> 2.
foreach(case IN ITEMS "5 3 65" "16 3 76" "1 1 62" "0 0 60")
  string(REPLACE " " ";" case "${case}")
  list(GET case 0 sum)
  list(GET case 1 longest)
  list(GET case 2 expected)
  f3d_design_part_timeout(timeout ${sum} ${longest})
  if(NOT timeout EQUAL expected)
    list(APPEND failures "a part of ${sum} s, its longest design ${longest} s, has the limit ${timeout} s, not ${expected} s")
  endif()
endforeach()

# The final bodies against the stored ones (mitcad#4794), on reports of two
# stored bodies: the first 12 faces where the file has 10 (0.0078125 mm
# apart where measured, a binary fraction the JSON reader gives back as
# written), the second 19 against 20 and not measured, a third with no body
# in the import. A difference of 3 faces in all.
set(bodies_json
    "{\"file\":\"B1\",\"file_faces\":10,\"mitcad_faces\":12,\"max_deviation\":0.0078125},"
    "{\"file\":\"B2\",\"file_faces\":20,\"mitcad_faces\":19},"
    "{\"file\":\"B3\",\"file_faces\":8}")
string(CONCAT faces_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":[" ${bodies_json} "]}]}")
# (A row without either key: the file's face counts, the geometric tolerance.)
f3d_design_body_checks("${faces_report}" d1 "" "")
if(NOT f3d_body_problems MATCHES "^d1: the final bodies' face counts differ from the stored ones' by 3 faces in all, more than the row's face difference \\(0\\): B1 12 faces, the file's 10, B2 19 faces, the file's 20$"
   OR f3d_body_notes)
  list(APPEND failures "a 3-face difference with no face difference in the row gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()
# (Its known difference: nothing; a larger one in the row: a note to lower it.)
f3d_design_body_checks("${faces_report}" d1 "" 3)
if(f3d_body_problems OR f3d_body_notes)
  list(APPEND failures "a 3-face difference with face difference 3 gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()
f3d_design_body_checks("${faces_report}" d1 "" 5)
if(f3d_body_problems OR NOT f3d_body_notes MATCHES "^d1: .* by 3 faces in all, fewer than the row's face difference \\(5\\): lower the row$")
  list(APPEND failures "a 3-face difference with face difference 5 gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()
# (The file's splits and slivers, mitcad#4832: 80 faces against the file's
# 97 of which 17 are its splits and slivers are the file's faces; 79 are
# one face apart, 98 one too.)
foreach(case IN ITEMS "80 0" "90 0" "79 1" "98 1")
  string(REPLACE " " ";" case "${case}")
  list(GET case 0 own)
  list(GET case 1 expected)
  string(CONCAT split_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":["
         "{\"file\":\"B1\",\"file_faces\":97,\"mitcad_faces\":${own},\"file_split_faces\":17,\"max_deviation\":0.001}"
         "]}]}")
  f3d_design_body_checks("${split_report}" d2 "" "")
  if(expected EQUAL 0 AND (f3d_body_problems OR f3d_body_notes))
    list(APPEND failures "${own} faces against the file's 97 with 17 splits and slivers gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
  endif()
  if(expected EQUAL 1 AND NOT f3d_body_problems MATCHES "^d2: the final bodies' face counts differ from the stored ones' by 1 faces in all, more than the row's face difference \\(0\\): B1 ${own} faces, the file's 97 \\(17 of them its splits and slivers\\)$")
    list(APPEND failures "${own} faces against the file's 97 with 17 splits and slivers gave \"${f3d_body_problems}\"")
  endif()
endforeach()
# (The row's surface deviation: every stored body measured, within it.)
f3d_design_body_checks("${faces_report}" d1 0.005 3)
list(LENGTH f3d_body_problems deviation_count)
if(NOT deviation_count EQUAL 3
   OR NOT f3d_body_problems MATCHES "d1: the body of B1 lies up to 0.0078125 mm from the stored one, more than 0.005 mm"
   OR NOT f3d_body_problems MATCHES "d1: the stored body B2 has no surface deviation measured"
   OR NOT f3d_body_problems MATCHES "d1: the stored body B3 has no surface deviation measured")
  list(APPEND failures "a surface deviation of 0.005 mm gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("${faces_report}" d1 0.01 3)
if(NOT f3d_body_problems STREQUAL "d1: the stored body B2 has no surface deviation measured;d1: the stored body B3 has no surface deviation measured")
  list(APPEND failures "a surface deviation of 0.01 mm gave \"${f3d_body_problems}\"")
endif()
# (Without it: the report's geometric tolerance, bodies not measured left out.)
string(REPLACE "\"geometric_tolerance\":0.01" "\"geometric_tolerance\":0.00390625" tight_report "${faces_report}")
f3d_design_body_checks("${tight_report}" d1 "" 3)
if(NOT f3d_body_problems STREQUAL "d1: the body of B1 lies up to 0.0078125 mm from the stored one, more than 0.00390625 mm (the import's geometric tolerance, as the row gives no surface deviation)")
  list(APPEND failures "a geometric tolerance of 0.00390625 mm gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("{\"designs\":[{\"bodies\":[]}]}" d2 "" "")
if(f3d_body_problems OR f3d_body_notes)
  list(APPEND failures "a report without bodies and a row without either key gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("{\"designs\":[{\"bodies\":[]}]}" d2 0.01 "")
if(NOT f3d_body_problems STREQUAL "d2: no stored body compared")
  list(APPEND failures "a report without bodies and a surface deviation in the row gave \"${f3d_body_problems}\"")
endif()
# (A body whose comparison ran out of time, mitcad#4992: with the row's
# surface deviation, measured when every face of both had a point measured,
# not otherwise; without it, its distances are checked as measured.)
string(CONCAT part_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":["
       "{\"file\":\"B1\",\"file_faces\":31,\"mitcad_faces\":31,\"max_deviation\":0.0625,"
       "\"deviation_in_part\":{\"measured\":560,\"points\":1350,\"every_face\":true}},"
       "{\"file\":\"B2\",\"file_faces\":59,\"mitcad_faces\":59,\"max_deviation\":0.000005,"
       "\"deviation_in_part\":{\"measured\":561,\"points\":1350,\"every_face\":false}}"
       "]}]}")
f3d_design_body_checks("${part_report}" d3 0.07 "")
if(NOT f3d_body_problems STREQUAL "d3: the stored body B2 was measured in part only (561 of 1350 points, not every face) before the comparison's time ran out")
  list(APPEND failures "bodies measured in part with a surface deviation in the row gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("${part_report}" d3 "" "")
if(NOT f3d_body_problems STREQUAL "d3: the body of B1 lies up to 0.0625 mm from the stored one, more than 0.01 mm (the import's geometric tolerance, as the row gives no surface deviation)")
  list(APPEND failures "bodies measured in part without a surface deviation in the row gave \"${f3d_body_problems}\"")
endif()
# (The row's surface deviation at least, mitcad#4992: every stored body
# measured completely, the largest distance reaching it, each body's
# reading and each side's time in the notes.)
string(CONCAT sides "\"deviation_sides\":["
       "{\"max\":0.0625,\"measured\":600,\"points\":600,\"every_face\":true,\"seconds\":1.5,"
       "\"searched\":12,\"searched_seconds\":0.25,\"free_form_seconds\":0.125,\"classified_seconds\":0.5},"
       "{\"max\":0.0625,\"measured\":650,\"points\":650,\"every_face\":true,\"seconds\":0.5,"
       "\"searched\":0,\"searched_seconds\":0,\"free_form_seconds\":0,\"classified_seconds\":0.25}]")
string(CONCAT whole_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":["
       "{\"file\":\"B1\",\"file_faces\":31,\"mitcad_faces\":31,\"max_deviation\":0.0625,${sides}},"
       "{\"file\":\"B2\",\"file_faces\":59,\"mitcad_faces\":59,\"max_deviation\":0}"
       "]}]}")
f3d_design_body_checks("${whole_report}" d4 0.07 "" 0.05)
# (Each body's reading, then the largest distance measured against the
# row's surface deviation, mitcad#5252.)
list(LENGTH f3d_body_notes note_count)
if(f3d_body_problems OR NOT note_count EQUAL 3)
  list(APPEND failures "bodies measured completely, 0.0625 mm, with surface deviation at least 0.05 gave \"${f3d_body_problems}\" and notes \"${f3d_body_notes}\"")
else()
  list(GET f3d_body_notes 0 note)
  set(expected_note "d4: the body of B1 lies up to 0.0625 mm from the stored one: the replay's 600 of 600 points up to 0.0625 mm in 1.5 s (12 searched through every face and edge near them in 0.25 s, free-form faces' searches 0.125 s, whether points lie in faces 0.5 s), the file's 650 of 650 points up to 0.0625 mm in 0.5 s (0 searched through every face and edge near them in 0 s, free-form faces' searches 0 s, whether points lie in faces 0.25 s)")
  if(NOT note STREQUAL expected_note)
    list(APPEND failures "the reading of a body measured completely was noted as \"${note}\", not \"${expected_note}\"")
  endif()
endif()
f3d_design_body_checks("${whole_report}" d4 0.07 "" 0.0625)
if(f3d_body_problems)
  list(APPEND failures "a largest distance equal to the surface deviation at least gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("${whole_report}" d4 0.07 "" 0.07)
if(NOT f3d_body_problems STREQUAL "d4: the bodies lie up to 0.0625 mm from the stored ones (B1), less than the row's surface deviation at least (0.07 mm): the comparison missed the known difference, or it is gone (then lower the row)")
  list(APPEND failures "a largest distance under the surface deviation at least gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("${part_report}" d3 0.07 "" 0.05)
list(LENGTH f3d_body_problems least_count)
if(NOT least_count EQUAL 3
   OR NOT f3d_body_problems MATCHES "d3: the stored body B1 was measured in part \\(560 of 1350 points\\) before the comparison's time ran out: the row's surface deviation at least \\(0.05 mm\\) asks every point of both sides")
  list(APPEND failures "bodies measured in part with surface deviation at least gave \"${f3d_body_problems}\"")
endif()
# The key in a row: a number, with a surface deviation it does not exceed;
# the row's twelfth field only where given.
set(least_rows "${WORK}/least")
file(MAKE_DIRECTORY "${least_rows}")
file(WRITE "${least_rows}/000000a1.txt" "parametric: #0\nsurface deviation: 0.07\nsurface deviation at least: 0.05\nfile size: 9\n")
file(WRITE "${least_rows}/000000a2.txt" "parametric: #0\nsurface deviation at least: 0.05\n")
file(WRITE "${least_rows}/000000a3.txt" "parametric: #0\nsurface deviation: 0.07\nsurface deviation at least: 0.08\n")
file(WRITE "${least_rows}/000000a4.txt" "parametric: #0\nsurface deviation: 0.07\nsurface deviation at least: some\n")
f3d_design_rows_read("${least_rows}")
list(LENGTH f3d_row_problems least_problems)
if(NOT f3d_designs STREQUAL "000000a1|#0||||||0.07||||0.05" OR NOT least_problems EQUAL 3
   OR NOT f3d_row_problems MATCHES "least/000000a2.txt: \"surface deviation at least\" without a \"surface deviation\""
   OR NOT f3d_row_problems MATCHES "least/000000a3.txt: \"surface deviation at least\" \\(0.08\\) above the \"surface deviation\" \\(0.07\\)"
   OR NOT f3d_row_problems MATCHES "least/000000a4.txt line 3: ")
  list(APPEND failures "the rows with surface deviation at least read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
# (A body of over the comparison's 300 faces left without a deviation,
# mitcad#5252 and #5240: with the row's surface deviation a note, not a failure; a
# small body not measured still fails; the largest distance measured is
# named.)
string(CONCAT large_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":["
       "{\"file\":\"B1\",\"file_faces\":10,\"mitcad_faces\":10,\"max_deviation\":0.25},"
       "{\"file\":\"B2\",\"file_faces\":434,\"mitcad_faces\":445},"
       "{\"file\":\"B3\",\"file_faces\":20,\"mitcad_faces\":20}"
       "]}]}")
f3d_design_body_checks("${large_report}" d5 0.5 11)
if(NOT f3d_body_problems STREQUAL "d5: the stored body B3 has no surface deviation measured"
   OR NOT f3d_body_notes STREQUAL "d5: the stored body B2 is not measured: over the comparison's 300 faces;d5: the bodies measured lie up to 0.25 mm from the stored ones, the row's surface deviation 0.5 mm")
  list(APPEND failures "a body of over 300 faces with a surface deviation in the row gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()

# The body trace (mitcad#5255): each stored body's line, then the trace's
# lines telling where the bodies leave their states, each item's line
# before the first of its own (not an item without one, nor before the
# final comparison), brackets and semicolons shown as parentheses and
# commas; the measures' lines limited, the rest counted. Bodies that are
# the stored ones give one line.
string(CONCAT traced_report "{\"designs\":[{\"replay_result\":\"differs\",\"bodies\":["
       "{\"file\":\"B1\",\"mitcad\":\"F4.b0 Body2\",\"file_faces\":9,\"mitcad_faces\":10,"
       "\"volume_difference\":0.125,\"max_deviation\":0.25},"
       "{\"file\":\"B2\",\"mitcad\":\"F9.b0 Body3\",\"file_faces\":434,\"mitcad_faces\":445,"
       "\"volume_difference\":-0.0625}"
       "]}]}")
string(CONCAT traced_trace "import: [0.50] file read: inputs found in 0.10 s\n"
       "import: [1.00] item 1: Sketch1\n"
       "import: [1.10] item 2: Revolve1\n"
       "import: [1.20] Revolve1: measures [1.0 mm3] against its state's [1.1 mm3]\n"
       "import: [2.00] item 3: Fillet1\n"
       "geometry: faces on one surface left in pieces by the merge (2 faces on one torus): F5:fillet(a), F5:fillet(b)\n"
       "import: [2.10] Fillet1: face counts [10] against its state's [9]\n"
       "import: [2.10] Fillet1: faces only in the replay: [torus 1.5]; only in the file's state 3: [torus 3.0]\n"
       "import: [3.00] item 4: Extrude1\n"
       "import: [3.10] Extrude1: measures [2.0 mm3] against its state's [2.1 mm3]\n"
       "import: [3.10] Extrude1: -> its state 4 (1e-9)\n"
       "import: comparing B1 (9 faces) with F4.b0 Body2 (10 faces), volumes 1 / 1\n")
f3d_design_body_trace("${traced_report}" "${traced_trace}" d6)
set(expected_trace
    "d6 body: the stored B1 as F4.b0 Body2: 10 faces, the file's 9, volume 0.125 (relative) off, surfaces up to 0.25 mm apart"
    "d6 body: the stored B2 as F9.b0 Body3: 445 faces, the file's 434, volume -0.0625 (relative) off, surfaces not measured (over the comparison's 300 faces)"
    "d6 trace: import: (1.10) item 2: Revolve1"
    "d6 trace: import: (1.20) Revolve1: measures (1.0 mm3) against its state's (1.1 mm3)"
    "d6 trace: import: (2.00) item 3: Fillet1"
    "d6 trace: geometry: faces on one surface left in pieces by the merge (2 faces on one torus): F5:fillet(a), F5:fillet(b)"
    "d6 trace: import: (2.10) Fillet1: face counts (10) against its state's (9)"
    "d6 trace: import: (2.10) Fillet1: faces only in the replay: (torus 1.5), only in the file's state 3: (torus 3.0)"
    "d6 trace: import: (3.00) item 4: Extrude1"
    "d6 trace: import: (3.10) Extrude1: measures (2.0 mm3) against its state's (2.1 mm3)"
    "d6 trace: import: comparing B1 (9 faces) with F4.b0 Body2 (10 faces), volumes 1 / 1")
if(NOT f3d_body_trace_lines STREQUAL expected_trace)
  list(APPEND failures "the body trace gave \"${f3d_body_trace_lines}\", not \"${expected_trace}\"")
endif()
set(measures_limit ${F3D_BODY_TRACE_MEASURES})
set(F3D_BODY_TRACE_MEASURES 1)
f3d_design_body_trace("${traced_report}" "${traced_trace}" d6)
set(F3D_BODY_TRACE_MEASURES ${measures_limit})
list(GET f3d_body_trace_lines -1 last_trace)
list(FIND f3d_body_trace_lines "d6 trace: import: (3.00) item 4: Extrude1" item_shown)
if(NOT last_trace STREQUAL "d6 trace: ... 1 more lines" OR NOT item_shown EQUAL -1)
  list(APPEND failures "with one measures line the body trace gave \"${f3d_body_trace_lines}\"")
endif()
f3d_design_body_trace("{\"designs\":[{\"replay_result\":\"matching\",\"bodies\":[]}]}" "${traced_trace}" d7)
if(NOT f3d_body_trace_lines STREQUAL "d7: the final bodies are the stored ones")
  list(APPEND failures "matching bodies gave the body trace \"${f3d_body_trace_lines}\"")
endif()

# The carried items (mitcad#5252, the checks of the former
# f3d.sweep_carried): an import report and the design it saved, with a
# base feature's body data to be left out. Extrude1 (#1) has nothing after
# it; Fillet1 (#2) a base feature of another component and one the warnings
# name as the start of the next item, Fillet2; Fillet2 (#3) a base feature
# of its own component; Chamfer1 (#4) is not verified; Fillet3 (#5) falls
# back (the parametric check's), and #9 is not in the report.
string(CONCAT carried_report "{\"designs\":[{\"warnings\":[\"Base2 brings the bodies to the file's state before Fillet2\"],"
       "\"items\":["
       "{\"index\":0,\"name\":\"Sketch1\",\"type\":\"Sketch\",\"outcome\":\"parametric\",\"features\":[\"F1\"]},"
       "{\"index\":1,\"name\":\"Extrude1\",\"type\":\"ExtrudeFeature\",\"outcome\":\"parametric\",\"verified\":true,\"features\":[\"F2\"]},"
       "{\"index\":2,\"name\":\"Fillet1\",\"type\":\"FilletFeature\",\"outcome\":\"parametric\",\"verified\":true,\"features\":[\"F3\"]},"
       "{\"index\":3,\"name\":\"Fillet2\",\"type\":\"FilletFeature\",\"outcome\":\"parametric\",\"verified\":true,\"features\":[\"F6\"]},"
       "{\"index\":4,\"name\":\"Chamfer1\",\"type\":\"ChamferFeature\",\"outcome\":\"parametric\",\"verified\":false,\"features\":[\"F7\"]},"
       "{\"index\":5,\"name\":\"Fillet3\",\"type\":\"FilletFeature\",\"outcome\":\"fallback\",\"features\":[\"F8\"]}"
       "]}]}")
string(CONCAT carried_design "{\n  \"features\": [\n"
       "    {\"uid\": \"F1\", \"type\": \"sketch\", \"name\": \"Sketch1\", \"component\": \"C1\"},\n"
       "    {\"uid\": \"F2\", \"type\": \"extrude\", \"name\": \"Extrude1\", \"component\": \"C1\"},\n"
       "    {\"uid\": \"F3\", \"type\": \"fillet\", \"name\": \"Fillet1\", \"component\": \"C1\"},\n"
       "    {\"uid\": \"F4\", \"type\": \"base\", \"name\": \"Base1\", \"component\": \"C2\", \"bodies\": [{\"data\": \"QUJDRA==\"}]},\n"
       "    {\"uid\": \"F5\", \"type\": \"base\", \"name\": \"Base2\", \"component\": \"C1\", \"bodies\": [{\"data\": \"RUZHSA==\"}]},\n"
       "    {\"uid\": \"F6\", \"type\": \"fillet\", \"name\": \"Fillet2\", \"component\": \"C1\"},\n"
       "    {\"uid\": \"F9\", \"type\": \"base\", \"name\": \"Base4\", \"component\": \"C1\", \"bodies\": [{\"data\": \"SUpLTA==\"}]},\n"
       "    {\"uid\": \"F7\", \"type\": \"chamfer\", \"name\": \"Chamfer1\", \"component\": \"C1\"},\n"
       "    {\"uid\": \"F8\", \"type\": \"base\", \"name\": \"Base3\", \"component\": \"C1\", \"bodies\": [{\"data\": \"TU5PUA==\"}]}\n"
       "  ]\n}\n")
file(WRITE "${WORK}/carried.mitcad" "${carried_design}")
f3d_design_carried_checks("${carried_report}" "${WORK}/carried.mitcad" d4 "#1,#2,Fillet2,#4,#5,#9")
set(expected_carried
    "d4: #3 FilletFeature: the base feature Base4 follows it in its component (the replay did not carry its result on)"
    "d4: #4 ChamferFeature is not verified against the file's history"
    "d4: #9, a carried item, is not in the report")
if(NOT f3d_carried_problems STREQUAL expected_carried
   OR NOT f3d_carried_notes STREQUAL "d4: #2 FilletFeature: the base feature Base2 after it is the next item's start")
  list(APPEND failures "the carried items gave \"${f3d_carried_problems}\" and \"${f3d_carried_notes}\", not \"${expected_carried}\"")
endif()
# (Each item alone: nothing after the extrusion; no design saved.)
f3d_design_carried_checks("${carried_report}" "${WORK}/carried.mitcad" d4 "Extrude1")
if(f3d_carried_problems OR f3d_carried_notes)
  list(APPEND failures "a carried item with nothing after it gave \"${f3d_carried_problems}\" and \"${f3d_carried_notes}\"")
endif()
f3d_design_carried_checks("${carried_report}" "${WORK}/no-such.mitcad" d4 "#1")
if(NOT f3d_carried_problems STREQUAL "d4: the import saved no design to check its carried items in")
  list(APPEND failures "carried items without a saved design gave \"${f3d_carried_problems}\"")
endif()

# A replay replaced by the row's fallback items alone (mitcad#5689): its
# fallbacks each among them and nothing else replaced but the first
# deviation; not with another item that fell back, stored bodies brought in
# at the end, an import cut short, or a replay that is not "replaced".
# (Each case: whether it is, the fallen items, comma separated, and the
# report's `replaced`.)
set(replaced_cases
    "yes|#7,#8|\"replaced\": {\"fallbacks\": [7, 8], \"first_deviation\": 7}"
    "yes|#7,#8,#9|\"replaced\": {\"fallbacks\": [8]}"
    "no|#7|\"replaced\": {\"fallbacks\": [7, 8], \"first_deviation\": 7}"
    "no|#7,#8|\"replaced\": {\"bodies\": [1], \"fallbacks\": [7, 8], \"first_deviation\": 7}"
    "no|#7|\"replaced\": {\"fallbacks\": [7], \"cut_short_at\": 9}"
    "no|#7|\"replaced\": {\"first_deviation\": 7}"
    "no|#7|\"no replaced\": 0")
foreach(case IN LISTS replaced_cases)
  string(REPLACE "|" ";" parts "${case}")
  list(GET parts 0 expected)
  list(GET parts 1 shown_fallen)
  list(GET parts 2 replaced)
  string(REPLACE "," ";" fallen "${shown_fallen}")
  f3d_design_replaced_by_fallbacks("{\"designs\": [{\"replay_result\": \"replaced\", ${replaced}}]}" "${fallen}")
  if((expected STREQUAL "yes") AND NOT f3d_replaced_by_fallbacks)
    list(APPEND failures "a replay replaced by its fallbacks ${shown_fallen} alone (${replaced}) was not taken so")
  elseif((expected STREQUAL "no") AND f3d_replaced_by_fallbacks)
    list(APPEND failures "a replay replaced beyond its fallbacks ${shown_fallen} (${replaced}) was taken as by them alone")
  endif()
endforeach()
f3d_design_replaced_by_fallbacks("{\"designs\": [{\"replay_result\": \"matching\"}]}" "#7")
if(f3d_replaced_by_fallbacks)
  list(APPEND failures "a matching replay was taken as replaced by fallbacks")
endif()

# The time after the replay (f3d_design_after_replay, mitcad#5256), on a
# trace as the import writes it: from "comparing the final bodies" at 100 s
# to the last stamp at 112.5 s, two bodies compared in 6.3 s (the slowest
# first, its points' time each way and the rest), a body cut whose two
# sides stopped at the trace's time for a body, told in words.
set(after_trace "${WORK}/after.trace")
file(WRITE "${after_trace}"
     "file read: inputs found in 1.25 s\n"
     "import: [0.50] item 0: Extrude1 (Extrude)\n"
     "import: [100.00] comparing the final bodies (solids differ: true)\n"
     "import: F2.b0: faces only in the replay [\"Plane 1.000 None None\"]; only in the file []\n"
     "import: F2.b0: material only in the replay not known: the cut was stopped after 4 s, the trace's time for a "
     "body; only in the file not known: the cut was stopped after 4 s, the trace's time for a body\n"
     "import: comparing Body1 (229 faces) with F2.b0 Body1 (229 faces), volumes 1000.000000 / 1000.100000\n"
     "import: deviation of Body1: the replay's samples 0.0300 mm from the file's body at most (at [1.0, 2.0, 3.0], "
     "600 of 600 samples, every face in 1.50 s), the file's 0.0250 mm from the replay's (at [1.0, 2.0, 3.0], "
     "600 of 600 samples, every face in 1.25 s)\n"
     "import: compared in 6.00 s\n"
     "import: comparing Body2 (12 faces) with F5.b0 Body2 (12 faces), volumes 10.000000 / 10.000000, its deviation "
     "only (the same measures)\n"
     "import: deviation of Body2: the replay's samples 0.0000 mm from the file's body at most (at [0.0, 0.0, 0.0], "
     "100 of 100 samples, every face in 0.10 s), the file's 0.0000 mm from the replay's (at [0.0, 0.0, 0.0], "
     "100 of 100 samples, every face in 0.10 s)\n"
     "import: compared in 0.30 s\n"
     "import: [112.50] the final bodies' rows made\n")
file(READ "${after_trace}" after_text)
set(rest_words "the rest (making its points, the volumes and the boolean differences)")
string(CONCAT expected_after
       "12.50 s after the replay: comparing the final bodies 6.30 s (compared: 2, the slowest "
       "Body1 against F2.b0 (229 faces, the file's 229) in 6.00 s: its points 1.50 s and 1.25 s, ${rest_words} 3.25 s, "
       "and Body2 against F5.b0 (12 faces, the file's 12) in 0.30 s: its points 0.10 s and 0.10 s, ${rest_words} 0.10 s), "
       "the rest 6.20 s (matching the bodies, the file's splits and the trace's cuts, bodies cut: 1, sides not known: 2, "
       "the cut was stopped after 4 s (2))")
f3d_design_after_replay("${after_trace}" a1 15)
if(NOT f3d_after_replay STREQUAL "12.50" OR NOT f3d_after_replay_shown STREQUAL expected_after
   OR f3d_after_replay_problems OR f3d_after_replay_notes)
  list(APPEND failures "a trace of 12.5 s after the replay, within 15 s, gave \"${f3d_after_replay}\", "
                       "\"${f3d_after_replay_shown}\", \"${f3d_after_replay_problems}\" and \"${f3d_after_replay_notes}\"")
endif()
# (Over the row's figure: a note, not a failure, with where the time went;
# the time follows the machine's load.)
f3d_design_after_replay("${after_trace}" a1 12)
if(f3d_after_replay_problems
   OR NOT f3d_after_replay_notes STREQUAL "a1: more than the row's 12 s after its replay: ${expected_after}")
  list(APPEND failures "a trace of 12.5 s after the replay, over 12 s, gave \"${f3d_after_replay_problems}\" "
                       "and \"${f3d_after_replay_notes}\"")
endif()
# (A cut that stops without saying why: a problem, its body named.)
string(REPLACE "not known: the cut was stopped after 4 s, the trace's time for a body; only"
               "not known: ; only" wordless_text "${after_text}")
file(WRITE "${WORK}/wordless.trace" "${wordless_text}")
f3d_design_after_replay("${WORK}/wordless.trace" a2 15)
if(NOT f3d_after_replay_problems STREQUAL "a2: the trace's cut of F2.b0 stopped or failed without saying why in words"
   OR f3d_after_replay_notes)
  list(APPEND failures "a cut not known without words gave \"${f3d_after_replay_problems}\"")
endif()
# (A try given up and run again: its last comparison counts, from 50 s.)
file(WRITE "${WORK}/again.trace"
     "import: [10.00] comparing the final bodies (solids differ: false)\n"
     "import: compared in 9.00 s\n"
     "import: [30.00] item 0: Extrude1 (Extrude)\n"
     "import: [50.00] comparing the final bodies (solids differ: false)\n"
     "import: [53.00] the final bodies' rows made\n")
f3d_design_after_replay("${WORK}/again.trace" a3 15)
if(NOT f3d_after_replay STREQUAL "3.00" OR f3d_after_replay_problems OR f3d_after_replay_notes
   OR NOT f3d_after_replay_shown STREQUAL "3.00 s after the replay: comparing the final bodies 0.00 s (compared: 0), the rest 3.00 s (matching the bodies, the file's splits and the trace's cuts, bodies cut: 0)")
  list(APPEND failures "a comparison run again gave \"${f3d_after_replay}\", \"${f3d_after_replay_shown}\" "
                       "and \"${f3d_after_replay_problems}\"")
endif()
# (No comparison in the trace: no time; with a row's figure a note.)
file(WRITE "${WORK}/none.trace" "import: [1.00] item 0: Extrude1 (Extrude)\n")
f3d_design_after_replay("${WORK}/none.trace" a4 "")
if(NOT f3d_after_replay STREQUAL "" OR f3d_after_replay_problems OR f3d_after_replay_notes)
  list(APPEND failures "a trace without a comparison and no figure gave \"${f3d_after_replay}\", "
                       "\"${f3d_after_replay_problems}\" and \"${f3d_after_replay_notes}\"")
endif()
f3d_design_after_replay("${WORK}/none.trace" a4 15)
if(f3d_after_replay_problems OR NOT f3d_after_replay_notes MATCHES "^a4: the trace compares no final bodies")
  list(APPEND failures "a trace without a comparison and a figure gave \"${f3d_after_replay_problems}\" "
                       "and \"${f3d_after_replay_notes}\"")
endif()

# The runner's table of the designs' expected times and peaks (mitcad#4837):
# the test runner's lines as given (the last one ended), then a line for
# each design it lacks, from its row: the check time (else the default
# 30 s) and the check memory (else 2048 MiB), in bytes.
f3d_design_files_table(table "000000d1\t95.50\t734003200\r\n000000d2\t12.00\t1000"
                       MEMORY "000000d1:3000" "000000d3:2500"
                       ROWS "000000d1|#0|||||||100" "000000d2|#0|||||||90" "000000d3|#0|||||||50"
                            "000000d5|#0|||||||" "000000d3-outside|#0|||||||40")
set(expected_table "000000d1\t95.50\t734003200\r\n000000d2\t12.00\t1000\n000000d3\t50\t2621440000\n"
                   "000000d5\t30\t2147483648\n000000d3-outside\t40\t2147483648\n")
string(CONCAT expected_table ${expected_table})
if(NOT table STREQUAL expected_table)
  list(APPEND failures "the runner's table of the designs read \"${table}\", not \"${expected_table}\"")
endif()
# Without the test runner's table: every design from its row.
f3d_design_files_table(table "" MEMORY ROWS "000000d1|#0|||||||100")
if(NOT table STREQUAL "000000d1\t100\t2147483648\n")
  list(APPEND failures "the runner's table of one design without a given table read \"${table}\"")
endif()

# The whole test with a broken row file beside a design it finds.
if(CMAKE_HOST_WIN32)
  message("f3d design rows: the run of f3d-designs.cmake left out on Windows")
else()
  set(corpus "${WORK}/corpus")
  file(MAKE_DIRECTORY "${corpus}")
  file(WRITE "${corpus}/design.f3d" "not a design, only its content id counts here\n")
  file(SHA256 "${corpus}/design.f3d" sum)
  string(SUBSTRING "${sum}" 0 8 good)
  file(SIZE "${corpus}/design.f3d" good_size)
  set(run_rows "${WORK}/run-rows")
  file(MAKE_DIRECTORY "${run_rows}")
  file(WRITE "${run_rows}/${good}.txt" "# The design in the corpus folder.\nparametric: #0\nfile size: ${good_size}\n")
  file(WRITE "${run_rows}/0000000b.txt" "parametric: #0\ntime limit: soon\n")
  set(script "${CMAKE_CURRENT_LIST_DIR}/f3d-designs.cmake")
  set(no_cli "${WORK}/no-mitcad-cli")

  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR out MATCHES "f3d designs: skipped")
    list(APPEND failures "with a broken row file the test passed or skipped (exit ${status}):\n${out}")
  endif()
  if(NOT out MATCHES "run-rows/0000000b.txt line 2: ")
    list(APPEND failures "the test's failure does not name the broken row file:\n${out}")
  endif()
  if(NOT out MATCHES "${good}: import-f3d failed")
    list(APPEND failures "the design beside the broken row file was not checked:\n${out}")
  endif()

  # As two parts (mitcad#4782): the one design in part 1, which fails with
  # its part named and the broken row file too; part 2 has no design and
  # passes, the broken row file left to part 1.
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-part-1" "-DROWS=${run_rows}" -DPART=1 -DPARTS=2
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  # (Its one design without a check time counts 30 s: its limit is
  # ceil(1.5 * 30) + 60 = 105 s, mitcad#5073, and alone it takes its own
  # 30 s two at once, mitcad#4837.)
  if(status EQUAL 0
     OR NOT out MATCHES "f3d designs: part 1 of 2: 1 designs, 30 s of check time, 30 s two at once \\(limit 105 s\\): ${good}"
     OR NOT out MATCHES "f3d designs \\(part 1 of 2\\):" OR NOT out MATCHES "run-rows/0000000b.txt line 2: "
     OR NOT out MATCHES "${good}: import-f3d failed")
    list(APPEND failures "part 1 of 2 did not check its design and fail with its part and the broken row file named "
                         "(exit ${status}):\n${out}")
  endif()
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-part-2" "-DROWS=${run_rows}" -DPART=2 -DPARTS=2
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: part 2 of 2: 0 designs" OR NOT out MATCHES "no design to check"
     OR out MATCHES "0000000b")
    list(APPEND failures "part 2 of 2, without a design, did not pass by itself (exit ${status}):\n${out}")
  endif()

  # A part told to check one design at a time (MITCAD_CORPUS_JOBS=1,
  # mitcad#7462) gives its designs to the parallel runner all the same, here
  # a stand-in that shows its list: checked in the part's own process they
  # left the test runner without their times, and the part without its
  # deadline.
  file(WRITE "${WORK}/runner" "#!/bin/sh\nfor last; do :; done\nsed 's/^/one job: /' \"$last\"\n")
  file(CHMOD "${WORK}/runner" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}" MITCAD_CORPUS_JOBS=1
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-one-job" "-DROWS=${run_rows}"
            "-DRUNNER=${WORK}/runner" -DPART=1 -DPARTS=2 -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT out MATCHES "one job: ${good}\t" OR out MATCHES "${good}: import-f3d failed")
    list(APPEND failures "a part told to check one design at a time did not give it to the runner (exit ${status}):\n${out}")
  endif()

  # A design that ended by itself without its result is not one that the
  # part's deadline ended, however long the part ran on the wall clock: the
  # runner's deadline leaves out the wait for a processor, and its exit
  # status 3 alone says that it came (W-627). The stand-in runner leaves the
  # design started, as a script that died, and exits with 1 after more than
  # the part's deadline (7 s less the margin of 5), then with 3 at once.
  foreach(case "1|2|7|${good}: ended after [0-9]+ s without its result|deadline"
               "3|0|100|${good}: still running at the part's deadline|without its result")
    string(REPLACE "|" ";" case "${case}")
    list(GET case 0 runner_status)
    list(GET case 1 runner_seconds)
    list(GET case 2 part_timeout)
    list(GET case 3 expected_text)
    list(GET case 4 other_text)
    set(run_work "${WORK}/run-runner-status-${runner_status}")
    file(WRITE "${WORK}/runner-status"
         "#!/bin/sh\nprintf 'started %s' \"$(date +%s)\" > \"${run_work}/${good}.state\"\nsleep ${runner_seconds}\n"
         "exit ${runner_status}\n")
    file(CHMOD "${WORK}/runner-status" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE)
    execute_process(
      COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
              "MITCAD_F3D_CORPUS=${corpus}"
              "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${run_work}" "-DROWS=${run_rows}"
              "-DRUNNER=${WORK}/runner-status" -DPART=1 -DPARTS=2 "-DTIMEOUT=${part_timeout}" -P "${script}"
      RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
    # (Its failure alone: the lines before it name the part's TIMEOUT.)
    string(REGEX REPLACE "^.*f3d designs \\(part 1 of 2\\):" "" failure "${out}")
    if(status EQUAL 0 OR NOT failure MATCHES "${expected_text}" OR failure MATCHES "${other_text}")
      list(APPEND failures "a part whose runner exited with ${runner_status} did not say \"${expected_text}\" alone "
                           "(exit ${status}):\n${out}")
    endif()
  endforeach()

  # A design with a test of its own (mitcad#6060): its own run (OWN) checks
  # it and fails with it named, the broken row file beside it not read; a
  # part has no design left to check.
  set(own_rows "${WORK}/own-rows")
  file(MAKE_DIRECTORY "${own_rows}")
  file(WRITE "${own_rows}/${good}.txt" "parametric: #0\nown test: its import is long\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-own-part" "-DROWS=${own_rows}" -DPART=1 -DPARTS=1
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: part 1 of 1: 0 designs" OR NOT out MATCHES "no design to check")
    list(APPEND failures "a part checked a design that has a test of its own (exit ${status}):\n${out}")
  endif()
  file(WRITE "${own_rows}/0000000b.txt" "parametric: #0\ntime limit: soon\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-own" "-DROWS=${own_rows}" "-DOWN=${good}"
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR NOT out MATCHES "f3d designs: ${good} by itself: 30 s of check time \\(limit 300 s\\)"
     OR NOT out MATCHES "f3d designs \\(${good} by itself\\):" OR NOT out MATCHES "${good}: import-f3d failed"
     OR out MATCHES "0000000b")
    list(APPEND failures "a design's own test did not check it alone and fail with it named (exit ${status}):\n${out}")
  endif()

  # A diagnosed design (mitcad#5112): its failed import is a line, not a
  # failure, and the test passes.
  set(diagnosed_rows "${WORK}/diagnosed-rows")
  file(MAKE_DIRECTORY "${diagnosed_rows}")
  file(WRITE "${diagnosed_rows}/${good}.txt" "parametric: #0\ndiagnosis: its causes are not known\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-diagnosed" "-DROWS=${diagnosed_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: ${good} is diagnosed"
     OR NOT out MATCHES "f3d designs: diagnosis, not a failure: ${good}: import-f3d failed")
    list(APPEND failures "a diagnosed design did not print its failed import as a line and pass (exit ${status}):\n${out}")
  endif()

  # A diagnosed design that imports (mitcad#5112), by a stand-in for the
  # command line tool that gives a report and a trace: the item that falls
  # back (report place 1, the trace's item 2) is printed with its deviation
  # on one line, the decoder's line about it and its own part of the trace,
  # from the line that starts it on, not the item's before it.
  set(fake "${WORK}/fake-cli")
  file(MAKE_DIRECTORY "${fake}")
  file(WRITE "${fake}/report.json"
       "{\"designs\": [{\"items\": [\n"
       "  {\"name\": \"Sketch1\", \"type\": \"Sketch\", \"outcome\": \"parametric\", \"index\": 0},\n"
       "  {\"name\": \"Revolve1\", \"type\": \"RevolveFeature\", \"outcome\": \"fallback\", \"index\": 1,\n"
       "   \"seconds\": 1.25, \"note\": \"its result is not the file's\",\n"
       "   \"deviation\": {\"volume_change\": 2.5, \"file_volume_change\": 2.25}}],\n"
       " \"replay_result\": \"replaced\", \"replay_message\": \"the stored bodies replace the replay's\",\n"
       " \"bodies\": [], \"warnings\": []}]}\n")
  file(WRITE "${fake}/trace.txt"
       "decode: item 2: what the decoder found of the item\n"
       "file read: inputs found in 0.10 s\n"
       "import: [0.10] item 1: Sketch1\n"
       "import: [0.20] the sketch before it\n"
       "import: [0.30] item 2: Revolve1\n"
       "import: item 1: revolve read: axis=true\n"
       "import:   profile loop (outer): c0 1/1\n"
       "import:   curve c0 (c0): Line\n" "import:   curve c1 (c1): Line\n" "import:   curve c2 (c2): Line\n"
       "import:   curve c3 (c3): Line\n" "import:   curve c4 (c4): Line\n" "import:   curve c5 (c5): Line\n"
       "import:   curve c6 (c6): Line\n" "import:   curve c7 (c7): Line\n" "import:   curve c8 (c8): Line\n"
       "import:   curve c9 (c9): Line\n" "import:   curve c10 (c10): Line\n" "import:   curve c11 (c11): Line\n"
       "import: [0.40] Revolve1: definition 1 evaluated ahead in 0.75 s (0.90 s of the wall clock)\n"
       "thread-trace: F3 faces=1 total=0.500000 whole=0.250000 check=0.125000 rest=0.000000\n"
       "face-copy: pattern F4 body F2.b0: the features' changes found in 0.125 s\n"
       "face-copy: pattern F4 removed piece 0 place 0 element 1: [6.5] mm3\n"
       "import: [0.50] Revolve1: the material it changes is centred elsewhere\n")
  # (More lines than are shown, then a shape as BREP text, shown whole.)
  foreach(filler RANGE 1 260)
    file(APPEND "${fake}/trace.txt" "import: filler ${filler} of the item\n")
  endforeach()
  file(APPEND "${fake}/trace.txt" "boolean-trace: operand 1 of 2 of a boolean\n"
       "boolean-trace: brep| CASCADE Topology V3\n" "boolean-trace: brep| +1 0\n")
  file(WRITE "${fake}/mitcad-cli"
       "#!/bin/sh\n"
       "# A stand-in for mitcad-cli import-f3d <design> --report <report>.\n"
       "cp \"${fake}/report.json\" \"$4\"\n"
       "cat \"${fake}/trace.txt\" >&2\n")
  file(CHMOD "${fake}/mitcad-cli" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${fake}/mitcad-cli" "-DWORK=${WORK}/run-diagnosed-import" "-DROWS=${diagnosed_rows}"
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  set(shown_problems "")
  if(NOT status EQUAL 0)
    list(APPEND shown_problems "it failed")
  endif()
  if(NOT out MATCHES "diagnosis ${good} #1 RevolveFeature: fallback")
    list(APPEND shown_problems "the item is not named")
  endif()
  if(NOT out MATCHES "diagnosis ${good} #1 deviation: {[^\n]*\"file_volume_change\"")
    list(APPEND shown_problems "its deviation is not on one line")
  endif()
  if(NOT out MATCHES "diagnosis ${good} #1 decode: decode: item 2: what the decoder found")
    list(APPEND shown_problems "the decoder's line is not shown")
  endif()
  if(NOT out MATCHES "diagnosis ${good} #1 trace: import: item 1: revolve read")
    list(APPEND shown_problems "the line naming it by its place is not shown")
  endif()
  if(NOT out MATCHES "diagnosis ${good} #1 own: import: \\(0.30\\) item 2: Revolve1"
     OR NOT out MATCHES "diagnosis ${good} #1 own: import:   profile loop \\(outer\\)"
     OR NOT out MATCHES "diagnosis ${good} #1 own: import: \\(0.50\\) Revolve1: the material")
    list(APPEND shown_problems "its own part of the trace is not shown")
  endif()
  if(out MATCHES "#1 [a-z]+: import: \\(0.10\\) item 1: Sketch1" OR out MATCHES "#1 [a-z]+: import: \\(0.20\\)")
    list(APPEND shown_problems "the item before it is shown as its own")
  endif()
  # (The sketch's curves one line each: the first 10 only, the rest
  # counted, and the item's lines after them still shown.)
  if(NOT out MATCHES "#1 own: import:   curve c9 \\(c9\\)" OR out MATCHES "#1 own: import:   curve c10 "
     OR NOT out MATCHES "#1 own: 2 more lines of the sketch's curves, regions and profile loops left out")
    list(APPEND shown_problems "the sketch's curves are not cut to the first 10")
  endif()
  if(out MATCHES "import: filler 260 " OR NOT out MATCHES "#1 own: [.][.][.] about [0-9]+ more lines"
     OR NOT out MATCHES "#1 own: boolean-trace: operand 1 of 2" OR NOT out MATCHES "#1 own: boolean-trace: brep[|] [+]1 0")
    list(APPEND shown_problems "a long trace is not cut, or a shape's BREP text with it")
  endif()
  if(shown_problems)
    list(APPEND failures "a diagnosed design that imports was not shown as expected (${shown_problems}; exit ${status}):\n${out}")
  endif()

  # A design with a probe (mitcad#5261), by the same stand-in: imported
  # twice, the probe's trace kept, both runs' item lines printed (the
  # item's place, never its name), a copy's line without a time left out,
  # and the test passing (the diagnosis takes the fallback).
  file(WRITE "${diagnosed_rows}/${good}.txt"
       "parametric: #0\ndiagnosis: its causes are not known\nprobe: MITCAD_THREAD_WHOLE=0\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${fake}/mitcad-cli" "-DWORK=${WORK}/run-probe" "-DROWS=${diagnosed_rows}"
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  set(shown_problems "")
  if(NOT status EQUAL 0)
    list(APPEND shown_problems "it failed")
  endif()
  if(NOT out MATCHES "f3d designs: ${good} probe \\(MITCAD_THREAD_WHOLE=0\\): [0-9]+ s in all, the design's own run [0-9]+ s"
     OR NOT EXISTS "${WORK}/run-probe/${good}.probe.trace" OR NOT EXISTS "${WORK}/run-probe/${good}.probe.json")
    list(APPEND shown_problems "the probe's run is not named or its files not kept")
  endif()
  if(NOT out MATCHES "f3d designs: ${good} probe #1 RevolveFeature: fallback in 1\\.25 s. own run: fallback in 1\\.25 s")
    list(APPEND shown_problems "the item's times in both runs are not shown")
  endif()
  if(NOT out MATCHES "f3d designs: ${good}: 1 threads in 50 cs, their whole faces 25 cs, their checks 12 cs"
     OR NOT out MATCHES "f3d designs: ${good} probe: 1 threads in 50 cs, their whole faces 25 cs, their checks 12 cs")
    list(APPEND shown_problems "the threads' lines of both runs are not shown")
  endif()
  foreach(run IN ITEMS "own run" "probe")
    if(NOT out MATCHES "f3d designs: ${good} ${run} #1: definition 1 evaluated ahead in 0\\.75 s \\(0\\.90 s of the wall clock\\)"
       OR NOT out MATCHES "f3d designs: ${good} ${run} #1: thread: F3 faces=1 total=0\\.500000 whole=0\\.250000"
       OR NOT out MATCHES "f3d designs: ${good} ${run} #1: face copy: pattern F4 body F2\\.b0: the features' changes found in 0\\.125 s")
      list(APPEND shown_problems "the ${run}'s time lines are not shown under the item's place")
    endif()
  endforeach()
  if(out MATCHES "#1: face copy: pattern F4 removed piece" OR out MATCHES "(own run|probe) #[0-9]+: [^\n]*Revolve1")
    list(APPEND shown_problems "a line without a time or the item's name is shown")
  endif()
  if(shown_problems)
    list(APPEND failures "a design with a probe was not shown as expected (${shown_problems}; exit ${status}):\n${out}")
  endif()

  # A row's accepted deviation (mitcad#5907) reaches the import as
  # MITCAD_IMPORT_ACCEPTED_DEVIATION=<faces>:<mm>, in its own run and its
  # probe's: a stand-in that writes down what it was given.
  set(accepting "${WORK}/accepting-cli")
  file(MAKE_DIRECTORY "${accepting}")
  file(WRITE "${accepting}/given.txt" "")
  file(WRITE "${accepting}/mitcad-cli"
       "#!/bin/sh\n"
       "echo \"given \$MITCAD_IMPORT_ACCEPTED_DEVIATION\" >> \"${accepting}/given.txt\"\n"
       "cp \"${fake}/report.json\" \"$4\"\n"
       "cat \"${fake}/trace.txt\" >&2\n")
  file(CHMOD "${accepting}/mitcad-cli" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
  file(WRITE "${diagnosed_rows}/${good}.txt"
       "parametric: #0\ndiagnosis: its causes are not known\nsurface deviation: 0.03\n"
       "accepted deviation: 0.025 mm on the stored body of 229 faces: a known cause\n"
       "probe: MITCAD_THREAD_WHOLE=0\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            --unset=MITCAD_IMPORT_ACCEPTED_DEVIATION "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${accepting}/mitcad-cli" "-DWORK=${WORK}/run-accepted" "-DROWS=${diagnosed_rows}"
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  file(READ "${accepting}/given.txt" given)
  if(NOT status EQUAL 0 OR NOT given STREQUAL "given 229:0.025\ngiven 229:0.025\n")
    list(APPEND failures
         "a row's accepted deviation did not reach both runs of the import as 229:0.025 (given \"${given}\"; exit ${status}):\n${out}")
  endif()

  # A design that fails keeps its run's trace and output (mitcad#5233):
  # a mitcad-cli that writes both and fails.
  string(TIMESTAMP run_mark "%s")
  set(failing_cli "${WORK}/failing-mitcad-cli")
  file(WRITE "${failing_cli}" "#!/bin/sh\necho \"the failing run's trace ${run_mark}\" >&2\n"
                              "echo \"the failing run's output ${run_mark}\"\nexit 2\n")
  file(CHMOD "${failing_cli}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE)
  file(WRITE "${diagnosed_rows}/${good}.txt" "parametric: #0\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${failing_cli}" "-DWORK=${WORK}/run-kept" "-DROWS=${diagnosed_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  set(kept_trace "")
  set(kept_text "")
  if(EXISTS "${WORK}/run-kept/${good}.failed.trace")
    file(READ "${WORK}/run-kept/${good}.failed.trace" kept_trace)
  endif()
  if(EXISTS "${WORK}/run-kept/${good}.failed.txt")
    file(READ "${WORK}/run-kept/${good}.failed.txt" kept_text)
  endif()
  if(status EQUAL 0 OR NOT out MATCHES "${good}: import-f3d failed \\(2\\)"
     OR NOT out MATCHES "f3d designs: ${good}: the failing run's files kept in "
     OR NOT kept_trace MATCHES "the failing run's trace ${run_mark}"
     OR NOT kept_text MATCHES "the failing run's output ${run_mark}")
    list(APPEND failures "a failing design did not keep its run's trace and output as ${good}.failed.trace and "
                         ".failed.txt (exit ${status}; trace \"${kept_trace}\", output \"${kept_text}\"):\n${out}")
  endif()

  # An item the row names parametric that falls back is named with the
  # report's note on one line (its semicolon and brackets shown as a comma
  # and parentheses), and an import that ran low on memory says where and
  # against which limit (mitcad#5233); the design fails.
  set(low_fake "${WORK}/fake-cli-low-memory")
  file(MAKE_DIRECTORY "${low_fake}")
  file(WRITE "${low_fake}/report.json"
       "{\"designs\": [{\"items\": [\n"
       "  {\"name\": \"Fillet1\", \"type\": \"FilletFeature\", \"outcome\": \"fallback\", \"index\": 0,\n"
       "   \"seconds\": 2.02, \"note\": \"the import ran low on memory; its edges [E1]\"}],\n"
       " \"low_memory\": {\"item\": 0, \"name\": \"Fillet1\", \"memory\": \"5.0 GiB of 5.2 GiB (data limit)\",\n"
       "                \"items\": 1},\n"
       " \"replay_result\": \"replaced\", \"replay_message\": \"the stored bodies replace the replay's\",\n"
       " \"bodies\": [], \"warnings\": []}]}\n")
  file(WRITE "${low_fake}/trace.txt"
       "file read: inputs found in 0.10 s\n"
       "import: [0.10] item 1: Fillet1\n"
       "import: [2.12] Fillet1: the import ran low on memory\n")
  file(WRITE "${low_fake}/mitcad-cli"
       "#!/bin/sh\n"
       "# A stand-in for mitcad-cli import-f3d <design> --report <report>.\n"
       "cp \"${low_fake}/report.json\" \"$4\"\n"
       "cat \"${low_fake}/trace.txt\" >&2\n")
  file(CHMOD "${low_fake}/mitcad-cli" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
  file(WRITE "${diagnosed_rows}/${good}.txt" "parametric: #0\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${low_fake}/mitcad-cli" "-DWORK=${WORK}/run-low-memory" "-DROWS=${diagnosed_rows}"
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  set(shown_problems "")
  if(status EQUAL 0)
    list(APPEND shown_problems "it passed")
  endif()
  if(NOT out MATCHES "${good}: Fillet1 fallback, not parametric \\(the import ran low on memory, its edges \\(E1\\)\\)")
    list(APPEND shown_problems "the item's note is not on its line")
  endif()
  if(NOT out MATCHES "f3d designs: ${good}: the import ran low on memory at #0 \\(5.0 GiB of 5.2 GiB \\(data limit\\)\\), 1 items took the file's bodies while it was")
    list(APPEND shown_problems "the low memory is not named")
  endif()
  # (And the item's own part of the trace, the first item the row names
  # parametric that is not, in the check's output.)
  if(NOT out MATCHES "f3d designs: ${good}: the trace of #0, the first item named parametric that is not"
     OR NOT out MATCHES "f3d designs: first item off ${good} #0 own: import: \\(0.10\\) item 1: Fillet1"
     OR NOT out MATCHES "f3d designs: first item off ${good} #0 own: import: \\(2.12\\) Fillet1: the import ran low")
    list(APPEND shown_problems "the item's trace is not shown")
  endif()
  if(shown_problems)
    list(APPEND failures "a design whose item fell back on low memory was not shown as expected (${shown_problems}; exit ${status}):\n${out}")
  endif()

  # A row's `deviation trace: yes` (mitcad#5202): the first item whose
  # bodies lie farther than 0.01 mm from its history state, either way, is
  # named with its own part of the trace (its dressup lines among them),
  # not the items' before or after it; an item exactly 0.01 mm off is
  # within. With every item within, one line says so.
  set(departure_fake "${WORK}/fake-cli-departure")
  file(MAKE_DIRECTORY "${departure_fake}")
  file(WRITE "${departure_fake}/report.json"
       "{\"designs\": [{\"items\": [\n"
       "  {\"name\": \"Fillet1\", \"type\": \"FilletFeature\", \"outcome\": \"parametric\", \"index\": 0},\n"
       "  {\"name\": \"Fillet2\", \"type\": \"FilletFeature\", \"outcome\": \"parametric\", \"index\": 1},\n"
       "  {\"name\": \"Fillet3\", \"type\": \"FilletFeature\", \"outcome\": \"parametric\", \"index\": 2}],\n"
       " \"replay_result\": \"matching\", \"bodies\": [], \"warnings\": []}]}\n")
  file(WRITE "${departure_fake}/within.txt"
       "file read: inputs found in 0.10 s\n"
       "import: [0.10] item 1: Fillet1\n"
       "dressup-trace: walked face [F1:a]: its boundary moved 1e-06 at most, 2e-05 allowed there, at (0.0000, 0.0000, 0.0000)\n"
       "import: Fillet1: against its history state 3: the replay's samples 0.0100 mm off at most "
       "(at Some([0.0, 0.0, 0.0])), the state's 0.0050 mm (at Some([0.0, 0.0, 0.0])); volumes 1.000 / 1.000\n")
  file(READ "${departure_fake}/within.txt" within_text)
  file(WRITE "${departure_fake}/trace.txt" "${within_text}"
       "import: [0.20] item 2: Fillet2\n"
       "dressup-trace: walked face [F2:side(c1[c4,c2])]: its boundary moved 0.31 at most, 0.02 allowed there, at "
       "(-0.7500, 90.0000, 307.5000)\n"
       "import: Fillet2: departing from its history state 4: faces only in the replay 1, only in the state 1, "
       "the same within the geometric tolerance 0; the faces nearest the farthest points first\n"
       "import: Fillet2: departing: only in the state: torus of 1.0050 mm² in [[-0.7500, 89.2500, 306.7100], "
       "[0.7500, 90.0000, 307.4635]], 0.0000 mm from the farthest points: centre [0.0000, 0.0000, 306.7135], "
       "axis [0.0000, 0.0000, 1.0000], radii 89.2500 and 0.7500\n"
       "import: Fillet2: more faces than its history state 4: 3 against 2, 1 more (0 after the item before); "
       "faces only in the replay 2, only in the state 1, the same within the geometric tolerance 0, the same "
       "on a surface of another kind 0; the faces nearest the farthest points first\n"
       "import: Fillet2: more faces: only in the replay: bspline of 0.5720 mm² in [[60.0000, 60.0000, 300.0000], "
       "[70.0000, 70.0000, 307.0000]], 0.0000 mm from the farthest points\n"
       "import: Fillet2: against its history state 4: the replay's samples 0.0090 mm off at most "
       "(at Some([0.0, 0.0, 0.0])), the state's 0.3100 mm (at Some([-0.75, 90.0, 307.5])); volumes 2.000 / 2.000\n"
       "import: [0.30] item 3: Fillet3\n"
       "dressup-trace: walked face [F3:c]: its boundary moved 0.5 at most, 0.02 allowed there, at (1.0, 2.0, 3.0)\n"
       "import: Fillet3: against its history state 5: the replay's samples 0.2000 mm off at most "
       "(at Some([1.0, 2.0, 3.0])), the state's 0.2000 mm (at Some([1.0, 2.0, 3.0])); volumes 3.000 / 3.000\n")
  file(WRITE "${departure_fake}/mitcad-cli"
       "#!/bin/sh\n"
       "# A stand-in for mitcad-cli import-f3d <design> --report <report>.\n"
       "cp \"${departure_fake}/report.json\" \"$4\"\n"
       "cat \"${departure_fake}/trace.txt\" >&2\n")
  file(CHMOD "${departure_fake}/mitcad-cli" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
  file(WRITE "${diagnosed_rows}/${good}.txt" "parametric: #0,#1,#2\ndeviation trace: yes\nfile size: ${good_size}\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${departure_fake}/mitcad-cli" "-DWORK=${WORK}/run-departure"
            "-DROWS=${diagnosed_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  set(shown_problems "")
  if(NOT out MATCHES "f3d designs: ${good}: the first departure: import: Fillet2: against its history state 4: ")
    list(APPEND shown_problems "the first item off its state is not named")
  endif()
  if(NOT out MATCHES "f3d designs: ${good} departure: import: \\(0.20\\) item 2: Fillet2"
     OR NOT out MATCHES "f3d designs: ${good} departure: dressup-trace: walked face \\(F2:side\\(c1\\(c4,c2\\)\\)\\): its boundary moved 0.31 at most")
    list(APPEND shown_problems "its own part of the trace is not shown")
  endif()
  # (With the faces only the replay or only the state has there, their
  # brackets shown as parentheses, mitcad#5353.)
  if(NOT out MATCHES "f3d designs: ${good} departure: import: Fillet2: departing from its history state 4: "
     OR NOT out MATCHES "f3d designs: ${good} departure: import: Fillet2: departing: only in the state: torus of 1.0050 mm² in \\(\\(-0.7500, 89.2500, 306.7100\\), \\(0.7500, 90.0000, 307.4635\\)\\), 0.0000 mm from the farthest points: centre \\(0.0000, 0.0000, 306.7135\\), axis \\(0.0000, 0.0000, 1.0000\\), radii 89.2500 and 0.7500")
    list(APPEND shown_problems "the faces where it departs are not shown")
  endif()
  if(out MATCHES "departure: [^\n]*(Fillet1|F1:a|Fillet3|F3:c)")
    list(APPEND shown_problems "another item's lines are shown as its own")
  endif()
  # (The items with more faces than their states in a part of their own,
  # not among the departure's lines, mitcad#5658.)
  if(NOT out MATCHES "f3d designs: ${good}: the first item with more faces than its history state: Fillet2\n"
     OR NOT out MATCHES "f3d designs: ${good} more faces: import: Fillet2: more faces than its history state 4: 3 against 2, 1 more "
     OR NOT out MATCHES "f3d designs: ${good} more faces: import: Fillet2: more faces: only in the replay: bspline of 0.5720 mm² in \\(\\(60.0000, 60.0000, 300.0000\\), \\(70.0000, 70.0000, 307.0000\\)\\)")
    list(APPEND shown_problems "the item with more faces than its state is not shown")
  endif()
  if(out MATCHES "departure: [^\n]*more faces")
    list(APPEND shown_problems "the extra faces are shown among the departure's lines")
  endif()
  if(shown_problems)
    list(APPEND failures "the first departure of a traced design was not shown as expected (${shown_problems}; exit ${status}):\n${out}")
  endif()
  file(WRITE "${departure_fake}/mitcad-cli"
       "#!/bin/sh\n"
       "# A stand-in for mitcad-cli import-f3d <design> --report <report>.\n"
       "cp \"${departure_fake}/report.json\" \"$4\"\n"
       "cat \"${departure_fake}/within.txt\" >&2\n")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${departure_fake}/mitcad-cli" "-DWORK=${WORK}/run-departure-within"
            "-DROWS=${diagnosed_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT out MATCHES "f3d designs: ${good}: every one of the 1 items traced lies within 0.01 mm of its history state"
     OR out MATCHES "first departure"
     OR NOT out MATCHES "f3d designs: ${good}: no item's bodies have more faces than its history state")
    list(APPEND failures "a traced design with every item within 0.01 mm of its state was not shown so (exit ${status}):\n${out}")
  endif()

  # A row's `fallback:` (mitcad#5689), by a stand-in of three items whose
  # second falls back and replaces the replay by itself alone: the row that
  # names it passes, with `replay matches: yes` too, and a fallback item
  # that comes in parametric is a note; the row that does not name it
  # fails, and so does one whose replay also took stored bodies in at the
  # end.
  set(fallback_fake "${WORK}/fake-cli-fallback")
  file(MAKE_DIRECTORY "${fallback_fake}")
  string(CONCAT fallback_head
         "{\"designs\": [{\"items\": [\n"
         "  {\"name\": \"Extrude1\", \"type\": \"ExtrudeFeature\", \"outcome\": \"parametric\", \"index\": 0,\n"
         "   \"input_provenance\": \"read\"},\n"
         "  {\"name\": \"Fillet1\", \"type\": \"FilletFeature\", \"outcome\": \"fallback\", \"index\": 1,\n"
         "   \"note\": \"fillet failed\"},\n"
         "  {\"name\": \"Fillet2\", \"type\": \"FilletFeature\", \"outcome\": \"parametric\", \"index\": 2,\n"
         "   \"input_provenance\": \"read\"}],\n"
         " \"replay_message\": \"Replayed, but the file's stored bodies replace results that differed: timeline "
         "item 1 came in as stored bodies.\",\n")
  string(CONCAT fallback_report "${fallback_head}"
         " \"replay_result\": \"replaced\", \"replaced\": {\"fallbacks\": [1], \"first_deviation\": 1},\n"
         " \"bodies\": [], \"warnings\": []}]}\n")
  string(CONCAT fallback_report_end "${fallback_head}"
         " \"replay_result\": \"replaced\", \"replaced\": {\"bodies\": [1], \"fallbacks\": [1], \"first_deviation\": 1},\n"
         " \"bodies\": [], \"warnings\": []}]}\n")
  file(WRITE "${fallback_fake}/report.json" "${fallback_report}")
  file(WRITE "${fallback_fake}/trace.txt"
       "file read: inputs found in 0.10 s\n"
       "import: [0.10] item 1: Extrude1\n"
       "import: [0.50] item 2: Fillet1\n"
       "import: [1.00] item 3: Fillet2\n"
       "import: [2.00] Fillet2: done\n")
  file(WRITE "${fallback_fake}/mitcad-cli"
       "#!/bin/sh\n"
       "# A stand-in for mitcad-cli import-f3d <design> --report <report>.\n"
       "cp \"${fallback_fake}/report.json\" \"$4\"\n"
       "cat \"${fallback_fake}/trace.txt\" >&2\n")
  file(CHMOD "${fallback_fake}/mitcad-cli" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE)
  # (Each case: the row, whether the design passes, and a line its output
  # holds; the second case's report has stored bodies brought in at the
  # end too.)
  set(fallback_cases
      "parametric: #0,#2\nfallback: #1\nreplay matches: yes\n|pass|f3d designs: ${good}: [0-9]+ s in all"
      "parametric: #0\nfallback: Fillet1,#2\nreplay matches: yes\n|pass|f3d designs: ${good}: #2 FilletFeature came in parametric \\(inputs read, no retry\\), which its row names fallback: move it to the row's parametric \\(a note, not a failure\\)"
      "parametric: #0,#2\nreplay matches: yes\n|fail|${good}: items fall back \\(not in the lab queue\\): #1"
      "parametric: #0,#1,#2\nreplay matches: yes\n|fail|${good}: Fillet1 fallback, not parametric \\(fillet failed\\)"
      "parametric: #0,#2\nfallback: #1\nreplay matches: yes\n|end|${good}: the stored bodies replace the replay's beyond the row's fallback items: "
      "parametric: #0,#2\nbroken in the design: #1\nreplay matches: yes\n|broken|f3d designs: ${good}: #1 FilletFeature is broken in the design itself, as its row says"
      "parametric: #0,#2\nbroken in the design: #1\nreplay matches: yes\n|fail|${good}: #1 FilletFeature falls back, but its note does not say that it is broken in the design, as its row does \\(fillet failed\\)")
  set(case_number 0)
  foreach(case IN LISTS fallback_cases)
    math(EXPR case_number "${case_number} + 1")
    string(REPLACE "|" ";" parts "${case}")
    list(GET parts 0 row)
    list(GET parts 1 expected)
    list(GET parts 2 wanted)
    if(expected STREQUAL "end")
      file(WRITE "${fallback_fake}/report.json" "${fallback_report_end}")
    elseif(expected STREQUAL "broken")
      # (Its note as the import writes it; the design passes.)
      string(REPLACE "fillet failed" "the item is broken in the design itself: its profile no longer closes"
             broken_report "${fallback_report}")
      file(WRITE "${fallback_fake}/report.json" "${broken_report}")
      set(expected "pass")
    else()
      file(WRITE "${fallback_fake}/report.json" "${fallback_report}")
    endif()
    file(WRITE "${diagnosed_rows}/${good}.txt" "${row}file size: ${good_size}\n")
    execute_process(
      COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
              "MITCAD_F3D_CORPUS=${corpus}"
              "${CMAKE_COMMAND}" "-DCLI=${fallback_fake}/mitcad-cli" "-DWORK=${WORK}/run-fallback-${case_number}"
              "-DROWS=${diagnosed_rows}" -P "${script}"
      RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
    string(REPLACE "\n" " / " shown_row "${row}")
    if(expected STREQUAL "pass" AND (NOT status EQUAL 0 OR NOT out MATCHES "${wanted}"))
      list(APPEND failures "the fallback row \"${shown_row}\" did not pass with the line it asks for (exit ${status}):\n${out}")
    elseif(NOT expected STREQUAL "pass" AND (status EQUAL 0 OR NOT out MATCHES "${wanted}"))
      list(APPEND failures "the fallback row \"${shown_row}\" (${expected}) did not fail with its line (exit ${status}):\n${out}")
    endif()
  endforeach()
  file(WRITE "${diagnosed_rows}/${good}.txt" "parametric: #0\nfile size: ${good_size}\n")

  # None of the designs found: the broken row still fails the test.
  file(RENAME "${run_rows}/${good}.txt" "${run_rows}/0000000a.txt")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-none" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR out MATCHES "f3d designs: skipped" OR NOT out MATCHES "run-rows/0000000b.txt line 2: ")
    list(APPEND failures "with none of the designs found, a broken row file did not fail the test (exit ${status}):\n${out}")
  endif()

  # Without the corpus variables (as on a machine without the designs): skipped as before.
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_CORPUS --unset=MITCAD_F3D_BACKUP
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-skip" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: skipped")
    list(APPEND failures "without the corpus variables the test did not skip (exit ${status}):\n${out}")
  endif()
endif()

if(failures)
  string(REPLACE ";" "\n  " shown "${failures}")
  message(FATAL_ERROR "f3d design rows:\n  ${shown}")
endif()
message("f3d design rows: ok")

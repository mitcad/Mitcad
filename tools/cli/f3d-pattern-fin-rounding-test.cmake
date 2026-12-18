# SPDX-License-Identifier: MIT
# The script's policies set (while(TRUE) and if() of constants need them;
# unset, under a CMake before 4.0 the loop that finds the item's part of
# the trace never runs and the item's definitions look unevaluated).
cmake_minimum_required(VERSION 3.24)
# The copies' rounding of a circular pattern of a fin (mitcad#5289, after
# mitcad#5288 and mitcad#3375): a design of MITCAD_F3D_BACKUP or
# MITCAD_F3D_CORPUS (never committed), found by its content id (the first 8
# hex digits of its SHA-256). C-Pattern1 (item 138) copies a nut's fin, an
# extrusion 0.54 mm wide, and its rounding of radius 2 (Fillet5, item 137)
# four times about the nut's axis. The rounding of each copy is one group
# of edges the geometry kernel rounds apart; the copies' groups are of two
# kinds. At each copy the group of the fin's two foot edges (the end face of
# the fin's extrusion, a lens: against the nut's cylinder beside it,
# concave, and against the fin's outer side, convex) failed in the kernel at
# its exact size, 5 to 8 s a try ("the computation of the rounding along an
# edge fails", one faulty contour), and was built 0.1 % smaller. On the
# import of 16.12.2026 these failures were 26 of the item's 58 s. The cause:
# the lens's rounding (OCCT port patch 0821) walks the convex rounding first
# only to find its balls' centres; at 2 that walk met the balls' fold before
# the end of the pipe it ran on, crept there and ended past it, and the
# surface through it had weights below zero. Port patch 5289 stops that walk
# short of the lens's ends; with it every group builds at its exact size.
#
# The design is imported up to the item (--last-item 138, without the
# final bodies' comparison: --no-compare), and the test checks that
# C-Pattern1 is parametric and verified, and that the pattern's rounding
# builds every group at its exact size: no rounding try of the pattern's
# feature that the kernel fails, other than the passes inside a group's
# rounding (its foot corners), and no try 0.1 % smaller ("scaled"); and
# that the item's definition with the fin's rounding (the fin and its
# rounding patterned, not the fin alone) is evaluated within the item's
# time. Each copy's foot corners' pass, which leaves the lens's concave
# edge alone, is tried on that copy's groups first and left out where they
# fail (mitcad#5289, second round). While it
# fails it prints those tries with their seconds, the group lines, the
# item's time and where the inputs are, for the geometry kernel's own tools
# (none of these changes a result, docs/development.md):
#
# - dump/ has the input body of each rounding of the original fin and of the
#   pattern (MITCAD_DRESSUP_DUMP, its features F143 to F146) with a DRAW
#   script that rounds its edges with the kernel's own fillet, named
#   `fillet-<stamp>-<n>-<feature>`; the stamp is the run's, printed below.
# - steps.log has the import's standard error: its trace
#   (MITCAD_IMPORT_TRACE), the fillets' tries and the kernel's errors
#   (MITCAD_DRESSUP_TRIES, MITCAD_DRESSUP_TRACE) and the features' times
#   (MITCAD_LOG_TIMING).
# - report.txt has the import's report.
#
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<dir> -P f3d-pattern-fin-rounding-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-pattern-fin-rounding-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "db73863f")
set(bytes 3333802)
set(label "f3d pattern fin rounding")
set(item 138)

# The design under the folders of MITCAD_F3D_BACKUP and MITCAD_F3D_CORPUS
# (each one folder or several separated by ':' or ';').
set(design "")
string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
foreach(folder IN LISTS folders)
  if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
    continue()
  endif()
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SIZE "${f}" size)
    # (Only files of the design's size are hashed.)
    if(NOT size EQUAL bytes)
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

# (The files of an earlier run are overwritten; the dumps carry the run's
# stamp in their names.)
file(MAKE_DIRECTORY "${WORK}/dump")
execute_process(
  COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_DRESSUP_DUMP=${WORK}/dump" "MITCAD_DRESSUP_DUMP_ONLY=F143,F144,F145,F146"
          MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1 MITCAD_DRESSUP_TRIES=1 MITCAD_LOG_TIMING=1
          "${CLI}" import-f3d "${design}" --no-compare --last-item ${item}
          --report "${WORK}/report.json"
  RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
file(WRITE "${WORK}/steps.log" "${err}")
file(WRITE "${WORK}/report.txt" "${out}")
message("${label}: the import's standard error in ${WORK}/steps.log, its report in ${WORK}/report.txt")
if(NOT rc EQUAL 0)
  string(LENGTH "${err}" length)
  set(tail "${err}")
  if(length GREATER 4000)
    math(EXPR from "${length} - 4000")
    string(SUBSTRING "${err}" ${from} 4000 tail)
  endif()
  message(FATAL_ERROR "${label}: the import of ${design_id} failed (${rc}):\n${out}\n...${tail}")
endif()

# (The lines without their semicolons, which would split them as list
# items: "left by an exception; the kernel did not build it".)
string(REPLACE ";" "," flat "${err}")
# The dumped inputs of this run.
string(REGEX MATCHALL "dressup-dump:[^\n]*" dumps "${flat}")
foreach(d IN LISTS dumps)
  message("${label}: ${d}")
endforeach()

set(failed "")
string(REGEX MATCH "\n +${item} [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "C-Pattern1" OR NOT row MATCHES " parametric +-> F[0-9]+ in [^\n]*\\(verified\\)")
  string(SUBSTRING "${row}" 0 400 shown)
  string(APPEND failed "\n  C-Pattern1: ${shown}")
endif()

# The item's part of the trace: from its "item <n>: C-Pattern1" line to the
# next item's, the one in the nut (another component has a C-Pattern1 too).
set(section "")
set(rest "${flat}")
while(TRUE)
  string(REGEX MATCH "import: \\[[0-9.]+\\] item [0-9]+: C-Pattern1\n" head "${rest}")
  if(head STREQUAL "")
    break()
  endif()
  string(FIND "${rest}" "${head}" at)
  string(LENGTH "${head}" head_length)
  math(EXPR after_at "${at} + ${head_length}")
  string(SUBSTRING "${rest}" ${after_at} -1 rest)
  set(body "${rest}")
  string(REGEX MATCH "\nimport: \\[[0-9.]+\\] item [0-9]+: " next "${rest}")
  if(NOT next STREQUAL "")
    string(FIND "${rest}" "${next}" end)
    string(SUBSTRING "${rest}" 0 ${end} body)
  endif()
  if(body MATCHES "item component: nut\n")
    set(section "${head}${body}")
    break()
  endif()
endwhile()

# The pattern's feature as it was evaluated (its id in the tries' lines;
# the report's row may name another where a base feature came before it).
set(feature "")
if(section MATCHES "Timing evaluate (F[0-9]+) C-Pattern1")
  set(feature "${CMAKE_MATCH_1}")
elseif(row MATCHES "-> (F[0-9]+) ")
  set(feature "${CMAKE_MATCH_1}")
endif()

# The item's time: its definitions evaluated, in its part of the trace.
string(REGEX MATCHALL "(import: [^\n]*C-Pattern1: (definition [0-9]+ )?evaluated[^\n]*|Timing evaluate [^\n]*C-Pattern1: [0-9.]+ ms)"
       times "${section}")
set(shown_times "")
foreach(t IN LISTS times)
  string(SUBSTRING "${t}" 0 200 t)
  string(APPEND shown_times "\n  time: ${t}")
endforeach()

# The pattern's roundings: each try of the kernel (dressup-tries), the
# groups (dressup-trace).
set(exact_failed "")
set(smaller "")
set(groups "")
set(foot_passes "")
if(NOT feature STREQUAL "")
  string(REGEX MATCHALL "dressup-tries: +${feature} rounding[^\n]*" tries "${flat}")
  foreach(t IN LISTS tries)
    string(REGEX REPLACE "^dressup-tries: +" "" t "${t}")
    string(FIND "${t}" ":" colon)
    string(SUBSTRING "${t}" 0 ${colon} what)
    if(what MATCHES ", scaled")
      string(APPEND smaller "\n  0.1 % smaller: ${t}")
    elseif(t MATCHES "the kernel did not build it" AND NOT what MATCHES "foot corners' pass")
      string(APPEND exact_failed "\n  failed at the exact size: ${t}")
    elseif(t MATCHES "the kernel did not build it")
      string(APPEND foot_passes "\n  a foot corners' pass the kernel fails: ${t}")
    endif()
  endforeach()
  string(REGEX MATCHALL "dressup-trace: fillet ${feature}: [^\n]*(edge groups apart|group [0-9]+|all groups)[^\n]*"
         lines "${flat}")
  foreach(g IN LISTS lines)
    string(SUBSTRING "${g}" 0 300 g)
    string(APPEND groups "\n  ${g}")
  endforeach()
else()
  string(APPEND failed "\n  the pattern's feature not found in the trace")
endif()
if(NOT exact_failed STREQUAL "" OR NOT smaller STREQUAL "")
  string(APPEND failed
         "\n  the copies' rounding (${feature}) does not build every group at its exact size:${exact_failed}${smaller}${groups}")
endif()

# The item's definition with the fin's rounding (its two features, the fin
# and its rounding) is evaluated within the item's time, to a result
# compared with the file's state (mitcad#5289, second round): in
# bundle-dev-1010's run it was cut short by the item's time after 24.3 s,
# its rounding still in the foot corners' passes (four builds of 10 edges
# the kernel failed, 3.3 to 4.0 s a copy). Whether that result matches the
# file's state is not checked here: from the replay's state before the item
# the copies' end faces of the fin lie 0.36 mm off the file's, with the fin
# alone too (the definition without the rounding), so neither definition
# matches there, and the item is matched from the file's later state (the
# base feature before it, as the row shows).
set(rounding_definition "C-Pattern1: [^\n]*\"features\":\\[\"F[0-9]+\",\"F[0-9]+\"\\][^\n]*")
if(NOT section MATCHES "${rounding_definition} -> its state [0-9]+[ :]")
  set(shown "")
  string(REGEX MATCHALL "${rounding_definition}(failed|-> its state)[^\n]*" outcomes "${section}")
  foreach(o IN LISTS outcomes)
    string(LENGTH "${o}" length)
    if(length GREATER 300)
      math(EXPR from "${length} - 300")
      string(SUBSTRING "${o}" ${from} 300 o)
    endif()
    string(APPEND shown "\n  ...${o}")
  endforeach()
  string(APPEND failed
         "\n  C-Pattern1's definition with the fin's rounding is not evaluated within the item's time:${shown}${foot_passes}${groups}")
endif()

if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}${shown_times}\n  inputs: ${WORK}/dump, ${WORK}/steps.log")
endif()
message("${label}: ok (${row})${shown_times}")

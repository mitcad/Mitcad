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
# The test checks that C-Pattern1 is parametric and verified, with no base
# feature before it (mitcad#3375), and that the
# pattern's rounding builds every group at its exact size: no rounding try of
# the pattern's feature that the kernel fails, other than the passes inside a
# group's rounding (its foot corners), and no try 0.1 % smaller ("scaled");
# and that the item's definition with the fin's rounding (the fin and its
# rounding patterned, not the fin alone) is evaluated within the item's time.
# Each copy's foot corners' pass, which leaves the lens's concave edge alone,
# is tried on that copy's groups first and left out where they fail
# (mitcad#5289, second round). While it fails it prints those tries with their
# seconds, the group lines, the item's time and where the trace is.
#
# This is the `check script:` of the design's row,
# tools/cli/f3d-designs/db73863f.txt (mitcad#6053): it reads the outputs of
# the one import f3d.corpus_designs makes of the design, whose trace has the
# rounding tries and the features' times by the row's `check traces:`
# (MITCAD_DRESSUP_TRIES, MITCAD_LOG_TIMING). It was the test
# cli.f3d_pattern_fin_rounding, which imported the design a second time, up
# to the item, for the same checks. That test also wrote the input bodies of
# the roundings for the kernel's own tools (MITCAD_DRESSUP_DUMP); the row
# does not: where the check fails, a `probe:` in the row with
# MITCAD_DRESSUP_DUMP=<folder> and MITCAD_DRESSUP_DUMP_ONLY=<features> writes
# them.
#
# cmake -DTEXT=<the import's text> -DTRACE=<its standard error>
#       -P f3d-pattern-fin-rounding-test.cmake

foreach(var TEXT TRACE)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-pattern-fin-rounding-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(label "f3d pattern fin rounding")
set(item 138)

file(READ "${TEXT}" out)
file(READ "${TRACE}" err)
# (The lines without their semicolons, which would split them as list
# items: "left by an exception; the kernel did not build it".)
string(REPLACE ";" "," flat "${err}")

set(failed "")
string(REGEX MATCH "\n +${item} [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "C-Pattern1" OR NOT row MATCHES " parametric +-> F[0-9]+ in [^\n]*\\(verified\\)")
  string(SUBSTRING "${row}" 0 400 shown)
  string(APPEND failed "\n  C-Pattern1: ${shown}")
endif()

# The item is built on the replay's own bodies (mitcad#3375): no base
# feature brings them to the file's state before it. (The row's `carried:`
# notes such a base feature at the item before it and fails no design for
# it. The other component's C-Pattern1 has none either.)
string(REGEX MATCH "[^\n]*brings the bodies to the file's state before C-Pattern1[^\n]*" based "${out}")
if(NOT based STREQUAL "")
  string(STRIP "${based}" based)
  string(SUBSTRING "${based}" 0 200 based)
  string(APPEND failed "\n  C-Pattern1 is not built on the replay's bodies: ${based}")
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
# the kernel failed, 3.3 to 4.0 s a copy). That the result matches the
# file's state is the row's to check: its `carried:` names the item
# (mitcad#3375), and the base feature before it is looked for below.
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
  message(FATAL_ERROR "${label}: FAIL${failed}${shown_times}\n  the trace: ${TRACE}")
endif()
message("${label}: ok (${row})${shown_times}")

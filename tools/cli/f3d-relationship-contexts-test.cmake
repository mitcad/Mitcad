# SPDX-License-Identifier: MIT
# Occurrences of other documents that relationships move (mitcad#3994): a
# design of MITCAD_F3D_BACKUP (never committed), found by its content id
# (the first 8 hex digits of its SHA-256), with the five documents it
# inserts in the reference folder beside it (`<design> vN.refs/`). Its
# relationships move an inserted housing and an inserted assembly, and the
# file keeps no placement of either but its insert's; the placements its
# later relationships' picked faces keep of the occurrences they were
# picked in (`_f3d.context`) tell where they went. Before, both stayed
# where their inserts put them (145.1 mm and 347 mm off along x), so
# row 3 of two relationships did not hold, and neither did the three
# relationships that moved them: 7 of the 15 rows came in.
#
# The design is imported with mitcad-cli import-f3d: its documents are
# linked from the reference folder, every relationship row comes in, no
# item is partial or falls back.
#
# One of the documents has roundings that take 5 to 10 s, which the
# document's own import evaluates; the design's copies take the documents'
# results (mitcad#6081): in the import's trace no copy evaluates for 10 s or
# more (one took 76 to 79 s), and some take results. The seconds are the
# import's clock's, which leaves out the load beside the import; the wall
# clock's stand behind them where they are longer (W-782).
#
# Its rounding of twelve rib tops against the walls, two of whose ends lie
# under the feet of bosses on a wall, is built by the geometry kernel in one
# go, as every other rounding of edge groups apart in the design is
# (mitcad#6214): no such rounding fails together or goes group by group (the
# twelve took 40 s so, two of the groups 11 and 13 s).
#
# This is the `check script:` of the design's row,
# tools/cli/f3d-designs/6de035fa.txt (mitcad#6053): it reads the text and
# the trace of the one import f3d.corpus_designs makes of the design. It was
# the test cli.f3d_relationship_contexts, which imported the design and its
# five documents a second time for the same checks.
#
# cmake -DTEXT=<the import's text> -DTRACE=<its standard error>
#       -P f3d-relationship-contexts-test.cmake

if(NOT DEFINED TEXT OR NOT DEFINED TRACE)
  message(FATAL_ERROR "f3d-relationship-contexts-test.cmake needs -DTEXT=... -DTRACE=...")
endif()

set(design_id "6de035fa")
set(label "f3d relationship contexts")
file(READ "${TEXT}" out)
set(trace "${TRACE}")

set(failed "")
if(NOT out MATCHES "documents referred to: 5 linked from their files, 0 not")
  string(REGEX MATCH "documents referred to:[^\n]*" found "${out}")
  string(APPEND failed "\n  the documents: ${found}")
endif()
if(NOT out MATCHES "14 timeline items: 6 parametric, 0 partial, 0 fallback, 8 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" found "${out}")
  string(APPEND failed "\n  the summary: ${found}")
endif()
if(NOT out MATCHES "relationships: 6 constraint sets, 15 of 15 constraints as rows")
  string(REGEX MATCH "relationships:[^\n]*" found "${out}")
  string(APPEND failed "\n  the relationships: ${found}")
endif()
foreach(n 1 2 3 4 5 6)
  if(NOT out MATCHES "GeometricRelationship${n} +GeometricRelationship +parametric")
    string(REGEX MATCH "[^\n]*GeometricRelationship${n} [^\n]*" found "${out}")
    string(APPEND failed "\n  GeometricRelationship${n}: ${found}")
  endif()
endforeach()
# (The copies' names are the design's: the lines are counted, not shown.)
set(copies 0)
set(taken 0)
set(longest -1)
set(longest_shown "none")
# (On a slower machine MITCAD_TEST_TIME_SCALE, a whole number, lengthens it.)
set(copy_limit 10)
if("$ENV{MITCAD_TEST_TIME_SCALE}" MATCHES "^[1-9][0-9]*$")
  math(EXPR copy_limit "${copy_limit} * $ENV{MITCAD_TEST_TIME_SCALE}")
endif()
file(STRINGS "${trace}" lines REGEX "the copy in .*: [0-9]+ (features evaluated|results taken)")
foreach(line IN LISTS lines)
  if(line MATCHES ": ([0-9]+) features evaluated, (([0-9]+)\\.[0-9]+) s of evaluation( \\([0-9.]+ s of the wall clock\\))?")
    math(EXPR copies "${copies} + 1")
    if(CMAKE_MATCH_2 GREATER longest)
      set(longest "${CMAKE_MATCH_2}")
      set(longest_shown "copy ${copies}, ${CMAKE_MATCH_1} features in ${CMAKE_MATCH_2} s${CMAKE_MATCH_4}")
    endif()
    if(CMAKE_MATCH_3 GREATER_EQUAL copy_limit)
      string(APPEND failed "\n  copy ${copies} evaluated ${CMAKE_MATCH_1} features in "
        "${CMAKE_MATCH_3} s, ${copy_limit} s or more")
    endif()
  elseif(line MATCHES ": ([0-9]+) results taken from its document")
    math(EXPR taken "${taken} + ${CMAKE_MATCH_1}")
  endif()
endforeach()
message("${label}: ${copies} copies, ${taken} results taken from their documents")
# (Also in a passing run: how near the limit it is, and by the wall clock's
# seconds how full the machine was. The K96.2 failure could not be set beside
# a passing run, whose log did not have them.)
message("${label}: the longest evaluation of a copy: ${longest_shown}, limit ${copy_limit} s")
if(copies EQUAL 0 OR taken EQUAL 0)
  string(APPEND failed "\n  the copies: ${copies}, ${taken} results taken from their documents")
endif()
# (The roundings of edge groups apart, by their features' ids.)
file(STRINGS "${trace}" lines REGEX "^dressup-trace: fillet F[0-9]+: ")
set(together 0)
foreach(line IN LISTS lines)
  if(line MATCHES "fillet F[0-9]+: all groups together at their exact size: built")
    math(EXPR together "${together} + 1")
  elseif(line MATCHES "fillet (F[0-9]+): (all groups together at their exact size: failed|groups one by one: group [0-9]+ of [0-9]+)")
    string(APPEND failed "\n  a rounding not built in one go: ${CMAKE_MATCH_1}: ${CMAKE_MATCH_2}")
  endif()
endforeach()
message("${label}: ${together} roundings of edge groups apart built in one go")
if(together EQUAL 0)
  string(APPEND failed "\n  no rounding of edge groups apart in the trace")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: ${design_id}:${failed}")
endif()
message("${label}: ${design_id}: every relationship row in, every relationship parametric")

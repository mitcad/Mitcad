# SPDX-License-Identifier: MIT
# A mirror of a join and a cut that goes through the cut (mitcad#4910,
# mitcad#4978): two versions of one design, one in MITCAD_F3D_BACKUP and one
# in MITCAD_F3D_CORPUS (never committed), each found by its content id (the
# first 8 hex digits of its SHA-256). Mirror3 (item 128) mirrors Extrude43,
# a join, and Extrude44, a cut through what Extrude43 adds, with their
# extents computed again. The mirror made its copies in the order the
# features were picked, so the cut's copy came first, reached nothing, and
# the result was 84 mm3 larger than the file's state after the item (what
# Extrude44 removes): the import took a joined mirror of the body instead,
# a guess with its inputs not decoded, 0.041 mm off the file's body, and
# a base feature brought the file's bodies in after it. A pattern's or
# mirror's copies of features now go in timeline order
# (core/model/src/features/pattern.rs).
#
# Imported with mitcad-cli import-f3d: Mirror3 parametric and verified from
# the features' mirror (no "inputs not decoded" guess), without a retry on
# the file's exact state, and no warning that a base feature brings the
# bodies that differ to the file's state after it or at it. The items
# after it that still fall back (Fillet34, item 137, and Fillet44, item
# 191: mitcad#4960) are not asked here. Each design's test is skipped when
# the design is not there.
#
# Extrude43 (item 125, mitcad#5027): its four profiles as decoded, two of
# them made before their sketch was edited (a pocket whose lines were
# shortened and joined by a new line, the U of a frame whose arc was made
# smaller so that it cuts the U in two), read walking every piece the way
# its record says with the gaps closed along the sketch's curves (the
# frame's outer side's two records one stretch where the arc no longer
# reaches the short line the loop came up from): parametric, verified and
# its inputs read (from the import's report). A failure prints its profile
# lines of the import's trace (MITCAD_IMPORT_TRACE).
#
# This script is a part of cli.f3d_floor_loop_design.<content id>
# (mitcad#5992): it no longer finds and imports the design itself (it was
# the ctests cli.f3d_mirror_features_order.<content id>, one per design),
# f3d-floor-loop-design-test.cmake imports each version once, traced, and
# runs it on that import: TEXT is the import's report text with the
# trace's warning lines after it (the output these checks read), TRACE the
# whole trace, REPORT the JSON report.
#
# cmake -DDESIGN=<content id> -DTEXT=<report text> -DTRACE=<trace>
#       -DREPORT=<JSON report> -P f3d-mirror-features-order-test.cmake

if(NOT DEFINED DESIGN OR NOT DEFINED TEXT OR NOT DEFINED TRACE OR NOT DEFINED REPORT)
  message(FATAL_ERROR
    "f3d-mirror-features-order-test.cmake needs -DDESIGN=... -DTEXT=... -DTRACE=... -DREPORT=...")
endif()

set(label "f3d mirror features order")
set(failed "")
# (One design, as the loop of the checks was when this script imported
# both itself.)
foreach(design_id IN ITEMS "${DESIGN}")
  file(READ "${TEXT}" out)
  # Extrude43 (item 125): parametric, verified and its inputs read (mitcad#5027).
  file(READ "${REPORT}" report)
  string(JSON item_count ERROR_VARIABLE no_items LENGTH "${report}" designs 0 items)
  set(extrude43 "")
  if(NOT no_items AND item_count GREATER 0)
    math(EXPR last_item "${item_count} - 1")
    foreach(i RANGE ${last_item})
      string(JSON n GET "${report}" designs 0 items ${i} index)
      if(n EQUAL 125)
        set(extrude43 ${i})
        break()
      endif()
    endforeach()
  endif()
  if(extrude43 STREQUAL "")
    string(APPEND failed "\n  ${design_id} Extrude43: item 125 not in the report")
  else()
    string(JSON name GET "${report}" designs 0 items ${extrude43} name)
    string(JSON outcome GET "${report}" designs 0 items ${extrude43} outcome)
    string(JSON verified ERROR_VARIABLE none GET "${report}" designs 0 items ${extrude43} verified)
    string(JSON provenance ERROR_VARIABLE none
      GET "${report}" designs 0 items ${extrude43} input_provenance)
    string(JSON note ERROR_VARIABLE no_note GET "${report}" designs 0 items ${extrude43} note)
    if(no_note)
      set(note "")
    endif()
    set(failing OFF)
    if(NOT name STREQUAL "Extrude43"
       OR NOT outcome STREQUAL "parametric"
       OR NOT (verified STREQUAL "ON" OR verified STREQUAL "true")
       OR NOT provenance STREQUAL "read")
      set(failing ON)
    endif()
    if(failing)
      string(SUBSTRING "${note}" 0 300 note)
      set(shown_text "")
      # The item's profile lines of the trace (records with `<-` where the
      # loop runs against its curve, and what each pass of readings found).
      file(STRINGS "${TRACE}" traced REGEX "\\] item [0-9]+: |profile")
      set(within OFF)
      set(shown 0)
      foreach(line IN LISTS traced)
        if(line MATCHES "\\] item [0-9]+: ")
          if(line MATCHES "\\] item [0-9]+: Extrude43$")
            set(within ON)
          else()
            set(within OFF)
          endif()
          continue()
        endif()
        if(within AND shown LESS 80)
          string(SUBSTRING "${line}" 0 400 line)
          string(APPEND shown_text "\n    ${line}")
          math(EXPR shown "${shown} + 1")
        endif()
      endforeach()
      if(shown EQUAL 0)
        string(APPEND shown_text "\n    (no profile line in Extrude43's part of ${TRACE})")
      endif()
      set(row "${design_id} item 125 ${name}: ${outcome}, verified ${verified}, inputs ${provenance} (${note})")
      string(APPEND failed "\n  ${row}${shown_text}")
    endif()
  endif()
  # A ';' in a row (a reason's text) would split it as a list below.
  string(REPLACE ";" "," out "${out}")
  # Mirror3's row and the line after it (a retry on the file's state is
  # written there).
  string(REGEX MATCH "\n +128 [^\n]*(\n[^\n]*)?" rows "${out}")
  string(REGEX MATCH "^\n +128 [^\n]*" row "${rows}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "^128 Mirror3 "
     OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)"
     OR row MATCHES "inputs not decoded")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${design_id} Mirror3: ${row}")
  endif()
  if(rows MATCHES "\n +retry on state [^\n]*")
    string(APPEND failed "\n  ${design_id} Mirror3 retried on the file's state: ${CMAKE_MATCH_0}")
  endif()
  # No base feature brings the file's bodies in after Mirror3.
  string(REGEX MATCH "\n +warning: [^\n]*brings the bodies that differ to the file's state (after|at) Mirror3[^\n]*"
    brought "${out}")
  if(NOT brought STREQUAL "")
    string(STRIP "${brought}" brought)
    string(SUBSTRING "${brought}" 0 400 brought)
    string(APPEND failed "\n  ${design_id} the file's bodies brought in: ${brought}")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${DESIGN})")

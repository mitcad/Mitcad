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
# 191: mitcad#4960) are not asked here. Each design is skipped when it is
# not there.
#
# Extrude43 (item 125, mitcad#5027): its four profiles as decoded, two of
# them made before their sketch was edited (a pocket whose lines were
# shortened and joined by a new line, the U of a frame whose arc was made
# smaller so that it cuts the U in two), read walking every piece the way
# its record says with the gaps closed along the sketch's curves:
# parametric and verified (from the import's report). Its inputs are still
# inferred on both versions (mitcad#5027 open): that is printed, not
# failed, with its profile lines of the import's trace (traced into the
# work folder), until they are read; a failure prints them too.
#
# cmake -DCLI=<mitcad-cli> [-DDESIGN=<content id>] [-DWORK=<folder>]
#       -P f3d-mirror-features-order-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-mirror-features-order-test.cmake needs -DCLI=...")
endif()
if(NOT DEFINED WORK)
  set(WORK "${CMAKE_CURRENT_BINARY_DIR}/f3d-mirror-features-order")
endif()

set(label "f3d mirror features order")
# Each design: its content id and its size in bytes.
set(designs "de7b8b9d:6695350" "a9e82a9a:6264862")
# With DESIGN only that one: each design is a test of its own,
# cli.f3d_mirror_features_order.<id>, as each import takes minutes.
if(DEFINED DESIGN)
  set(chosen "")
  foreach(entry IN LISTS designs)
    if(entry MATCHES "^${DESIGN}:")
      list(APPEND chosen "${entry}")
    endif()
  endforeach()
  if(chosen STREQUAL "")
    message(FATAL_ERROR "${label}: no design ${DESIGN} in this test")
  endif()
  set(designs "${chosen}")
endif()

string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(files "")
foreach(folder IN LISTS folders)
  if(IS_DIRECTORY "${folder}")
    file(GLOB_RECURSE found LIST_DIRECTORIES false "${folder}/*.f3d")
    list(APPEND files ${found})
  endif()
endforeach()
list(SORT files)

set(checked 0)
set(failed "")
foreach(entry IN LISTS designs)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 design_id)
  list(GET entry 1 bytes)
  set(design "")
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized.)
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
  if(design STREQUAL "")
    message("${label}: ${design_id} not found in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS")
    continue()
  endif()
  math(EXPR checked "${checked} + 1")
  set(work "${WORK}/${design_id}")
  file(MAKE_DIRECTORY "${work}")
  # Traced (MITCAD_IMPORT_TRACE) into the work folder, so that a failure
  # of Extrude43 shows its profile records and readings below; the
  # trace's warning lines join the output the checks read.
  set(ENV{MITCAD_IMPORT_TRACE} 1)
  execute_process(COMMAND "${CLI}" import-f3d "${design}" --report "${work}/report.json"
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_FILE "${work}/trace.txt")
  unset(ENV{MITCAD_IMPORT_TRACE})
  file(STRINGS "${work}/trace.txt" warnings REGEX "warning: ")
  string(REPLACE ";" "\n" warnings "${warnings}")
  string(APPEND out "\n${warnings}")
  if(NOT code EQUAL 0)
    string(APPEND failed "\n  ${design_id}: mitcad-cli import-f3d exited with ${code}")
    continue()
  endif()
  # Extrude43 (item 125): parametric and verified; inputs not yet read are printed (mitcad#5027).
  file(READ "${work}/report.json" report)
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
       OR NOT (verified STREQUAL "ON" OR verified STREQUAL "true"))
      set(failing ON)
    endif()
    if(failing OR NOT provenance STREQUAL "read")
      string(SUBSTRING "${note}" 0 300 note)
      set(shown_text "")
      # The item's profile lines of the trace (records with `<-` where the
      # loop runs against its curve, and what each pass of readings found).
      file(STRINGS "${work}/trace.txt" traced REGEX "\\] item [0-9]+: |profile")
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
        string(APPEND shown_text "\n    (no profile line in Extrude43's part of ${work}/trace.txt)")
      endif()
      set(row "${design_id} item 125 ${name}: ${outcome}, verified ${verified}, inputs ${provenance} (${note})")
      if(failing)
        string(APPEND failed "\n  ${row}${shown_text}")
      else()
        message("${label}: not yet read (mitcad#5027): ${row}${shown_text}")
      endif()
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
if(checked EQUAL 0)
  message("${label}: skipped (no design in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${checked} designs)")

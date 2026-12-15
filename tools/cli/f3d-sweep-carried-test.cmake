# SPDX-License-Identifier: MIT
# Items replayed on a body that carries a swept thread's difference from the
# file's (mitcad#2921, mitcad#3056; never committed): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS found by its content id (the first
# 8 hex digits of its SHA-256). A nut's thread is swept along the crest of the plug's thread; the
# replay's sweep is exact, its walls up to 8.3 um off the file's, and the
# items after it build on that body, its difference carried within the
# import's geometric tolerance (mitcad#2879).
#
# The design stays in its corpus's lab queue (an extrusion whose profile
# names a curve its sketch no longer has falls back), so f3d.corpus_designs
# skips it; this test checks the items named here alone. Each must come in
# parametric and verified against the file's history, with its inputs read
# or inferred, without a retry on the file's exact state, and with no base
# feature in its component between its feature and the next item's (no
# base feature brought the body to the file's state after it):
#
# - #19, the join of the region between the nut's rim and the outline the
#   sweep leaves on its top (Sketch9's linked curves as projections of the
#   replay's edges, mitcad#2921): it buries the wall the file's join
#   buries.
# - #137, a rounding of radius 2 along the top edge of a fin 0.54 mm wide on
#   the nut's rim (mitcad#3056, core/import/docs/f3d-rounds-4.md): the ball
#   is wider than the fin's top, and the geometry kernel's search for where
#   it starts passes over the thread's groove beside an exact inner wall
#   tilted 9e-8 rad from the fin's side (port patch 3056).
#
# A base feature there that the import's report names as bringing the bodies
# to the file's state before the next item is that item's start, not this
# item's fallback: the next item is matched only from the file's state
# before its own operations. It is printed, not counted. (#137's next item,
# the circular pattern C-Pattern1, has such a start, as it had before
# mitcad#3056 behind #137's own fallback: its copies' rounding needs an
# edge the original lacks, the fin's top against the nut's cylinder: the
# file rounds it first, rolling on the top's far edge, then the edges it
# leaves along the fin's side from tip to tip, whose ends at the tips the
# geometry kernel does not build yet, mitcad#3375,
# core/import/docs/f3d-rounds-4.md.)
#
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<dir> [-DITEMS=<indices>] -P f3d-sweep-carried-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-sweep-carried-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "db73863f")
# The items checked, by their timeline indices (-DITEMS=<list> for others).
set(items 19 137)
if(DEFINED ITEMS)
  set(items ${ITEMS})
endif()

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
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("f3d sweep carried: skipped (no design ${design_id} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
# Without the surface comparison of the final bodies (--no-compare,
# mitcad#4857): the test checks the items named above, which are verified
# against the file's history states as they are replayed; the deviations of
# the final bodies, up to a minute of sampling, are not looked at here.
execute_process(
  COMMAND "${CLI}" import-f3d "${design}" --no-compare --save "${WORK}/design.mitcad" --report "${WORK}/report.json"
  RESULT_VARIABLE rc OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT rc EQUAL 0)
  message(FATAL_ERROR "f3d sweep carried: the import of ${design_id} failed (${rc}):\n${out}\n${err}")
endif()
file(READ "${WORK}/report.json" report)
file(READ "${WORK}/design.mitcad" saved)

# The report's items, by timeline index: their place in the list.
string(JSON item_count LENGTH "${report}" designs 0 items)
math(EXPR last_item "${item_count} - 1")
set(indices "")
foreach(i RANGE ${last_item})
  string(JSON index GET "${report}" designs 0 items ${i} index)
  list(APPEND indices "${index}")
endforeach()

# The saved features in order: uid, type and component of each.
string(JSON feature_count LENGTH "${saved}" features)
math(EXPR last_feature "${feature_count} - 1")
set(uids "")
foreach(k RANGE ${last_feature})
  string(JSON uid GET "${saved}" features ${k} uid)
  list(APPEND uids "${uid}")
endforeach()

# The report's warnings (one naming a semicolon falls apart in the list; the
# warnings looked for have none).
set(warnings "")
string(JSON warning_count ERROR_VARIABLE no_warnings LENGTH "${report}" designs 0 warnings)
if(NOT no_warnings AND warning_count GREATER 0)
  math(EXPR last_warning "${warning_count} - 1")
  foreach(w RANGE ${last_warning})
    string(JSON warning GET "${report}" designs 0 warnings ${w})
    list(APPEND warnings "${warning}")
  endforeach()
endif()

# An item's first feature, empty when it has none.
function(first_feature at out_var)
  set(feature "")
  string(JSON n ERROR_VARIABLE none LENGTH "${report}" designs 0 items ${at} features)
  if(NOT none AND n GREATER 0)
    string(JSON feature GET "${report}" designs 0 items ${at} features 0)
  endif()
  set(${out_var} "${feature}" PARENT_SCOPE)
endfunction()

set(failed "")
foreach(index IN LISTS items)
  list(FIND indices "${index}" at)
  if(at LESS 0)
    string(APPEND failed "\n  #${index}: not in the report")
    continue()
  endif()
  string(JSON name GET "${report}" designs 0 items ${at} name)
  string(JSON outcome GET "${report}" designs 0 items ${at} outcome)
  string(JSON verified ERROR_VARIABLE none GET "${report}" designs 0 items ${at} verified)
  string(JSON provenance ERROR_VARIABLE none GET "${report}" designs 0 items ${at} input_provenance)
  string(JSON retry ERROR_VARIABLE no_retry GET "${report}" designs 0 items ${at} exact_retry)
  if(NOT outcome STREQUAL "parametric")
    string(JSON note ERROR_VARIABLE none GET "${report}" designs 0 items ${at} note)
    string(APPEND failed "\n  #${index} ${name}: ${outcome}, not parametric (${note})")
    continue()
  endif()
  if(NOT verified STREQUAL "ON" AND NOT verified STREQUAL "true")
    string(APPEND failed "\n  #${index} ${name}: not verified against the file's history")
  endif()
  if(NOT provenance MATCHES "^(read|inferred)$")
    string(APPEND failed "\n  #${index} ${name}: its inputs ${provenance}, neither read nor inferred")
  endif()
  if(NOT no_retry AND NOT retry STREQUAL "" AND NOT retry STREQUAL "null")
    string(APPEND failed "\n  #${index} ${name}: parametric only after a retry on the file's exact state")
  endif()
  # No base feature of its component between its feature and the next
  # item's that has one.
  first_feature(${at} own)
  if(own STREQUAL "")
    string(APPEND failed "\n  #${index} ${name}: no feature")
    continue()
  endif()
  list(FIND uids "${own}" from)
  string(JSON component GET "${saved}" features ${from} component)
  set(next "")
  set(next_name "")
  math(EXPR after "${at} + 1")
  if(after LESS_EQUAL last_item)
    foreach(j RANGE ${after} ${last_item})
      first_feature(${j} next)
      if(NOT next STREQUAL "")
        string(JSON next_name GET "${report}" designs 0 items ${j} name)
        break()
      endif()
    endforeach()
  endif()
  if(next STREQUAL "")
    set(to ${feature_count})
  else()
    list(FIND uids "${next}" to)
  endif()
  math(EXPR k "${from} + 1")
  while(k LESS to)
    string(JSON type GET "${saved}" features ${k} type)
    string(JSON c ERROR_VARIABLE none GET "${saved}" features ${k} component)
    if(type STREQUAL "base" AND c STREQUAL component)
      string(JSON base GET "${saved}" features ${k} name)
      list(FIND warnings "${base} brings the bodies to the file's state before ${next_name}" starts_next)
      if(NOT next_name STREQUAL "" AND starts_next GREATER_EQUAL 0)
        message("f3d sweep carried: #${index} ${name}: base feature ${base} after it is the start of ${next_name}")
      else()
        string(APPEND failed "\n  #${index} ${name}: base feature ${base} follows it in its component")
      endif()
    endif()
    math(EXPR k "${k} + 1")
  endwhile()
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "f3d sweep carried: ${design_id}:${failed}")
endif()
message("f3d sweep carried: ${design_id}: items ${items} parametric on the replay's bodies")

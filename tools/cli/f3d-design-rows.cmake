# SPDX-License-Identifier: MIT
# The rows of f3d.corpus_designs (f3d-designs.cmake), one file per design in
# tools/cli/f3d-designs/ (mitcad#4252): parallel branches that add or change
# designs then touch files of their own, not one shared list. The test reads
# the folder each time it runs (no re-configure for a new design), and a row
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
#   reference folder: yes       the design is checked from its copy in a
#                               reference folder (`<design> vN.refs` beside
#                               the design it was made for), whose derives
#                               find that design there; other copies of the
#                               same content are not it (mitcad#4185)
#   out of the test: <why>      the design is not checked (one line on the
#                               test's output names it); the rest of the row
#                               stays for its return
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
#                            <retried>|<replay matches>` (empty fields for
#                            keys not given; `yes` for replay matches)
#   f3d_in_reference_folder  the ids with `reference folder: yes`
#   f3d_out_of_test          the ids with `out of the test`, not in
#                            f3d_designs
#   f3d_row_problems         one line per row file that cannot be read,
#                            naming the file (its design is in none of the
#                            lists above)

# One row file: sets f3d_row_id, f3d_row, f3d_row_reference, f3d_row_out and
# f3d_row_problem in the caller's scope.
function(f3d_design_row_read path shown)
  set(f3d_row_id "" PARENT_SCOPE)
  set(f3d_row "" PARENT_SCOPE)
  set(f3d_row_reference FALSE PARENT_SCOPE)
  set(f3d_row_out FALSE PARENT_SCOPE)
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
  foreach(key IN ITEMS parametric inferred limit volumes retried reference out replay)
    set(value_${key} "")
  endforeach()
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
    if(key STREQUAL "parametric" OR key STREQUAL "inferred" OR key STREQUAL "retried")
      if(NOT value MATCHES "${items_pattern}")
        set(f3d_row_problem "${at}: \"${key}\" is not a list of items separated by commas without spaces"
            PARENT_SCOPE)
        return()
      endif()
      set(value_${key} "${value}")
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
    elseif(key STREQUAL "out of the test")
      if(value STREQUAL "")
        set(f3d_row_problem "${at}: \"out of the test\" says why" PARENT_SCOPE)
        return()
      endif()
      set(value_out TRUE)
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
  set(f3d_row_id "${id}" PARENT_SCOPE)
  set(f3d_row
      "${id}|${value_parametric}|${value_inferred}|${value_limit}|${value_volumes}|${value_retried}|${value_replay}"
      PARENT_SCOPE)
  if(value_reference)
    set(f3d_row_reference TRUE PARENT_SCOPE)
  endif()
  if(value_out)
    set(f3d_row_out TRUE PARENT_SCOPE)
  endif()
endfunction()

function(f3d_design_rows_read folder)
  set(designs "")
  set(reference "")
  set(out "")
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
      if(f3d_row_reference)
        list(APPEND reference "${f3d_row_id}")
      endif()
    endif()
  endforeach()
  set(f3d_designs "${designs}" PARENT_SCOPE)
  set(f3d_in_reference_folder "${reference}" PARENT_SCOPE)
  set(f3d_out_of_test "${out}" PARENT_SCOPE)
  set(f3d_row_problems "${problems}" PARENT_SCOPE)
endfunction()

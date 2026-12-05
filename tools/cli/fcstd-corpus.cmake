# SPDX-License-Identifier: MIT
# FreeCAD documents kept outside the repository (never committed): every
# .FCStd under the folders of MITCAD_FCSTD_CORPUS (a path list, like PATH)
# is imported with mitcad-cli import-fcstd; one with a dump next to it
# (<name>.json, tools/freecad-export/dump.py) is compared with it: the
# volumes, areas and world centres of mass of its bodies, parts and links.
# Every file must come in fully parametric: no object and no feature of its
# history falls back to FreeCAD's stored shape; a file known to fall back is
# listed in the corpus folder's lab queue and skipped (lab-queue.cmake,
# mitcad#2739; the reference models' "# Mitcad expects: no fallback" lines
# now hold for every file; "# Mitcad expects: parametric <object>, ..."
# lines name objects that must come in parametric, not partial,
# mitcad#2896). A model whose script has "# Mitcad change: <parameter> =
# <expression>" lines and a variant <name>_changed (the same change made
# in FreeCAD) is imported again with those parameters changed
# (import-fcstd --set) and compared with the variant's dump. Prints a line
# per file; skipped without the corpus. A file whose history fell back
# fails and says how many fallbacks of each group (mitcad#539: missing in
# MitCad, no parametric counterpart, other; the report's `fallback_group`),
# and the last line has the totals.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> [-DRUNNER=<mitcad_run_parallel>]
#       -P fcstd-corpus.cmake
#
# With RUNNER, each file is checked in a child process of its own (this
# script with -DFILE=<file>), several at once, and the lines come in the
# files' order (mitcad#70, core/tests/parallel_runs.hpp): MITCAD_CORPUS_JOBS
# (default: the cores / 4, bounded by the memory available /
# MITCAD_CORPUS_MEMORY, default 4G per file) and MITCAD_CORPUS_TIMEOUT.
# MITCAD_CORPUS_JOBS=1 checks them one after another in this process.

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fcstd-corpus.cmake needs -D${var}=...")
  endif()
endforeach()

# Checks one file and prints its line; `file_failed` tells the caller.
function(check_file file)
  get_filename_component(dir "${file}" DIRECTORY)
  get_filename_component(stem "${file}" NAME_WE)
  get_filename_component(parent "${dir}" NAME)
  set(dump "${dir}/${stem}.json")
  set(arguments import-fcstd "${file}" --report "${WORK}/${parent}-${stem}.json")
  if(EXISTS "${dump}")
    list(APPEND arguments --reference "${dump}")
  endif()
  execute_process(COMMAND "${CLI}" ${arguments} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(REGEX MATCH "[0-9]+ objects: [0-9]+ bodies[^\n]*" summary "${out}")
  string(REGEX MATCH "reference: [^\n]*" reference "${out}")
  # The fallbacks by group (the report's line "fallbacks by group: …").
  set(groups "")
  if(out MATCHES "fallbacks by group: ([0-9]+) missing in MitCad, ([0-9]+) without a parametric counterpart, ([0-9]+) other")
    if(NOT "${CMAKE_MATCH_1}${CMAKE_MATCH_2}${CMAKE_MATCH_3}" STREQUAL "000")
      set(groups "; fallbacks: ${CMAKE_MATCH_1} missing, ${CMAKE_MATCH_2} no counterpart, ${CMAKE_MATCH_3} other")
    endif()
  endif()
  set(file_groups "${groups}" PARENT_SCOPE)
  # Fully parametric: no object and no feature of its history falls back
  # to FreeCAD's stored shape (mitcad#2739; a file known to fall back is in
  # the lab queue). The objects' count and the features' groups both: a
  # feature of an object counted otherwise can fall back alone.
  if(status EQUAL 0 AND (NOT summary MATCHES ", 0 fallback," OR groups))
    set(status 1)
    string(REGEX MATCHALL "\n  feature [^\n]*: fallback[^\n]*\n    note: [^\n]*" fallbacks "${out}")
    string(REPLACE ";" "" fallbacks "${fallbacks}")
    string(REPLACE "\n  feature" "\n    feature" fallbacks "${fallbacks}")
    set(out "\n    falls back (not in the lab queue):${fallbacks}")
  endif()
  set(script "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../freecad-export/models/${stem}.py")
  # The objects the model's script names as parametric ("# Mitcad expects:
  # parametric <object>, <object>", mitcad#2896): each comes in parametric,
  # not partial (a helix extrusion whose Helix Curve takes the Part helix's
  # sizes).
  if(status EQUAL 0 AND EXISTS "${script}")
    file(STRINGS "${script}" expected REGEX "^# Mitcad expects: parametric ")
    set(not_parametric "")
    foreach(line IN LISTS expected)
      string(REGEX REPLACE "^# Mitcad expects: parametric +" "" names "${line}")
      string(REPLACE "," ";" names "${names}")
      foreach(name IN LISTS names)
        string(STRIP "${name}" name)
        if(NOT name STREQUAL "" AND NOT out MATCHES "\n  feature ${name} \\([^)\n]*\\): parametric ")
          string(REGEX MATCH "\n  feature ${name} \\([^\n]*" line_of "${out}")
          string(REGEX REPLACE "^\n  " "" line_of "${line_of}")
          string(APPEND not_parametric "\n    ${name} is not parametric: ${line_of}")
        endif()
      endforeach()
    endforeach()
    if(not_parametric)
      set(status 1)
      set(out "${not_parametric}")
    endif()
  endif()
  # The model's parameters changed as its variant has them in FreeCAD
  # ("# Mitcad change: <parameter> = <expression>"): the result against
  # the variant's dump.
  if(status EQUAL 0 AND EXISTS "${script}" AND EXISTS "${dir}/${stem}_changed.json")
    file(STRINGS "${script}" changes REGEX "^# Mitcad change: ")
    set(sets)
    foreach(line IN LISTS changes)
      string(REGEX REPLACE "^# Mitcad change: *([^ =]+) *= *(.*)$" "\\1=\\2" change "${line}")
      list(APPEND sets --set "${change}")
    endforeach()
    if(sets)
      execute_process(COMMAND "${CLI}" import-fcstd "${file}" ${sets}
                              --reference "${dir}/${stem}_changed.json"
                              --report "${WORK}/${parent}-${stem}-changed.json"
                      RESULT_VARIABLE changed_status OUTPUT_VARIABLE changed_out ERROR_VARIABLE changed_err)
      string(REGEX MATCH "reference: [^\n]*" changed_reference "${changed_out}")
      string(REPLACE ";" " " shown "${sets}")
      set(reference "${reference}; changed (${shown}): ${changed_reference}")
      if(NOT changed_status EQUAL 0)
        set(status 1)
        string(REGEX MATCHALL "\n    [^\n]*" changed_differences "${changed_out}")
        set(out "\n    after ${shown}:${changed_err}${changed_differences}")
      elseif(NOT changed_out MATCHES ", 0 fallback,"
             OR (changed_out MATCHES "fallbacks by group:" AND NOT changed_out MATCHES
                 "fallbacks by group: 0 missing in MitCad, 0 without a parametric counterpart, 0 other"))
        # The changed model is fully parametric too.
        set(status 1)
        string(REGEX MATCHALL "\n  feature [^\n]*: fallback[^\n]*\n    note: [^\n]*" fallbacks "${changed_out}")
        string(REPLACE ";" "" fallbacks "${fallbacks}")
        string(REPLACE "\n  feature" "\n    feature" fallbacks "${fallbacks}")
        set(out "\n    after ${shown}, falls back:${fallbacks}")
      endif()
    endif()
  endif()
  if(status EQUAL 0)
    message("ok     ${parent}/${stem}: ${summary}${groups}; ${reference}")
    set(file_failed FALSE PARENT_SCOPE)
  else()
    string(REGEX MATCHALL "\n    [^\n]*" differences "${out}")
    message("FAILED ${parent}/${stem}: ${summary}${groups}; ${reference}${err}${differences}")
    set(file_failed TRUE PARENT_SCOPE)
  endif()
endfunction()

# Adds the fallbacks by group of the files' lines in `text` to the totals.
function(add_groups text)
  string(REGEX MATCHALL "fallbacks: [0-9]+ missing, [0-9]+ no counterpart, [0-9]+ other" found "${text}")
  foreach(line IN LISTS found)
    string(REGEX MATCH "^fallbacks: ([0-9]+) missing, ([0-9]+) no counterpart, ([0-9]+) other$" parsed "${line}")
    math(EXPR missing "${total_missing} + ${CMAKE_MATCH_1}")
    math(EXPR none "${total_none} + ${CMAKE_MATCH_2}")
    math(EXPR other "${total_other} + ${CMAKE_MATCH_3}")
    set(total_missing ${missing})
    set(total_none ${none})
    set(total_other ${other})
  endforeach()
  set(total_missing ${total_missing} PARENT_SCOPE)
  set(total_none ${total_none} PARENT_SCOPE)
  set(total_other ${total_other} PARENT_SCOPE)
endfunction()

# A child of the parallel run: one file.
if(DEFINED FILE)
  check_file("${FILE}")
  return()
endif()

set(corpus "$ENV{MITCAD_FCSTD_CORPUS}")
if(NOT CMAKE_HOST_WIN32)
  string(REPLACE ":" ";" corpus "${corpus}")
endif()
set(files)
foreach(dir IN LISTS corpus)
  if(IS_DIRECTORY "${dir}")
    file(GLOB_RECURSE found "${dir}/*.FCStd" "${dir}/*.fcstd")
    list(APPEND files ${found})
  endif()
endforeach()
list(REMOVE_DUPLICATES files)
list(SORT files)
if(NOT files)
  message("FreeCAD corpus: skipped (set MITCAD_FCSTD_CORPUS to folders of .FCStd files)")
  return()
endif()
# The files that fall back wait in the lab queue, not checked (mitcad#2739):
# named as on their lines, <folder>/<name>.
include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")
lab_queue_read(queued ${corpus})
set(checked "")
set(left_out "")
foreach(file IN LISTS files)
  get_filename_component(dir "${file}" DIRECTORY)
  get_filename_component(stem "${file}" NAME_WE)
  get_filename_component(parent "${dir}" NAME)
  list(FIND queued "${parent}/${stem}" at)
  if(at GREATER -1)
    list(APPEND left_out "${parent}/${stem}")
  else()
    list(APPEND checked "${file}")
  endif()
endforeach()
set(files "${checked}")
if(NOT files)
  lab_queue_line("FreeCAD corpus" ${left_out})
  message("FreeCAD corpus: no file to check")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(failed)
set(compared 0)
set(total_missing 0)
set(total_none 0)
set(total_other 0)
list(LENGTH files count)
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT jobs STREQUAL "1")
  # Each file in a child process of its own; the runner prints their lines
  # in this order and "FAILED <name>: ..." for a child that did not finish.
  set(list "${WORK}/files.txt")
  file(WRITE "${list}" "")
  foreach(file IN LISTS files)
    get_filename_component(dir "${file}" DIRECTORY)
    get_filename_component(stem "${file}" NAME_WE)
    get_filename_component(parent "${dir}" NAME)
    if(EXISTS "${dir}/${stem}.json")
      math(EXPR compared "${compared} + 1")
    endif()
    file(APPEND "${list}" "${parent}/${stem}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}\t-DFILE=${file}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
  endforeach()
  execute_process(COMMAND "${RUNNER}" "${list}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  # 0: every child passed, 1: some failed; anything else (the runner not
  # built, or ended) is no pass (mitcad#1718).
  if(NOT status MATCHES "^[01]$")
    message(FATAL_ERROR "${RUNNER}: ${out}")
  endif()
  string(REGEX REPLACE "\n$" "" shown "${out}")
  message("${shown}")
  add_groups("${out}")
  string(REGEX MATCHALL "(^|\n)FAILED [^:\n]*:" lines "${out}")
  foreach(line IN LISTS lines)
    string(REGEX REPLACE "^\n?FAILED ([^:\n]*):$" "\\1" name "${line}")
    list(APPEND failed "${name}")
  endforeach()
  if(failed)
    list(REMOVE_DUPLICATES failed)
  endif()
else()
  foreach(file IN LISTS files)
    get_filename_component(dir "${file}" DIRECTORY)
    get_filename_component(stem "${file}" NAME_WE)
    get_filename_component(parent "${dir}" NAME)
    if(EXISTS "${dir}/${stem}.json")
      math(EXPR compared "${compared} + 1")
    endif()
    check_file("${file}")
    add_groups("${file_groups}")
    if(file_failed)
      list(APPEND failed "${parent}/${stem}")
    endif()
  endforeach()
endif()
list(LENGTH failed failures)
lab_queue_line("FreeCAD corpus" ${left_out})
message("FreeCAD corpus: ${count} files, ${compared} with a dump, ${failures} failed; "
        "fallbacks: ${total_missing} missing in MitCad, ${total_none} without a parametric "
        "counterpart, ${total_other} other")
if(failed)
  message(FATAL_ERROR "failed: ${failed}")
endif()

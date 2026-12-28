# SPDX-License-Identifier: MIT
# Part files kept outside the repository (never committed): every .ipt
# under the folders of MITCAD_IPT_CORPUS (a path list, like PATH) is
# imported with mitcad-cli import-ipt (mitcad#60), with its parameters and
# features replayed against the ASM history. Every body must be built and
# every solid valid; every parameter must be read and its expression
# translated, and agree with its stored value (in the file and in Mitcad);
# the replay's final bodies must be the file's (none missing, none extra),
# and a file whose B-rep records hold bodies, or whose result lists bodies,
# must not come in without any (mitcad#1913). The line per file gives the
# features' outcomes; no feature may fall back (come in as the file's stored bodies),
# nor may the stored bodies replace the replay's at its end (its replay
# result "replaced", mitcad#3318): a file that does is listed in the corpus
# folder's lab queue and skipped (lab-queue.cmake, mitcad#2739). A file with a STEP file of the same part next to
# it (<name>.stp or <name>.step) is compared with it: the same number of
# solids, each one's volume and area within a relative limit, 1e-6 unless
# the folder's references.tsv gives the file another one
# ("<name>.ipt<TAB><limit><TAB><why>": a reference that was not exported
# from this file models the part a little differently, and the limit is
# that difference as measured, so that a change in what the import reads
# still fails). Prints a line per file; skipped without the corpus.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> [-DRUNNER=<mitcad_run_parallel>]
#       -P ipt-corpus.cmake
#
# With RUNNER, each file is checked in a child process of its own (this
# script with -DFILE=<file>), several at once, and the lines come in the
# files' order (mitcad#70, core/tests/parallel_runs.hpp): MITCAD_CORPUS_JOBS,
# MITCAD_CORPUS_MEMORY and MITCAD_CORPUS_TIMEOUT. MITCAD_CORPUS_JOBS=1
# checks them one after another in this process.

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "ipt-corpus.cmake needs -D${var}=...")
  endif()
endforeach()

# The STEP reference of a file, if any.
function(reference_of file out)
  get_filename_component(dir "${file}" DIRECTORY)
  get_filename_component(stem "${file}" NAME_WE)
  set(found "")
  foreach(extension stp step STP STEP)
    if(NOT found AND EXISTS "${dir}/${stem}.${extension}")
      set(found "${dir}/${stem}.${extension}")
    endif()
  endforeach()
  set(${out} "${found}" PARENT_SCOPE)
endfunction()

# A file's label in the lines: its path in its corpus folder without the
# extension (folders of earlier versions hold files of the same name).
function(label_of file out)
  set(label "")
  foreach(dir IN LISTS corpus)
    if(NOT label AND IS_DIRECTORY "${dir}")
      file(RELATIVE_PATH relative "${dir}" "${file}")
      if(NOT relative MATCHES "^\\.\\./")
        set(label "${relative}")
      endif()
    endif()
  endforeach()
  if(NOT label)
    get_filename_component(label "${file}" NAME)
  endif()
  string(REGEX REPLACE "\\.[^./]*$" "" label "${label}")
  set(${out} "${label}" PARENT_SCOPE)
endfunction()

# Checks one file and prints its line; `file_failed` tells the caller.
function(check_file file label)
  get_filename_component(dir "${file}" DIRECTORY)
  get_filename_component(name "${file}" NAME)
  string(REPLACE "/" "-" report "${label}")
  # A geometry kernel call that does not return for 300 s: the item it
  # hung on takes the file's bodies (mitcad-cli import-ipt --hang-limit).
  set(arguments import-ipt "${file}" --report "${WORK}/${report}.json" --hang-limit 300)
  reference_of("${file}" reference)
  set(limit "")
  if(reference)
    list(APPEND arguments --reference "${reference}")
    if(EXISTS "${dir}/references.tsv")
      file(STRINGS "${dir}/references.tsv" lines)
      foreach(line IN LISTS lines)
        if(line MATCHES "^${name}\t([^\t]+)")
          set(limit "${CMAKE_MATCH_1}")
        endif()
      endforeach()
    endif()
    if(limit)
      list(APPEND arguments --max-relative "${limit}")
    endif()
  endif()
  execute_process(COMMAND "${CLI}" ${arguments} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(REGEX MATCH "Imported [0-9]+ bodies[^\n]*" summary "${out}")
  string(REGEX REPLACE "Imported ([0-9]+ bodies) of [^ ]+ " "\\1 " summary "${summary}")
  string(REGEX MATCH "reference [^\n]*" compared "${out}")
  string(REGEX MATCH "[0-9]+ timeline items: [^\n]*" items "${out}")
  string(REGEX MATCH "expressions: [^\n]*" expressions "${out}")
  if(items)
    set(summary "${summary}; ${items}")
  endif()
  # Fully parametric: no feature falls back to the file's stored bodies
  # (mitcad#2739; a file known to fall back is in the lab queue).
  set(fell "")
  if(items MATCHES " ([0-9]+) fallback")
    if(NOT CMAKE_MATCH_1 EQUAL 0)
      set(status 1)
      string(REGEX MATCHALL "\n +[0-9]+ [^\n]* fallback [^\n]*" fell "${out}")
      string(REPLACE ";" "" fell "${fell}")
      set(fell "\n  falls back (not in the lab queue):${fell}")
    endif()
  endif()
  # Nor do the stored bodies replace the replay's at its end where they
  # differ (mitcad#3318): such a replay is not a replayed part, though its
  # final bodies then match the file's (they are its own).
  if(items MATCHES "[0-9]+ skipped; replay replaced by stored bodies")
    set(status 1)
    string(REGEX MATCH "\n +replay: [^\n]*" replaced "${out}")
    set(fell "${fell}\n  the stored bodies replace the replay's (not in the lab queue):${replaced}")
  endif()
  # The parameters: every expression translated agrees with the file, and
  # with Mitcad's evaluation.
  if(expressions MATCHES "expressions: ([0-9]+) translated, ([0-9]+) agree with the stored values, ([0-9]+) differ")
    if(NOT CMAKE_MATCH_1 EQUAL CMAKE_MATCH_2 OR NOT CMAKE_MATCH_3 EQUAL 0)
      set(status 1)
    endif()
  endif()
  # Every parameter is read and its expression translated: no body shows
  # one that came in as a plain value.
  if(expressions AND NOT (expressions MATCHES ", 0 not translated," AND out MATCHES ", 0 not read\\)"))
    set(status 1)
    set(fell "${fell}\n  parameters not read or not translated: ${expressions}")
  endif()
  if(out MATCHES "parameters: [0-9]+ imported, [0-9]+ as values, [0-9]+ renamed, [0-9]+ skipped, ([0-9]+) mismatched")
    if(NOT CMAKE_MATCH_1 EQUAL 0)
      set(status 1)
    endif()
  endif()
  # The final bodies are the file's.
  if(out MATCHES "not in the replay|extra body in the replay")
    set(status 1)
  endif()
  # The file's B-rep records hold bodies: some come in (an empty part, or
  # one of mesh bodies, has none in them).
  set(stored 0)
  string(REGEX MATCHALL "\n  B-rep record [^\n]*, [0-9]+ bodies" records "${out}")
  foreach(record IN LISTS records)
    string(REGEX REPLACE ".*, ([0-9]+) bodies$" "\\1" n "${record}")
    math(EXPR stored "${stored} + ${n}")
  endforeach()
  if(stored GREATER 0 AND out MATCHES "Imported 0 bodies")
    set(status 1)
  endif()
  # Nor a file whose result lists bodies that neither its B-rep records nor
  # its mesh features hold (mitcad#1913).
  if(out MATCHES "bodies that neither its B-rep record nor a mesh feature holds")
    set(status 1)
  endif()
  # Every body built and valid.
  if(out MATCHES "Imported ([0-9]+) bodies of [^\n]* \\([0-9]+ solids, ([0-9]+) valid; ([0-9]+) not built\\)")
    if(NOT CMAKE_MATCH_2 EQUAL CMAKE_MATCH_1 OR NOT CMAKE_MATCH_3 EQUAL 0)
      set(status 1)
    endif()
  else()
    set(status 1)
  endif()
  if(status EQUAL 0)
    if(compared)
      message("ok     ${label}: ${summary}; ${compared}")
    else()
      message("ok     ${label}: ${summary}; no reference")
    endif()
    set(file_failed FALSE PARENT_SCOPE)
  else()
    string(REGEX MATCHALL "\n  (not built|warning)[^\n]*|\n[^\n]*(not in the replay|extra body|mismatched)[^\n]*" problems "${out}")
    string(REGEX MATCHALL "\n    [^\n]*" differences "${out}")
    string(REGEX MATCHALL "\n  [^\n]*INVALID[^\n]*" invalid "${out}")
    message("FAILED ${label}:${summary}; ${compared}${err}${invalid}${problems}${differences}${fell}")
    set(file_failed TRUE PARENT_SCOPE)
  endif()
endfunction()

# A child of the parallel run: one file.
set(corpus "$ENV{MITCAD_IPT_CORPUS}")
if(NOT CMAKE_HOST_WIN32)
  string(REPLACE ":" ";" corpus "${corpus}")
endif()

if(DEFINED FILE)
  check_file("${FILE}" "${LABEL}")
  return()
endif()
set(files)
foreach(dir IN LISTS corpus)
  if(IS_DIRECTORY "${dir}")
    file(GLOB_RECURSE found "${dir}/*.ipt" "${dir}/*.IPT")
    list(APPEND files ${found})
  endif()
endforeach()
list(REMOVE_DUPLICATES files)
list(SORT files)
if(NOT files)
  message("ipt corpus: skipped (set MITCAD_IPT_CORPUS to folders of .ipt files)")
  return()
endif()
# The files that fall back wait in the lab queue, not checked (mitcad#2739).
include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")
lab_queue_read(queued ${corpus})
set(checked "")
set(left_out "")
foreach(file IN LISTS files)
  label_of("${file}" label)
  list(FIND queued "${label}" at)
  if(at GREATER -1)
    list(APPEND left_out "${label}")
  else()
    list(APPEND checked "${file}")
  endif()
endforeach()
set(files "${checked}")
if(NOT files)
  lab_queue_line("ipt corpus" ${left_out})
  message("ipt corpus: no file to check")
  return()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(failed)
set(compared 0)
list(LENGTH files count)
foreach(file IN LISTS files)
  reference_of("${file}" reference)
  if(reference)
    math(EXPR compared "${compared} + 1")
  endif()
endforeach()
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT jobs STREQUAL "1")
  # Each file in a child process of its own; the runner prints their lines
  # in this order and "FAILED <name>: ..." for a child that did not finish.
  set(list "${WORK}/files.txt")
  file(WRITE "${list}" "")
  foreach(file IN LISTS files)
    label_of("${file}" label)
    file(APPEND "${list}" "${label}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}\t-DFILE=${file}\t-DLABEL=${label}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
  endforeach()
  execute_process(COMMAND "${RUNNER}" "${list}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  # 0: every child passed, 1: some failed; anything else (the runner not
  # built, or ended) is no pass (mitcad#1718).
  if(NOT status MATCHES "^[01]$")
    message(FATAL_ERROR "${RUNNER}: ${out}")
  endif()
  string(REGEX REPLACE "\n$" "" shown "${out}")
  message("${shown}")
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
    label_of("${file}" label)
    check_file("${file}" "${label}")
    if(file_failed)
      list(APPEND failed "${label}")
    endif()
  endforeach()
endif()
list(LENGTH failed failures)
lab_queue_line("ipt corpus" ${left_out})
message("ipt corpus: ${count} files, ${compared} with a STEP reference, ${failures} failed")
if(failed)
  message(FATAL_ERROR "failed: ${failed}")
endif()

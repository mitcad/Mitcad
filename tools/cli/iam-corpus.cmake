# SPDX-License-Identifier: MIT
# Assembly files kept outside the repository (never committed): every .iam
# under the folders of MITCAD_IAM_CORPUS, or MITCAD_IPT_CORPUS when that is
# unset (a path list, like PATH; its own variable so that the assemblies
# need not join ipt.corpus's parts) is
# imported with mitcad-cli import-iam (mitcad#60, stage 4), each part with
# its parameters and features, the corpus folders searched for referenced
# files by name. Every occurrence that is not suppressed must be placed,
# every part file found must import, every placement must agree with the
# one the file displays (where the file keeps one), and every placed
# part's bodies must lie within the range box the file stores for it; a
# part whose result lists bodies must bring them (a part without geometry
# is one whose file holds none, mitcad#1913).
# Files that are not in the corpus (library parts, files of other
# projects) are reported, not failed. Prints a line per file; skipped
# without the corpus.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> [-DRUNNER=<mitcad_run_parallel>]
#       [-DASSEMBLY=<id> | -DLEAVE=<id>,...] -P iam-corpus.cmake
#
# In tests of its own (mitcad#6060; tools/cli/CMakeLists.txt): with ASSEMBLY
# only the files with that content id (the first 8 hex digits of their
# SHA-256; copies of a project hold the same assembly beside their own
# parts, and each copy is checked) are checked, iam.corpus_assembly.<id>;
# with LEAVE the files with those ids are left out, iam.corpus, and named
# by id in a line. Together they check every file.
#
# With RUNNER, each file is checked in a child process of its own (this
# script with -DFILE=<file>), several at once, and the lines come in the
# files' order (mitcad#70, core/tests/parallel_runs.hpp): MITCAD_CORPUS_JOBS,
# MITCAD_CORPUS_MEMORY and MITCAD_CORPUS_TIMEOUT. MITCAD_CORPUS_JOBS=1
# checks them one after another in this process.

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "iam-corpus.cmake needs -D${var}=...")
  endif()
endforeach()

set(corpus "$ENV{MITCAD_IAM_CORPUS}")
if(corpus STREQUAL "")
  set(corpus "$ENV{MITCAD_IPT_CORPUS}")
endif()
if(NOT CMAKE_HOST_WIN32)
  string(REPLACE ":" ";" corpus "${corpus}")
endif()

# A file's label in the lines: its path in its corpus folder without the
# extension (copies of a project hold assemblies of the same name).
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
function(check_file file)
  label_of("${file}" label)
  string(REPLACE "/" "-" report "${label}")
  set(arguments import-iam "${file}" --report "${WORK}/${report}.json")
  foreach(folder IN LISTS corpus)
    if(IS_DIRECTORY "${folder}")
      list(APPEND arguments --search "${folder}")
    endif()
  endforeach()
  execute_process(COMMAND "${CLI}" ${arguments} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(REGEX MATCH "Imported assembly [^\n]*" summary "${out}")
  string(REGEX REPLACE "Imported assembly [^:]+: " "" summary "${summary}")
  string(REGEX MATCH "files found: [^\n]*" found "${out}")
  string(REGEX MATCH "check: [0-9]+ of [0-9]+ parts. bodies lie within[^\n]*" boxes "${out}")
  string(REGEX MATCH "check: [0-9]+ of [0-9]+ placements agree[^\n]*" centres "${out}")
  string(REGEX MATCH "parts without geometry: [^\n]*" empty "${out}")
  if(NOT summary)
    set(status 1)
  endif()
  # Every occurrence placed, every part file found imported.
  if(summary MATCHES "[^0-9]0 not placed" AND summary MATCHES " 0 failed;")
  else()
    set(status 1)
  endif()
  # Every body a part lists comes in (mitcad#1913): a part without geometry
  # is one whose file holds none.
  if(empty MATCHES "parts that list bodies not found: [1-9]")
    set(status 1)
  endif()
  if(empty)
    set(empty "; ${empty}")
  endif()
  if(status EQUAL 0)
    message("ok     ${label}: ${summary}; ${found}; ${boxes}; ${centres}${empty}")
    set(file_failed FALSE PARENT_SCOPE)
  else()
    string(REGEX MATCHALL "\n  (check failed|warning)[^\n]*|\n  part [^\n]*failed[^\n]*" problems "${out}")
    message("FAILED ${label}: ${summary}; ${found}; ${boxes}; ${centres}${empty}${err}${problems}")
    set(file_failed TRUE PARENT_SCOPE)
  endif()
endfunction()

# A child of the parallel run: one file.
if(DEFINED FILE)
  check_file("${FILE}")
  return()
endif()

set(files)
foreach(dir IN LISTS corpus)
  if(IS_DIRECTORY "${dir}")
    file(GLOB_RECURSE found "${dir}/*.iam" "${dir}/*.IAM")
    list(APPEND files ${found})
  endif()
endforeach()
list(REMOVE_DUPLICATES files)
list(SORT files)
if(NOT files)
  message("iam corpus: skipped (set MITCAD_IAM_CORPUS or MITCAD_IPT_CORPUS to folders of .iam files)")
  return()
endif()
if(DEFINED ASSEMBLY OR DEFINED LEAVE)
  if(DEFINED ASSEMBLY AND DEFINED LEAVE)
    message(FATAL_ERROR "iam-corpus.cmake: ASSEMBLY (one assembly) and LEAVE (all but some) are not for the same run")
  endif()
  string(REPLACE "," ";" leave "${LEAVE}")
  set(kept)
  set(left_ids)
  foreach(file IN LISTS files)
    file(SHA256 "${file}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    list(FIND leave "${id}" left)
    if(DEFINED ASSEMBLY)
      if(id STREQUAL "${ASSEMBLY}")
        list(APPEND kept "${file}")
      endif()
    elseif(left GREATER -1)
      list(APPEND left_ids "${id}")
    else()
      list(APPEND kept "${file}")
    endif()
  endforeach()
  set(files "${kept}")
  if(left_ids)
    list(LENGTH left_ids left_count)
    list(REMOVE_DUPLICATES left_ids)
    list(JOIN left_ids ", " left_shown)
    message("iam corpus: ${left_count} files left to iam.corpus_assembly.<id>: ${left_shown}")
  endif()
  if(NOT files)
    if(DEFINED ASSEMBLY)
      message("iam corpus: skipped (no assembly ${ASSEMBLY} in the corpus)")
    else()
      message("iam corpus: skipped (every assembly of the corpus has a test of its own)")
    endif()
    return()
  endif()
endif()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(failed)
list(LENGTH files count)
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT jobs STREQUAL "1")
  # Each file in a child process of its own; the runner prints their lines
  # in this order and "FAILED <name>: ..." for a child that did not finish.
  set(list "${WORK}/files.txt")
  file(WRITE "${list}" "")
  foreach(file IN LISTS files)
    label_of("${file}" label)
    file(APPEND "${list}" "${label}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}\t-DFILE=${file}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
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
    check_file("${file}")
    if(file_failed)
      list(APPEND failed "${label}")
    endif()
  endforeach()
endif()
list(LENGTH failed failures)
message("iam corpus: ${count} files, ${failures} failed")
if(failed)
  message(FATAL_ERROR "failed: ${failed}")
endif()

# SPDX-License-Identifier: MIT
# A part file of an assembly converted from a building model whose
# conversion read no geometry (mitcad#5113, mitcad#1913): one of the
# owner's own parts (never committed), found by its content id (the first 8
# hex digits of its SHA-256) under the folders of MITCAD_IPT_CORPUS and
# MITCAD_IAM_CORPUS (path lists, like PATH). The file holds no feature, no
# sketch and no parameter (its definitions segment has only the origin's
# planes, axes and centre point and the empty body folders), its B-rep
# record is an ASM file of one history state with no bodies, its result
# lists none and it has no mesh feature: there is nothing to replay.
#
# Imported with mitcad-cli import-ipt, it comes in through the real path,
# with nothing taken from a fallback: no design history (no parameters,
# features or timeline items to replay, so no line of them), no bodies and
# none failed, one B-rep record of no bodies and one history state, the
# report's geometry "none" and the warning that says why in words. Skipped
# when the file is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P ipt-converted-empty-part-test.cmake

# (The policies of 3.24: with CMP0054 unset, the quoted "records" below
# would be read as the variable of the B-rep record lines.)
cmake_minimum_required(VERSION 3.24)

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "ipt-converted-empty-part-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(label "ipt converted empty part")
# Each part: its content id and its size in bytes.
set(parts "52a953f0:58368")

set(folders "")
foreach(variable MITCAD_IPT_CORPUS MITCAD_IAM_CORPUS)
  set(list "$ENV{${variable}}")
  if(NOT CMAKE_HOST_WIN32)
    string(REPLACE ":" ";" list "${list}")
  endif()
  list(APPEND folders ${list})
endforeach()
set(files "")
foreach(folder IN LISTS folders)
  if(NOT folder STREQUAL "" AND IS_DIRECTORY "${folder}")
    file(GLOB_RECURSE found LIST_DIRECTORIES false "${folder}/*.ipt" "${folder}/*.IPT")
    list(APPEND files ${found})
  endif()
endforeach()
list(REMOVE_DUPLICATES files)
list(SORT files)

file(MAKE_DIRECTORY "${WORK}")
set(checked 0)
set(failed "")
foreach(entry IN LISTS parts)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 part_id)
  list(GET entry 1 bytes)
  set(part "")
  foreach(f IN LISTS files)
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    # (Only files of the part's size are hashed.)
    file(SIZE "${f}" size)
    if(NOT size EQUAL bytes)
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL part_id)
      set(part "${f}")
      break()
    endif()
  endforeach()
  if(part STREQUAL "")
    message("${label}: ${part_id} not found in MITCAD_IPT_CORPUS or MITCAD_IAM_CORPUS")
    continue()
  endif()
  math(EXPR checked "${checked} + 1")
  set(report "${WORK}/${part_id}.json")
  execute_process(COMMAND "${CLI}" import-ipt "${part}" --report "${report}" --hang-limit 300
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT code EQUAL 0)
    string(APPEND failed "\n  ${part_id}: mitcad-cli import-ipt exited with ${code}: ${err}")
    continue()
  endif()
  # No bodies, none of them failed to build.
  if(NOT out MATCHES "Imported 0 bodies of [^\n]* \\(0 solids, 0 valid; 0 not built\\)")
    string(REGEX MATCH "Imported [^\n]*" line "${out}")
    string(APPEND failed "\n  ${part_id}: not 0 bodies with none failed: ${line}")
  endif()
  # One B-rep record: no bodies, an ASM history of one state.
  string(REGEX MATCHALL "\n  B-rep record [^\n]*" records "${out}")
  list(LENGTH records record_count)
  if(NOT record_count EQUAL 1 OR NOT records MATCHES ", 0 bodies, history of 1 states$")
    string(APPEND failed "\n  ${part_id}: not one B-rep record of no bodies and one history state:${records}")
  endif()
  # Nothing to replay: no parameters, features or timeline items (the
  # import with the history prints them), so nothing falls back.
  foreach(history_line IN ITEMS "\n  parameters: " "\n  features: " " timeline items: ")
    if(out MATCHES "${history_line}")
      string(APPEND failed "\n  ${part_id}: a design history was read (\"${history_line}\"), the file has none")
    endif()
  endforeach()
  # Why there are no bodies, in words.
  if(NOT out MATCHES "warning: the part has no bodies: its B-rep record holds none, it lists none and it has no mesh features")
    string(APPEND failed "\n  ${part_id}: no warning that the part has no bodies")
  endif()
  # The report says the same: geometry "none", no body imported or skipped.
  if(NOT EXISTS "${report}")
    string(APPEND failed "\n  ${part_id}: no report written")
    continue()
  endif()
  file(READ "${report}" json)
  string(JSON geometry ERROR_VARIABLE problem GET "${json}" geometry)
  if(problem OR NOT geometry STREQUAL "none")
    string(APPEND failed "\n  ${part_id}: the report's geometry is \"${geometry}\", not \"none\" ${problem}")
  endif()
  foreach(key imported skipped records)
    string(JSON n ERROR_VARIABLE problem LENGTH "${json}" ${key})
    if(key STREQUAL "records")
      set(want 1)
    else()
      set(want 0)
    endif()
    if(problem OR NOT n EQUAL want)
      string(APPEND failed "\n  ${part_id}: the report's ${key} has ${n} entries, not ${want} ${problem}")
    endif()
  endforeach()
  if(failed STREQUAL "")
    message("${label}: ${part_id}: 0 bodies, no design history, geometry none, as the file holds")
  endif()
endforeach()

if(checked EQUAL 0)
  message("${label}: skipped (none of its parts in MITCAD_IPT_CORPUS or MITCAD_IAM_CORPUS)")
  return()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: failed:${failed}\n--- output:\n${out}")
endif()

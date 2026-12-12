# SPDX-License-Identifier: MIT
# The reference replace faces (mitcad#4376, mitcad#4429): four designs of
# MITCAD_F3D_MODELS (never committed), found by their content ids (the first
# 16 hex digits of the file's SHA-256), each a block a Replace Face item
# replaces a face of by a face of a surface extruded beside it:
# VARIANT=rounds a top with its long edges rounded, the tangent chain on
# (the rounds carried up with the top, mitcad#4429), and with the chain off
# VARIANT=slot a block with a slot, VARIANT=flat by a flat surface,
# VARIANT=arc by an arc's surface. Imported with mitcad-cli import-f3d,
# every item comes in parametric, the replay matches the file's bodies,
# every modeling input is read (the surface extrusion along a sketch line
# too since mitcad#4429), and the replace face is verified with its inputs
# read (the report's input_provenance). Before, the decoder did not know
# the item's class and it fell back to the stored bodies (mitcad#4376); the
# tangent chain over rounds fell back until mitcad#4429. Skipped without the
# design.
#
# cmake -DCLI=<mitcad-cli> -DVARIANT=rounds|slot|flat|arc [-DWORK=<dir>] -P f3d-replace-face-test.cmake

if(NOT DEFINED CLI OR NOT DEFINED VARIANT)
  message(FATAL_ERROR "f3d-replace-face-test.cmake needs -DCLI=... -DVARIANT=...")
endif()
if(NOT DEFINED WORK)
  set(WORK "${CMAKE_CURRENT_BINARY_DIR}")
endif()

if(VARIANT STREQUAL "rounds")
  set(content_id "353ec4e10edb2286")
  set(bytes 57885)
  set(items 6)
elseif(VARIANT STREQUAL "slot")
  set(content_id "de6d5837fb3a52fe")
  set(bytes 58430)
  set(items 7)
elseif(VARIANT STREQUAL "flat")
  set(content_id "10abec6bdc1d2843")
  set(bytes 54228)
  set(items 5)
elseif(VARIANT STREQUAL "arc")
  set(content_id "c142043bd81cf059")
  set(bytes 66733)
  set(items 5)
else()
  message(FATAL_ERROR "f3d-replace-face-test.cmake: VARIANT is rounds, slot, flat or arc")
endif()
set(label "replace face ${VARIANT}")

set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
  # (Only files of the design's size are hashed.)
  if(NOT size EQUAL bytes)
    continue()
  endif()
  file(SHA256 "${file}" sha)
  string(SUBSTRING "${sha}" 0 16 id)
  if(id STREQUAL content_id)
    set(design "${file}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")
set(report_file "${WORK}/f3d-replace-face-${VARIANT}.json")
execute_process(COMMAND "${CLI}" import-f3d "${design}" --report "${report_file}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "${items} timeline items: ${items} parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: [0-9]+ read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" found "${out}")
  string(APPEND failed "\n  the inputs: ${found}")
endif()
# The replace face's row: the last item, parametric and verified.
math(EXPR last "${items} - 1")
string(REGEX MATCH "\n +${last} [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  the replace face: ${row}")
endif()
# Its inputs (the faces, the replacement and the tangent chain) read.
file(READ "${report_file}" report)
string(JSON provenance ERROR_VARIABLE provenance_missing GET "${report}" designs 0 items ${last}
       input_provenance)
if(provenance_missing OR NOT provenance STREQUAL "read")
  string(APPEND failed "\n  the replace face's inputs: ${provenance}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")

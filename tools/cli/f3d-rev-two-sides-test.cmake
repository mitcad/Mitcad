# SPDX-License-Identifier: MIT
# The reference revolve with two side angles (mitcad#3975): a design of
# MITCAD_F3D_MODELS (never committed), found by its content id (the first
# 16 hex digits of the file's SHA-256): the rectangle (10, 0) to (20, 30) mm
# on XY turned about a centre line on the Y axis, 60 degrees to the first
# side and 30 to the second (a quarter of a tube, 7068.58 mm3). Imported
# with mitcad-cli import-f3d, both items come in parametric with their
# inputs read, the replay matches the file's body, and the revolve turns
# the file's way (two sides, its first angle MitCad's second). Before, the
# revolve turned the mirror image and fell back to the stored body.
# Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -P f3d-rev-two-sides-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-rev-two-sides-test.cmake needs -DCLI=...")
endif()

set(content_id "7b51c79028f07684")
set(bytes 54310)
set(label "revolve two sides")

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

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "2 timeline items: 2 parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: 1 read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" found "${out}")
  string(APPEND failed "\n  the inputs: ${found}")
endif()
# The revolve's row: the last item, parametric and verified.
string(REGEX MATCH "\n +1 Revolve1 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  the revolve: ${row}")
endif()
if(NOT out MATCHES "\\(F[0-9]+\\.b0\\): volume 7068\\.5[0-9]* mm3")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the tube: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")

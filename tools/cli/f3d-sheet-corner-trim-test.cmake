# SPDX-License-Identifier: MIT
# The reference sheet-metal flange on two edges with a trim to bend corner
# relief (mitcad#3820): a design of MITCAD_F3D_MODELS (never committed),
# found by its content id (the first 16 hex digits of the file's SHA-256):
# a 100 x 80 plate 2.5 mm thick with one Flange of 20 mm, Inside, on two
# edges that meet at a corner, mitred, its rule's corner relief Trim to
# Bend. Imported with mitcad-cli import-f3d, every item comes in parametric
# and the replay matches the stored body: the flange (the third item, `#2`)
# is one Flange on both edges with the corner shape `trim_to_bend` (each
# bend running on to the other's tangent line, no relief cut), verified
# against the file's history, and the body has the stored 24245.874 mm3 and
# 26 faces. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -P f3d-sheet-corner-trim-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-sheet-corner-trim-test.cmake needs -DCLI=...")
endif()

set(content_id "83a64bc6b7280324")
set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
  # (The design is 108920 bytes: only files of that size are hashed.)
  if(NOT size EQUAL 108920)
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
  message("sheet corner trim: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "sheet corner trim: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
string(REGEX MATCH "\n +2 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\): one flange on all its edges, mitered where they meet; corner relief: trim to bend")
  string(APPEND failed "\n  the flange: ${row}")
endif()
if(NOT out MATCHES "\\(sheet_flange\\): ok")
  string(APPEND failed "\n  no Flange in the timeline")
endif()
if(out MATCHES "\\(sheet_corner_relief\\)")
  string(APPEND failed "\n  a Corner Relief was cut at the trim to bend corner")
endif()
if(NOT out MATCHES "volume 24245\\.87[0-9]* mm3, area [0-9.]+ mm2, 26 faces")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "sheet corner trim: FAIL${failed}")
endif()
message("sheet corner trim: ok (${row})")

# SPDX-License-Identifier: MIT
# The reference sheet-metal flanges on two edges with a round corner relief,
# a tear corner relief, and without the miter option (mitcad#4385): designs
# of MITCAD_F3D_MODELS (never committed), each found by its content id (the
# first 16 hex digits of the file's SHA-256): a 100 x 80 plate 2.5 mm thick
# with one Flange of 20 mm, Inside, on two edges that meet at a corner.
# Imported with mitcad-cli import-f3d, every item comes in parametric and the
# replay matches the stored body; the flange (the third item, `#2`) is
#
# - round: one Flange on both edges, mitred, with the corner shape
#   `trim_to_bend`, and a round Corner Relief of its two bends (24177.53 mm3,
#   27 faces as stored);
# - tear: one Flange on both edges with the corner shape `diagonal`, no
#   Corner Relief (24256.66 mm3, 24 faces);
# - nomiter: one Flange on both edges with the corner shape
#   `trim_walls_to_bend`, no Corner Relief (24190.96 mm3, 24 faces);
#
# verified against the file's history. Skipped without the design.
#
# cmake -DCLI=<mitcad-cli> -DCASE=round|tear|nomiter -P f3d-sheet-corner-4385-test.cmake

if(NOT DEFINED CLI OR NOT DEFINED CASE)
  message(FATAL_ERROR "f3d-sheet-corner-4385-test.cmake needs -DCLI=... and -DCASE=...")
endif()

# Per case: the content id, the file's size (only files of that size are
# hashed), the flange row's note and whether a Corner Relief follows, the
# body's volume and faces.
if(CASE STREQUAL "round")
  set(content_id "0ee375f37c9b80a0")
  set(bytes 120229)
  set(note "mitered where they meet; corner relief: round")
  set(features "F[0-9]+, F[0-9]+")
  set(relief ON)
  set(volume "24177\\.5[0-9]*")
  set(faces 27)
elseif(CASE STREQUAL "tear")
  set(content_id "5b869ae51f794d23")
  set(bytes 114113)
  set(note "mitered where they meet; corner relief: tear")
  set(features "F[0-9]+")
  set(relief OFF)
  set(volume "24256\\.6[0-9]*")
  set(faces 24)
elseif(CASE STREQUAL "nomiter")
  set(content_id "711f10bdb0927c19")
  set(bytes 107530)
  set(note "each wall ending at the other's bend where they meet; corner relief: trim to bend")
  set(features "F[0-9]+")
  set(relief OFF)
  set(volume "24190\\.9[0-9]*")
  set(faces 24)
else()
  message(FATAL_ERROR "f3d-sheet-corner-4385-test.cmake: unknown CASE ${CASE}")
endif()
set(name "sheet corner ${CASE}")

set(models "$ENV{MITCAD_F3D_MODELS}")
set(files "")
if(NOT models STREQUAL "" AND IS_DIRECTORY "${models}")
  file(GLOB_RECURSE files LIST_DIRECTORIES false "${models}/*.f3d")
endif()
set(design "")
foreach(file IN LISTS files)
  file(SIZE "${file}" size)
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
  message("${name}: skipped (MITCAD_F3D_MODELS has not the design)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${name}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
string(REGEX MATCH "\n +2 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES " parametric +-> ${features} \\(verified\\): one flange on all its edges, ${note}")
  string(APPEND failed "\n  the flange: ${row}")
endif()
if(relief)
  if(NOT out MATCHES "\\(sheet_flange\\): ok\n[^\n]*\\(sheet_corner_relief\\): ok")
    string(APPEND failed "\n  no Flange followed by its Corner Relief in the timeline")
  endif()
else()
  if(NOT out MATCHES "\\(sheet_flange\\): ok")
    string(APPEND failed "\n  no Flange in the timeline")
  endif()
  if(out MATCHES "\\(sheet_corner_relief\\)")
    string(APPEND failed "\n  a Corner Relief was cut at the corner")
  endif()
endif()
if(NOT out MATCHES "volume ${volume} mm3, area [0-9.]+ mm2, ${faces} faces")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${name}: FAIL${failed}")
endif()
message("${name}: ok (${row})")

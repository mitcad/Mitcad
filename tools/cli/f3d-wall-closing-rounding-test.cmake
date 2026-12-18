# SPDX-License-Identifier: MIT
# A rounding whose wall closes to zero height onto a corner rounding
# (mitcad#3936, mitcad#3912; port patch 3936): a design of MITCAD_F3D_BACKUP
# or MITCAD_F3D_CORPUS (never committed), found by its content id (the first
# 8 hex digits of its SHA-256). A prism 60 high whose caps' corners are
# rounded with 1 (Fillet3, built at its exact size since mitcad#3912), with
# two tongues beyond a wall whose corners at the slot between them are
# rounded with 7 down onto the cap; the cap's edge along the wall, a sliver
# under those roundings closing to zero height at the edge's ends, rounded
# with 2 on both caps (Fillet5, item 10). At one end the rounding of 7 meets
# the corner rounding on the cap's edge line: the geometry kernel cuts the
# rounding there by the rounding of 7 (port patch 3936) as at the other end,
# where the cap goes on.
#
# Imported with mitcad-cli import-f3d, every item comes in parametric (14)
# with its inputs read (11), the replay matches the file's bodies (the body
# 25319.84 mm3), and Fillet5 is verified against the file's history (in the
# import lab 5.6e-7 from its state). Before port patch 3936 Fillet5 fell
# back and the replay was replaced by the stored bodies. Skipped when the
# design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-wall-closing-rounding-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-wall-closing-rounding-test.cmake needs -DCLI=...")
endif()

set(design_id "f19dfd97")
set(bytes 103206)
set(label "f3d wall closing rounding")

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
    # (A name with a ';' is split by the list and a broken link has no
    # file: such entries are passed over, not sized; mitcad#5201.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SIZE "${f}" size)
    # (Only files of the design's size are hashed.)
    if(NOT size EQUAL bytes)
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no design ${design_id} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

execute_process(COMMAND "${CLI}" import-f3d "${design}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "14 timeline items: 14 parametric, 0 partial, 0 fallback, 0 skipped; replay matches")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: 11 read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" inputs "${out}")
  string(APPEND failed "\n  the inputs: ${inputs}")
endif()
if(NOT out MATCHES "\\(F[0-9]+\\.b0\\): volume 25319\\.8[0-9]* mm3")
  string(REGEX MATCH "[^\n]*\\(F[0-9]+\\.b0\\): volume[^\n]*" body "${out}")
  string(APPEND failed "\n  the body: ${body}")
endif()
string(REGEX MATCH "\n +10 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "Fillet5" OR NOT row MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(APPEND failed "\n  Fillet5: ${row}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${row})")

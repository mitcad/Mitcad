# SPDX-License-Identifier: MIT
# A chamfer along a straight run of edges across wedges (mitcad#4224,
# geometry/src/straight_run_dressup.hpp): a design of MITCAD_F3D_BACKUP
# (never committed), found by its content id (the first 8 hex digits of its
# SHA-256). Its Chamfer3 (item 22) bevels 2 the twelve edges of a thin
# wall's slanted end with its sides, top and bottom: along each side the
# end's edge runs on one line across two wedges where earlier bevels of
# pockets' rims (Chamfer1, Chamfer2) reach the side, and the file's bevel
# is one plane along the whole line, cutting those bevels' faces. The
# geometry kernel failed the twelve edges ("the corner's computation gives
# no result"), and without the wedges' edges ended the side's bevels in
# corners of their own, 1.2 mm off the file's; the item fell back.
#
# Imported with mitcad-cli import-f3d: Chamfer3 comes in parametric and
# verified against the file's history. The same import also checks the
# slanted construction plane and its extruded panel (mitcad#4223): the
# plane through Sketch4's lifted lines and the extrusion of their loop.
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-straight-run-chamfer-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-straight-run-chamfer-test.cmake needs -DCLI=...")
endif()

set(design_id "ebd77010")
set(bytes 553380)
set(label "f3d straight run chamfer")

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
string(REGEX MATCH "\n +22 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "Chamfer3" OR NOT row MATCHES " parametric -> F[0-9]+ [^\n]*\\(verified\\)")
  message(FATAL_ERROR "${label}: FAIL\n  Chamfer3: ${row}")
endif()
message("${label}: ok (${row})")

foreach(item Plane2 Sketch5 Extrude4 Pipe1)
  string(REGEX MATCH "\n +[0-9]+ ${item} [^\n]*" row "${out}")
  if(NOT row MATCHES " parametric -> F[0-9]+")
    message(FATAL_ERROR "${label}: expected parametric ${item}, got:${row}")
  endif()
  if((item STREQUAL "Extrude4" OR item STREQUAL "Pipe1") AND NOT row MATCHES "\\(verified\\)")
    message(FATAL_ERROR "${label}: ${item} differs from the file's history:${row}")
  endif()
endforeach()

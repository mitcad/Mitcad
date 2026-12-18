# SPDX-License-Identifier: MIT
# A turned part's side hole cut after the axial hole's rim at its tip is
# rounded (mitcad#4026, port patch 4019 of mitcad#4019): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
# content id (the first 8 hex digits of its SHA-256). A spline profile
# revolved (hollow, its tip on the axis), a hole of 2 along the axis through
# the tip, the hole's rim at the tip rounded with 1 (Fillet5, the rim in
# two edges split at the surfaces' seams), a side hole of 1.5 cut across the
# wall at mid height (Extrude2), its rim rounded (Fillet6) and a circular
# pattern of the hole and its rounding (C-Pattern1). The file keeps no
# history and its timeline marker is right after the first sketch: every
# later item comes in as a rolled-back feature with its definition.
#
# Imported with mitcad-cli import-f3d, every item comes in parametric (13)
# with its inputs read (10), none skipped. Before port patch 4019 the side
# hole's cut on the rounded body left no solid (the rounding's contact
# edges meet the revolved face's seam vertex 2e-5 of the angle past the
# seam, within the vertex's tolerance, and OCCT's wire walks took the two
# points for two): Extrude2, Fillet6 and C-Pattern1 were placeholders. And
# until mitcad#4026 the rolled-back pattern came in without the rolled-back
# rounding among its objects (inputs inferred). Skipped when the design is
# not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-tip-rim-rounding-side-hole-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-tip-rim-rounding-side-hole-test.cmake needs -DCLI=...")
endif()

set(design_id "37b5c839")
set(bytes 98167)
set(label "f3d tip rim rounding side hole")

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
if(NOT out MATCHES "13 timeline items: 13 parametric, 0 partial, 0 fallback, 0 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "modeling inputs: 10 read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs:[^\n]*" inputs "${out}")
  string(APPEND failed "\n  the inputs: ${inputs}")
endif()
if(NOT out MATCHES "rolled back in the file: 10 modeling items as features after the marker, 0 as placeholders")
  string(REGEX MATCH "rolled back in the file:[^\n]*" rolled "${out}")
  string(APPEND failed "\n  the rolled-back items: ${rolled}")
endif()
# The side hole, its rounding and the pattern: rolled-back features with
# their definitions; the pattern repeats the rounding on its copies.
foreach(pair "10 Extrude2" "11 Fillet6" "12 C-Pattern1")
  string(REGEX MATCH "\n +${pair} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES " parametric +-> F[0-9]+: rolled back in the file")
    string(APPEND failed "\n  ${pair}: ${row}")
  endif()
endforeach()
string(REGEX MATCH "\n +12 C-Pattern1 [^\n]*" row "${out}")
if(NOT row MATCHES "its fillets and chamfers repeated on the copies")
  string(STRIP "${row}" row)
  string(APPEND failed "\n  C-Pattern1 without its rounding: ${row}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok")

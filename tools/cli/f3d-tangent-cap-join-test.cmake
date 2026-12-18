# SPDX-License-Identifier: MIT
# A hook design (24 items, `99ef321f`, mitcad#4392): Sweep1 starts from a
# profile on a plane tangent to the top of a rod of radius 8. The replay's
# rod (Extrude1, from Sketch1's partial solve) lies 11.6 µm high with its
# radius 5.6 µm short, its top 5.9 µm above that plane; the exact join of
# the sweep worked the contact out as two section lines 0.0195 mm apart and
# kept the strip of the cap between them and a sliver of a side as faces
# of their own (60 faces after Sweep1 against the file's 58; the mirror and
# the roundings after it repeated them, and the body ended with 160 or 161
# faces against the file's 150). The join within the import's tolerance
# now takes such a contact as the line (test_tangent_cap_join.cpp).
#
# Imported with mitcad-cli import-f3d: Sweep1 comes in parametric and
# verified against the file's history, and the body (F3.b0) ends with the
# file's 150 faces; the import does not say that its faces differ from the
# file's. Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-tangent-cap-join-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-tangent-cap-join-test.cmake needs -DCLI=...")
endif()

set(design_id "99ef321f")
set(bytes 587293)
set(label "f3d tangent cap join")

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
set(failed "")
string(REGEX MATCH "\n +12 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "Sweep1" OR NOT row MATCHES " parametric -> F[0-9]+ [^\n]*\\(verified\\)")
  string(APPEND failed "\n  Sweep1: ${row}")
endif()
string(REGEX MATCH "\\(F3\\.b0\\): volume [^\n]*" body "${out}")
if(NOT body MATCHES ", 150 faces,")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(out MATCHES "faces against the file's 150")
  string(REGEX MATCH "[^\n]*faces against the file's 150[^\n]*" differ "${out}")
  string(APPEND failed "\n  ${differ}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL (mitcad-cli exited with ${code})${failed}")
endif()
message("${label}: ok (${body})")

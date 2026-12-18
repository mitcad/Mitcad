# SPDX-License-Identifier: MIT
# A chamfer of every edge of a plate's underside where a slotted ring
# stands under it (mitcad#4161; port patch 4161): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
# content id (the first 8 hex digits of its SHA-256). Its Chamfer1 (item
# 48) bevels the 16 edges of the underside 1.5: the ring's three slots are
# 3 wide, so each slot's two walls' bevels meet on its middle line, the
# arcs' bevels meeting them at its ends, and the underside falls into the
# disc inside the ring and the rest. Before the patch the geometry kernel
# could not build the chamfer at its size (the walls' bevels were taken to
# intersect each other); the 0.1 % smaller retry built it with a sliver of
# the underside left in each slot, the underside one face, and the body had
# 60 faces against the file's 61, which the pattern after it repeated: the
# body ended with 192 faces against the file's 196.
#
# Imported with mitcad-cli import-f3d: Chamfer1 comes in parametric and
# verified against the file's history, and the body it is on (F2.b0) ends
# with the file's 196 faces; the import does not say that this body's
# faces differ from the file's (other bodies of the design are other
# tickets', mitcad#4125). Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-slot-bevels-meet-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-slot-bevels-meet-test.cmake needs -DCLI=...")
endif()

set(design_id "12ba73d9")
set(bytes 2128514)
set(label "f3d slot bevels meet")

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
string(REGEX MATCH "\n +48 [^\n]*" row "${out}")
string(STRIP "${row}" row)
if(NOT row MATCHES "Chamfer1" OR NOT row MATCHES " parametric -> F[0-9]+ [^\n]*\\(verified\\)")
  string(APPEND failed "\n  Chamfer1: ${row}")
endif()
string(REGEX MATCH "\\(F2\\.b0\\): volume [^\n]*" body "${out}")
if(NOT body MATCHES ", 196 faces,")
  string(APPEND failed "\n  the body: ${body}")
endif()
if(out MATCHES "faces against the file's 196")
  string(REGEX MATCH "[^\n]*faces against the file's 196[^\n]*" differ "${out}")
  string(APPEND failed "\n  ${differ}")
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${body})")

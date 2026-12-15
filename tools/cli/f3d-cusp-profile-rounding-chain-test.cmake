# SPDX-License-Identifier: MIT
# A profile that tapers to a cusp and a free-form rounding chain whose
# inputs were lost in the file (mitcad#4691, mitcad#4812): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed), found by its
# content id (the first 8 hex digits of its SHA-256).
#
# Extrude8 (item 50) extrudes a disc of radius 100 divided into seven
# regions; between two lobes a region tapers to a point where arcs of
# radius 15 touch the circle from inside, which the sketch's values put
# 7e-11 to 2.5e-10 mm outside it: the wire check took the wire for
# self-intersecting until the cusp vertex's tolerance was widened
# (mitcad#4691, geometry/src/profile.cpp). Fillet17 (item 33) rounds 32
# edges between earlier roundings with 16 free-form faces, each replacing
# the two pieces of one chain between a torus and a cylinder; 16 of its
# inputs do not resolve in the file's own history (a face of the edge is
# not in the state the item was made from) and were found only some states
# earlier, as quarter arcs of 4.712 mm that the state before the item no
# longer has. They no longer veto the history step's proof (mitcad#4812),
# and its 32 edges are read.
#
# Imported with mitcad-cli import-f3d: 137 of 142 items parametric, 4
# skipped, Extrude8 and Fillet17 verified against the file's history with
# their inputs read. C-Pattern12 (item 137) still falls back (mitcad#4911).
# Skipped when the design is not there.
#
# cmake -DCLI=<mitcad-cli> -P f3d-cusp-profile-rounding-chain-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-cusp-profile-rounding-chain-test.cmake needs -DCLI=...")
endif()

set(design_id "fc4f1709")
set(bytes 5896469)
set(label "f3d cusp profile rounding chain")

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
if(NOT out MATCHES "142 timeline items: 137 parametric, 0 partial, 1 fallback, 4 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
# Fillet17: its 32 edges proven by its history step, read as edges found
# by their names (not the import's guess).
string(REGEX MATCH "\n +33 [^\n]*" chain "${out}")
string(STRIP "${chain}" chain)
if(NOT chain MATCHES "Fillet17"
   OR NOT chain MATCHES " parametric +-> F[0-9]+ \\(verified\\): edges found by their names in the file")
  string(SUBSTRING "${chain}" 0 400 chain)
  string(APPEND failed "\n  Fillet17: ${chain}")
endif()
# Extrude8: the profile that tapers to a cusp, as decoded.
string(REGEX MATCH "\n +50 [^\n]*" cusp "${out}")
string(STRIP "${cusp}" cusp)
if(NOT cusp MATCHES "Extrude8"
   OR NOT cusp MATCHES " parametric +-> F[0-9]+ \\(verified\\): the profiles as decoded")
  string(SUBSTRING "${cusp}" 0 400 cusp)
  string(APPEND failed "\n  Extrude8: ${cusp}")
endif()
if(NOT failed STREQUAL "")
  # What explains it: the items that are not parametric (the occurrences
  # and inserts aside, which build nothing).
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(skipped|fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "Occurrence|ComponentInsert")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  not parametric: ${r}")
    endif()
  endforeach()
  string(REGEX MATCH "\n  replay: [^\n]*" replay "${out}")
  string(APPEND failed "${replay}")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${chain})")

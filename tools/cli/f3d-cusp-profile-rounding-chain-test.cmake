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
# and its 32 edges are read. Extrude16 (item 79) and Extrude33 (item 123)
# take their profiles as decoded and read (mitcad#4920): a circle whose
# every piece the profile lists is taken whole, and a gap a deleted line
# left is closed along the line drawn again in its place.
#
# Imported with mitcad-cli import-f3d: 137 of 142 items parametric, 4
# skipped, Extrude8 and Fillet17 verified against the file's history with
# their inputs read; 95 items' inputs read, 1 inferred (Extrude27), none
# unknown. C-Pattern12 (item 137, a ring pattern of a hole and
# the bevel of its rim, two copies across a rib under the plate) still
# falls back, for the cause mitcad#5040 found on the file's own state 466
# (mitcad#5077): the fifth copy's bevel (element 4) of the rim's arcs on
# both pieces of the underside (both found since mitcad#4896) is wider
# than one of those pieces and cannot meet the rib's wall beyond it. The
# test asks for that cause; where C-Pattern12 is otherwise, it prints its
# lines of the import trace (MITCAD_IMPORT_TRACE: each definition tried and
# why it failed, its retry on the file's state). Skipped when the design
# is not there.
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

# The import trace (standard error) in a file of its own beside the test
# (its working directory), read only where C-Pattern12 is not as wanted.
# The import's report is kept beside it too, as text (.txt) and as JSON
# (.json), so that a bundle check leaves the design's whole item table and
# its counts (placements, visibility, sketches, inputs) to be read after it
# (mitcad#4920). The trace's timestamps and each item's "in N s (M s of
# the wall clock)" tell the import's own time from a busy machine's.
set(trace "${CMAKE_CURRENT_BINARY_DIR}/f3d-cusp-profile-rounding-chain.trace")
set(report "${CMAKE_CURRENT_BINARY_DIR}/f3d-cusp-profile-rounding-chain.json")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 "${CLI}" import-f3d "${design}"
                        --report "${report}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_FILE "${trace}")
file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/f3d-cusp-profile-rounding-chain.txt" "${out}")
if(NOT code EQUAL 0)
  # The end of the trace, where the import stopped.
  file(SIZE "${trace}" trace_size)
  set(from 0)
  if(trace_size GREATER 4000)
    math(EXPR from "${trace_size} - 4000")
  endif()
  file(READ "${trace}" trace_end OFFSET ${from})
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d exited with ${code}\n${out}\n  the trace's end:\n${trace_end}")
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
# C-Pattern12 (item 137): the hole, another extrusion and the rim's bevel
# repeated round the ring. It falls back for the cause found on the file's
# own state (mitcad#5040, mitcad#5077): the definition with all three
# features fails at the bevel of element 4, and so does its retry on state
# 466. When mitcad#5077 makes it parametric, this asks for it verified
# against the file's state after it and the summary for 138 parametric.
# Where it is otherwise, its lines of the import trace say which definition
# failed first and how, and what its retry on the file's state gave.
string(REGEX MATCH "\n +137 [^\n]*" pattern "${out}")
string(STRIP "${pattern}" pattern)
file(STRINGS "${trace}" retried ENCODING UTF-8
     REGEX "^import: \\[[0-9.]+\\] C-Pattern12: not from state 466: Chamfer6 at element 4: chamfer failed")
if(NOT pattern MATCHES "C-Pattern12" OR NOT pattern MATCHES " fallback +-> F[0-9]+: " OR retried STREQUAL "")
  string(SUBSTRING "${pattern}" 0 400 pattern)
  string(APPEND failed "\n  C-Pattern12: ${pattern}")
  file(STRINGS "${trace}" traced ENCODING UTF-8 REGEX "^import: \\[[0-9.]+\\] C-Pattern12[:;, ]" LIMIT_COUNT 60)
  # (Joined by line breaks as written; a ';' inside a line breaks it too.)
  string(REPLACE ";" "\n    " traced "${traced}")
  string(SUBSTRING "${traced}" 0 8000 traced)
  string(APPEND failed "\n  C-Pattern12 in the import trace:\n    ${traced}")
endif()
# Extrude8: the profile that tapers to a cusp, as decoded.
string(REGEX MATCH "\n +50 [^\n]*" cusp "${out}")
string(STRIP "${cusp}" cusp)
if(NOT cusp MATCHES "Extrude8"
   OR NOT cusp MATCHES " parametric +-> F[0-9]+ \\(verified\\): the profiles as decoded")
  string(SUBSTRING "${cusp}" 0 400 cusp)
  string(APPEND failed "\n  Extrude8: ${cusp}")
endif()
# Extrude16 (item 79) and Extrude33 (item 123): their profiles as decoded
# (mitcad#4920). Extrude16's hole loop lists every piece of a circle with 90
# notches, which the file cut into 103 pieces and the sketch's curves cut
# into 180: taken whole, the notches are no longer material. Extrude33's
# bottom line was drawn again under a new id: the gap it left is closed
# along that line, exactly. Only Extrude27 is left inferred.
foreach(row IN ITEMS "79;Extrude16" "123;Extrude33")
  list(GET row 0 at)
  list(GET row 1 name)
  string(REGEX MATCH "\n +${at} [^\n]*" line "${out}")
  string(STRIP "${line}" line)
  if(NOT line MATCHES "${name}"
     OR NOT line MATCHES " parametric +-> F[0-9]+ \\(verified\\): the profiles as decoded")
    string(SUBSTRING "${line}" 0 400 line)
    string(APPEND failed "\n  ${name}: ${line}")
  endif()
endforeach()
if(NOT out MATCHES "modeling inputs: 95 read, 1 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs: [^\n]*" inputs "${out}")
  string(APPEND failed "\n  the inputs: ${inputs}")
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

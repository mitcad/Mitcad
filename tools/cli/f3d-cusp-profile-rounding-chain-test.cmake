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
# left is closed along the line drawn again in its place. Extrude27 (item
# 110) too (mitcad#4983): its band between two arcs lost the outer arc,
# which was drawn again under a new id, and the gap is closed by that arc's
# piece (not a chord), selecting the band's two regions.
#
# C-Pattern12 (item 137) repeats a hole with its rim's chamfer six times
# round the plate; two copies land across a rib under the plate, the rim
# two short arcs beyond the rib's walls, and on one of them the copy's seam
# splits the arc in two edges. The chamfer is ended on the walls' planes
# (band_wall_ends, mitcad#4896), the two edges taken as the one edge the
# cut of the band joins them into (mitcad#5077).
#
# Imported with mitcad-cli import-f3d: 138 of 142 items parametric, 4
# skipped (component inserts and a pattern of occurrences, nothing to
# build), Extrude8, Fillet17 and C-Pattern12 verified against the file's
# history, Extrude8's and Fillet17's inputs read; 97 items' inputs read
# (C-Pattern12's among them since mitcad#5077, Extrude27's since
# mitcad#4983), none inferred or unknown. Where C-Pattern12 is otherwise,
# the test prints its lines of the import trace (MITCAD_IMPORT_TRACE: each
# definition tried and why it failed, its retry on the file's state).
# C-Pattern11 (item 94) still comes in only through its retry on the
# file's state before it (mitcad#4911): its lines of the import trace and
# of the pattern trace (MITCAD_PATTERN_TRACE) are printed on every run, and
# the test fails while the retry is needed, so that the check's log keeps
# them. Skipped when the design is not there.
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

# The import trace (standard error) in a file of its own beside the test
# (its working directory), read only where C-Pattern12 is not as wanted.
# The import's report is kept beside it too, as text (.txt) and as JSON
# (.json), so that a bundle check leaves the design's whole item table and
# its counts (placements, visibility, sketches, inputs) to be read after it
# (mitcad#4920). The trace's timestamps and each item's "in N s (M s of
# the wall clock)" tell the import's own time from a busy machine's.
set(trace "${CMAKE_CURRENT_BINARY_DIR}/f3d-cusp-profile-rounding-chain.trace")
set(report "${CMAKE_CURRENT_BINARY_DIR}/f3d-cusp-profile-rounding-chain.json")
execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 MITCAD_PATTERN_TRACE=1
                        "${CLI}" import-f3d "${design}" --report "${report}"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_FILE "${trace}")
file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/f3d-cusp-profile-rounding-chain.txt" "${out}")
# C-Pattern11 (item 94, mitcad#4911): a circular pattern of two joining
# extrusions (Extrude20 and item 93's) with their extents computed again at
# each copy. On the replay's own state it fails with "no copy of ... reaches
# a body" and comes in only through its retry on the file's state before it
# (Base7), although the two states differ only in how one cylinder face is
# split. Its lines of the import trace and of the pattern trace
# (MITCAD_PATTERN_TRACE, core/model/src/features/pattern.rs: each place's
# definition and extents, each copy built again at its place with its box,
# volume and faces, the participant bodies, the copies kept as near them
# and whether the join reached a body) are printed whether the test passes
# or not, so that the check's log shows where the two tries part.
file(STRINGS "${trace}" pattern11 ENCODING UTF-8
     REGEX "^(import: \\[[0-9.]+\\] |pattern-trace: )C-Pattern11[:;, ]" LIMIT_COUNT 300)
list(LENGTH pattern11 pattern11_lines)
message("${label}: C-Pattern11 in the import and pattern traces (${pattern11_lines} lines):")
foreach(line IN LISTS pattern11)
  string(SUBSTRING "${line}" 0 1200 line)
  message("  ${line}")
endforeach()
# (No pattern trace line under that name: the first ones, which show the
# names the replay gives the patterns.)
if(NOT pattern11 MATCHES "pattern-trace: ")
  file(STRINGS "${trace}" first ENCODING UTF-8 REGEX "^pattern-trace: " LIMIT_COUNT 40)
  message("${label}: no pattern trace line of C-Pattern11; the first pattern trace lines:")
  foreach(line IN LISTS first)
    string(SUBSTRING "${line}" 0 400 line)
    message("  ${line}")
  endforeach()
endif()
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
if(NOT out MATCHES "142 timeline items: 138 parametric, 0 partial, 0 fallback, 4 skipped")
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
# repeated six times round the ring, verified against the file's history
# (mitcad#5077). Where it is otherwise, its lines of the import trace say
# which definition failed first and how, and what its retry on the file's
# state gave.
string(REGEX MATCH "\n +137 [^\n]*" copies "${out}")
string(STRIP "${copies}" copies)
if(NOT copies MATCHES "C-Pattern12"
   OR NOT copies MATCHES "CircularPatternFeature +parametric +-> F[0-9]+ \\(verified\\)")
  string(SUBSTRING "${copies}" 0 400 copies)
  string(APPEND failed "\n  C-Pattern12: ${copies}")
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
# along that line, exactly. Extrude27 (item 110, mitcad#4983): the gap its
# deleted arc of radius 85 left is closed by that arc drawn again (its
# piece 2 of 3 between the two lines), exactly.
foreach(row IN ITEMS "79;Extrude16" "110;Extrude27" "123;Extrude33")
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
if(NOT out MATCHES "modeling inputs: 97 read, 0 inferred, 0 unknown")
  string(REGEX MATCH "modeling inputs: [^\n]*" inputs "${out}")
  string(APPEND failed "\n  the inputs: ${inputs}")
endif()
# C-Pattern11 (item 94, mitcad#4911): wanted on the replay's own state,
# without a base feature that brings the file's bodies in before it. While
# that retry is needed the test fails, so that the check keeps its output
# with C-Pattern11's lines of the import and pattern traces (printed above).
set(report_text "")
if(EXISTS "${report}")
  file(READ "${report}" report_text)
endif()
string(FIND "${out}${report_text}" "brings the bodies to the file's state before C-Pattern11" retry_at)
if(NOT retry_at EQUAL -1)
  string(APPEND failed "\n  C-Pattern11: comes in only through the retry on the file's state before it"
                       " (its ${pattern11_lines} lines of the import and pattern traces are printed above)")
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

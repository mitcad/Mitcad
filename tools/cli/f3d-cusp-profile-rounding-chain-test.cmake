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
# C-Pattern11 (item 94) is verified on the replay's own state, with no
# retry on the file's state before it (mitcad#4911); where it is otherwise,
# the test prints its lines of the import trace and of the pattern trace
# (MITCAD_PATTERN_TRACE).
#
# This is the `check script:` of the design's row,
# tools/cli/f3d-designs/fc4f1709.txt (mitcad#6053): it reads the outputs of
# the one import f3d.corpus_designs makes of the design. It was the test
# cli.f3d_cusp_profile_rounding_chain, which imported the design a second
# time for the same checks.
#
# cmake -DTEXT=<the import's text> -DREPORT=<its JSON report>
#       -DTRACE=<its standard error> -P f3d-cusp-profile-rounding-chain-test.cmake

foreach(var TEXT REPORT TRACE)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "f3d-cusp-profile-rounding-chain-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(label "f3d cusp profile rounding chain")
set(trace "${TRACE}")
set(report "${REPORT}")
file(READ "${TEXT}" out)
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
# C-Pattern11 (item 94, mitcad#4911): a circular pattern of two joining
# extrusions (Extrude20 and item 93's) with their extents computed again at
# each copy (Adjust), verified against the file's history on the replay's
# own state (within 4.1e-6 of the file's state 442), with no base feature
# that brings the file's bodies in before it (the retry on the file's
# state, Base7, which it needed while the copy of item 93 reached no body
# on the replay's state). Where it is otherwise, its lines of the import
# trace and of the pattern trace (MITCAD_PATTERN_TRACE,
# core/model/src/features/pattern.rs: each place's definition and extents,
# each copy built again at its place with its box, volume and faces, the
# participant bodies, the copies kept as near them and whether the join
# reached a body) show where its try on the replay's state parts from the
# file.
string(REGEX MATCH "\n +94 [^\n]*" ring "${out}")
string(STRIP "${ring}" ring)
set(report_text "")
if(EXISTS "${report}")
  file(READ "${report}" report_text)
endif()
string(FIND "${out}${report_text}" "brings the bodies to the file's state before C-Pattern11" retry_at)
if(NOT ring MATCHES "C-Pattern11"
   OR NOT ring MATCHES "CircularPatternFeature +parametric +-> F[0-9]+ \\(verified\\)"
   OR NOT retry_at EQUAL -1)
  string(SUBSTRING "${ring}" 0 400 ring)
  string(APPEND failed "\n  C-Pattern11: ${ring}")
  if(NOT retry_at EQUAL -1)
    string(APPEND failed " (only through the retry on the file's state before it)")
  endif()
  file(STRINGS "${trace}" traced ENCODING UTF-8
       REGEX "^(import: \\[[0-9.]+\\] |pattern-trace: )C-Pattern11[:;, ]" LIMIT_COUNT 300)
  set(lines "")
  foreach(line IN LISTS traced)
    string(SUBSTRING "${line}" 0 1200 line)
    string(APPEND lines "\n    ${line}")
  endforeach()
  string(APPEND failed "\n  C-Pattern11 in the import and pattern traces:${lines}")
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

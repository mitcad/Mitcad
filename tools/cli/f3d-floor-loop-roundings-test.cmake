# SPDX-License-Identifier: MIT
# Roundings along channels whose ends pass through slots in thin walls
# (mitcad#4960, after mitcad#4910 and mitcad#4978): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed) in two versions
# that import alike, each found by its content id (the first 8 hex digits
# of its SHA-256).
#
# Mirror3 (item 128) mirrors two extrusions as features; since the copies
# go in timeline order (mitcad#4910) it matches the file's state within
# 4e-6 mm, so the file's body is no longer brought in, and the replay first
# deviates from the file at Fillet34 (item 137).
#
# Fillet34 rounds four concave edges of 69 mm along two channels (radius 9;
# the channels 19 wide). Each channel ends at a wall 1 mm thick with a slot
# 7 mm wide through it, right in front of the rounding balls' centres. In
# the file the roundings run on past the channel's end: through the slot
# and the end wall's top (whose faces beside the slot lose their tops down
# to the roundings, 0.51 mm below the floor) and round the rib's end as a
# torus of 9 by 9. OCCT's fillet ends them against the end wall: 4797.3 mm3
# of change against the file's 4914.8 (-2.4 %), the file's faces at the
# rib's ends up to 0.655 mm off. Fillet44 (radius 10, on the file's body
# after Fillet34) makes the same run on at the channels' other ends; OCCT
# fails it (the rounding wider than the face beside it, which it would take
# away), and its one-edge definition does not finish in the item's time.
# The stored states show that the file's run on is not a rolling ball
# (mitcad#5026): the outer rounding's cylinder runs straight through the
# end wall's material, and the rib-side torus is the section turned a whole
# turn about the rib's end, cutting the rib's far face. It is the fill
# merged with the body. mitcad#5061 builds the straight end in general (a
# concave rounding's fill run on past its end, filled_on_past_ends, also
# where the kernel fails at size and the rounding is first ended on the end
# wall's plane), but on this design the rule still refuses it (below); the
# turned end round the rib is not built: by the owner's
# decision it waits for a second case that shows how such an end is built,
# and the item takes the file's stored body until then. So Fillet34 still
# falls back, and Fillet44 after it. Fillet44's one-edge definition is its
# two-edge one (the tangent chain takes the other edge in); it finishes,
# past its share (34 to 38 s against 20 s), and fails: the kernel's
# rounding of 10 is wider than the torus face beside its edge, and each
# recovery cannot end the rounding at the chain's ends. The file's state
# after it also differs beyond its edges, by Fillet34's cylinders run on
# 0.134 mm into the start wall: the same merged fill
# (core/import/docs/f3d-history.md). Its definitions stop at the item's
# deadline; the retry on the file's state before it exactly, which kept the
# rounded body and so repeated them for another half of the item's time, is
# not made (mitcad#5498).
#
# Extrude16 (item 79) is asked for with its profile as decoded and
# verified (mitcad#4920). The import's report is kept beside the test as
# f3d-floor-loop-roundings-<content id>.txt and .json, for the design's
# report table after a bundle check.
#
# Extrude54 (item 169) joins a ring up to a body that lies apart from its
# sketch: read at the body's first face (mitcad#5183), its inputs are read.
#
# Both versions are checked, each on its own (mitcad#5057). This script is
# a part of cli.f3d_floor_loop_design.<content id> (mitcad#5992): it no
# longer finds and imports the design itself (it was the ctests
# cli.f3d_floor_loop_roundings and cli.f3d_floor_loop_roundings.a9e82a9a),
# f3d-floor-loop-design-test.cmake imports each version once and runs it
# on that import's kept text (the report and the trace's warning lines)
# and JSON report.
#
# With WHOLE the import is of the whole design. Without it only the items
# the design's test names were replayed, the others taking the file's bodies
# (f3d-floor-loop-design-test.cmake), so what needs every item is left to
# the whole import's test: the summary's counts, the first deviation and
# Fillet44. Mirror3, Extrude16, Extrude54, Fillet34 with its own result and
# the seven skipped items are checked in both, and without WHOLE that only
# items left out fell back besides Fillet34.
#
# cmake -DDESIGN=<content id> -DTEXT=<kept .txt> -DREPORT=<kept .json>
#       [-DWHOLE=ON] -P f3d-floor-loop-roundings-test.cmake

if(NOT DEFINED DESIGN OR NOT DEFINED TEXT OR NOT DEFINED REPORT)
  message(FATAL_ERROR "f3d-floor-loop-roundings-test.cmake needs -DDESIGN=... -DTEXT=... -DREPORT=...")
endif()

set(label "f3d floor loop roundings")
set(design_id "${DESIGN}")
file(READ "${TEXT}" out)
set(failed "")
# The report's text for lists of its rows: a note may hold a semicolon
# ("suppressed in the file; its definition did not come in: ..."), at which
# a CMake list would cut the row in two.
string(REPLACE ";" "," rows_text "${out}")
# The note of an item the import was asked not to replay.
set(left_out "not replayed: the import was asked for other timeline items")
if(NOT WHOLE)
  # Only some items replayed, as the design's test asks, and none of them
  # fell back but Fillet34 (below).
  if(NOT out MATCHES "\n  warning: only the timeline items asked for were replayed")
    string(APPEND failed "\n  no warning that only the items asked for were replayed")
  endif()
  if(NOT out MATCHES "(^|\n)[^\n]*: 199 timeline items: ")
    string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
    string(APPEND failed "\n  the summary (wanted 199 timeline items): ${summary}")
  endif()
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]* fallback   ?[^\n]*" fell_back "${rows_text}")
  foreach(r IN LISTS fell_back)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "^137 " AND NOT r MATCHES "${left_out}")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  replayed and fell back: ${r}")
    endif()
  endforeach()
elseif(NOT out MATCHES "199 timeline items: 190 parametric, 0 partial, 2 fallback, 7 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(WHOLE AND NOT out MATCHES "The replay first deviates from the file at timeline item 137\\.")
  string(REGEX MATCH "\n  replay: [^\n]*" replay "${out}")
  string(APPEND failed "\n  the first deviation:${replay}")
endif()
# Mirror3: the features' mirror, verified (the file's body not brought in).
string(REGEX MATCH "\n +128 [^\n]*" mirror "${out}")
string(STRIP "${mirror}" mirror)
if(NOT mirror MATCHES "Mirror3" OR NOT mirror MATCHES " parametric +-> F[0-9]+ \\(verified\\)")
  string(SUBSTRING "${mirror}" 0 400 mirror)
  string(APPEND failed "\n  Mirror3: ${mirror}")
endif()
# Extrude16 (item 79): the ring whose hole runs along a circle with 90
# notches and the arcs lying on it between them, its profile as decoded and
# verified (mitcad#4920: the circle whose every piece the loop lists is
# taken whole), as in rank 151's design.
string(REGEX MATCH "\n +79 [^\n]*" ring "${out}")
string(STRIP "${ring}" ring)
if(NOT ring MATCHES "Extrude16"
   OR NOT ring MATCHES " parametric +-> F[0-9]+ \\(verified\\): the profiles as decoded")
  string(SUBSTRING "${ring}" 0 400 ring)
  string(APPEND failed "\n  Extrude16: ${ring}")
endif()
# Extrude54 (item 169, mitcad#5183): a ring joined up to the core body, which
# lies 10 mm past the ring's sketch. The file stores the far-side byte for
# the extent but ends the ring at the body's first face; read so (a body
# apart from the sketch's plane), its inputs are read, the first definition
# verified.
string(REGEX MATCH "\n +169 [^\n]*" joined "${out}")
string(STRIP "${joined}" joined)
if(NOT joined MATCHES "Extrude54"
   OR NOT joined MATCHES " parametric +-> F[0-9]+ \\(verified\\): the profiles as decoded")
  string(SUBSTRING "${joined}" 0 400 joined)
  string(APPEND failed "\n  Extrude54: ${joined}")
endif()
set(ring_inputs "no report")
if(EXISTS "${REPORT}")
  file(READ "${REPORT}" report)
  string(JSON item_count ERROR_VARIABLE items_missing LENGTH "${report}" designs 0 items)
  set(ring_inputs "item 169 not in the report")
  if(NOT items_missing AND item_count GREATER 169)
    string(JSON ring_name ERROR_VARIABLE e1 GET "${report}" designs 0 items 169 name)
    string(JSON ring_inputs ERROR_VARIABLE e2 GET "${report}" designs 0 items 169 input_provenance)
    string(JSON ring_verified ERROR_VARIABLE e3 GET "${report}" designs 0 items 169 verified)
    if(e1 OR NOT ring_name STREQUAL "Extrude54")
      set(ring_inputs "item 169 is ${ring_name}")
    elseif(e2)
      set(ring_inputs "no inputs")
    elseif(e3 OR NOT ring_verified)
      set(ring_inputs "${ring_inputs}, not verified")
    endif()
  endif()
endif()
if(NOT ring_inputs STREQUAL "read")
  string(APPEND failed "\n  Extrude54's inputs (wanted read, verified): ${ring_inputs}")
endif()
# Fillet34 and Fillet44: the file's stored bodies until the rounding runs on
# past a channel's end (mitcad#5061); parametric is better, and this test is
# to be changed with it. The fallback's cause text is not checked: it depends
# on the item's time share ("fillet failed", or "no definition gave the
# file's result" when the definitions were cut short).
set(stored_rows "137:Fillet34")
if(WHOLE)
  list(APPEND stored_rows "191:Fillet44")
endif()
foreach(row_item IN LISTS stored_rows)
  string(REPLACE ":" ";" row_item "${row_item}")
  list(GET row_item 0 index)
  list(GET row_item 1 feature)
  string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "${feature} " OR NOT row MATCHES " fallback +-> F[0-9]+: "
     OR row MATCHES "${left_out}")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${feature}: ${row}")
  endif()
endforeach()
# Fillet44 ends at the end of its item's time (mitcad#5498). Its two
# definitions fail or are cut short at the item's deadline (60 s) without
# building a result, on the body as the file's state before it has it. The
# retry on that state exactly kept that body and brought in only bodies the
# rounding does not touch: the same definitions on the same body, in half
# the time again (the item took 91.6 s in bundle-dev-1059). That retry is no
# longer made, so the report has no exact retry for the item, and its
# seconds stay within the item's time and a margin for its checks (75 s;
# not checked where MITCAD_TEST_TIME_SCALE lengthens the times). Where
# every body before it is the state's within the tolerance (the pattern of
# Fillet35 and Fillet36 since port patch 4255, mitcad#4255), there is
# nothing to bring and no retry either: the report then notes the bodies
# kept and none replaced ("nothing to replace: not tried again"). A retry
# that was made replaced some body.
# (Only in the whole import: Fillet44 is left out otherwise.)
set(fillet44_time "no report")
if(NOT WHOLE)
  set(fillet44_time "")
elseif(EXISTS "${REPORT}")
  string(JSON fillet44_name ERROR_VARIABLE e1 GET "${report}" designs 0 items 191 name)
  string(JSON fillet44_retry ERROR_VARIABLE no_retry GET "${report}" designs 0 items 191 exact_retry)
  set(fillet44_replaced 0)
  if(NOT no_retry AND NOT fillet44_retry STREQUAL "null")
    string(JSON fillet44_replaced ERROR_VARIABLE no_replaced LENGTH "${fillet44_retry}" replaced)
    if(no_replaced)
      set(fillet44_replaced 0)
    endif()
  endif()
  string(JSON fillet44_seconds ERROR_VARIABLE e2 GET "${report}" designs 0 items 191 seconds)
  set(fillet44_time "")
  set(scale "$ENV{MITCAD_TEST_TIME_SCALE}")
  if(e1 OR NOT fillet44_name STREQUAL "Fillet44")
    set(fillet44_time "item 191 is ${fillet44_name}")
  elseif(fillet44_replaced GREATER 0)
    set(fillet44_time "tried again on the state exactly: ${fillet44_retry}")
  elseif(e2)
    set(fillet44_time "no seconds")
  elseif((scale STREQUAL "" OR scale EQUAL 1) AND fillet44_seconds GREATER 75)
    set(fillet44_time "${fillet44_seconds} s")
  endif()
endif()
if(NOT fillet44_time STREQUAL "")
  string(SUBSTRING "${fillet44_time}" 0 400 fillet44_time)
  string(APPEND failed "\n  Fillet44 within its item's time (no exact retry, at most 75 s): ${fillet44_time}")
endif()
# Fillet34's own result (not kept, the turned ends waiting): the
# roundings ended against the end wall change the body by 4797.33 mm3,
# 117.45 short of the file's 4914.79. The straight ends run on
# (mitcad#5061, filled_on_where_built) would bring it nearer, the turned
# ends still short of it, so up to 5031 mm3. On this design the rule does
# not build them yet: the bundle check of 15.12.2026 still gave 4797.33,
# the rule refusing them at a check its log does not name (its exits say
# why under MITCAD_TRACE_END_PLANES). Hence from 4797 to 5031 mm3: never
# less than the roundings ended against the end wall, and the straight
# ends, once built, within the range.
string(REGEX MATCH "\n +137 [^\n]*\n( +[^0-9 \n][^\n]*\n)*" fillet34 "${out}")
string(REGEX MATCH "deviating result \\(not kept\\): volume change ([0-9]+)\\.[0-9]+ mm[^ ]* against the file's 4914\\.7874"
  change "${fillet34}")
if(change STREQUAL "" OR CMAKE_MATCH_1 LESS 4797 OR CMAKE_MATCH_1 GREATER 5031)
  string(REGEX MATCH "deviating result[^\n]*" deviation "${fillet34}")
  string(SUBSTRING "${deviation}" 0 400 deviation)
  string(APPEND failed "\n  Fillet34's own result out of its range (its change wanted from 4797 to 5031 mm3): ${deviation}")
endif()
# The seven skipped items (mitcad#5057): five occurrences and inserts, which
# place occurrences of components and build no geometry, and two items with
# nothing to build: Feature1 (item 121), a tangent relationship that does
# not hold where the file places the occurrences (the faces 0.36 mm into
# each other right after it, 6.55 mm apart at the end; holding it would move
# and turn an occurrence away from the file's placement), and Context1
# (item 133), the assembly context of a component of another design.
# (The outcome column is 10 wide: "skipped" and three spaces, then the
# item's component or its note.)
string(REGEX MATCHALL "\n +[0-9]+ [^\n]* skipped   [^\n]*" skipped_rows "${rows_text}")
set(other_skipped "")
set(placing 0)
set(skipped_list "")
foreach(r IN LISTS skipped_rows)
  string(STRIP "${r}" r)
  # (The design's suppressed item, 103, where it is left out.)
  if(NOT WHOLE AND r MATCHES "${left_out}")
    continue()
  endif()
  string(SUBSTRING "${r}" 0 160 short)
  string(APPEND skipped_list "\n  skipped: ${short}")
  if(r MATCHES "Occurrence|ComponentInsert")
    math(EXPR placing "${placing} + 1")
    continue()
  endif()
  string(REGEX MATCH "^[0-9]+" index "${r}")
  list(APPEND other_skipped "${index}")
  if(index STREQUAL "121" AND NOT (r MATCHES "Feature1 +TangentRelationship "
      AND r MATCHES ": a tangent of a plane and a cylinder: "))
    string(SUBSTRING "${r}" 0 400 r)
    string(APPEND failed "\n  Feature1 (a tangent the file does not hold): ${r}")
  elseif(index STREQUAL "133" AND NOT r MATCHES "Context1 +Context +skipped +: no geometry: ")
    string(SUBSTRING "${r}" 0 400 r)
    string(APPEND failed "\n  Context1: ${r}")
  endif()
endforeach()
if(NOT other_skipped STREQUAL "121;133" OR NOT placing EQUAL 5)
  string(APPEND failed "\n  skipped: items ${other_skipped} besides ${placing} occurrences and inserts\
 (wanted 121 and 133 besides 5)${skipped_list}")
endif()
if(NOT failed STREQUAL "")
  # What explains it: the items that are not parametric (the occurrences
  # and inserts aside, which build nothing).
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(skipped|fallback|partial) [^\n]*" odd "${rows_text}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "Occurrence|ComponentInsert" AND NOT r MATCHES "${left_out}")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  not parametric: ${r}")
    endif()
  endforeach()
  message(FATAL_ERROR "${label}: FAIL (${design_id})${failed}")
endif()
message("${label}: ok (${design_id}: ${mirror})${skipped_list}")

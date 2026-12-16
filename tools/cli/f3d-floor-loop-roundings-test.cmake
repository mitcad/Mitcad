# SPDX-License-Identifier: MIT
# Roundings along channels whose ends pass through slots in thin walls
# (mitcad#4960, after mitcad#4910 and mitcad#4978): a design of
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS (never committed) in two versions
# that import alike, the first found taken, by content id (the first 8 hex
# digits of its SHA-256).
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
# merged with the body. Both fall back until the owner decides how such an
# end is built (mitcad#5061; core/import/docs/f3d-history.md).
#
# Extrude16 (item 79) is asked for with its profile as decoded and
# verified (mitcad#4920). The import's report is kept beside the test as
# f3d-floor-loop-roundings-<content id>.txt and .json, for the design's
# report table after a bundle check.
#
# cmake -DCLI=<mitcad-cli> [-DDESIGN=<content id>] -P f3d-floor-loop-roundings-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-floor-loop-roundings-test.cmake needs -DCLI=...")
endif()

set(label "f3d floor loop roundings")
# Each version's content id and its size in bytes.
set(designs "de7b8b9d:6695350" "a9e82a9a:6264862")
# With DESIGN only that one (mitcad#5057): cli.f3d_floor_loop_roundings
# takes the first version found, cli.f3d_floor_loop_roundings.a9e82a9a the
# earlier version on its own, so that both versions are imported when both
# are there (each import takes minutes).
if(DEFINED DESIGN)
  set(chosen "")
  foreach(entry IN LISTS designs)
    if(entry MATCHES "^${DESIGN}:")
      list(APPEND chosen "${entry}")
    endif()
  endforeach()
  if(chosen STREQUAL "")
    message(FATAL_ERROR "${label}: no design ${DESIGN} in this test")
  endif()
  set(designs "${chosen}")
endif()
string(REGEX REPLACE ":[0-9]+" "" wanted_ids "${designs}")
string(REPLACE ";" " or " wanted_ids "${wanted_ids}")

string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(design "")
foreach(entry IN LISTS designs)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 wanted)
  list(GET entry 1 bytes)
  foreach(folder IN LISTS folders)
    if(NOT IS_DIRECTORY "${folder}" OR NOT design STREQUAL "")
      continue()
    endif()
    file(GLOB_RECURSE files LIST_DIRECTORIES false "${folder}/*.f3d")
    list(SORT files)
    foreach(f IN LISTS files)
      # (A name with a ';' is split by the list and a broken link has no
      # file: such entries are passed over, not sized.)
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
      if(id STREQUAL wanted)
        set(design "${f}")
        set(design_id "${id}")
        break()
      endif()
    endforeach()
  endforeach()
endforeach()
if(design STREQUAL "")
  message("${label}: skipped (no ${wanted_ids} in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()

# The import's report kept beside the test (its working directory), as
# text and as JSON, one pair per version, so that a bundle check leaves
# the design's whole item table and its counts to be read after it
# (mitcad#4920).
set(kept "${CMAKE_CURRENT_BINARY_DIR}/f3d-floor-loop-roundings-${design_id}")
execute_process(COMMAND "${CLI}" import-f3d "${design}" --report "${kept}.json"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE out)
file(WRITE "${kept}.txt" "${out}")
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: mitcad-cli import-f3d of ${design_id} exited with ${code}\n${out}")
endif()
set(failed "")
if(NOT out MATCHES "199 timeline items: 190 parametric, 0 partial, 2 fallback, 7 skipped")
  string(REGEX MATCH "[^\n]*timeline items[^\n]*" summary "${out}")
  string(APPEND failed "\n  the summary: ${summary}")
endif()
if(NOT out MATCHES "The replay first deviates from the file at timeline item 137\\.")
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
# Fillet34 and Fillet44: the file's stored bodies until the rounding runs on
# past a channel's end (mitcad#5061); parametric is better, and this test is
# to be changed with it. The fallback's cause text is not checked: it depends
# on the item's time share ("fillet failed", or "no definition gave the
# file's result" when the definitions were cut short).
foreach(row_item "137:Fillet34" "191:Fillet44")
  string(REPLACE ":" ";" row_item "${row_item}")
  list(GET row_item 0 index)
  list(GET row_item 1 feature)
  string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "${feature} " OR NOT row MATCHES " fallback +-> F[0-9]+: ")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${feature}: ${row}")
  endif()
endforeach()
# The seven skipped items (mitcad#5057): five occurrences and inserts, which
# place occurrences of components and build no geometry, and two items with
# nothing to build: Feature1 (item 121), a tangent relationship that does
# not hold where the file places the occurrences (the faces 0.36 mm into
# each other right after it, 6.55 mm apart at the end; holding it would move
# and turn an occurrence away from the file's placement), and Context1
# (item 133), the assembly context of a component of another design.
# (The outcome column is 10 wide: "skipped" and three spaces, then the
# item's component or its note.)
string(REGEX MATCHALL "\n +[0-9]+ [^\n]* skipped   [^\n]*" skipped_rows "${out}")
set(other_skipped "")
set(placing 0)
set(skipped_list "")
foreach(r IN LISTS skipped_rows)
  string(STRIP "${r}" r)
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
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(skipped|fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    if(NOT r MATCHES "Occurrence|ComponentInsert")
      string(SUBSTRING "${r}" 0 400 r)
      string(APPEND failed "\n  not parametric: ${r}")
    endif()
  endforeach()
  message(FATAL_ERROR "${label}: FAIL (${design_id})${failed}")
endif()
message("${label}: ok (${design_id}: ${mirror})${skipped_list}")

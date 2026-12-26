# SPDX-License-Identifier: MIT
# A plate's underside rounded where it meets the conical feet of bosses, and
# a bracket's side rounded where it meets a bevel (mitcad#4481): a design of
# MITCAD_F3D_CORPUS, also in MITCAD_F3D_BACKUP as an earlier copy (never
# committed), each found by its content id (the first 8 hex digits of its
# SHA-256). The plate stands on four round bosses whose feet an earlier
# chamfer made conical; Fillet3 (item 33) rounds the underside with 10 along
# the four feet and the roundings of 3 round the plate's outline beside
# them. The replay's cones have their seams elsewhere than the file's, which
# splits one rounding of 3 at a seam (one face more than the file's), and at
# OCCT's default tolerances the walk between the underside and two of the
# cones took a step back onto itself and the contour was refused as a
# twisted surface: the item fell back. It is now built again with the walk
# ten times finer (kFinerWalk in geometry/src/dressup.cpp). In the hanger
# component, Fillet1 (item 54) rounds with 3 the edge between the bracket's
# side and its bevel of 1, which ends on the roundings of a slot's corners
# of the plate; at the default tolerances the corners at both ends of the
# edge found no curve of an edge on a face round them, and at OCCT's tight
# tolerances (kTight) they build, to the file's volume.
#
# Imported with mitcad-cli import-f3d: Fillet3 and Fillet1 parametric and
# verified against the file's history, without a retry on the file's state,
# and no item but OffsetFaces1 (item 69) falls back or comes in partly. The
# file's offset moves the faces joined smoothly to the chosen ones and keeps
# the roundings beside them at their radius; Offset Face's carry_tangent does
# that (mitcad#4531) by the kernel's face removal of the roundings beside the
# moved faces, group by group: the rim roundings at the plate's top (F70),
# the foot roundings along the pockets' side walls (their corners closed by
# port patch 5018), then each far wall's group, whose foot rounding starts
# at its cylinder's seam on one wall (port patch 4956, mitcad#4956). Every
# removal passes, and the chain is offset, on this plate through the
# regions the moved faces enclose (the kernel's offset of the body leaves a
# foot corner far from the pockets open); the roundings are then made again
# on the moved faces. There the regions' sides alone took the material
# behind each far wall and the corners the pockets' roundings fill for
# hollows, so the far walls' upper strips and chamfers and the moved
# roundings lost their names; such cells are now told apart by their
# overlap with the regions (mitcad#5411). A sliver of pocket at each pocket
# corner, between the narrow flat face there and the rounding it runs
# smoothly into, lies wholly where the faces moved through and overlaps
# nothing old: it is told by the nearest old cell of its sides, so that the
# flat face stays and the rounding is not carried past it. The roundings
# made again find their sides on the pieces the regions route splits off
# faces the roundings' taking away had split (`F17:end(...)#0#0`).
# The first three layers of roundings are made again; the fourth (F23) is
# refused by the checker at one end of the left pocket's run (bundles
# dev-1222 to dev-1278), so OffsetFaces1 is accepted parametric and verified,
# or falling back only where its roundings are made again (mitcad#5411 keeps
# the rest). The cause lies a layer earlier: in bundle dev-1278's written
# input of the refused layer, the edge where F20 ends against the offset's
# strip at that pocket's corner stops at the middle of its span, its vertex
# widened to 0.8 mm (the mirrored corner ends on its vertex); a layer with
# such an edge is now traced and its input written. On that fallback the
# layers made, a layer with an edge short of its vertex, and the refused
# layer (its faces and runs, its files) are printed, and on a failure the regions
# route's trace (each cell with its overlap) and each rounding whose sides no
# longer meet (where each side lies) too.
# Thread1 (item 37), suppressed in the
# file through the cut that made its three tapped holes (suppressed too),
# comes in suppressed with its definition: no state of the file holds the
# holes, so its faces are found by their names, the cut's side faces, with
# the cut built again (mitcad#4532). Each design is skipped when it is not
# there.
#
# cmake -DCLI=<mitcad-cli> [-DDESIGN=<content id>] -P f3d-plate-feet-rounding-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "f3d-plate-feet-rounding-test.cmake needs -DCLI=...")
endif()

set(label "f3d plate feet rounding")
# Each design: its content id and its size in bytes.
set(designs "98a29231:1917851" "24523ade:1907940")
# With DESIGN only that one (mitcad#4838): each design is a test of its own,
# cli.f3d_plate_feet_rounding.<id>, as the two imports one after the other
# took 520 to 620 s in one test.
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

string(REPLACE ";" ":" folders "$ENV{MITCAD_F3D_BACKUP}:$ENV{MITCAD_F3D_CORPUS}")
string(REPLACE ":" ";" folders "${folders}")
set(files "")
foreach(folder IN LISTS folders)
  if(IS_DIRECTORY "${folder}")
    file(GLOB_RECURSE found LIST_DIRECTORIES false "${folder}/*.f3d")
    list(APPEND files ${found})
  endif()
endforeach()
list(SORT files)

set(checked 0)
set(failed "")
foreach(entry IN LISTS designs)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 design_id)
  list(GET entry 1 bytes)
  set(design "")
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
    if(id STREQUAL design_id)
      set(design "${f}")
      break()
    endif()
  endforeach()
  if(design STREQUAL "")
    message("${label}: ${design_id} not found in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS")
    continue()
  endif()
  math(EXPR checked "${checked} + 1")
  set(failed_before "${failed}")
  # With the offset's trace on (mitcad#5018): the report's rows on standard
  # output, the trace on standard error, read apart. The shell trace gives
  # the regions the moved faces enclose and the draft trace a rounding not
  # made again (mitcad#5411), printed on a failure only.
  # A layer of roundings made again that fails is written as BREP (its body
  # and its edges) into a folder of the build tree, over the last run's, so
  # that the kernel's runs can be run alone in DRAW (mitcad#5411; bundle
  # dev-1239 refused the fourth layer at one corner).
  set(layers "${CMAKE_CURRENT_BINARY_DIR}/plate-feet-layers/${design_id}")
  file(MAKE_DIRECTORY "${layers}")
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                          MITCAD_SHELL_TRACE=1 MITCAD_DRAFT_TRACE=1
                          "MITCAD_LAYER_DUMP=${layers}"
                          "${CLI}" import-f3d "${design}"
    RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT code EQUAL 0)
    string(APPEND failed "\n  ${design_id}: mitcad-cli import-f3d exited with ${code}")
    continue()
  endif()
  # A ';' in a row (a reason's text) would split it as a list below.
  string(REPLACE ";" "," out "${out}")
  foreach(item IN ITEMS "33:Fillet3" "54:Fillet1")
    string(REPLACE ":" ";" item "${item}")
    list(GET item 0 index)
    list(GET item 1 name)
    string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
    string(STRIP "${row}" row)
    if(NOT row MATCHES "${name}" OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)")
      string(SUBSTRING "${row}" 0 400 row)
      string(APPEND failed "\n  ${design_id} ${name}: ${row}")
    endif()
  endforeach()
  # OffsetFaces1 (item 69): parametric and verified, or falling back only
  # where its roundings are made again after every removal passed: a
  # rounding whose sides no longer meet, or a layer of roundings the
  # checker refuses (bundles dev-1222 to dev-1268: the fourth layer, F23,
  # at one end of the left pocket's run; mitcad#5411 keeps making it
  # parametric). A refused removal or any other reason fails. Its row is
  # printed on a pass too, and the trace of the roundings made again (each
  # layer, a refused layer's faces and runs, the written layer's files) on
  # every fallback, below.
  set(offset_remade_fallback
    " fallback +-> F[0-9, F]+: offset faces failed, (the moved faces no longer meet the faces a rounding joined|a rounding made again along the moved faces' edge would cross itself)")
  string(REGEX MATCH "\n +69 [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  string(SUBSTRING "${row}" 0 400 row)
  message("${label}: ${design_id} ${row}")
  set(offset_fell_back FALSE)
  if(row MATCHES "${offset_remade_fallback}")
    set(offset_fell_back TRUE)
  endif()
  if(NOT row MATCHES "^69 OffsetFaces1 "
     OR NOT (row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)" OR offset_fell_back))
    string(APPEND failed "\n  ${design_id} OffsetFaces1: ${row}")
  endif()
  # Thread1 (item 37), suppressed in the file through the cut that made its
  # holes, with its definition: its faces found by their names (mitcad#4532).
  # (Its note's ';' is a ',' here, replaced above.)
  string(REGEX MATCH "\n +37 [^\n]*" row "${out}")
  string(STRIP "${row}" row)
  if(NOT row MATCHES "^37 Thread1 "
     OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*suppressed in the file, not checked")
    string(SUBSTRING "${row}" 0 400 row)
    string(APPEND failed "\n  ${design_id} Thread1: ${row}")
  endif()
  # No other row falls back or comes in partly.
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(fallback|partial) [^\n]*" odd "${out}")
  foreach(r IN LISTS odd)
    string(STRIP "${r}" r)
    # (OffsetFaces1's row is checked above.)
    if(r MATCHES "^69 OffsetFaces1 ")
      continue()
    endif()
    string(SUBSTRING "${r}" 0 400 r)
    string(APPEND failed "\n  ${design_id} not parametric: ${r}")
  endforeach()
  # No item retried on the file's exact state.
  if(out MATCHES "\n +retry on state [0-9]+")
    string(REGEX MATCHALL "\n +[0-9]+ [^\n]*\n +retry on state [^\n]*" retried "${out}")
    string(APPEND failed "\n  ${design_id} retried:${retried}")
  endif()
  # Each removal of the offset's roundings at its gap (mitcad#5018): the
  # volume it took and the largest tolerance of the vertices of the faces
  # beside the gap, printed on a pass too (the bundle's log is the measure).
  # The foot roundings along the side walls (F20 with F23 and F24, a group
  # traced under its last feature, F24, with the foot patches) make no
  # vertex above the geometric tolerance of 0.01 mm at the far walls' foot
  # corners, where their growth on the floor left vertices of 2.4 to 2.9 mm
  # before port patch 5018. They are removed before the far walls' group
  # (F18 with F22, traced as F22), which is printed with the volume it
  # takes where it comes away.
  string(REPLACE ";" "," err "${err}")
  string(REGEX MATCHALL "the roundings of F[0-9]+ at their gap: [^\n]*" gaps "${err}")
  list(REMOVE_DUPLICATES gaps)
  set(foot "")
  set(walls "")
  foreach(g IN LISTS gaps)
    message("${label}: ${design_id} ${g}")
    if(g MATCHES "^the roundings of F24 at their gap: ")
      set(foot "${g}")
    elseif(g MATCHES "^the roundings of F22 at their gap: ")
      set(walls "${g}")
    endif()
  endforeach()
  set(foot_failed "")
  if(foot STREQUAL "")
    set(foot_failed "\n  ${design_id} foot corners: no removal of the foot roundings (the group F24) traced")
  elseif(NOT foot MATCHES "\\(0 of them made by the removal\\)$")
    set(foot_failed "\n  ${design_id} foot corners: ${foot}")
  endif()
  string(APPEND failed "${foot_failed}")
  # The far walls' group (F18 with F22 and their corner patches, traced as
  # F22), removed at both walls at once (mitcad#5607): its gap's line gives
  # the volume taken in each region of its faces, one at each wall. Both
  # walls take the same volume within the geometric tolerance (their
  # difference at most 0.01 mm over the larger wall's removed faces), and
  # no vertex beside the gap is above 0.01 mm. With patch 4956 alone, on
  # an earlier replay's body, the walls took 26 and 22 mm3 (mitcad#4843).
  if(walls STREQUAL "")
    string(APPEND failed "\n  ${design_id} far walls: no removal of the far walls' group (the group F22) traced")
  elseif(NOT walls MATCHES " in 2 regions: "
         OR NOT walls MATCHES ", the regions' volumes differing by [0-9.]+ mm3, within the geometric tolerance's "
         OR NOT walls MATCHES ", 0 above 0\\.01 mm \\(0 of them made by the removal\\)$")
    string(APPEND failed "\n  ${design_id} far walls: ${walls}")
  endif()
  # On any failure of this design, the offset's own trace: its steps
  # carrying the tangent chain (not the chain's and the roundings' lists,
  # which the removals' own lines name again), the regions the moved faces
  # enclose (each surface, region and name carried, and each name of the
  # body not in their result; not the shell trace of other features), and a
  # rounding whose sides no longer meet when it is made again, and a layer of
  # roundings the kernel could not make, with its faulty runs of edges and
  # corners (mitcad#5411; bundle dev-1214 left that line out), or made but
  # not valid, with the faces the checker refuses (bundle dev-1222 had only
  # the failure's words).
  if(NOT failed STREQUAL "" AND NOT failed STREQUAL "${failed_before}")
    string(REGEX MATCHALL
      "offset faces trace: [^\n]*|shell trace: region of moved faces: [^\n]*|draft features: no edge between [^\n]*|draft features: the layer's roundings (not made|made but not valid|made with an edge short of its vertex)[^\n]*"
      traced "${err}")
    list(REMOVE_DUPLICATES traced)
    foreach(t IN LISTS traced)
      if(t MATCHES "carrying the tangent chain: (in the chain|rounding beside it|  beside them|a corner patch between)")
        continue()
      endif()
      # (A name not in the regions' result lists the faces on its wall. A
      # rounding whose sides no longer meet says where each side lies before
      # its list of every face, kept to 3000 characters; a layer not valid
      # its refused faces and its runs, to 8000.)
      if(t MATCHES "^draft features: the layer's roundings made (but not valid|with an edge short)")
        string(SUBSTRING "${t}" 0 8000 t)
      elseif(t MATCHES "^draft features: (no edge between |the layer's roundings not made)")
        string(SUBSTRING "${t}" 0 3000 t)
      else()
        string(SUBSTRING "${t}" 0 900 t)
      endif()
      string(APPEND failed "\n  ${design_id} trace: ${t}")
    endforeach()
  elseif(offset_fell_back)
    # A pass with OffsetFaces1 falling back where its roundings are made
    # again: the layers made, the rounding or layer that stopped them, and
    # the layer's files written (mitcad#5411), so each bundle's log shows
    # how far the roundings came.
    string(REGEX MATCHALL
      "offset faces trace: carrying the tangent chain: (layer [0-9]+ \\([0-9]+ roundings\\) made again|wrote |could not write )[^\n]*|draft features: no edge between [^\n]*|draft features: the layer's roundings (not made|made but not valid|made with an edge short of its vertex)[^\n]*"
      traced "${err}")
    list(REMOVE_DUPLICATES traced)
    foreach(t IN LISTS traced)
      string(SUBSTRING "${t}" 0 8000 t)
      message("${label}: ${design_id} trace: ${t}")
    endforeach()
  endif()
endforeach()
if(checked EQUAL 0)
  message("${label}: skipped (no design in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${checked} designs)")

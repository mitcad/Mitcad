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
# Imported with mitcad-cli import-f3d: Fillet3, Fillet1 and OffsetFaces1
# (item 69) parametric and verified against the file's history, without a
# retry on the file's state, and no item falls back or comes in partly. The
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
# Until port patch 5411 the fourth layer of roundings made again (F23) was
# refused by the checker at one end of the left pocket's run (bundles
# dev-1222 to dev-1291) and OffsetFaces1 fell back: a layer earlier, the
# kernel's cut where F20 ends on the offset's narrow strip at that pocket's
# corner was given the strip's far edge as the rounding's end on the wall
# (PerformIntersectionAtEnd, where the contact meets the strip past its edge
# with the wall), so the edge stopped at the middle of its span and its
# vertex was widened to 0.8 mm, and the run's other end had vertices of 3.39
# and 0.49 mm. With the patch, bundle dev-1306 made the layers up to F23
# and stopped at F24's rounding between the wall and the pocket's end: the
# two faces meet along two edges, one rounded by F20 and the other by F24
# after F23, and F20's rounding made again took both, as the names give
# only the faces. Each such edge is now left to the later layer's rounding
# whose face in the input body lies nearer along it. Bundle dev-1308 left
# it so in layer 1, and F24 still found none after F23: F23's run along
# the pocket's floor goes on smoothly into it, and the kernel carries a run
# along tangent edges. Such an edge is now named after the later rounding
# when the run has its radius (F24 is not made a second time), and refused
# at another radius. Bundle dev-1312 so made the layers up to F67 (F24
# with F20's), and the kernel refused F68's at the two corners where its
# rounding of the right pocket's wall rim meets the small planes F67's rim
# rounding of the same radius ends on (the replay's facets, mitcad#4600);
# the fillet feature makes F68 after F67 in the replay. A layer the kernel
# cannot make at its defaults is now built again as the fillet feature
# builds such a rounding (round_edges: the walk finer for a twisted
# contour, OCCT's tolerances tightened for a corner without an edge's
# curve), and each refused corner says the kernel's word. Bundle dev-1315
# showed it: "the max number of faces reached", the end's walk round the
# vertex along the top running past its faces, as the wall's contact ends
# at the small plane's lowest vertex (the plane as high as the radius) and
# the top's runs on beside it. Port patch 5411 caps such an end in the
# plane, the whole cut past it, along F67's edge (the file's 0.0222 mm2
# facets). Bundle dev-1323 so made the layers up to F68, and F70's
# rounding of the left pocket's wall with the rounding of the plate's edge
# (F34) found no edge: where the pocket's corner cuts below the plate's
# top, F70's rim rounding runs from the top onto F34, and the removal of
# F70 had grown the top over that corner, so the walls ended on a sliver
# of it, up to 0.2 mm above F34. A removal whose rounding's sides no longer
# meet is now refused at that reach (sides_apart in
# geometry/src/draft_rounds.cpp), with the rounding, where it lay and the
# faces next to its sides, and its input and result are written beside the
# layers' files. Bundle dev-1325's files showed the kernel's removal of
# features closing a thin lens off in the pocket's mouth there (the grown
# top over the corner, the grown F34 under it) and joining it to the body;
# port patch 5411's removal part leaves such a solid of grown faces out.
# In bundle dev-1330 that removal took F70 away as it should, and the
# eighth layer (F68) was made with the caps at its rim's ends refused as
# badly oriented: in that layer's input the earlier rounding beyond each
# cap lies reversed in the shell, and the cap took it turned forward (port
# patch 5411 keeps its orientation now). In bundle dev-1335 every layer
# was made again, and the result came within the tolerance of the file's
# state, but the volume the item takes is not the file's (-316.57 mm3
# against -226.00, 28.3 % off), so the item fell back. Bundle dev-1337's
# bodies and "differs" lines showed where: the offset's chain grew past
# corner roundings taken away and made again into the pocket's far wall
# and the walls of the recess below, which the file leaves in place. The
# chain is now grown again without those roundings (mitcad#5411), and since
# bundle dev-1351 OffsetFaces1 comes in parametric and verified, which is
# all this test accepts (mitcad#7740). The faces the chain leaves where they
# are, and the roundings of the chain taken away and made again, are printed
# on every run.
# On a failure OffsetFaces1's row, the layers made, a layer with an edge
# short of its vertex, a refused layer (its faces and runs, its files), the
# regions route's trace (each cell with its overlap), each edge left to a
# later layer or carried into by an earlier layer's run, each rounding whose
# sides no longer meet (where each side lies, the faces without a name
# beside it, its layer's files) and the faces where the offset's result and
# the file's state differ are printed. The two designs have the same items
# and their layers had the same inputs, so when 98a29231 fails, 24523ade is
# imported too and the first row and the first traced step where the two
# differ are printed (mitcad#7740).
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

# The design of `bytes` bytes with the content id `id`, "" when it is not
# there.
function(find_design id bytes out_var)
  set(${out_var} "" PARENT_SCOPE)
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
    string(SUBSTRING "${sum}" 0 8 found_id)
    if(found_id STREQUAL id)
      set(${out_var} "${f}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
endfunction()

# The import of `design`, its files written into `layers`: `code`, `out` and
# `err` in the caller.
# With the offset's trace on (mitcad#5018): the report's rows on standard
# output, the trace on standard error, read apart. The shell trace gives
# the regions the moved faces enclose and the draft trace a rounding not
# made again (mitcad#5411), printed on a failure only.
# A layer of roundings made again that fails is written as BREP (its body
# and its edges) into a folder of the build tree, over the last run's, so
# that the kernel's runs can be run alone in DRAW (mitcad#5411; bundle
# dev-1239 refused the fourth layer at one corner).
# OffsetFaces1's result is set beside the file's state after it
# (mitcad#5411): the faces only in the replay and only in the file's state,
# each with its area and box, are traced (MITCAD_IMPORT_TRACE_DIFF), and
# the bodies it was checked with are written into `offset-item` beside the
# layers' files (MITCAD_IMPORT_DUMP, `<number>-OffsetFaces1.<which>.0.bin`,
# read by DRAW's `binrestore`), so that the two can be cut from each other.
function(import_traced design layers)
  file(MAKE_DIRECTORY "${layers}")
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                          MITCAD_SHELL_TRACE=1 MITCAD_DRAFT_TRACE=1
                          "MITCAD_LAYER_DUMP=${layers}"
                          MITCAD_IMPORT_TRACE_DIFF=OffsetFaces1
                          "MITCAD_IMPORT_DUMP=${layers}/offset-item"
                          MITCAD_IMPORT_DUMP_ITEMS=OffsetFaces1
                          "${CLI}" import-f3d "${design}"
    RESULT_VARIABLE run_code OUTPUT_VARIABLE run_out ERROR_VARIABLE run_err)
  set(code "${run_code}" PARENT_SCOPE)
  set(out "${run_out}" PARENT_SCOPE)
  set(err "${run_err}" PARENT_SCOPE)
endfunction()

# What an import did, as two lists of lines to set beside another design's:
# its report's items' rows and its trace's steps (where an item departs from
# its state, the offset's chain, removals, regions and layers, and the faces
# where OffsetFaces1 and the file's state differ). Left out is what differs
# from run to run or by the file alone: times, the folder written to and the
# numbers of the file's states. (A ';' or a bracket would join or split the
# lists' lines.)
function(run_lines run_out run_err layers rows_var steps_var)
  set(text "\n${run_out}\n")
  set(trace "\n${run_err}\n")
  string(REPLACE "${layers}" "(folder)" trace "${trace}")
  # (The steps of a removal are traced by the time they take.)
  string(REGEX REPLACE "offset faces trace: carrying the tangent chain: a step of the removal from [^\n]*\n" ""
    trace "${trace}")
  string(REGEX REPLACE "[0-9]+\\.[0-9]+ s" "(time) s" trace "${trace}")
  foreach(which IN ITEMS text trace)
    string(REPLACE ";" "," ${which} "${${which}}")
    string(REPLACE "[" "(" ${which} "${${which}}")
    string(REPLACE "]" ")" ${which} "${${which}}")
    string(REGEX REPLACE " state [0-9]+" " state" ${which} "${${which}}")
    # (A number of 0.00999 or less written with an exponent is 0 here.)
    string(REGEX REPLACE "-?[0-9]+(\\.[0-9]+)?e-([1-9][0-9]+|0?[3-9])" "0.0" ${which} "${${which}}")
  endforeach()
  string(REGEX MATCHALL "\n +[0-9]+ [^\n]*(\n +retry on state[^\n]*)?" rows "${text}")
  string(REGEX MATCHALL
    "(offset faces trace: |draft features: |shell trace: region of moved faces: |import: [^\n]*: departing |OffsetFaces1: faces only in the replay: )[^\n]*"
    steps "${trace}")
  set(${rows_var} "${rows}" PARENT_SCOPE)
  set(${steps_var} "${steps}" PARENT_SCOPE)
endfunction()

# Whether two lines say the same: the same words, each decimal number within
# 0.01 of the other's (the import's geometric tolerance in mm).
function(same_line mine other out_var)
  set(${out_var} FALSE PARENT_SCOPE)
  if(mine STREQUAL other)
    set(${out_var} TRUE PARENT_SCOPE)
    return()
  endif()
  set(number "-?[0-9]+\\.[0-9]+")
  foreach(which IN ITEMS mine other)
    string(REGEX REPLACE "${number}" "#" ${which}_words "${${which}}")
    string(REGEX MATCHALL "${number}" ${which}_numbers "${${which}}")
  endforeach()
  if(NOT mine_words STREQUAL other_words)
    return()
  endif()
  foreach(a b IN ZIP_LISTS mine_numbers other_numbers)
    if(a STREQUAL b)
      continue()
    endif()
    # Each in whole ten-thousandths, as CMake counts in whole numbers.
    foreach(which IN ITEMS a b)
      string(REGEX MATCH "^(-?)([0-9]+)\\.([0-9]+)$" matched "${${which}}")
      set(sign "${CMAKE_MATCH_1}")
      set(whole "${CMAKE_MATCH_2}")
      string(SUBSTRING "${CMAKE_MATCH_3}0000" 0 4 part)
      string(LENGTH "${whole}" digits)
      if(digits GREATER 12)
        return()
      endif()
      math(EXPR ${which}_value "${whole} * 10000 + 1${part} - 10000")
      if(sign STREQUAL "-")
        math(EXPR ${which}_value "0 - ${${which}_value}")
      endif()
    endforeach()
    math(EXPR apart "(${a_value}) - (${b_value})")
    if(apart GREATER 100 OR apart LESS -100)
      return()
    endif()
  endforeach()
  set(${out_var} TRUE PARENT_SCOPE)
endfunction()

# The first line where the lists named `mine_var` and `other_var` differ,
# with the last one they share, or that they are the same.
function(first_difference mine_var other_var what design_id reference_id out_var)
  set(shared "(none)")
  foreach(mine other IN ZIP_LISTS ${mine_var} ${other_var})
    if(NOT DEFINED mine)
      set(mine "(no more)")
    endif()
    if(NOT DEFINED other)
      set(other "(no more)")
    endif()
    same_line("${mine}" "${other}" same)
    if(NOT same)
      foreach(which IN ITEMS mine other shared)
        string(STRIP "${${which}}" ${which})
        string(SUBSTRING "${${which}}" 0 3000 ${which})
      endforeach()
      set(said "\n  ${design_id} beside ${reference_id}, the first ${what} that differs:")
      string(APPEND said "\n    ${design_id}: ${mine}\n    ${reference_id}: ${other}")
      string(APPEND said "\n    the last alike before it: ${shared}")
      set(${out_var} "${said}" PARENT_SCOPE)
      return()
    endif()
    set(shared "${mine}")
  endforeach()
  set(${out_var} "\n  ${design_id} beside ${reference_id}: every ${what} the same" PARENT_SCOPE)
endfunction()

# Where the failed import of 98a29231 first differs from 24523ade's, "" for
# another design (mitcad#7740): 24523ade is imported here for it, on a
# failure only, its files into a folder of its own, as its own test may run
# beside this one.
function(beside_reference design_id run_out run_err layers out_var)
  set(${out_var} "" PARENT_SCOPE)
  if(NOT design_id STREQUAL "98a29231")
    return()
  endif()
  find_design(24523ade 1907940 reference)
  if(reference STREQUAL "")
    set(${out_var} "\n  ${design_id}: 24523ade not found, not set beside it" PARENT_SCOPE)
    return()
  endif()
  set(reference_layers "${layers}-beside-24523ade")
  import_traced("${reference}" "${reference_layers}")
  set(said "")
  if(NOT code EQUAL 0)
    set(said "\n  24523ade beside it: mitcad-cli import-f3d exited with ${code}")
  endif()
  run_lines("${run_out}" "${run_err}" "${layers}" my_rows my_steps)
  run_lines("${out}" "${err}" "${reference_layers}" its_rows its_steps)
  first_difference(my_rows its_rows "row" ${design_id} 24523ade rows_said)
  first_difference(my_steps its_steps "traced step" ${design_id} 24523ade steps_said)
  set(${out_var} "${said}${rows_said}${steps_said}" PARENT_SCOPE)
endfunction()

set(checked 0)
set(failed "")
foreach(entry IN LISTS designs)
  string(REPLACE ":" ";" entry "${entry}")
  list(GET entry 0 design_id)
  list(GET entry 1 bytes)
  find_design(${design_id} ${bytes} design)
  if(design STREQUAL "")
    message("${label}: ${design_id} not found in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS")
    continue()
  endif()
  math(EXPR checked "${checked} + 1")
  set(failed_before "${failed}")
  set(layers "${CMAKE_CURRENT_BINARY_DIR}/plate-feet-layers/${design_id}")
  import_traced("${design}" "${layers}")
  if(NOT code EQUAL 0)
    beside_reference(${design_id} "${out}" "${err}" "${layers}" beside)
    string(APPEND failed "\n  ${design_id}: mitcad-cli import-f3d exited with ${code}${beside}")
    continue()
  endif()
  # A ';' in a row (a reason's text) would split it as a list below.
  string(REPLACE ";" "," out "${out}")
  # OffsetFaces1's row is printed on a pass too.
  foreach(item IN ITEMS "33:Fillet3" "54:Fillet1" "69:OffsetFaces1")
    string(REPLACE ":" ";" item "${item}")
    list(GET item 0 index)
    list(GET item 1 name)
    string(REGEX MATCH "\n +${index} [^\n]*" row "${out}")
    string(STRIP "${row}" row)
    if(name STREQUAL "OffsetFaces1")
      string(SUBSTRING "${row}" 0 400 said)
      message("${label}: ${design_id} ${said}")
    endif()
    if(NOT row MATCHES "${name}" OR NOT row MATCHES " parametric +-> F[0-9]+[^\n]*\\(verified\\)")
      string(SUBSTRING "${row}" 0 400 row)
      string(APPEND failed "\n  ${design_id} ${name}: ${row}")
    endif()
  endforeach()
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
      "offset faces trace: [^\n]*|shell trace: region of moved faces: [^\n]*|draft features: (no edge between|left to a rounding of a later layer:|made with the layer's run the kernel carries on into its edge:|the layer's run carried on by the kernel into) [^\n]*|draft features: the layer's roundings (not made|made but not valid|made with an edge short of its vertex)[^\n]*"
      traced "${err}")
    list(REMOVE_DUPLICATES traced)
    foreach(t IN LISTS traced)
      if(t MATCHES "carrying the tangent chain: (in the chain|rounding beside it|  beside them|a corner patch between)")
        continue()
      endif()
      # (A name not in the regions' result lists the faces on its wall. A
      # rounding whose sides no longer meet says where each side lies before
      # its list of every face, kept to 3000 characters, as does a removal
      # refused for such a rounding; a layer not valid its refused faces and
      # its runs, to 8000.)
      if(t MATCHES "^draft features: the layer's roundings made (but not valid|with an edge short)")
        string(SUBSTRING "${t}" 0 8000 t)
      elseif(t MATCHES "^draft features: (no edge between |the layer's roundings not made)"
             OR t MATCHES "but the sides of a rounding no longer meet")
        string(SUBSTRING "${t}" 0 3000 t)
      else()
        string(SUBSTRING "${t}" 0 900 t)
      endif()
      string(APPEND failed "\n  ${design_id} trace: ${t}")
    endforeach()
    # Where OffsetFaces1's result and the file's state differ
    # (MITCAD_IMPORT_TRACE_DIFF above, each definition checked): the faces
    # only in the replay, only in the file's state and the same within the
    # geometric tolerance (surface, area, box), the file's faces about each
    # of the replay's own, and where its bodies were written.
    string(REGEX MATCHALL
      "OffsetFaces1: (faces only in the replay: |  the file's faces about the replay's |its bodies written to )[^\n]*"
      differ "${err}")
    list(REMOVE_DUPLICATES differ)
    foreach(t IN LISTS differ)
      string(SUBSTRING "${t}" 0 12000 t)
      string(APPEND failed "\n  ${design_id} differs: ${t}")
    endforeach()
    beside_reference(${design_id} "${out}" "${err}" "${layers}" beside)
    string(APPEND failed "${beside}")
  endif()
  # On every run, the chain the offset moves (mitcad#5411): its size, each
  # rounding of the chain taken away and made again, each face the chain
  # leaves where it is (reached only over such roundings) and each such
  # rounding left in place (beside none of the moved faces).
  string(REGEX MATCHALL
    "offset faces trace: carrying the tangent chain: (along \\([^\n]*chosen|a rounding of the chain made with roundings beside it|a face of the chain reached only over roundings taken away|a rounding of the chain beside none of the moved faces)[^\n]*"
    chain_lines "${err}")
  list(REMOVE_DUPLICATES chain_lines)
  foreach(t IN LISTS chain_lines)
    string(SUBSTRING "${t}" 0 600 t)
    message("${label}: ${design_id} chain: ${t}")
  endforeach()
endforeach()
if(checked EQUAL 0)
  message("${label}: skipped (no design in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS)")
  return()
endif()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "${label}: FAIL${failed}")
endif()
message("${label}: ok (${checked} designs)")

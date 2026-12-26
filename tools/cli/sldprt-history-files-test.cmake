# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The .sldprt feature history on single parts of the corpus
# MITCAD_SLDPRT_CORPUS names (mitcad#2930; private, never committed): each
# part found by its content id (the first 8 hex digits of its SHA-256) and
# imported with mitcad-cli import-sldprt --check --report:
#
# - c7c42359: a ring with a fillet on a circular edge (where a cylinder
#   meets a flat face) comes in with its history, which gives the stored
#   bodies exactly;
# - ba3672f5: a part with a chamfer on a circular edge, the same;
# - d97cfbe5: a part with a mirror of a tapped hole about an origin plane
#   comes in with its history, which gives the stored bodies exactly;
# - 31532138: a bar's tip whose through cut of two holes, one of them split
#   by the tip's outline, takes the holes alone (not the outline's region
#   the loop selects, which the stored bodies keep whole, and both halves
#   of the split hole): its history gives the stored bodies;
# - 4051bb4a: a plate whose first extrusion's loop takes a hole for
#   material and leaves two lobes out takes the lobes the stored bodies
#   fill too (no later item adds material: its circular patterns copy a
#   cut and a hole): its history gives the stored bodies;
# - 2afb21aa: a sprocket whose square bore has round reliefs drilled at its
#   corners (the side lines cross the relief circles), chamfered round its
#   rim: the chamfer's edges where the sides cross the reliefs, read from
#   the stored bodies, are the replay's: its history gives the stored
#   bodies;
# - 02ec4862: a bar whose history starts from a stored body (its only
#   state) and whose two later cuts share a sketch of slots: each cut takes
#   the slot its walls lie in, chosen by the stored bodies as in a part
#   without a history: its history gives the stored bodies;
# - 9efd896b: a soft jaw whose countersunk screw holes have a head
#   clearance (each countersink 10 mm below the face under a bore of its
#   diameter) comes in with counterdrilled holes: its history gives the
#   stored bodies;
# - 3afd2200: a bar whose first slot pocket is a cut named `1` (all
#   digits, as a parameter may be named) keeps that cut, so its four slots'
#   floor chamfers all find their edges: its history gives the stored
#   bodies;
# - e0e4c15b: a tool holder turned from a sketch whose ring is drawn as a
#   rectangle on the outline's edge (a region of its own) turns that ring
#   too, the regions the stored bodies fill: its history gives the stored
#   bodies;
# - 98013100: a block whose tapped hole is drilled from a plane (its
#   centre on no stored planar face), its direction not read: the other
#   way, the one that cuts the block, is taken: its history gives the
#   stored bodies;
# - f435b7a4: a turned tool holder whose cuts across it keep one distance
#   but the stored bodies show them emptied alike on both sides of their
#   sketch: they cut both ways: its history gives the stored bodies;
# - 77207ee3: a threaded ring whose 2 mm, 70 degree chamfer runs across
#   its whole 5 mm top: the side its distance lies on read from the stored
#   cone's slope: its history gives the stored bodies;
# - 2979c693: a sprocket end whose square boss's corners are rounded
#   through the earlier chamfer's mitre (port 3686): the later chamfer of
#   the roundings' ends, whose cones the rounding already made, is skipped
#   as already made: its history gives the stored bodies;
# - faf382ca: a processor bar whose slot is cut up to an earlier rebate's
#   floor: the regions it takes are those the stored bodies show emptied
#   down to that floor: its history gives the stored bodies;
# - 940f37e5: a subplate whose countersunk holes (with a head clearance)
#   share their diameter with a plain hole of another feature: the
#   countersinks' centres are on the cylinders their own feature names:
#   its history gives the stored bodies;
# - 002b8c53: a block whose long cut of two concentric circles takes the
#   inner disc only (the ring a counterbore 3.5 to 14.5 mm deep, seen with
#   the depths sampled densely): its history gives the stored bodies;
# - 10106e46: a harvester bar whose slot cut leaves the slot's other half,
#   where no wall of it lies and its next cut reaches: its history gives
#   the stored bodies;
# - 99548ff5: a bar whose three slots of one sketch are cut one each by
#   three cuts at their own depths (2, 2.1 and 2.1 mm), a pattern of holes
#   after them: each cut takes its own slot (the last no longer deepens
#   the first): its history gives the stored bodies;
# - a51607d3: a hammer whose first extrusion's sketch draws its head's
#   block partly on the outline (curves along one another) extrudes the
#   block too, chosen among all the sketch's regions by the stored bodies:
#   its history gives the stored bodies;
# - 10bc4d53: a bar whose pocket cut's wall runs along its round end's
#   seam: the cut, made again with the seam turned away from it, takes the
#   pockets the stored bodies show (not two others): its history gives the
#   stored bodies;
# - ed89b4ea: a plate whose sketch draws a circle beside the outline,
#   which its extrusion leaves out (no point of the circle's disc in the
#   stored bodies, nothing after it but fillets): no disc of its own, its
#   history gives the stored bodies;
# - 522c69fa: a small part whose extrusion's loop takes two slivers beside
#   its outline that the stored bodies hold no point of, the same;
# - b6b9bc17: a bar from a stored body whose last extrusion's loop takes a
#   region the stored bodies hold no point of, the same;
# - 79a9026b: a block whose two cuts follow two sketches, the first cut's
#   walls over the second sketch: the second cut takes the first sketch
#   (not the taken one again, which cut nothing): its history gives the
#   stored bodies;
# - 1d4be1b3: a part whose second extrusion's loop holds an area the
#   sketch's other edges split into pieces, one of them left empty by the
#   stored bodies: the extrusion takes the area's filled pieces, not the
#   whole area, and its history gives the stored bodies;
# - 487c0e03: a part from a stored body whose extrusion's area has such an
#   empty piece, the same;
# - 4fd98900: a part whose first extrusion is copied round an axis, the
#   copies merged into its body: the pattern's copies join the body (one
#   body, not one per copy) and its history gives the stored bodies;
# - eef7dda3: a disk whose tapped hole and its circular pattern failed in
#   the file (no hole in the stored body): the hole's centre is its
#   placement sketch's own point, and both come in suppressed with their
#   definitions; its history gives the stored bodies;
# - 5708f04e: a part whose last fillet failed in the file: its edges are
#   those between the faces its records name, and it comes in suppressed
#   with its definition; the same;
# - d8bf8265, d899b9d8: parts whose plain hole failed in the file, as the
#   disk's tapped hole; the same;
# - f49dfa7d, 0e757089, 96576483: parts with hole-wizard slots whose
#   sketch points also centre a longer pair of stored ends (a slot's end
#   and its neighbour's): each slot takes its own, shortest pair, and the
#   cut is the slot alone, without an island between two slots; the same;
# - 0a617be3: a disc whose sketch has a circle inside another, the inner
#   disc left empty by the stored body where only a later pattern of holes
#   has walls: the holes' walls lie in the ring, not in the inner disc, so
#   the disc is left out of the extrusion; the same;
# - 9a30ae73, 13f76f4b, 8f8ea1bd, 33eb752d: parts with holes drilled into
#   a round bar from the plane on its top, where the bodies have no planar
#   face: the plane comes in tangent to the bar's cylindrical face, not as
#   a fixed plane; the same;
# - 99d030f1: a part with a tapped hole suppressed in the file: placed by
#   its sketch's own points, it comes in suppressed with its definition;
#   the same;
# - 366c0464, 08fdb75a, 8e2936f1: parts whose patterns are suppressed in
#   the file (no stored face ties them to the features they copy): each
#   takes the features its list of object references names, and comes in
#   suppressed with its definition; the first part's class references
#   are tied all at once, so a fillet after a pattern is read too; the
#   same;
# - 368a8836, a78511df: two bars whose tip pocket's sketch a line splits in
#   two: the cut takes both halves its chooser lists, not the first region
#   of the sketch's own table of regions, so the pocket has every corner its
#   10 mm fillet rounds (mitcad#6490); the same;
# - 013f9b4e: a bar whose end's cut empties a piece between two of its
#   walls, a later cut taking the regions its file lists elsewhere: the
#   piece goes with the cut, not left as a body of its own (mitcad#6490);
#   the same;
# - 95422818: a bearing mount whose last cut lists four corner pieces beside
#   its bore's edge, which the sketch does not draw: the cut takes the region
#   its walls lie in, not the two caps alone (mitcad#6490); the same.
#
# Each output also lists the replay's items, its line of outcomes and a
# row per item with its type, and each report's replay is a full one
# (`replay_result` matching: no stored body stands in for a replayed one,
# mitcad#3429). A failing part's output ends with the reader's trace
# lines of the regions and contours its extrusions list (imported again
# with MITCAD_IMPORT_TRACE; mitcad#5200). Skipped when the variable is not
# set or a part is not found.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> [-DRUNNER=<mitcad_run_parallel>]
#       -P sldprt-history-files-test.cmake
#
# With RUNNER, each part is imported and checked in a child process of its
# own (this script with -DID=<content id> -DPART=<file>), several at once
# as the corpus tests do (MITCAD_CORPUS_JOBS, MITCAD_CORPUS_MEMORY;
# MITCAD_CORPUS_JOBS=1 checks them one after another in this process): one
# after another the parts took 420 s in a check (mitcad#4853).

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "sldprt-history-files-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(roots "$ENV{MITCAD_SLDPRT_CORPUS}")
# (A child gets its part from its parent, with or without the variable.)
if(DEFINED PART)
  set(roots "-")
endif()
if(roots STREQUAL "")
  message(STATUS "sldprt history files: skipped (MITCAD_SLDPRT_CORPUS not set)")
  return()
endif()
if(NOT WIN32)
  string(REPLACE ":" ";" roots "${roots}")
endif()

# The parts by content id, what the import's output must show for each
# (its feature counts, then the outcome) and what its report must show
# ("-": nothing). No value holds a semicolon, CMake's list separator.
set(ids c7c42359 ba3672f5 d97cfbe5 31532138 4051bb4a 2afb21aa 02ec4862 9efd896b 3afd2200 e0e4c15b 98013100 f435b7a4 77207ee3 2979c693 faf382ca 940f37e5 002b8c53 10106e46 99548ff5 a51607d3 10bc4d53 ed89b4ea 522c69fa b6b9bc17 79a9026b 1d4be1b3 487c0e03 4fd98900 eef7dda3 5708f04e d8bf8265 d899b9d8 f49dfa7d 0e757089 96576483 0a617be3 9a30ae73 13f76f4b 8f8ea1bd 33eb752d 99d030f1 366c0464 08fdb75a 8e2936f1 368a8836 a78511df 013f9b4e 95422818)
set(counts_c7c42359 "feature history: extrude 1/1, fillet 1/1, sketch 1/1")
set(counts_ba3672f5 "feature history: chamfer 1/1, extrude 1/1, sketch 2/2")
set(counts_d97cfbe5 "feature history: extrude 1/1, hole 1/1, mirror 1/1, sketch 1/1")
set(counts_31532138 "feature history: extrude 7/7, fillet 4/4, hole 1/1, sketch 5/5")
set(counts_4051bb4a "feature history: circular pattern 2/2, extrude 2/2, hole 1/1, sketch 2/2")
set(counts_2afb21aa "feature history: chamfer 1/1, circular pattern 1/1, extrude 4/4, fillet 4/4, sketch 5/5")
set(counts_02ec4862 "feature history: extrude 2/2, imported body 1/1, sketch 2/2")
set(counts_9efd896b "feature history: extrude 4/4, hole 1/1, sketch 5/5")
set(counts_3afd2200 "feature history: chamfer 4/4, extrude 5/5, imported body 1/1, sketch 6/6")
set(counts_e0e4c15b "feature history: circular pattern 1/1, hole 1/1, revolve 1/1, sketch 1/1")
set(counts_98013100 "feature history: extrude 3/3, hole 1/1, linear pattern 3/3, sketch 4/4")
set(counts_f435b7a4 "feature history: extrude 3/3, linear pattern 1/1, revolve 1/1, sketch 3/3")
set(counts_77207ee3 "feature history: chamfer 2/2, extrude 1/1, sketch 1/1")
set(counts_2979c693 "feature history: chamfer 2/2, circular pattern 1/1, extrude 5/5, fillet 4/4, sketch 8/8")
set(counts_faf382ca "feature history: extrude 7/7, fillet 4/5, sketch 9/9")
set(counts_940f37e5 "feature history: extrude 7/7, hole 1/1, sketch 12/12")
set(counts_002b8c53 "feature history: extrude 5/5, fillet 1/1, sketch 5/5")
set(counts_10106e46 "feature history: extrude 5/5, fillet 4/4, sketch 6/6")
set(counts_99548ff5 "feature history: extrude 7/7, fillet 2/2, hole 1/1, linear pattern 1/1, sketch 7/7")
set(counts_a51607d3 "feature history: chamfer 1/1, extrude 2/2, sketch 2/2")
set(counts_10bc4d53 "feature history: extrude 3/3, fillet 1/1, sketch 3/3")
set(counts_ed89b4ea "feature history: extrude 1/1, fillet 2/2, sketch 1/1")
set(counts_522c69fa "feature history: extrude 1/1, fillet 2/2, sketch 2/2")
set(counts_b6b9bc17 "feature history: extrude 2/2, imported body 1/1, sketch 2/2")
set(counts_79a9026b "feature history: extrude 6/6, sketch 5/5")
set(counts_1d4be1b3 "feature history: extrude 2/2, fillet 1/1, sketch 2/2")
set(counts_487c0e03 "feature history: extrude 1/1, imported body 1/1, sketch 1/1")
set(counts_4fd98900 "feature history: circular pattern 1/1, extrude 2/2, sketch 3/3")
set(counts_eef7dda3 "feature history: circular pattern 1/1, extrude 1/1, hole 1/1, sketch 1/1")
set(counts_5708f04e "feature history: extrude 3/3, fillet 3/3, sketch 7/7")
set(counts_d8bf8265 "feature history: extrude 3/3, hole 1/1, sketch 6/6")
set(counts_d899b9d8 "feature history: extrude 5/5, fillet 1/1, hole 1/1, sketch 7/7")
set(counts_f49dfa7d "feature history: extrude 2/2, hole 1/1, linear pattern 1/1, sketch 2/2")
set(counts_0e757089 "feature history: circular pattern 1/1, extrude 1/1, hole 2/2, mirror 1/1, sketch 1/1")
set(counts_96576483 "feature history: extrude 1/1, hole 2/2, mirror 1/1, sketch 1/1")
set(counts_0a617be3 "feature history: circular pattern 1/1, extrude 1/1, hole 1/1, sketch 1/1")
set(counts_9a30ae73 "feature history: chamfer 1/1, extrude 4/4, hole 1/1, sketch 6/6")
set(counts_13f76f4b "feature history: chamfer 1/1, extrude 3/3, hole 1/1, sketch 4/4")
set(counts_8f8ea1bd "feature history: chamfer 1/1, circular pattern 1/1, extrude 3/3, fillet 1/1, hole 1/1, revolve 1/1, sketch 13/13")
set(counts_33eb752d "feature history: extrude 1/1, hole 1/1, sketch 1/1")
set(counts_99d030f1 "feature history: extrude 2/2, hole 3/3, linear pattern 1/1, sketch 2/2")
set(counts_366c0464 "feature history: circular pattern 2/2, extrude 2/2, fillet 2/2, revolve 1/1, sketch 6/6")
set(counts_08fdb75a "feature history: extrude 4/4, hole 4/4, linear pattern 5/5, sketch 5/5")
set(counts_8e2936f1 "feature history: circular pattern 1/1, extrude 1/1, hole 1/1, revolve 1/1, sketch 2/2")
set(counts_368a8836 "feature history: extrude 7/7, fillet 4/5, hole 2/2, sketch 6/6")
set(counts_a78511df "feature history: extrude 7/7, fillet 4/5, hole 2/2, sketch 6/6")
set(counts_013f9b4e "feature history: extrude 8/8, fillet 4/4, sketch 10/10")
set(counts_95422818 "feature history: circular pattern 1/1, extrude 2/2, revolve 1/1, sketch 3/3")
set(report_c7c42359 "-")
set(report_ba3672f5 "-")
set(report_d97cfbe5 "MirrorFeature +parametric")
set(report_31532138 "Cut-Extrude6")
set(report_4051bb4a "Boss-Extrude1")
set(report_2afb21aa "Chamfer2")
set(report_02ec4862 "Cut-Extrude2")
set(report_9efd896b "HoleFeature")
set(report_3afd2200 "Chamfer1")
set(report_e0e4c15b "RevolveFeature")
set(report_98013100 "HoleFeature")
set(report_f435b7a4 "Cut-Extrude2")
set(report_77207ee3 "Chamfer1")
set(report_2979c693 "Chamfer3")
set(report_faf382ca "Cut-Extrude5")
set(report_940f37e5 "HoleFeature")
set(report_002b8c53 "Cut-Extrude4")
set(report_10106e46 "Cut-Extrude5")
set(report_99548ff5 "Cut-Extrude6")
set(report_a51607d3 "Boss-Extrude1")
set(report_10bc4d53 "Cut-Extrude2")
set(report_ed89b4ea "Boss-Extrude1")
set(report_522c69fa "Boss-Extrude2")
set(report_b6b9bc17 "Boss-Extrude1")
set(report_79a9026b "Cut-Extrude2")
set(report_1d4be1b3 "Boss-Extrude2")
set(report_487c0e03 "Boss-Extrude1")
set(report_4fd98900 "CirPattern1")
set(report_eef7dda3 "CirPattern1")
set(report_5708f04e "Fillet4")
set(report_d8bf8265 "Diameter Hole1")
set(report_d899b9d8 "Diameter Hole1")
set(report_f49dfa7d "Diameter Slo")
set(report_0e757089 "Diameter Slo")
set(report_96576483 "CBORE SLOT for M6 Hex H")
set(report_0a617be3 "CirPattern1")
set(report_9a30ae73 "CBORE for M6 Hex Socket Head Cap Screw1")
set(report_13f76f4b "CBORE for M6 Hex Socket Head Cap Screw1")
set(report_8f8ea1bd "CBORE for M8 Hex Socket Head Cap Screw1")
set(report_33eb752d "Diameter Hole1")
set(report_99d030f1 "M6 Tapped Hole2")
set(report_366c0464 "CirPattern2")
set(report_08fdb75a "LPattern5")
set(report_8e2936f1 "CirPattern1")
set(report_368a8836 "Fillet4")
set(report_a78511df "Fillet4")
set(report_013f9b4e "Cut-Extrude5")
set(report_95422818 "Cut-Extrude2")
set(replayed "replayed, its result is the stored bodies")
# The replay's own rows in the output: its line of outcomes and a row per
# item with its type (the import lab's rows per feature type).
set(row_c7c42359 "FilletFeature +parametric")
set(row_ba3672f5 "ChamferFeature +parametric")
set(row_d97cfbe5 "MirrorFeature +parametric")
set(row_31532138 "Cut-Extrude6 +ExtrudeFeature +parametric")
set(row_4051bb4a "Boss-Extrude1 +ExtrudeFeature +parametric")
set(row_2afb21aa "Chamfer2 +ChamferFeature +parametric")
set(row_02ec4862 "Cut-Extrude2 +ExtrudeFeature +parametric")
set(row_9efd896b "HoleFeature +parametric")
set(row_3afd2200 "Chamfer1 +ChamferFeature +parametric")
set(row_e0e4c15b "Revolve1 +RevolveFeature +parametric")
set(row_98013100 "Tapped Hole1 +HoleFeature +parametric")
set(row_f435b7a4 "Cut-Extrude2 +ExtrudeFeature +parametric")
set(row_77207ee3 "Chamfer1 +ChamferFeature +parametric")
set(row_2979c693 "Chamfer3 +ChamferFeature +skipped")
set(row_faf382ca "Cut-Extrude5 +ExtrudeFeature +parametric")
set(row_940f37e5 "HoleFeature +parametric")
set(row_002b8c53 "Cut-Extrude4 +ExtrudeFeature +parametric")
set(row_10106e46 "Cut-Extrude5 +ExtrudeFeature +parametric")
set(row_99548ff5 "Cut-Extrude6 +ExtrudeFeature +parametric")
set(row_a51607d3 "Boss-Extrude1 +ExtrudeFeature +parametric")
set(row_10bc4d53 "Cut-Extrude2 +ExtrudeFeature +parametric")
set(row_ed89b4ea "Boss-Extrude1 +ExtrudeFeature +parametric")
set(row_522c69fa "Boss-Extrude2 +ExtrudeFeature +parametric")
set(row_b6b9bc17 "Boss-Extrude1 +ExtrudeFeature +parametric")
set(row_79a9026b "Cut-Extrude2 +ExtrudeFeature +parametric")
set(row_1d4be1b3 "Boss-Extrude2 +ExtrudeFeature +parametric")
set(row_487c0e03 "Boss-Extrude1 +ExtrudeFeature +parametric")
set(row_4fd98900 "CirPattern1 +CircularPatternFeature +parametric")
set(row_eef7dda3 "CirPattern1 +CircularPatternFeature +parametric")
set(row_5708f04e "Fillet4 +FilletFeature +parametric")
set(row_d8bf8265 "Diameter Hole1 +HoleFeature +parametric")
set(row_d899b9d8 "Diameter Hole1 +HoleFeature +parametric")
set(row_f49dfa7d "Diameter Slo~ +ExtrudeFeature +parametric")
set(row_0e757089 "Diameter Slo~ +ExtrudeFeature +parametric")
set(row_96576483 "CBORE SLOT for M6 Hex H~ +ExtrudeFeature +parametric")
set(row_0a617be3 "CirPattern1 +CircularPatternFeature +parametric")
set(row_9a30ae73 "CBORE for M6 Hex Socket~ +ConstructionPlane +parametric")
set(row_13f76f4b "CBORE for M6 Hex Socket~ +ConstructionPlane +parametric")
set(row_8f8ea1bd "CBORE for M8 Hex Socket~ +ConstructionPlane +parametric")
set(row_33eb752d "Diameter Hole1~ +ConstructionPlane +parametric")
set(row_99d030f1 "M6 Tapped Hole2 +HoleFeature +parametric")
set(row_366c0464 "CirPattern2 +CircularPatternFeature +parametric")
set(row_08fdb75a "LPattern5 +RectangularPatternFeature +parametric")
set(row_8e2936f1 "CirPattern1 +CircularPatternFeature +parametric")
set(row_368a8836 "Fillet4 +FilletFeature +parametric")
set(row_a78511df "Fillet4 +FilletFeature +parametric")
set(row_013f9b4e "Cut-Extrude5 +ExtrudeFeature +parametric")
set(row_95422818 "Cut-Extrude2 +ExtrudeFeature +parametric")

# The reader's trace lines of the regions and contours each extrusion's
# chooser lists (mitcad#5199, mitcad#5200) for part `part`, imported again
# with MITCAD_IMPORT_TRACE, into `var`: a failing part's output shows what
# was read and whether it was taken.
function(listed_trace part var)
  execute_process(COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1
                          MITCAD_IMPORT_TRACE_LACK=1
                          "${CLI}" import-sldprt "${part}" --check
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(REGEX MATCHALL "sldprt: [^\n]*it lists[^\n]*" lines "${err}")
  string(REPLACE ";" "\n" lines "${lines}")
  # The replay's check of the listed regions against the stored bodies
  # (mitcad#5499): taken or why not, region by region; the stored bodies'
  # material each item leaves the replay short of, and the final
  # comparison (the first item that deviates).
  string(REGEX MATCHALL "import:[^\n]*(regions the file lists|listed check|a region box the file lists|material the replay lacks|the replay's bodies measure| comparing |faces only in the replay)[^\n]*"
         checked "${err}")
  string(REPLACE ";" "\n" checked "${checked}")
  string(APPEND lines "\n${checked}")
  set(${var} "listed regions and contours read (trace):\n${lines}\n" PARENT_SCOPE)
endfunction()

# Imports part `part` (content id `id`) and checks it; writes "ok" or what
# failed to <WORK>/<id>.result.
function(check_part id part)
  set(shown "${counts_${id}}")
  set(reported "${report_${id}}")
  set(report "${WORK}/${id}.json")
  set(result_file "${WORK}/${id}.result")
  execute_process(COMMAND "${CLI}" import-sldprt "${part}" --check --report "${report}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  string(FIND "${out}" "${shown}" at)
  string(FIND "${out}" "${replayed}" replay_at)
  if(NOT status EQUAL 0 OR at EQUAL -1 OR replay_at EQUAL -1)
    listed_trace("${part}" trace)
    file(WRITE "${result_file}" "${id}: expected \"${shown}\" and \"${replayed}\" (exit ${status}):\n${out}\n${trace}")
    return()
  endif()
  if(NOT out MATCHES "timeline items: [0-9]+ parametric" OR NOT out MATCHES "${row_${id}}")
    file(WRITE "${result_file}" "${id}: the output does not list the replay's items (\"${row_${id}}\"):\n${out}\n")
    return()
  endif()
  # Replayed only as a full replay, never one the stored bodies replace
  # (mitcad#3429).
  set(result "")
  if(EXISTS "${report}")
    file(READ "${report}" json)
    string(JSON result ERROR_VARIABLE json_error GET "${json}" history replay replay_result)
  endif()
  if(NOT result STREQUAL "matching")
    listed_trace("${part}" trace)
    file(WRITE "${result_file}" "${id}: the report's replay is not a full one (replay_result \"${result}\")\n${trace}")
    return()
  endif()
  if(NOT reported STREQUAL "-")
    if(NOT EXISTS "${report}")
      file(WRITE "${result_file}" "${id}: the import wrote no report\n")
      return()
    endif()
    file(READ "${report}" json)
    if(NOT json MATCHES "${reported}")
      file(WRITE "${result_file}" "${id}: the report does not show \"${reported}\"\n")
      return()
    endif()
  endif()
  file(WRITE "${result_file}" "ok")
endfunction()

# A child of the parallel run: one part.
if(DEFINED PART)
  check_part("${ID}" "${PART}")
  return()
endif()

set(parts "")
foreach(root IN LISTS roots)
  file(GLOB_RECURSE found LIST_DIRECTORIES false "${root}/*.sldprt" "${root}/*.SLDPRT")
  list(APPEND parts ${found})
endforeach()
list(REMOVE_DUPLICATES parts)

# Each wanted part by its content id, every file hashed once (the parts
# wanted are small: larger files are not hashed).
set(left ${ids})
foreach(candidate IN LISTS parts)
  file(SIZE "${candidate}" size)
  if(size GREATER 4000000)
    continue()
  endif()
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 cid)
  if(cid IN_LIST left)
    set(part_${cid} "${candidate}")
    list(REMOVE_ITEM left "${cid}")
    if(left STREQUAL "")
      break()
    endif()
  endif()
endforeach()
foreach(id IN LISTS ids)
  if(NOT DEFINED part_${id})
    message(STATUS "sldprt history files: skipped (no part ${id} in MITCAD_SLDPRT_CORPUS)")
    return()
  endif()
endforeach()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT jobs STREQUAL "1")
  set(list "${WORK}/parts.txt")
  file(WRITE "${list}" "")
  foreach(id IN LISTS ids)
    file(APPEND "${list}" "${id}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}\t-DID=${id}\t-DPART=${part_${id}}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
  endforeach()
  execute_process(COMMAND "${RUNNER}" "${list}" RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status MATCHES "^[01]$")
    message(FATAL_ERROR "${RUNNER}: ${out}")
  endif()
else()
  foreach(id IN LISTS ids)
    check_part("${id}" "${part_${id}}")
  endforeach()
endif()
set(failed "")
foreach(id IN LISTS ids)
  set(result "${id}: the child ended without a result")
  if(EXISTS "${WORK}/${id}.result")
    file(READ "${WORK}/${id}.result" result)
  endif()
  if(result STREQUAL "ok")
    message(STATUS "ok   ${id}: ${counts_${id}}")
  else()
    string(APPEND failed "${result}\n")
  endif()
endforeach()
if(NOT failed STREQUAL "")
  message(FATAL_ERROR "sldprt history files:\n${failed}")
endif()


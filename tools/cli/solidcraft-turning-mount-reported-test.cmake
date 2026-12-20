# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# Cloud report #2132's design (mitcad#5520; never committed): the `.sc`
# design in `cloud-2132/` under MITCAD_MITCAD_REPORTED, found by its
# content id (the first 8 hex digits of its SHA-256), copied into WORK and
# imported by mitcad-cli import-solidcraft. A format-91 design of four
# components: a round base (Body1); a mount of two side boards (Body2)
# turning on the base by a revolute joint, a side board joined To Object
# to its own body that the file keeps apart from what it runs to; a handle
# (Body3) cut and rounded, then joined into the mount's body by a Combine
# of the root; a tube (Body4) turning between the boards by a second
# revolute joint, cut; thirteen captured positions: two moves of the tube,
# three values of a joint the file no longer has, eight values of the two
# joints. Checked:
# - read as format 91 with the newer-design warning (read up to 63), its
#   check passing: three bodies (the handle's joined into the mount's),
#   each valid by the kernel's checker;
# - the mount's side board joins the mount's body (0.91.0 made it a body of
#   its own, so every later feature named the bodies one off: the handle's
#   cut, its fillets, the tube's cut and the Combine failed);
# - the boards, sketched on a YZ plane through a point, stand up in that
#   plane's axes (they came in a quarter turn about its normal, lying);
# - the sketches on the boards' faces lie on the faces where they are now,
#   not where the file saved their planes 40 mm away, so the notch at the
#   boards' top cuts them (it cut between the boards and failed);
# - the Combine of the root built in the mount's component, its tool of
#   the handle's linked;
# - the captured positions in, but the three that set only the joint the
#   file does not have, which are named so; both joints in, the motion
#   study keeping both joints' keys;
# - every other feature parametric or partial; every timeline feature
#   computing, the three placeholders apart; the design saved opens again;
# - the part between the boards (Extrude7) and the second cut, sketched on
#   that part's side (Sketch10, Extrude9), stand where the file's program
#   puts them now (mitcad#5634): the part's sketch (Sketch9) projects the
#   board's face as it is now, its bottom edge's end 177.35 mm from the
#   middle (the file saved the projected curves 20.32 mm nearer, before an
#   edit of the boards), the part's corner 15 mm from it, and the second
#   cut's sketch lies on the part's side 162.35 mm from the middle, each
#   within 0.01 mm; neither sketch keeps a link to geometry fixed.
# Skipped when the folder or the design is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P solidcraft-turning-mount-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "solidcraft-turning-mount-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "21514ca9") # the .sc design

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/cloud-2132")
  message(STATUS "solidcraft turning mount reported: skipped (MITCAD_MITCAD_REPORTED/cloud-2132 is not there)")
  return()
endif()
file(GLOB_RECURSE candidates LIST_DIRECTORIES false "${reported}/cloud-2132/*.sc")
set(found "")
foreach(candidate IN LISTS candidates)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(found "${candidate}")
    break()
  endif()
endforeach()
if(found STREQUAL "")
  message(STATUS "solidcraft turning mount reported: skipped (no design ${design_id} in ${reported}/cloud-2132)")
  return()
endif()

# Copied into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(COPY_FILE "${found}" "${WORK}/design.sc")

file(WRITE "${WORK}/expected.json" [=[
{
  "body_count": 3,
  "bodies": [{"name": "Body1"}, {"name": "Body2"}, {"name": "Body4"}],
  "valid": true
}
]=])

execute_process(COMMAND "${CLI}" import-solidcraft "${WORK}/design.sc" --expected "${WORK}/expected.json"
                        --save "${WORK}/design.mitcad" --json
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the import or its check failed (${status}):\n${out}\n${err}")
endif()

# fail(<what>): the test fails with the output.
macro(fail what)
  message(FATAL_ERROR "${what}\n${out}")
endmacro()

# Read as format 91 with the newer-design warning.
string(JSON format GET "${out}" import format)
if(NOT format EQUAL 91)
  fail("format ${format}, expected 91")
endif()
string(JSON reads_up_to ERROR_VARIABLE no_newer GET "${out}" import newer reads_up_to)
if(NOT no_newer STREQUAL "NOTFOUND" OR NOT reads_up_to EQUAL 63)
  fail("no newer-design warning reading up to format 63: ${no_newer}")
endif()
string(JSON passed GET "${out}" import check passed)
if(NOT passed)
  fail("the check did not pass")
endif()

# The features: those of the mount, the handle and the tube built, the
# captured positions in but the three of the joint the file does not have.
set(built Extrude5 Extrude6 Mirror1 Extrude7 Extrude8 Extrude9 Extrude10 Extrude11
          Fillet1 Fillet2 Fillet3 Combine1 Extrude12 Extrude13 Extrude14
          CapturePosition1 CapturePosition2 CapturePosition6 CapturePosition7
          CapturePosition8 CapturePosition9 CapturePosition10 CapturePosition11
          CapturePosition12 CapturePosition13)
set(gone_joint CapturePosition3 CapturePosition4 CapturePosition5)
set(seen "")
string(JSON features LENGTH "${out}" import features)
math(EXPR last "${features} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" import features ${i} name)
  string(JSON outcome GET "${out}" import features ${i} outcome)
  string(JSON notes GET "${out}" import features ${i} notes)
  if(name IN_LIST gone_joint)
    if(NOT outcome STREQUAL "unmapped" OR NOT notes MATCHES "a joint the file does not have")
      fail("${name} came in ${outcome}, not named for the joint the file does not have: ${notes}")
    endif()
    list(APPEND seen "${name}")
    continue()
  endif()
  if(NOT outcome STREQUAL "parametric" AND NOT outcome STREQUAL "partial")
    fail("${name} came in ${outcome}: ${notes}")
  endif()
  if(name IN_LIST built)
    list(APPEND seen "${name}")
  endif()
  # The part's sketch and the second cut's follow the faces and edges they
  # project (mitcad#5634).
  if(name STREQUAL "Sketch9" OR name STREQUAL "Sketch10")
    if(notes MATCHES "a link to geometry")
      fail("${name} keeps a link to geometry fixed: ${notes}")
    endif()
    string(JSON ${name}_uid GET "${out}" import features ${i} features 0)
  endif()
  # The side board joins the mount's body.
  if(name STREQUAL "Extrude7" AND notes MATCHES "a new body")
    fail("Extrude7 made a body of its own: ${notes}")
  endif()
  # The root's Combine is built in the mount's component, the handle's
  # body linked as its tool.
  if(name STREQUAL "Combine1")
    if(NOT notes MATCHES "built in component [^,]+, not in the root component")
      fail("Combine1 does not say where it was built: ${notes}")
    endif()
    if(NOT notes MATCHES "a tool of it is a body of another component, linked there")
      fail("Combine1 does not link the handle's body: ${notes}")
    endif()
  endif()
endforeach()
list(LENGTH seen found)
list(LENGTH built wanted_built)
list(LENGTH gone_joint wanted_gone)
math(EXPR wanted "${wanted_built} + ${wanted_gone}")
if(NOT found EQUAL wanted)
  fail("of the features checked only ${seen} came in")
endif()

# Both revolute joints in, and the motion study keeps both joints' keys.
string(JSON joints LENGTH "${out}" import joints)
if(NOT joints EQUAL 2)
  fail("${joints} joints, expected 2")
endif()
math(EXPR last "${joints} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" import joints ${i} name)
  string(JSON outcome GET "${out}" import joints ${i} outcome)
  string(JSON feature GET "${out}" import joints ${i} feature)
  if(outcome STREQUAL "failed" OR feature STREQUAL "" OR feature STREQUAL "null")
    string(JSON notes GET "${out}" import joints ${i} notes)
    fail("joint ${name} did not come in: ${notes}")
  endif()
endforeach()
string(JSON notes GET "${out}" import notes)
if(notes MATCHES "the keys of joint")
  fail("the motion study lost a joint's keys: ${notes}")
endif()

# Every timeline feature computing; the only placeholders the three of the
# joint the file does not have.
string(JSON timeline LENGTH "${out}" document timeline features)
math(EXPR last "${timeline} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" document timeline features ${i} name)
  string(JSON type GET "${out}" document timeline features ${i} type)
  string(JSON state GET "${out}" document timeline features ${i} status)
  if(type STREQUAL "placeholder")
    if(NOT name IN_LIST gone_joint)
      fail("${name} is a placeholder")
    endif()
  elseif(NOT state STREQUAL "ok")
    fail("${name} (${type}) is ${state}")
  endif()
endforeach()

# Saved, it opens again with every feature computing.
execute_process(COMMAND "${CLI}" info "${WORK}/design.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0 OR out MATCHES "\\): error:")
  message(FATAL_ERROR "the saved design does not open with every feature computing (${status}):\n${out}\n${err}")
endif()

# The part between the boards and the second cut where the file's program
# puts them now (mitcad#5634). Sketch9 lies on the board's inner face, its
# x axis along -y of the mount's component: the board's bottom edge, which
# it projects, ends 177.35 mm from the middle now (sqrt(240^2 - 150^2) - 10;
# the file saved it 157.03 mm from it), and the part's corner p23 lies 15 mm
# from that end; Sketch10 lies on the part's side, 162.35 mm from the
# middle (y in the mount's coordinates). Each within 0.01 mm.
foreach(sketch Sketch9 Sketch10)
  if(NOT DEFINED ${sketch}_uid)
    message(FATAL_ERROR "${sketch} did not come in")
  endif()
  file(WRITE "${WORK}/${sketch}-query.json" "{\"query\": \"sketch\", \"uid\": \"${${sketch}_uid}\"}\n")
endforeach()
file(WRITE "${WORK}/no-steps.json" "[{\"comment\": \"The design as it opens.\"}]\n")
execute_process(COMMAND "${CLI}" run "${WORK}/no-steps.json" --open "${WORK}/design.mitcad"
                        --query "${WORK}/Sketch9-query.json" "${WORK}/Sketch9-answer.json"
                        --query "${WORK}/Sketch10-query.json" "${WORK}/Sketch10-answer.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the sketches' query failed (${status}):\n${out}\n${err}")
endif()

# within(<what> <value> <low> <high>): <value> lies from <low> to <high>
# (the expected value 0.01 mm either way; `if` compares them as reals).
function(within what value low high)
  if(NOT value MATCHES "^-?[0-9]" OR value LESS low OR value GREATER high)
    message(FATAL_ERROR "${what} is ${value}, not from ${low} to ${high}")
  endif()
endfunction()

# point_at(<answer> <id> <x> <y>): sets <x> and <y> to where the sketch's
# answer has point <id>.
function(point_at answer id x y)
  string(JSON count LENGTH "${answer}" entities)
  math(EXPR last "${count} - 1")
  foreach(k RANGE ${last})
    string(JSON entity GET "${answer}" entities ${k} id)
    if(entity STREQUAL id)
      string(JSON u GET "${answer}" entities ${k} at 0)
      string(JSON v GET "${answer}" entities ${k} at 1)
      set(${x} "${u}" PARENT_SCOPE)
      set(${y} "${v}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  message(FATAL_ERROR "no point ${id} in the sketch:\n${answer}")
endfunction()

# (Both sketches compute without warnings: the timeline check above.)
file(READ "${WORK}/Sketch9-answer.json" board)
# The board's bottom edge's end (the file's p3, projected) and the part's
# corner (p23) on that edge.
point_at("${board}" p3 end_u end_v)
within("Sketch9's projected end of the board's bottom edge (u)" "${end_u}" -177.3599345 -177.3399345)
within("Sketch9's projected end of the board's bottom edge (v)" "${end_v}" 47.99 48.01)
point_at("${board}" p23 corner_u corner_v)
within("the part's corner in Sketch9 (u)" "${corner_u}" -162.3599345 -162.3399345)
within("the part's corner in Sketch9 (v)" "${corner_v}" 47.99 48.01)

file(READ "${WORK}/Sketch10-answer.json" cut)
string(JSON side GET "${cut}" frame origin 1)
within("the second cut's sketch plane (y)" "${side}" 162.3399345 162.3599345)

message(STATUS "ok   the reported turning mount: three bodies, its features, captured positions and joints in")

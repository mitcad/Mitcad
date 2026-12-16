# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #1686's design (mitcad#5088, after mitcad#4893; never committed):
# the reporter's archive in `github-1686/` under MITCAD_MITCAD_REPORTED,
# found by its content id (the first 8 hex digits of its SHA-256), the `.sc`
# design in it by its own, unpacked into WORK and imported by mitcad-cli
# import-solidcraft. A format-91 design of four components placed where
# their origins meet: a board (Body1) with posts patterned along a path; a
# button (Body2) whose construction plane and sketch stand on the board's
# post; a cover plate (Body3) on a plane over the button's top, with walls
# running up to the board's side face, holes, mirrors, a chamfer and a cut
# whose profile is the whole face a sketch on the button's bottom projects
# (`linked_faces`); a second plate (Body4) on a root plane over the button's
# top, coincident with the cover plate, with a part that runs up to the
# cover plate's start face, keeping that body apart and joining its own.
# Checked:
# - read as format 91 with the newer-design warning (read up to 63), its
#   check passing: the four bodies, each valid by the kernel's checker; the
#   button's and the cover plate's boxes as the file saved them with its
#   chamfers;
# - none of the file's 35 features failed or unmapped (in 0.89.0 27 failed:
#   the picks on other components' bodies found no body, the whole-face
#   profile was not read);
# - the construction planes, the sketch and the extrudes that pick faces of
#   other components' bodies link them, with the Import Report's note: also
#   the second plate's extrude whose face, named after the cover plate's
#   extrude, lies where the second plate's own start face is (mitcad#5088:
#   taken there, the extrude would join nothing and make a fifth body);
# - every timeline feature computing, no placeholder; the design saved
#   opens again with every feature computing.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P solidcraft-stacked-components-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "solidcraft-stacked-components-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "ae6308d1") # the reporter's archive of the design
set(design_id "3c5368b4") # the .sc design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1686")
  message(STATUS "solidcraft stacked components reported: skipped (MITCAD_MITCAD_REPORTED/github-1686 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-1686/*.zip")
set(archive "")
foreach(candidate IN LISTS archives)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL archive_id)
    set(archive "${candidate}")
    break()
  endif()
endforeach()
if(archive STREQUAL "")
  message(STATUS "solidcraft stacked components reported: skipped (no archive ${archive_id} in ${reported}/github-1686)")
  return()
endif()

# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}/unpacked")
file(GLOB_RECURSE candidates LIST_DIRECTORIES false "${WORK}/unpacked/*.sc")
set(design "")
foreach(candidate IN LISTS candidates)
  file(SHA256 "${candidate}" sum)
  string(SUBSTRING "${sum}" 0 8 id)
  if(id STREQUAL design_id)
    set(design "${candidate}")
    break()
  endif()
endforeach()
if(design STREQUAL "")
  message(FATAL_ERROR "the archive ${archive_id} holds no design ${design_id}")
endif()

# The four bodies, each valid; the button's (Body2) and the cover plate's
# (Body3) boxes as the file saved them with the chamfers that pick their
# edges (`edge_refs`).
file(WRITE "${WORK}/expected.json" [=[
{
  "bbox_tolerance": 1e-3,
  "body_count": 4,
  "bodies": [
    {"name": "Body1"},
    {"name": "Body2", "bbox": {"min": [-37.8, -6, 6.4], "max": [-25.8, 6, 12.15]}},
    {"name": "Body3", "bbox": {"min": [-45, -15, -2.7], "max": [45, 15, 10.7]}},
    {"name": "Body4"}
  ],
  "valid": true
}
]=])

execute_process(COMMAND "${CLI}" import-solidcraft "${design}" --expected "${WORK}/expected.json"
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
string(JSON newer_format ERROR_VARIABLE no_newer GET "${out}" import newer format)
if(NOT no_newer STREQUAL "NOTFOUND" OR NOT newer_format EQUAL 91)
  fail("no newer-design warning of format 91: ${no_newer}")
endif()
string(JSON reads_up_to GET "${out}" import newer reads_up_to)
if(NOT reads_up_to EQUAL 63)
  fail("the warning says the import reads up to format ${reads_up_to}, expected 63")
endif()
string(JSON passed GET "${out}" import check passed)
if(NOT passed)
  fail("the check did not pass")
endif()

# The file's 35 features: none failed or unmapped. The ones that pick a
# face of another component's body link it, with the report's note.
set(cross Plane1 Plane2 Plane3 Plane4 Plane5 Sketch9 Extrude7 Extrude11)
string(JSON features LENGTH "${out}" import features)
if(NOT features EQUAL 35)
  fail("${features} features of the file, expected 35")
endif()
set(linked "")
math(EXPR last "${features} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" import features ${i} name)
  string(JSON outcome GET "${out}" import features ${i} outcome)
  string(JSON notes GET "${out}" import features ${i} notes)
  if(NOT outcome STREQUAL "parametric" AND NOT outcome STREQUAL "partial")
    fail("${name} came in ${outcome}: ${notes}")
  endif()
  if(name IN_LIST cross)
    if(NOT notes MATCHES "is on a body of another component, linked there")
      fail("${name} does not say that it links another component's body: ${notes}")
    endif()
    list(APPEND linked "${name}")
  endif()
  # The second plate's sketch is on the root's plane, linked (mitcad#5088).
  if(name STREQUAL "Sketch10"
     AND NOT notes MATCHES "construction plane, axis or point it uses is in another component, linked there")
    fail("Sketch10 does not say that it links the root's plane: ${notes}")
  endif()
  # The second plate's extrude up to the cover plate joins its own plate.
  if(name STREQUAL "Extrude11" AND notes MATCHES "has no body to join")
    fail("Extrude11 made a new body: ${notes}")
  endif()
endforeach()
list(LENGTH linked found)
list(LENGTH cross wanted)
if(NOT found EQUAL wanted)
  fail("the features that pick other components' faces: only ${linked} of ${cross}")
endif()

# Every timeline feature computing, no placeholder.
string(JSON timeline LENGTH "${out}" document timeline features)
math(EXPR last "${timeline} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" document timeline features ${i} name)
  string(JSON type GET "${out}" document timeline features ${i} type)
  string(JSON state GET "${out}" document timeline features ${i} status)
  if(NOT state STREQUAL "ok" OR type STREQUAL "placeholder")
    fail("${name} (${type}) is ${state}")
  endif()
endforeach()

# Saved, it opens again with every feature computing.
execute_process(COMMAND "${CLI}" info "${WORK}/design.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0 OR out MATCHES "\\): error:")
  message(FATAL_ERROR "the saved design does not open with every feature computing (${status}):\n${out}\n${err}")
endif()

message(STATUS "ok   the reported stacked components: four bodies, no feature failed, other components' faces linked")

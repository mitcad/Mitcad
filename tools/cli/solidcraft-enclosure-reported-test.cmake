# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #926's enclosure (mitcad#3220, after mitcad#2875; never
# committed): the reporter's archive in `github-926/` under
# MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits
# of its SHA-256), the `.sc` design in it by its own, unpacked into WORK
# and imported by mitcad-cli import-solidcraft. A format-74 design of two
# bodies, an enclosure (Base) and its lid (Lid), made of box and cylinder
# cuts and joins naming the body each changes, four patterns of vent cuts
# (each box on a hidden plane of its own), fillets, chamfers, two holes and
# a text engraved 0.6 into the lid. Checked:
# - read as format 74 with the newer-design warning (format 74, read up to
#   63), its check passing: two bodies, each valid by the kernel's
#   checker, with the volume and box MitCad builds (within 1e-4: about
#   1.4 mm3 on the lid, where the engraving takes about 112 mm3 and the
#   letters' counters would put back about 18) and within 0.1 % of the
#   file's own result (the volumes of its stored preview meshes, 25452.5
#   and 14411.1 mm3);
# - none of the file's 60 features failed or unmapped; the four vent
#   patterns, the engraving's extrude and the lid's root fillet (whose
#   edges the file names after a post's side flush with a wider shank's,
#   picked where they were before an edit) parametric or with notes only;
# - the text sketch with all its 252 outline curves, the text itself named
#   as left out;
# - every timeline feature computing, no placeholder; the design saved
#   opens again with every feature computing.
# Skipped when the folder or the archive is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P solidcraft-enclosure-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "solidcraft-enclosure-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(archive_id "6e23d5ec") # the reporter's archive
set(design_id "1cf455a3") # the .sc design in it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-926")
  message(STATUS "solidcraft enclosure reported: skipped (MITCAD_MITCAD_REPORTED/github-926 is not there)")
  return()
endif()
file(GLOB archives LIST_DIRECTORIES false "${reported}/github-926/*.zip")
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
  message(STATUS "solidcraft enclosure reported: skipped (no archive ${archive_id} in ${reported}/github-926)")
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

# The bodies as MitCad builds them (mitcad#3220's import, checked against
# the file's stored preview meshes below).
file(WRITE "${WORK}/expected.json" [=[
{
  "volume_tolerance": 1e-4,
  "bbox_tolerance": 1e-3,
  "body_count": 2,
  "bodies": [
    {"name": "Base", "volume_mm3": 25465.269819276094,
     "bbox": {"min": [-28, -84.25, 0], "max": [28, 15, 22.5]}},
    {"name": "Lid", "volume_mm3": 14410.502242149736,
     "bbox": {"min": [-28, -84.25, 8.1], "max": [28, 15, 25]}}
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

# Read as format 74 with the newer-design warning.
string(JSON format GET "${out}" import format)
if(NOT format EQUAL 74)
  fail("format ${format}, expected 74")
endif()
string(JSON newer_format ERROR_VARIABLE no_newer GET "${out}" import newer format)
if(NOT no_newer STREQUAL "NOTFOUND" OR NOT newer_format EQUAL 74)
  fail("no newer-design warning of format 74: ${no_newer}")
endif()
string(JSON reads_up_to GET "${out}" import newer reads_up_to)
if(NOT reads_up_to EQUAL 63)
  fail("the warning says the import reads up to format ${reads_up_to}, expected 63")
endif()
string(JSON passed GET "${out}" import check passed)
if(NOT passed)
  fail("the check did not pass")
endif()

# Within 0.1 % of the file's own result: the volumes of its stored
# preview meshes (whole mm3; a mesh's chords cut a little off the rounds).
foreach(pair "Base;25452" "Lid;14411")
  list(GET pair 0 name)
  list(GET pair 1 stored)
  string(JSON count LENGTH "${out}" import bodies)
  set(volume "")
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON body GET "${out}" import bodies ${i} name)
    if(body STREQUAL name)
      string(JSON volume GET "${out}" import bodies ${i} volume_mm3)
    endif()
  endforeach()
  if(volume STREQUAL "")
    fail("no body ${name}")
  endif()
  string(REGEX MATCH "^[0-9]+" whole "${volume}")
  math(EXPR off "${whole} - ${stored}")
  if(off LESS 0)
    math(EXPR off "0 - ${off}")
  endif()
  math(EXPR allowed "${stored} / 1000 + 1")
  if(off GREATER allowed)
    fail("${name}: volume ${volume} mm3, the file's result ${stored} (${off} apart, ${allowed} allowed)")
  endif()
endforeach()

# The file's 60 features: none failed or unmapped; the vent patterns, the
# engraving and the lid's root fillet came in.
string(JSON features LENGTH "${out}" import features)
if(NOT features EQUAL 60)
  fail("${features} features of the file, expected 60")
endif()
set(seen "")
math(EXPR last "${features} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" import features ${i} name)
  string(JSON outcome GET "${out}" import features ${i} outcome)
  if(NOT outcome STREQUAL "parametric" AND NOT outcome STREQUAL "partial")
    string(JSON notes GET "${out}" import features ${i} notes)
    fail("${name} came in ${outcome}: ${notes}")
  endif()
  if(name MATCHES "^(TopVents|BottomVents|SideVents|LidVents|LidEtching|PostRoots)$")
    list(APPEND seen "${name}")
  endif()
endforeach()
list(LENGTH seen found)
if(NOT found EQUAL 6)
  fail("the vent patterns, the engraving and the root fillet: only ${seen}")
endif()

# The text sketch: all 252 outline curves, the text named as left out.
string(JSON sketches LENGTH "${out}" import sketches)
if(NOT sketches EQUAL 1)
  fail("${sketches} sketches in the report, expected 1")
endif()
string(JSON curves GET "${out}" import sketches 0 curves)
if(NOT curves EQUAL 252)
  fail("the text sketch has ${curves} curves, expected 252")
endif()
string(JSON dropped GET "${out}" import sketches 0 dropped)
if(NOT dropped MATCHES "a text")
  fail("the text sketch does not name the text as left out: ${dropped}")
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

message(STATUS "ok   the reported enclosure: Base and Lid valid with their cutouts, vents and engraving, no feature failed")

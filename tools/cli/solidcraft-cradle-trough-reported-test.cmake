# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# GitHub #1531's design (mitcad#4447, a follow-up of mitcad#4414; never
# committed): SolidCraft's own test fixture `cradle-trough-fill-union.sc`
# in `github-1531/` under MITCAD_MITCAD_REPORTED, found by its content id
# (the first 8 hex digits of its SHA-256), imported by mitcad-cli
# import-solidcraft. A format-35 cradle: a base plate sketched with corner
# chamfers at 45 and 135 degrees, an end plate and two sides cut by a round
# trough, a plate on a side's face, and an extrude that fills the trough,
# picked by a rectangle's four lines that two upright lines cross.
# Checked: one body of SolidCraft's 310877.4893529924 mm3 (within
# 0.01 mm3); the four extrudes parametric without a note; the first
# sketch with nothing left out (its seven line angles are angles from the
# sketch's x axis); every timeline feature computing. Skipped when the
# folder or the file is not there.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P solidcraft-cradle-trough-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "solidcraft-cradle-trough-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(design_id "b471a4db") # SolidCraft's fixture as the report names it

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-1531")
  message(STATUS "solidcraft cradle trough reported: skipped (MITCAD_MITCAD_REPORTED/github-1531 is not there)")
  return()
endif()
file(GLOB candidates LIST_DIRECTORIES false "${reported}/github-1531/*")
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
  message(STATUS "solidcraft cradle trough reported: skipped (no file ${design_id} in ${reported}/github-1531)")
  return()
endif()

file(MAKE_DIRECTORY "${WORK}")

# The volume relative to 310877.49 mm3: 3e-8 is 0.0093 mm3.
file(WRITE "${WORK}/expected.json" [=[
{
  "volume_tolerance": 3e-8,
  "body_count": 1,
  "total": {"volume_mm3": 310877.4893529924}
}
]=])

execute_process(COMMAND "${CLI}" import-solidcraft "${design}" --expected "${WORK}/expected.json" --json
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the import or its check failed (${status}):\n${out}\n${err}")
endif()

# fail(<what>): the test fails with the output.
macro(fail what)
  message(FATAL_ERROR "${what}\n${out}")
endmacro()

string(JSON passed GET "${out}" import check passed)
if(NOT passed)
  fail("the check did not pass")
endif()

# The four extrudes parametric without a note.
string(JSON features LENGTH "${out}" import features)
set(extrudes 0)
math(EXPR last "${features} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" import features ${i} name)
  string(JSON kind GET "${out}" import features ${i} kind)
  string(JSON outcome GET "${out}" import features ${i} outcome)
  string(JSON notes LENGTH "${out}" import features ${i} notes)
  if(kind STREQUAL "extrude")
    if(NOT outcome STREQUAL "parametric" OR NOT notes EQUAL 0)
      fail("${name} came in ${outcome} with ${notes} notes")
    endif()
    math(EXPR extrudes "${extrudes} + 1")
  endif()
endforeach()
if(NOT extrudes EQUAL 4)
  fail("${extrudes} extrudes, expected 4")
endif()

# The first sketch with nothing left out.
string(JSON name GET "${out}" import sketches 0 name)
string(JSON dropped LENGTH "${out}" import sketches 0 dropped)
if(NOT name STREQUAL "Sketch1" OR NOT dropped EQUAL 0)
  fail("${name}: ${dropped} items left out, expected Sketch1 with none")
endif()

# Every timeline feature computing.
string(JSON timeline LENGTH "${out}" document timeline features)
math(EXPR last "${timeline} - 1")
foreach(i RANGE ${last})
  string(JSON name GET "${out}" document timeline features ${i} name)
  string(JSON state GET "${out}" document timeline features ${i} status)
  if(NOT state STREQUAL "ok")
    fail("${name} is ${state}")
  endif()
endforeach()

message(STATUS "ok   the reported cradle: 1 body of the file's volume, 4 extrudes parametric, the line angles read")

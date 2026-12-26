# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# The bent guide of GitHub #372 and #456 (mitcad#1930; never committed): an
# archive in `github-372/` under MITCAD_MITCAD_REPORTED, found by its content
# id (the first 8 hex digits of its SHA-256), unpacked into WORK. Its profile
# sketch lies on a plane of a local coordinate system whose attachment
# offset along x is minus the bend radius (a VarSet's BendRadius), and the
# ribs' sketch takes the same radius as a dimension. Skipped when the folder
# or the archive is not there.
#
# Three imports, all that need one: the document as it is (45 mm, saved into
# WORK), and with the bend radius set to 50 and to 15 mm by the import
# (mitcad-cli import-fcstd --set). The other radii are changes of the saved
# design in one opening (mitcad-cli run --open, "One opening for many cases"
# in docs/development.md): set_parameter, the document's report, the exports
# at that radius, and undo before the next one.
#
# At 50 mm the profile sketch's centre moves 5 mm further along -x with the
# ribs (the coordinate system's offset is the sketch's placement on its
# plane), and the body reaches 5 mm further along -x (within 0.01 mm: the
# ribs, which may reach furthest, start a degree into the bend). Both this
# import and the one at 45 mm report no warning and no skipped object
# (mitcad#1960).
#
# At every radius but 15 mm every feature (the Fillet on the ends too)
# rebuilds without a warning, and the body stays within its two pads' ends
# (y and x at most 2 mm past the axes' planes). Before OCCT port patch 1800
# the corner where the roundings of a pad's end meet was trimmed at 32 mm
# (mitcad#2009) by a curve three quarters of a turn the wrong way round: a
# valid body that reached 3.8 mm beyond the pad.
#
# At 30, 25, 24 and 20 mm (mitcad#2018) the body's volume lies on the line
# through the volumes at 32 and 45 mm within 0.1 mm3 (the swept tube and
# ribs grow in proportion to the radius; the roundings' corners are
# approximated within hundredths of a cubic millimetre). Below about 31 mm
# the corner where the rounding of the rib 1 degree from each end meets the
# flat's rim is set back past the rim's end: before OCCT port patch 1801 the
# Fillet gave an invalid shape there or a body left open, and from 23.5 to
# 24.5 mm the rounding of that rib's outer edge failed before patch 1802.
#
# At 24.5 and 25 mm the body's box also reaches no further along y than
# the guide's outside at the end on the y axis: the bend radius plus 3.7
# (the profile's reach out from the bend's axis; the body's largest y
# and smallest x are both radius + 3.7 at 30 and 45 mm, a fine
# triangulation's too), and 0.01 mm: the box is the trimmed faces'
# (mitcad#2020). Before, the corner plates' surfaces beyond their faces
# took it to y = 31.57 at 24.5 mm.
#
# At 24.5, 25 and 32 mm the body is exported as STL at deviations of 0.0005,
# 0.002, 0.01 and 0.05 mm with an angle of 10 degrees (mitcad#2018), and at
# the finest settings (0.002 mm with 5 degrees, 0.0005 and 0.002 mm with
# 2 degrees, mitcad#2022): every face meshes. Each export meshes a copy of
# the body without the triangles of the one before, so that the order does
# not matter. Before OCCT port patch 1803 the plate of the corner whose
# set-back walks over the inner rim's end could not be triangulated at
# 0.01 mm (25) or 0.05 mm (24.5), and before patch 1804 the other corners'
# plates at the finest settings ("a face could not be triangulated").
#
# The design's limit (mitcad#2038): each of the three ribs spans 4 degrees
# about the bend's axis, and the Fillet rounds the edges of a rib's inner
# sloped side (a cone from 1.905 to 1.27 mm inside the bend radius R) with
# 0.5 at both the rib's start and its end. The side is
# (R - 1.905) 2 sin(2 degrees) wide at its foot: below R = 16.23 mm the two
# roundings' contacts (0.5 each, the faces at right angles) reach across it,
# and below about 16.7 mm their ends on the face under its foot cross each
# other (the kernel reports the roundings intersecting at 16.6 mm and builds
# at 16.8 mm). The profile reaches 3.7 mm across the axis, the ribs 3.53 mm:
# far below that. So at 16.8 mm, given with its unit and as a plain number,
# everything still rebuilds; at 15 mm, by the import and by set_parameter,
# the Fillet is refused, its message saying in words why (the roundings
# reach into the face between them, which is narrower) with the edges and
# the face as places, no names or coordinates in the message.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P fcstd-bend-reported-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "fcstd-bend-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(reported "$ENV{MITCAD_MITCAD_REPORTED}")
if(reported STREQUAL "" OR NOT IS_DIRECTORY "${reported}/github-372")
  message(STATUS "fcstd bend reported: skipped (MITCAD_MITCAD_REPORTED/github-372 is not there)")
  return()
endif()

# The file under `folder` (a glob) whose content id is `id`, or "".
function(find_by_id folder pattern id result)
  file(GLOB_RECURSE candidates LIST_DIRECTORIES false "${folder}/${pattern}")
  set(${result} "" PARENT_SCOPE)
  foreach(candidate IN LISTS candidates)
    file(SHA256 "${candidate}" sum)
    string(SUBSTRING "${sum}" 0 8 found)
    if(found STREQUAL id)
      set(${result} "${candidate}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
endfunction()

find_by_id("${reported}/github-372" "*.zip" "ecf7139b" archive)
if(archive STREQUAL "")
  message(STATUS "fcstd bend reported: skipped (no archive ecf7139b in ${reported}/github-372)")
  return()
endif()
# Unpacked into WORK, so that nothing is written beside the reported files.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(ARCHIVE_EXTRACT INPUT "${archive}" DESTINATION "${WORK}")
file(GLOB_RECURSE documents LIST_DIRECTORIES false "${WORK}/*.FCStd" "${WORK}/*.fcstd")
list(LENGTH documents count)
if(NOT count EQUAL 1)
  message(FATAL_ERROR "the archive ecf7139b holds ${count} FreeCAD documents, not one")
endif()
list(GET documents 0 document)

# Imports the document (with `ARGN`: --set name=expression) into `out`:
# the import report and the document report as JSON.
function(import out)
  execute_process(COMMAND "${CLI}" import-fcstd "${document}" ${ARGN} --json
                  RESULT_VARIABLE status OUTPUT_VARIABLE json ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "the import ${ARGN} failed (${status}):\n${err}")
  endif()
  set(${out} "${json}" PARENT_SCOPE)
endfunction()

# The centre (x) of the profile sketch, the object `Sketch`, in an import's
# answer.
function(profile_x json out)
  string(JSON count LENGTH "${json}" import sketches)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON name GET "${json}" import sketches ${i} object)
    if(name STREQUAL "Sketch")
      string(JSON x ERROR_VARIABLE none GET "${json}" import sketches ${i} center 0)
      if(NOT none STREQUAL "NOTFOUND")
        message(FATAL_ERROR "the profile sketch has no centre: ${none}")
      endif()
      set(${out} "${x}" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  message(FATAL_ERROR "the profile sketch was not imported")
endfunction()

# An import without a warning and without skipped objects: the VarSet's
# values are parameters, the coordinate system is carried by the sketch on
# it (mitcad#1960).
function(nothing_skipped json what)
  string(JSON warnings LENGTH "${json}" import warnings)
  if(NOT warnings EQUAL 0)
    string(JSON first GET "${json}" import warnings 0)
    message(FATAL_ERROR "${what}: ${warnings} import warnings, the first: ${first}")
  endif()
  string(JSON count LENGTH "${json}" import items)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON outcome GET "${json}" import items ${i} outcome)
    if(outcome STREQUAL "skipped")
      string(JSON name GET "${json}" import items ${i} name)
      string(JSON note ERROR_VARIABLE none GET "${json}" import items ${i} note)
      message(FATAL_ERROR "${what}: ${name} is skipped (${note})")
    endif()
  endforeach()
endfunction()

# The functions from here on read a document's report: an import's
# `document`, or a query step's answer.

# A number of millimetres in nanometres, rounded towards zero (CMake
# compares integers only); a number with a negative exponent is below them.
function(nanometres text out what)
  if(text MATCHES "[eE]-")
    set(text "0")
  elseif(text MATCHES "[eE]")
    message(FATAL_ERROR "${what}: ${text} is out of range")
  endif()
  string(REGEX MATCH "^(-?)([0-9]*)\\.?([0-9]*)" match "${text}")
  # (Kept now: the REGEX REPLACE below sets the CMAKE_MATCH variables anew.)
  set(sign "${CMAKE_MATCH_1}")
  set(whole "${CMAKE_MATCH_2}")
  string(SUBSTRING "${CMAKE_MATCH_3}000000" 0 6 fraction)
  if(whole STREQUAL "")
    set(whole 0)
  endif()
  string(REGEX REPLACE "^0+([0-9])" "\\1" fraction "${fraction}")
  math(EXPR nm "${whole} * 1000000 + ${fraction}")
  if(sign STREQUAL "-")
    math(EXPR nm "-${nm}")
  endif()
  set(${out} "${nm}" PARENT_SCOPE)
endfunction()

# Whether |a - b - expected| is within `tolerance` nanometres.
function(near a b expected tolerance what)
  foreach(v a b expected)
    nanometres("${${v}}" ${v}_nm "${what}")
  endforeach()
  math(EXPR diff "${a_nm} - ${b_nm} - ${expected_nm}")
  if(diff LESS -${tolerance} OR diff GREATER ${tolerance})
    message(FATAL_ERROR "${what}: ${a} - ${b} is not ${expected}")
  endif()
endfunction()

# Every feature on the timeline rebuilt, the Fillet on the ends among them,
# each with its status ok: no error and no warning either (mitcad#2038:
# before OCCT port patch 1805 the Fillet warned at 45 mm, the document's own
# radius, that a corner reaches 0.02 mm out of the body; the timeline's
# error is empty for a warning, so that an error-only check passed).
function(rebuilt report what)
  set(names)
  string(JSON count LENGTH "${report}" timeline features)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" timeline features ${i} name)
    string(JSON status GET "${report}" timeline features ${i} status)
    if(NOT status STREQUAL "ok")
      string(JSON notices ERROR_VARIABLE none GET "${report}" timeline features ${i} notices)
      message(FATAL_ERROR "${what}: ${name} is ${status}: ${notices}")
    endif()
    list(APPEND names "${name}")
  endforeach()
  if(NOT "Fillet" IN_LIST names)
    message(FATAL_ERROR "${what}: the Fillet is not on the timeline (${names})")
  endif()
endfunction()

# Whether every body lies within the two pads' ends: its smallest y and
# its largest x at most 2 mm (and 0.01 mm) past the axes' planes.
function(within_pads report what)
  string(JSON count LENGTH "${report}" bodies)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON y GET "${report}" bodies ${i} bbox min 1)
    string(JSON x GET "${report}" bodies ${i} bbox max 0)
    nanometres("${y}" y_nm "${what}")
    nanometres("${x}" x_nm "${what}")
    if(y_nm LESS -2010000 OR x_nm GREATER 2010000)
      message(FATAL_ERROR "${what}: the body reaches beyond a pad's end (smallest y ${y}, largest x ${x})")
    endif()
  endforeach()
endfunction()

# The smallest x of the bodies.
function(reach report out)
  set(least "")
  string(JSON count LENGTH "${report}" bodies)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON x ERROR_VARIABLE none GET "${report}" bodies ${i} bbox min 0)
    if(none STREQUAL "NOTFOUND" AND (least STREQUAL "" OR x LESS least))
      set(least "${x}")
    endif()
  endforeach()
  set(${out} "${least}" PARENT_SCOPE)
endfunction()

# Whether every body's largest y is at most the guide's outside at the end
# on the y axis: the bend radius `radius` (mm) plus the profile's reach
# 3.7 from the bend's axis, and 0.01 mm (mitcad#2020: the box over the
# trimmed faces, not the corner plates' surfaces beyond them).
function(within_outer_rim report radius what)
  nanometres("${radius}" radius_nm "${what}")
  math(EXPR limit "${radius_nm} + 3710000")
  string(JSON count LENGTH "${report}" bodies)
  math(EXPR last "${count} - 1")
  foreach(i RANGE ${last})
    string(JSON y GET "${report}" bodies ${i} bbox max 1)
    nanometres("${y}" y_nm "${what}")
    if(y_nm GREATER limit)
      message(FATAL_ERROR "${what}: the body's box reaches y ${y}, past the guide's outside at ${radius} + 3.7")
    endif()
  endforeach()
endfunction()

# The volume of the one body, in millionths of a cubic millimetre.
function(volume_of report out what)
  string(JSON count LENGTH "${report}" bodies)
  if(NOT count EQUAL 1)
    message(FATAL_ERROR "${what}: ${count} bodies, not one")
  endif()
  string(JSON v GET "${report}" bodies 0 volume)
  nanometres("${v}" v_n "${what}")
  set(${out} "${v_n}" PARENT_SCOPE)
endfunction()

# The Fillet refused and every other feature ok, the Fillet's message in
# words: why, without names or points, with its places.
function(refused report what)
  string(JSON count LENGTH "${report}" timeline features)
  math(EXPR last "${count} - 1")
  set(found FALSE)
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" timeline features ${i} name)
    string(JSON status GET "${report}" timeline features ${i} status)
    if(NOT name STREQUAL "Fillet")
      if(NOT status STREQUAL "ok")
        message(FATAL_ERROR "${what}: ${name} is ${status}")
      endif()
      continue()
    endif()
    set(found TRUE)
    if(NOT status STREQUAL "error")
      message(FATAL_ERROR "${what}: the Fillet is ${status}, not refused")
    endif()
    string(JSON message GET "${report}" timeline features ${i} notices 0 message)
    string(JSON places LENGTH "${report}" timeline features ${i} notices 0 places)
    if(NOT message MATCHES "the roundings of two edges reach 0.5 and 0.5 mm into the face between them, which is only 0.9[0-9]* mm wide there: the face would vanish under them")
      message(FATAL_ERROR "${what}: the message does not say why in words: ${message}")
    endif()
    if(message MATCHES "[EVF][0-9]*[{:]|r\\{|\\[-?[0-9]")
      message(FATAL_ERROR "${what}: the message names faces, edges or points: ${message}")
    endif()
    if(places LESS 3)
      message(FATAL_ERROR "${what}: ${places} places, not the two edges and the face")
    endif()
  endforeach()
  if(NOT found)
    message(FATAL_ERROR "${what}: no Fillet on the timeline")
  endif()
endfunction()

# The three imports.
import(at45 --save "${WORK}/bend-45.mitcad")
import(at50 --set "BendRadius=50 mm")
import(at15 --set "BendRadius=15 mm")
foreach(radius 45 50 15)
  string(JSON import_${radius} GET "${at${radius}}" document)
endforeach()
foreach(radius 45 50)
  nothing_skipped("${at${radius}}" "the import at ${radius} mm")
  rebuilt("${import_${radius}}" "the import at ${radius} mm")
  within_pads("${import_${radius}}" "the import at ${radius} mm")
endforeach()
refused("${import_15}" "the import at 15 mm")

# The profile follows the radius, 5 mm further along -x, and so does the
# bend.
profile_x("${at45}" x_45)
profile_x("${at50}" x_50)
near("${x_50}" "${x_45}" "-5" 1000 "the profile sketch's centre")
reach("${import_45}" min_45)
reach("${import_50}" min_50)
near("${min_50}" "${min_45}" "-5" 10000 "the body's smallest x")

# The changes made in one opening of the design at 45 mm: each one's name
# here and the value set_parameter takes, as JSON. A script's steps and what
# each does (for a step that fails) are collected side by side.
set(changes 32 30 25 24.5 24 20 limit_unit limit_plain below)
set(values "\"32 mm\"" "\"30 mm\"" "\"25 mm\"" "\"24.5 mm\"" "\"24 mm\"" "\"20 mm\"" "\"16.8 mm\"" 16.8 15)
set(meshed 24.5 25 32)
# The STL exports' deviations (mm) and angles (degrees), and the angles in
# radians, as the export command takes them.
set(settings 0.0005:10 0.002:10 0.01:10 0.05:10 0.002:5 0.0005:2 0.002:2)
set(radians_10 0.17453292519943295)
set(radians_5 0.08726646259971647)
set(radians_2 0.03490658503988659)

set(script "")
set(steps)
function(step what json)
  if(NOT script STREQUAL "")
    string(APPEND script ",\n ")
  endif()
  set(script "${script}${json}" PARENT_SCOPE)
  set(steps ${steps} "${what}" PARENT_SCOPE)
endfunction()

foreach(change value IN ZIP_LISTS changes values)
  set(what_${change} "set_parameter BendRadius ${value}")
  step("${what_${change}}" "{\"cmd\": \"set_parameter\", \"name\": \"BendRadius\", \"value\": ${value}}")
  list(LENGTH steps report_step_${change})
  step("${what_${change}}: the report" "{\"query\": {\"query\": \"report\"}}")
  if(change IN_LIST meshed)
    foreach(setting IN LISTS settings)
      string(REPLACE ":" ";" pair "${setting}")
      list(GET pair 0 deviation)
      list(GET pair 1 angle)
      step("the bend radius ${change} mm: the STL export at a deviation of ${deviation} mm and an angle of ${angle} degrees"
           "{\"cmd\": \"export\", \"path\": \"${WORK}/bend-${change}.stl\", \"refinement\": {\"deviation\": ${deviation}, \"angle\": ${radians_${angle}}}}")
    endforeach()
  endif()
  step("${what_${change}}: its undo" "{\"cmd\": \"undo\"}")
endforeach()
list(LENGTH steps last_report_step)
step("the report after the last undo" "{\"query\": {\"query\": \"report\"}}")

file(WRITE "${WORK}/changes.json" "[${script}]\n")
execute_process(COMMAND "${CLI}" run "${WORK}/changes.json" --open "${WORK}/bend-45.mitcad"
                        --answers "${WORK}/answers.json" --json --timings
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  # The failing step in words: "steps[17]: ..." of the error.
  set(what "the changes in one opening")
  if(err MATCHES "steps\\[([0-9]+)\\]: ")
    list(GET steps ${CMAKE_MATCH_1} what)
  endif()
  message(FATAL_ERROR "${what} fails (${status}):\n${err}")
endif()
message(STATUS "the steps' times in the one opening:\n${err}")
file(READ "${WORK}/answers.json" answers)
foreach(change IN LISTS changes)
  string(JSON report_${change} GET "${answers}" ${report_step_${change}})
endforeach()
string(JSON report_last GET "${answers}" ${last_report_step})

# Every feature rebuilds and the body stays within the pads' ends at every
# radius down to 16.8 mm; below the limit the Fillet is refused.
foreach(change 32 30 25 24.5 24 20 limit_unit limit_plain)
  rebuilt("${report_${change}}" "${what_${change}}")
  within_pads("${report_${change}}" "${what_${change}}")
endforeach()
refused("${report_below}" "${what_below}")

within_outer_rim("${report_24.5}" 24.5 "the bend radius 24.5 mm")
within_outer_rim("${report_25}" 25 "the bend radius 25 mm")

# The volume at each lower radius lies on the line through the volumes at
# 32 and 45 mm (the document's own radius), within 0.1 mm3 (mitcad#2018).
# (Not at 24.5 mm: the line's arithmetic is in whole millimetres.)
volume_of("${report_32}" v32 "the bend radius 32 mm")
volume_of("${import_45}" v45 "the bend radius 45 mm")
foreach(radius 30 25 24 20)
  volume_of("${report_${radius}}" v "the bend radius ${radius} mm")
  math(EXPR expected "${v32} + (${v45} - ${v32}) * (${radius} - 32) / 13")
  math(EXPR diff "${v} - ${expected}")
  if(diff LESS -100000 OR diff GREATER 100000)
    message(FATAL_ERROR "the bend radius ${radius} mm: the volume is ${diff} millionths of a mm3 off the line through 32 and 45 mm")
  endif()
endforeach()

# Each change was taken back before the next: after the last undo the
# design is the one at 45 mm again (its volume within 0.001 mm3).
rebuilt("${report_last}" "after the last undo")
volume_of("${report_last}" v_last "after the last undo")
math(EXPR diff "${v_last} - ${v45}")
if(diff LESS -1000 OR diff GREATER 1000)
  message(FATAL_ERROR "after the last undo the volume is ${diff} millionths of a mm3 off the import's at 45 mm")
endif()

# The same export from the command line, whose angle is in degrees.
execute_process(COMMAND "${CLI}" export "${WORK}/bend-45.mitcad" "${WORK}/bend-45.stl"
                        --deviation 0.01 --angle 10
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "mitcad-cli export at a deviation of 0.01 mm and an angle of 10 degrees fails (${status}):\n${err}")
endif()

message(STATUS "ok  the bend follows its radius: the profile and the body move 5 mm, every feature rebuilds without a warning at 16.8 (with a unit and without), 20, 24, 24.5, 25, 30, 32, 45 and 50 mm, nothing skipped, the body within its pads and its volume on the line, its box within the guide at 24.5 and 25 mm, its faces meshed at 24.5, 25 and 32 mm down to the finest settings; at 15 mm the Fillet is refused in words, by the import and by set_parameter")

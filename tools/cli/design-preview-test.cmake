# SPDX-License-Identifier: MIT
# mitcad-cli's saves store a design preview (mitcad#5009, GitHub #1661): a
# script's design saved with run --save has `preview` with `format` png and
# a width and height of at most 256 pixels, which mitcad-thumbnailer writes
# as a PNG; convert adds one to a file that has none (a version 1 file) and
# keeps the one a file has (the application's picture, here a 1 x 1 PNG put
# in its place); a design with no body to draw is saved without one, with a
# warning on stderr.
#
# cmake -DCLI=<mitcad-cli> -DSCRIPT=<script.json with a body> -DOLD=<file.mitcad without a preview>
#       -DWORK=<folder> [-DTHUMBNAILER=<mitcad-thumbnailer>] -P design-preview-test.cmake

foreach(var CLI SCRIPT OLD WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "design-preview-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

function(cli)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  endif()
  set(out "${out}" PARENT_SCOPE)
  set(err "${err}" PARENT_SCOPE)
endfunction()

# The file's preview: format png, width and height 1 to 256, PNG data in
# base64; its fields in `<prefix>_width`, `<prefix>_height`, `<prefix>_data`.
function(check_preview file prefix)
  file(READ "${file}" text)
  string(JSON format ERROR_VARIABLE missing GET "${text}" preview format)
  if(missing)
    message(FATAL_ERROR "${file} has no preview: ${missing}")
  endif()
  if(NOT format STREQUAL "png")
    message(FATAL_ERROR "${file}'s preview has the format ${format}, not png")
  endif()
  string(JSON width GET "${text}" preview width)
  string(JSON height GET "${text}" preview height)
  if(width LESS 1 OR width GREATER 256 OR height LESS 1 OR height GREATER 256)
    message(FATAL_ERROR "${file}'s preview is ${width} x ${height} pixels, not 1 to 256 a side")
  endif()
  string(JSON data GET "${text}" preview data)
  if(NOT data MATCHES "^iVBORw0KGgo")
    message(FATAL_ERROR "${file}'s preview data is no PNG")
  endif()
  set(${prefix}_width "${width}" PARENT_SCOPE)
  set(${prefix}_height "${height}" PARENT_SCOPE)
  set(${prefix}_data "${data}" PARENT_SCOPE)
endfunction()

function(check_no_preview file)
  file(READ "${file}" text)
  string(JSON format ERROR_VARIABLE missing GET "${text}" preview)
  if(NOT missing)
    message(FATAL_ERROR "${file} has a preview, expected none")
  endif()
endfunction()

# A script's design, saved: a preview drawn.
set(saved "${WORK}/script.mitcad")
cli(run "${SCRIPT}" --save "${saved}")
if(err MATCHES "without a preview")
  message(FATAL_ERROR "run --save warned of a missing preview:\n${err}")
endif()
check_preview("${saved}" run)
message(STATUS "run --save: a ${run_width} x ${run_height} preview")

# The thumbnailer gives the file manager a PNG of it.
if(DEFINED THUMBNAILER AND NOT THUMBNAILER STREQUAL "")
  set(thumbnail "${WORK}/thumbnail.png")
  execute_process(COMMAND "${THUMBNAILER}" "${saved}" "${thumbnail}" 256
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(NOT status EQUAL 0 OR NOT EXISTS "${thumbnail}")
    message(FATAL_ERROR "mitcad-thumbnailer gave no thumbnail (${status}):\n${out}${err}")
  endif()
  file(READ "${thumbnail}" signature LIMIT 8 HEX)
  if(NOT signature STREQUAL "89504e470d0a1a0a")
    message(FATAL_ERROR "mitcad-thumbnailer's thumbnail is no PNG: ${signature}")
  endif()
endif()

# A file without a preview, converted: one drawn.
check_no_preview("${OLD}")
set(converted "${WORK}/converted.mitcad")
cli(convert "${OLD}" "${converted}")
check_preview("${converted}" converted)

# A file with a preview (the application's): convert and run --open --save
# keep it.
set(one_pixel "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
file(READ "${saved}" text)
string(JSON text SET "${text}" preview "{\"format\": \"png\", \"width\": 1, \"height\": 1, \"data\": \"${one_pixel}\"}")
set(app "${WORK}/app.mitcad")
file(WRITE "${app}" "${text}")
set(kept "${WORK}/kept.mitcad")
cli(convert "${app}" "${kept}")
check_preview("${kept}" kept)
if(NOT kept_data STREQUAL one_pixel OR NOT kept_width EQUAL 1 OR NOT kept_height EQUAL 1)
  message(FATAL_ERROR "convert replaced the preview the file had (${kept_width} x ${kept_height})")
endif()
set(empty_script "${WORK}/empty.json")
file(WRITE "${empty_script}" "[{\"comment\": \"Nothing changed.\"}]\n")
set(reopened "${WORK}/reopened.mitcad")
cli(run "${empty_script}" --open "${app}" --save "${reopened}")
check_preview("${reopened}" reopened)
if(NOT reopened_data STREQUAL one_pixel)
  message(FATAL_ERROR "run --open --save replaced the preview the file had")
endif()

# No body to draw: saved without a preview, with one warning line.
set(sketch_script "${WORK}/sketch.json")
file(WRITE "${sketch_script}" "[{\"cmd\": \"sketch.create\"}]\n")
set(no_bodies "${WORK}/no-bodies.mitcad")
cli(run "${sketch_script}" --save "${no_bodies}")
check_no_preview("${no_bodies}")
string(REGEX MATCHALL "warning: [^\n]*saved without a preview: the design shows no bodies to draw" lines "${err}")
list(LENGTH lines count)
if(NOT count EQUAL 1)
  message(FATAL_ERROR "no one warning of the preview left out:\n${err}")
endif()

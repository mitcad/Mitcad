# SPDX-License-Identifier: MIT
# Design files of version 3 (P12a) through mitcad-cli: a project's store
# keeps each base feature's B-rep data once, the version 3 file opens with
# the same bodies as the single file it was converted from, and converted
# back it is the same file.
#
# cmake -DCLI=<mitcad-cli> -DSOURCE=<file.mitcad with base features>
#       -DWORK=<folder> -P project-test.cmake

foreach(var CLI SOURCE WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "project-test.cmake needs -D${var}=...")
  endif()
endforeach()

function(cli expect)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(expect STREQUAL "ok" AND NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  elseif(expect STREQUAL "fail" AND status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} should fail:\n${out}${err}")
  endif()
  set(out "${out}${err}" PARENT_SCOPE)
endfunction()

function(brep_files result)
  file(GLOB_RECURSE files "${WORK}/project/.mitcad/brep/*")
  list(LENGTH files count)
  set(${result} ${count} PARENT_SCOPE)
endfunction()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

cli(ok project init "${WORK}/project" --no-history)
foreach(name .mitcad/project.json .gitattributes .gitignore)
  if(NOT EXISTS "${WORK}/project/${name}")
    message(FATAL_ERROR "project init did not write ${name}: ${out}")
  endif()
endforeach()

# Into the project: version 3, the data in the store.
set(v3 "${WORK}/project/parts/part.mitcad")
cli(ok convert "${SOURCE}" "${v3}" --format v3)
if(NOT out MATCHES "\\(version 3,")
  message(FATAL_ERROR "convert --format v3 did not write version 3: ${out}")
endif()
file(READ "${v3}" text)
# Every B-rep object refers to the store (sha256) and has no inline data.
# Only the "brep" objects count: other inline data stays in the file, such
# as the design preview's PNG that the command line tool's saves draw
# (mitcad#5009), which made a check of the whole text fail (mitcad#5087).
string(REGEX MATCHALL "\"brep\": {[^}]*}" breps "${text}")
list(LENGTH breps brep_count)
if(brep_count EQUAL 0)
  message(FATAL_ERROR "the version 3 file has no B-rep data:\n${text}")
endif()
foreach(brep IN LISTS breps)
  if(NOT brep MATCHES "\"sha256\": \"[0-9a-f]+\"" OR brep MATCHES "\"data\":")
    message(FATAL_ERROR "the version 3 file does not refer to its B-rep data:\n${brep}")
  endif()
endforeach()
# The single file's preview stays in the version 3 file, inline, for file
# managers' thumbnailers.
file(READ "${SOURCE}" source_text)
string(JSON source_preview ERROR_VARIABLE no_source_preview GET "${source_text}" preview data)
if(NOT no_source_preview)
  string(JSON v3_preview ERROR_VARIABLE no_v3_preview GET "${text}" preview data)
  if(no_v3_preview OR NOT v3_preview STREQUAL source_preview)
    message(FATAL_ERROR "the version 3 file does not keep the single file's preview")
  endif()
endif()
brep_files(stored)
if(stored EQUAL 0)
  message(FATAL_ERROR "no B-rep files in the project's store")
endif()

# Saved again (auto, in the project) as another file: no new B-rep file.
cli(ok convert "${v3}" "${WORK}/project/copy.mitcad")
brep_files(again)
if(NOT again EQUAL stored)
  message(FATAL_ERROR "the same B-rep data was stored again: ${stored} files, then ${again}")
endif()

# The same bodies (volumes, areas, faces) as the single file.
cli(ok info "${SOURCE}")
set(single_report "${out}")
cli(ok info "${v3}")
if(NOT out STREQUAL single_report)
  message(FATAL_ERROR "the version 3 file opens differently:\n${out}\nthe single file:\n${single_report}")
endif()

# What is hidden is the design's (mitcad#7679): a copy of the project
# without .mitcad/local, as a clone has it, shows the same. What is isolated
# stays with the user.
file(WRITE "${WORK}/hide.json" "[
  {\"cmd\": \"set_view_show\", \"sketches\": false},
  {\"cmd\": \"set_folder_visible\", \"folder\": \"construction\", \"visible\": false},
  {\"cmd\": \"set_isolation\", \"items\": [{\"body\": \"F2.b0\"}]}
]\n")
file(WRITE "${WORK}/hidden.json" "[
  {\"expect\": {\"query\": {\"query\": \"document\"}, \"result\": {\"display\": {
    \"show\": {\"sketches\": false}, \"folders\": {\"C0\": {\"construction\": false}}}}}}
]\n")
set(hidden "parts/hidden.mitcad")
cli(ok run "${WORK}/hide.json" --open "${v3}" --save "${WORK}/project/${hidden}")
set(local "${WORK}/project/.mitcad/local/display/${hidden}.json")
if(NOT EXISTS "${local}")
  message(FATAL_ERROR "what is isolated is not kept in .mitcad/local")
endif()
file(READ "${local}" local_text)
file(READ "${WORK}/project/${hidden}" hidden_text)
if(NOT local_text MATCHES "\"isolated\"" OR local_text MATCHES "\"folders\"" OR hidden_text MATCHES "\"isolated\"")
  message(FATAL_ERROR "Isolate alone belongs in .mitcad/local:\n${local_text}")
endif()
file(COPY "${WORK}/project/" DESTINATION "${WORK}/cloned" REGEX "/\\.mitcad/local$" EXCLUDE)
if(EXISTS "${WORK}/cloned/.mitcad/local")
  message(FATAL_ERROR "the copy has the user's own state")
endif()
foreach(folder project cloned)
  cli(ok run "${WORK}/hidden.json" --open "${WORK}/${folder}/${hidden}")
endforeach()

# Back to one file (v2), outside the project: the same file.
cli(ok convert "${v3}" "${WORK}/single.mitcad" --format v2)
file(READ "${WORK}/single.mitcad" back_text)
if(NOT back_text STREQUAL source_text)
  message(FATAL_ERROR "v2 -> v3 -> v2 changed the file")
endif()

# Version 3 needs a project.
cli(fail convert "${v3}" "${WORK}/outside.mitcad" --format v3)
if(NOT out MATCHES "is not in a MitCad project")
  message(FATAL_ERROR "convert --format v3 outside a project: ${out}")
endif()

# Missing data: the file opens, its base features fail with a message.
file(GLOB_RECURSE files "${WORK}/project/.mitcad/brep/*")
list(GET files 0 first)
file(REMOVE "${first}")
cli(ok info "${v3}")
if(NOT out MATCHES "is missing from the project store \\(\\.mitcad/brep\\)")
  message(FATAL_ERROR "a missing B-rep file is not reported:\n${out}")
endif()
message(STATUS "design files of version 3: ${stored} B-rep files, same bodies, same file back")

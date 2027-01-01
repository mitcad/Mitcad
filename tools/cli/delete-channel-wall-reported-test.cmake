# SPDX-License-Identifier: MIT
# Delete Face of a wall of a closed channel on the reported design
# (mitcad#4226), a design of MITCAD_F3D_CORPUS or MITCAD_F3D_BACKUP (never
# committed) found by its content id and size, as its row in f3d-designs/.
#
# 1. mitcad-cli import-f3d writes the stored bodies of every item's state
#    into WORK/dump and replays nothing (MITCAD_IMPORT_DRESSUPS_STATES).
# 2. `test_geometry_loft_shell delete_channel_wall --reported WORK/dump`
#    finds the two deletes among them and makes each on the file's body
#    before it (geometry/tests/test_delete_channel_wall.cpp).
#
# The case is made at each run: a stored one had gone missing, and its test
# passed without it. So where the folders are there and the design is not,
# this test fails; it is skipped only without any folder.
#
# cmake -DCLI=<mitcad-cli> -DTEST=<test_geometry_loft_shell> -DWORK=<folder>
#       -P delete-channel-wall-reported-test.cmake

cmake_minimum_required(VERSION 3.24)
foreach(var CLI TEST WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "delete-channel-wall-reported-test.cmake needs -D${var}=...")
  endif()
endforeach()
include("${CMAKE_CURRENT_LIST_DIR}/f3d-design-rows.cmake")

set(label "delete channel wall reported")
set(design_id "ebd77010")
set(bytes 553380)
# The timeline's items (#0 is an occurrence).
set(last_item 52)

f3d_design_folders(folders)
if(NOT folders)
  message("${label}: skipped (MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP name no folder)")
  return()
endif()
f3d_design_files_find(FOLDERS ${folders} WANTED "${design_id}:${bytes}")
if(NOT f3d_found)
  message(FATAL_ERROR "${label}: FAIL: no design ${design_id} (${bytes} bytes) in the folders of MITCAD_F3D_CORPUS "
                      "and MITCAD_F3D_BACKUP: the reported deletes are not tested")
endif()

# A fresh dump each run: the test reads every body in it.
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
set(items "")
foreach(item RANGE 1 ${last_item})
  list(APPEND items ${item})
endforeach()
list(JOIN items "," items)
execute_process(COMMAND "${CMAKE_COMMAND}" -E env "MITCAD_IMPORT_DRESSUPS=${WORK}/dump"
                        "MITCAD_IMPORT_DRESSUPS_ITEMS=${items}" MITCAD_IMPORT_DRESSUPS_STATES=1
                        "${CLI}" import-f3d "${f3d_found_path_${design_id}}" --no-references --no-compare
                        --report "${WORK}/report.json"
  RESULT_VARIABLE code OUTPUT_VARIABLE out ERROR_VARIABLE err)
string(REGEX MATCHALL "import: item [0-9]+: [^\n]*" written "${err}")
list(JOIN written "\n" written)
if(NOT code EQUAL 0 OR NOT IS_DIRECTORY "${WORK}/dump")
  message(FATAL_ERROR "${label}: FAIL: the import wrote no stored bodies (exit ${code}):\n${written}")
endif()

execute_process(COMMAND "${TEST}" delete_channel_wall --reported "${WORK}/dump"
  RESULT_VARIABLE code OUTPUT_VARIABLE deletes ERROR_VARIABLE deletes)
message("${label}: the deletes exited with ${code}:\n${deletes}")
if(NOT code EQUAL 0)
  message(FATAL_ERROR "${label}: FAIL: a reported delete is not the file's (the bodies in ${WORK}/dump); the import's "
                      "states:\n${written}")
endif()
message("${label}: ok")

# SPDX-License-Identifier: MIT
# A fillet weld round a pipe branch set so far to the side that it touches
# the main pipe's side, where the faces leave no corner for it (mitcad#7373):
# the bead stops before the flat place and goes on after it, and says so.
#
# cli.weld_offset_branch (tests/weld_offset_branch.json): the flat place
# inside a joint edge, on a small design; and a joint that is flat all along,
# refused in words.
add_test(NAME cli.weld_offset_branch
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/weld_offset_branch.json")
set_tests_properties(cli.weld_offset_branch PROPERTIES TIMEOUT 300)

# cli.weld_offset_branches_reported: MitCad Cloud report #2569's design, the
# archive under MITCAD_MITCAD_REPORTED in cloud-2569/
# (weld-offset-branches-reported-test.cmake; skipped without the design): a
# 3 mm fillet round each of its two branches, picked and found, previewed,
# added, saved and opened again, solid and cosmetic; the flat place lies at
# the joint edges' ends.
add_test(NAME cli.weld_offset_branches_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/weld-offset-branches-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/weld-offset-branches-reported-test.cmake")
set_tests_properties(cli.weld_offset_branches_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "weld offset branches reported: skipped" TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.weld_offset_branches_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()

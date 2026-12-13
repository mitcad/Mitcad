# SPDX-License-Identifier: MIT
# A closed shell of a split body whose face on the split plane is two faces
# on one plane, the split's face and a notch's floor (mitcad#4486): the
# faces are made one before the kernel's offset
# (tests/shell_split_notch_floor_on_plane.json).
add_test(NAME cli.shell_split_notch_floor_on_plane
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_split_notch_floor_on_plane.json")
set_tests_properties(cli.shell_split_notch_floor_on_plane PROPERTIES TIMEOUT 300)

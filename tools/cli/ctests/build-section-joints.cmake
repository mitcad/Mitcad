# SPDX-License-Identifier: MIT
# The corners of a frame along sketch lines follow the sketch its section is
# a region of (mitcad#6248, GitHub #1883) with the real kernel and no
# library: a hollow 40 x 30 section on a 500 x 350 rectangle, its width
# dimension set to 60, undone; the frame given another region, also one
# drawn after the frame. On a new design; all geometry synthetic.
add_test(NAME cli.build_section_joints
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_section_joints.json")

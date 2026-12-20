# SPDX-License-Identifier: MIT
# Profiles along sketch lines as one frame with the real kernel
# (mitcad#5579): a 500 x 300 mm rectangle and a stem across it get a member
# each, one component and one folded timeline group; one build_edit of the
# frame's component swaps every member to another source (the miters and
# the T's kept, the old source gone), undone in one step, and build_remove
# with set takes the frame whole. On build_line_frame.mitcad's synthetic
# profile and tube.
add_test(NAME cli.build_line_frame
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_line_frame.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_line_frame.mitcad")

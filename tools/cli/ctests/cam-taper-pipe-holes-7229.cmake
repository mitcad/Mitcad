# SPDX-License-Identifier: MIT
# The holes of a setup tapped with a cosmetic taper pipe thread on the
# geometry kernel (mitcad#7229): in a plate thicker and one thinner than the
# taper, copies by patterns, a countersunk and a blind one and a Thread
# feature's, found from the face to the bottom; Make Hole Operations' Spot
# and Drill of them (tests/cam_taper_pipe_holes.json).
add_test(NAME cli.cam_taper_pipe_holes
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/cam_taper_pipe_holes.json"
          --save "${CMAKE_CURRENT_BINARY_DIR}/cam-taper-pipe-holes.mitcad")
set_tests_properties(cli.cam_taper_pipe_holes PROPERTIES TIMEOUT 120)

# SPDX-License-Identifier: MIT
# Mount Component's First wall on a square tube with the real kernel
# (mitcad#4533): a bracket mounted with Tapped holes through the first
# wall of build_tube.mitcad's synthetic 50.8 x 50.8 x 3.175 tube gets its
# holes through the near wall only, the preview names the crossings it
# read along each hole's axis, and the mount edited with the same settings
# is not refused.
add_test(NAME cli.build_mount_first_wall
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_mount_first_wall.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_tube.mitcad")

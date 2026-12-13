# SPDX-License-Identifier: MIT
# Mount Component's First wall on the parts library's own square tube with
# the real kernel (mitcad#4533): build_hss_tube.mitcad holds the library's
# HSS 2x2x1/8 design (rounded corners, section and bore sketched and
# extruded), L = 700. A bracket mounted with Tapped holes through the first
# wall, as the panel does it (the mount, then the screws as an edit of
# their own), keeps its holes in the near wall only, and the mount edited
# with the same settings gives the same holes.
add_test(NAME cli.build_mount_first_wall_hss
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_mount_first_wall_hss.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_hss_tube.mitcad")

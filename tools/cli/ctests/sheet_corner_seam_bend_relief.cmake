# SPDX-License-Identifier: MIT
# The rules' corner relief after a Corner Seam whose bends were made by
# Bends (mitcad#3588, the Bend case of cli.sheet_corner_seam_fold_relief),
# with the real kernel: two wall faces placed on a face's edges at a corner
# and joined to it by Bends with tangent ports, the seam (Overlap with Extend
# Corner) trimming one Bend's bend, and the rules' Rectangular relief cut
# where it meets the other; the volumes and Flat Pattern areas with the
# relief, with the rules' flag off, a Tear, and either Bend with a relief of
# its own (tests/sheet_corner_seam_bend_relief.json).
add_test(NAME cli.sheet_corner_seam_bend_relief
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_corner_seam_bend_relief.json")
set_tests_properties(cli.sheet_corner_seam_bend_relief PROPERTIES TIMEOUT 180)

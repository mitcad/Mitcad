# SPDX-License-Identifier: MIT
# The rules' corner relief after a Corner Seam whose bends were made by
# Contour Flanges (mitcad#3588, the Contour Flange case of
# cli.sheet_corner_seam_fold_relief), with the real kernel: a Contour Flange
# of one line on each of two edges at a corner of a face, the later one
# cutting the rules' Rectangular relief where its bend meets the earlier
# one, the seam (Overlap with Extend Corner) trimming its wall at the same
# corner; the volumes and Flat Pattern areas with the relief, with the
# rules' flag off, a Tear, and either Contour Flange with a relief of its own
# (tests/sheet_corner_seam_contour_relief.json).
add_test(NAME cli.sheet_corner_seam_contour_relief
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_corner_seam_contour_relief.json")
set_tests_properties(cli.sheet_corner_seam_contour_relief PROPERTIES TIMEOUT 180)

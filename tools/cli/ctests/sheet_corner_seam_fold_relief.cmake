# SPDX-License-Identifier: MIT
# The rules' corner relief after a Corner Seam whose bends were not made by a
# Flange (mitcad#3577, the code of mitcad#3378), with the real kernel: a
# blank's two flaps folded up at a corner of its face, the seam (Overlap with
# Extend Corner) trimming one fold's bend, and the rules' Rectangular relief
# cut where that bend meets the other fold's bend; the volumes and Flat
# Pattern areas with the relief, with the rules' flag off and with a Tear
# (tests/sheet_corner_seam_fold_relief.json).
add_test(NAME cli.sheet_corner_seam_fold_relief
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_corner_seam_fold_relief.json")
set_tests_properties(cli.sheet_corner_seam_fold_relief PROPERTIES TIMEOUT 180)

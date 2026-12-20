# SPDX-License-Identifier: MIT
# A fillet weld round a round branch standing on a round pipe (mitcad#5720),
# with the real kernel (tests/weld_pipe_branch.json): found all round the
# seam, previewed and added, its sections laid on both curved faces and
# lofted, one valid bead touching the pipes without overlapping them, the
# seam's length and the bead's volume; recomputed, cosmetic, and refused in
# words where the main pipe ends 1 mm beyond the seam, under the toe.
add_test(NAME cli.weld_pipe_branch
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/weld_pipe_branch.json")
set_tests_properties(cli.weld_pipe_branch PROPERTIES TIMEOUT 300)

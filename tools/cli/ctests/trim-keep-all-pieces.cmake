# SPDX-License-Identifier: MIT
# Trim's Keep All Pieces on the real kernel (mitcad#8120, GitHub
# mitcad/Mitcad#2148): a round wall trimmed by a plane to its lower half,
# edited to All Pieces without a pick: both pieces in the same body with the
# whole area, also after the plane moves (tests/trim_keep_all_pieces.json).
add_test(NAME cli.trim_keep_all_pieces
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/trim_keep_all_pieces.json")
set_tests_properties(cli.trim_keep_all_pieces PROPERTIES TIMEOUT 60)

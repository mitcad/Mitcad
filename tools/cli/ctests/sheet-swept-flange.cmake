# SPDX-License-Identifier: MIT
# Swept Flange (mitcad#6670, GitHub #1785) with the real kernel against
# blanks and bodies worked out apart from the model: round the outside and
# the inside of an arc and along the reported stepped edge, each of its two
# radii and two K-factors varied on its own; cuts, a rounded and a bevelled
# corner on it through Unfold, Refold and edits, its Flat Pattern and its
# Drawing view alike; along a tangent chain of lines and an arc, and round
# sharp corners beside an arc and a spline (mitcad#6926).
foreach(kind IN ITEMS curved stepped chain corner)
  add_test(NAME cli.sheet_swept_flange_${kind}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_swept_flange_${kind}.json")
endforeach()
add_test(NAME cli.sheet_swept_flange_edits
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_swept_flange_edits.json")

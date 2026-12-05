# SPDX-License-Identifier: MIT
# A drag's release check reached on its own (mitcad#3473, the check of
# mitcad#3345): an arm on an as-built hinge whose axis is a point of a
# marker that slides along the arm. The preview of a quarter turn is
# accepted; the recompute in timeline order turns the arm about where the
# marker's point went, so the release is refused naming the hinge, with no
# undo step and nothing moved. A drag of the marker along the arm is kept in
# one undo step.
add_test(NAME cli.drag_release_refused
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drag_release_refused.json")

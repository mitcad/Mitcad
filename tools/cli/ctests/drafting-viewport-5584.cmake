# SPDX-License-Identifier: MIT
# The model space put on a sheet (mitcad#5584): a model space viewport made
# at 1:10 and changed to 1:5 through mitcad-cli, read back with
# drafting_view, drafting_viewport_fit and drafting_extents; one undo takes
# the scale back (tests/drafting_viewport_5584.json).
add_test(NAME cli.drafting_viewport_5584
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/drafting_viewport_5584.json")

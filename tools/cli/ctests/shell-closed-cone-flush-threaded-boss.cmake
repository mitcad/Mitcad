# SPDX-License-Identifier: MIT
# The stress corpus item S6733 whole (mitcad#4769, follow-up of mitcad#4663
# and its OCCT port patch): a cone 1000 tall with a boss flush with its top
# rim (a concave crease of 0.143 degrees), the boss chamfered 0.25 and
# threaded M1x0.25 (modelled), a separate small cylinder body, and the main
# body shelled 0.06 inside with no face removed: the shell builds without a
# warning, the cylinder is left as it was, and the wall is the body less its
# closed void (tests/shell_closed_cone_flush_threaded_boss.json).
add_test(NAME cli.shell_closed_cone_flush_threaded_boss
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_closed_cone_flush_threaded_boss.json")
set_tests_properties(cli.shell_closed_cone_flush_threaded_boss PROPERTIES TIMEOUT 600)

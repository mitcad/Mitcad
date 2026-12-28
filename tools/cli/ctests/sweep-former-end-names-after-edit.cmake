# SPDX-License-Identifier: MIT
# References to the ends of a sweep turned past its bend's axis by the names
# from before mitcad#7053, and then a rounded corner of the profile, which
# changes its region's key: once the sweep holds the new key, two
# extrusions, an axis and a point keep each their own end with the warning of
# a sketch change, and Auto Fix writes the ends' own names, also Auto Fix of
# the sweep (mitcad#7259; tests/sweep_former_end_names_after_edit.json).
add_test(NAME cli.sweep_former_end_names_after_edit
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sweep_former_end_names_after_edit.json")
set_tests_properties(cli.sweep_former_end_names_after_edit PROPERTIES TIMEOUT 100)

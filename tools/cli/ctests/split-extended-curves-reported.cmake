# SPDX-License-Identifier: MIT
# Extend Splitting Tool with open sketch curves (GitHub mitcad/Mitcad#1558,
# mitcad#4509), with the real kernel: a short line beside a cylinder splits
# it where the line carried on crosses it (and cuts nothing with Extend
# off), a line ending halfway into a plate splits it in two, an arc beside a
# plate is carried on along its circle and cuts a circular segment off, and
# Split Face splits a plate's top by a line beside it.
add_test(NAME cli.split_extended_curves_reported
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/split_extended_curves_reported.json")

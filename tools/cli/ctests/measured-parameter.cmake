# SPDX-License-Identifier: MIT
# Measured Parameter (mitcad#4708, GitHub mitcad/Mitcad#1590) with the real
# kernel: a block's 8 edges kept as one Total length in a reference
# parameter that a later Extrude's Distance uses, following the block's
# sketch; a feature before it refused the name; an area, a volume, an angle
# and the distance across two parallel faces; a pick gone fails the feature
# and keeps the last value.
add_test(NAME cli.measured_parameter
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measured_parameter.json")

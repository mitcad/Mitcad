# SPDX-License-Identifier: MIT
# Measure on round faces and edges stored as splines (mitcad#6252) with the
# real kernel (tests/measure_round_splines.json): the B-spline walls and
# rims of two holes in a sheet body's flange have their circle, the default
# Measurement kind Diameter, a Measured Parameter's diameter and their axis
# and centre distances.
add_test(NAME cli.measure_round_splines
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_round_splines.json")

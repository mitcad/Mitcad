# SPDX-License-Identifier: MIT
# No decision about a piece of a body in replace.cpp from the quick volume
# alone (mitcad#7198): reads the source.
add_test(NAME geometry.piece_volume_uses
  COMMAND "${CMAKE_COMMAND}" "-DSOURCE=${CMAKE_CURRENT_SOURCE_DIR}/src/replace.cpp"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/piece-volume-uses.cmake")

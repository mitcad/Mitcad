# SPDX-License-Identifier: MIT
# A sketch's joint separated again (mitcad#5551): two lines whose ends a
# Coincident merged are listed in the sketch query's joints;
# sketch.separate_point gives the second line an end of its own, undo joins
# them again, Split at Point at the joint separates it too, and a free end
# is refused in words.
add_test(NAME cli.sketch_separate_point
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sketch_separate_point.json")

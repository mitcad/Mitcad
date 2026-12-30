# SPDX-License-Identifier: MIT
# A cut on a body whose far parts hold it together (mitcad#7895): the bolt
# holes of a flanged tee's third flange, with the flanges of the run just
# above and below the size from which holes away from the tool sit out a cut,
# leave one valid body of the right volume; so does the cut of a wall
# between two plates that pillars still hold together.
target_sources(test_geometry_booleans PRIVATE tests/test_cut_flange_beside_pipe.cpp)
add_test(NAME geometry.cut_flange_beside_pipe COMMAND test_geometry_booleans cut_flange_beside_pipe)

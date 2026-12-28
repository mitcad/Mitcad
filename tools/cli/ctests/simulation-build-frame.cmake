# SPDX-License-Identifier: MIT
# A BUILD profile frame as beams (mitcad#4809): two synthetic square tubes of
# build_tube.mitcad placed in line by BUILD (a rigid joint) as a cantilever;
# the study lists the joint as rigid, and the deflection and the stress are
# those of Timoshenko's beam.
add_test(NAME cli.simulation_build_frame
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/opened-design/simulation_build_frame.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_tube.mitcad")

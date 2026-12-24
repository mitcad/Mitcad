# SPDX-License-Identifier: MIT
# A BUILD profile frame as beams against the same frame as solids
# (mitcad#4809, the verification case of mitcad#1335 section 16): two
# synthetic square tubes of build_tube.mitcad placed in line by BUILD (a
# rigid joint) as a cantilever; the beam model lists the joint as rigid and
# matches Timoshenko's beam; the solid model, bonded where the tubes meet and
# refined until its largest displacement settles, is within 1 % of the beams'
# deflection and 3 % of their stress.
add_test(NAME cli.simulation_build_frame
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/simulation_build_frame.json"
          --open "${CMAKE_CURRENT_SOURCE_DIR}/tests/build_tube.mitcad")

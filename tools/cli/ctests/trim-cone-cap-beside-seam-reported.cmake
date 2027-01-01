# SPDX-License-Identifier: MIT
# Trim Surface of a cone's cap by a smaller cap on the same cone whose
# closed edge starts beside the cone's seam line and crosses it partway
# along (mitcad#5417, GitHub mitcad/Mitcad#1743): the reporter's two sets
# and the small cap's cylinder turned to five more angles about its axis,
# each Trim ok, one face with two loops, the ring of 15.863 mm2 that the
# set with the edge starting on the seam line gives; Split Body of the same
# two faces (tool body and tool face) gives the ring and the cap in both
# sets, a tool beside the face and Split Face are refused
# (tests/trim_cone_cap_beside_seam_reported.json).
add_test(NAME cli.trim_cone_cap_beside_seam_reported
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/trim_cone_cap_beside_seam_reported.json")
set_tests_properties(cli.trim_cone_cap_beside_seam_reported PROPERTIES TIMEOUT 300)

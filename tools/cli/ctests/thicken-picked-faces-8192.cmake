# SPDX-License-Identifier: MIT
# Thicken of picked faces of a surface body (mitcad#8192, MitCad Cloud report
# #2818): the reported U sheet's middle face alone becomes one plate, then an
# end, both ends, two faces that share an edge, and the whole body
# (tests/thicken_picked_faces_8192.json).
add_test(NAME cli.thicken_picked_faces_8192
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/thicken_picked_faces_8192.json")

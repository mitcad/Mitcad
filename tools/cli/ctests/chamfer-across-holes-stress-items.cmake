# SPDX-License-Identifier: MIT
# The stress corpus' six hole items of port patch 3426 on their own scripts
# (mitcad#3558): a chamfer whose contact on the top reaches holes beside its
# edge (one of them breaking the edge's loop) builds, and the holes pierce
# the bevel: each holed body holds the volume of the same body chamfered
# first and holed after (tests/chamfer_across_holes_*.json). The notched
# items chamfer the top's whole outer loop; the items' scripts' partial
# loop, its chain ending at the breaking hole, is mitcad#3972.
foreach(mitcad_cli_chamfer_across_holes
    chamfer_across_holes_small_spline_outline
    chamfer_across_holes_small_spline_outline_moved_far
    chamfer_across_holes_spline_outline
    chamfer_across_holes_notched_paddle
    chamfer_across_holes_big_notched_paddle_turned_and_moved
    chamfer_across_holes_dome_cover_notch_beside_the_seam)
  add_test(NAME cli.${mitcad_cli_chamfer_across_holes}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${mitcad_cli_chamfer_across_holes}.json")
  set_tests_properties(cli.${mitcad_cli_chamfer_across_holes} PROPERTIES TIMEOUT 300)
endforeach()

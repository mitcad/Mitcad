# SPDX-License-Identifier: MIT
# One of the stress corpus' hole items of port patch 3426 on its own script
# (mitcad#3558): a chamfer whose contact on the top reaches holes beside its
# edge (one of them breaking the edge's loop) builds, and the holes pierce
# the bevel: the holed body holds the volume of the same body chamfered
# first and holed after (tests/chamfer_across_holes_notched_paddle.json);
# the other items are geometry.port.3972.
foreach(mitcad_cli_chamfer_across_holes
    chamfer_across_holes_notched_paddle)
  add_test(NAME cli.${mitcad_cli_chamfer_across_holes}
    COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/${mitcad_cli_chamfer_across_holes}.json")
  set_tests_properties(cli.${mitcad_cli_chamfer_across_holes} PROPERTIES TIMEOUT 300)
endforeach()

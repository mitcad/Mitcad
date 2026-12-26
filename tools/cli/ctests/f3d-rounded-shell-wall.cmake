# SPDX-License-Identifier: MIT
# A rounded inward shell whose wall the file stores with a face the other
# way round (mitcad#5204; f3d-rounded-shell-wall-test.cmake), the design
# found by its content id in MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS, imported
# with the document it inserts (mitcad#6179): every item's outcome, 13 of the
# 15 parametric, Shell2 verified on the file's own state after Fillet6 (which
# falls back, mitcad#5055), its inputs, change, note and the final body's
# deviation printed, and the stored wall's inner faces the exact offsets
# (mitcad#5236, mitcad#5259; f3d-rounded-shell-offsets-test.cmake, run on the
# same import); skipped without the design. It writes the two final walls for
# cli.f3d_rounded_shell_wall_cut, which runs after it. Not as a ctest fixture:
# the test runner runs a fixture's setup on the machine of the check runs
# only, where this import took 136 s on average (73 to 266 s) beside the next
# bundle's build, against 46 s in the check that ran it on a cluster node. For
# the same reason it is labelled node-only (mitcad#6589, mitcad#5268): in a run
# with cluster nodes it waits for a node.
add_test(NAME cli.f3d_rounded_shell_wall
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-rounded-shell-wall-test.cmake")
set_tests_properties(cli.f3d_rounded_shell_wall PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d rounded shell wall: skipped"
  LABELS node-only)

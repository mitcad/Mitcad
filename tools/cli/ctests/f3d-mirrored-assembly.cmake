# SPDX-License-Identifier: MIT
# A mirrored assembly and a profile centred on a wedge (mitcad#4256;
# f3d-mirrored-assembly-test.cmake), a design of MITCAD_F3D_BACKUP found by
# its content id with its documents in the reference folder beside it:
# every item parametric or skipped, the mirror in six new components;
# skipped without the design. Labelled node-only (mitcad#4946, mitcad#5268):
# on the machine of the check runs it took 244 to 333 s beside the next
# bundle's build, against 112 to 154 s on a node, so in a run with cluster
# nodes it waits for a node. Its report and trace go to the work folder, its
# slow items and steps printed (mitcad#5920).
add_test(NAME cli.f3d_mirrored_assembly
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-mirrored-assembly"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-mirrored-assembly-test.cmake")
set_tests_properties(cli.f3d_mirrored_assembly PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d mirrored assembly: skipped"
  LABELS node-only)

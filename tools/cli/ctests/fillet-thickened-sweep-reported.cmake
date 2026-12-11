# SPDX-License-Identifier: MIT
# Fillet1 on the reported thickened, stitched extrude-and-sweep of GitHub
# #1283 (mitcad#3711, mitcad#3986) under MITCAD_MITCAD_REPORTED in
# github-1283/, and a chamfer of the same edge in its place: every edge's
# 3D curve within 0.01 mm of its curves on its faces (Thicken2's too), each
# result one solid, valid by MitCad's own check
# (fillet-thickened-sweep-reported-test.cmake; skipped without the files).
add_test(NAME cli.fillet_thickened_sweep_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DPROBE=$<TARGET_FILE:test_probe_edge_curve_gaps>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-thickened-sweep-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-thickened-sweep-reported-test.cmake")
set_tests_properties(cli.fillet_thickened_sweep_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet thickened sweep reported: skipped" TIMEOUT 900)

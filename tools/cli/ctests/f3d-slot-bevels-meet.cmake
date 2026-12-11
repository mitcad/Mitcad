# SPDX-License-Identifier: MIT
# A plate's underside chamfered where a slotted ring stands under it, the
# bevels of each slot's walls meeting on its middle line (mitcad#4161;
# f3d-slot-bevels-meet-test.cmake), the design found by its content id in
# MITCAD_F3D_BACKUP or MITCAD_F3D_CORPUS: Chamfer1 verified, the body with
# the file's faces; skipped without the design.
add_test(NAME cli.f3d_slot_bevels_meet
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-slot-bevels-meet-test.cmake")
set_tests_properties(cli.f3d_slot_bevels_meet PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "f3d slot bevels meet: skipped")

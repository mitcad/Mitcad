# SPDX-License-Identifier: MIT
# Cloud report #2132's design (mitcad#5520), a format-91 .sc design under
# MITCAD_MITCAD_REPORTED in cloud-2132/: a round base, a mount of two side
# boards turning on it, a handle joined into the mount by a Combine of the
# root, and a tube turning between the boards, with captured positions of
# its two revolute joints; its three bodies valid, the features of the
# mount, the handle and the tube built, the captured positions and both
# joints in (solidcraft-turning-mount-reported-test.cmake; skipped without
# the file).
add_test(NAME cli.solidcraft_turning_mount_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/solidcraft-turning-mount-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/solidcraft-turning-mount-reported-test.cmake")
set_tests_properties(cli.solidcraft_turning_mount_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "solidcraft turning mount reported: skipped" TIMEOUT 600)

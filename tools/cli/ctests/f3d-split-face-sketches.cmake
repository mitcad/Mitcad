# SPDX-License-Identifier: MIT
# Sketches on a face split in two and on another sketch's profile
# (mitcad#4081; f3d-split-face-sketches-test.cmake), a corpus design found by
# its content id in MITCAD_F3D_CORPUS or MITCAD_F3D_BACKUP: both sketches
# attached, none on a fixed plane; skipped without the design.
add_test(NAME cli.f3d_split_face_sketches
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-split-face-sketches"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-split-face-sketches-test.cmake")
set_tests_properties(cli.f3d_split_face_sketches PROPERTIES TIMEOUT 600
  SKIP_REGULAR_EXPRESSION "split face sketches: skipped")

# SPDX-License-Identifier: MIT
# A relationship that slides a part inside a copy through an earlier
# relationship (mitcad#4511; f3d-relationship-slides-inside-copy-test.cmake),
# a design of MITCAD_F3D_BACKUP found by its content id with its documents in
# the reference folder beside it: every relationship row comes in, no item
# partial, the documents named without a context share their copies'
# components and each feature evaluated more than once is named with its rule
# (mitcad#5053); skipped without the design. Its report and trace go to the
# work folder, its slow items and steps printed (mitcad#5868).
add_test(NAME cli.f3d_relationship_slides_inside_copy
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/f3d-relationship-slides-inside-copy"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-relationship-slides-inside-copy-test.cmake")
set_tests_properties(cli.f3d_relationship_slides_inside_copy PROPERTIES TIMEOUT 1500
  SKIP_REGULAR_EXPRESSION "f3d relationship slides inside copy: skipped")

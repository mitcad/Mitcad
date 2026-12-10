# SPDX-License-Identifier: MIT
# Occurrences of other documents that relationships move (mitcad#3994;
# f3d-relationship-contexts-test.cmake), a design of MITCAD_F3D_BACKUP found
# by its content id with its documents in the reference folder beside it:
# every relationship row comes in where the file's contexts place the
# occurrences; skipped without the design.
add_test(NAME cli.f3d_relationship_contexts
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/f3d-relationship-contexts-test.cmake")
set_tests_properties(cli.f3d_relationship_contexts PROPERTIES TIMEOUT 900
  SKIP_REGULAR_EXPRESSION "f3d relationship contexts: skipped")

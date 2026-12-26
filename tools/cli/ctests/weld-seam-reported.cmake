# SPDX-License-Identifier: MIT
# MitCad Cloud report #2408's design (mitcad#6562), the archive under
# MITCAD_MITCAD_REPORTED in cloud-2408/: a tube rolled of 4 mm sheet, open at
# its seam, groove welded to itself along the seam: one valid bead that fills
# the V and the gap, the V cut from both lips, listed once and with its symbol
# on a drawing (weld-seam-reported-test.cmake; skipped without the design; the
# synthetic cases are cli.weld_seam).
add_test(NAME cli.weld_seam_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/weld-seam-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/weld-seam-reported-test.cmake")
set_tests_properties(cli.weld_seam_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "weld seam reported: skipped" TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.weld_seam_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()

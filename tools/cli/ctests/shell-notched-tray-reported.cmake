# SPDX-License-Identifier: MIT
# MitCad Cloud report #2361's design (mitcad#6133), under
# MITCAD_MITCAD_REPORTED in cloud-2361/: a tray with a round notch across its
# rounded rim, shelled 2 mm inside with its bottom removed. The notch gets its
# inside of the wall and the volume is the exact one, Sharp as saved and
# Rounded; the one warning says that the rim's roundings close up
# (shell-notched-tray-reported-test.cmake; skipped without the design; the
# same body built by the test is geometry.shell_notch_in_rounded_rim).
add_test(NAME cli.shell_notched_tray_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/shell-notched-tray-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/shell-notched-tray-reported-test.cmake")
set_tests_properties(cli.shell_notched_tray_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "shell notched tray reported: skipped" TIMEOUT 300)
if(WIN32)
  set_property(TEST cli.shell_notched_tray_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()

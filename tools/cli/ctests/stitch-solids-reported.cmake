# SPDX-License-Identifier: MIT
# Stitch of solids on the design of MitCad Cloud report #1612 (mitcad#4246),
# the design under MITCAD_MITCAD_REPORTED in cloud-1612/: its first Stitch
# gathers four surface bodies that meet only at points, Stitch of three
# solids that share no open edge fails naming Combine and keeps the bodies,
# Combine Join makes them one body and a 5 mm Fillet rounds the junction of
# the loft with the tube (stitch-solids-reported-test.cmake; skipped
# without the design).
add_test(NAME cli.stitch_solids_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/stitch-solids-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/stitch-solids-reported-test.cmake")
set_tests_properties(cli.stitch_solids_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "stitch solids reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.stitch_solids_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()

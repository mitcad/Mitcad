# SPDX-License-Identifier: MIT
# MitCad Cloud report #2272's design (mitcad#5890), the archive under
# MITCAD_MITCAD_REPORTED in cloud-2272/: the 2 mm fillet of the tangent
# chain round a drafted plate's bottom, its lug and its boss is refused in
# words marking where the walk stopped and saying the two faces there, and
# a 2 mm chamfer of it builds (fillet-drafted-plate-lug-chain-reported-test.cmake;
# skipped without the design). A failing run shows the error's detail: the
# edge where the walk stopped, its two faces and the point.
add_test(NAME cli.fillet_drafted_plate_lug_chain_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-drafted-plate-lug-chain-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/fillet-drafted-plate-lug-chain-reported-test.cmake")
set_tests_properties(cli.fillet_drafted_plate_lug_chain_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet drafted plate lug chain reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.fillet_drafted_plate_lug_chain_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()

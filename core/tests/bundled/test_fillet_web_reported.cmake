# SPDX-License-Identifier: MIT
# Fillet on the reporter's design of MitCad Cloud report #1381 (mitcad#3817):
# Body1 after Extrude3, one set at 1.5 mm, Tangent Chain on, Rolling Ball
# corners; the pocket rims and the web's outer top edges with each top strip
# or pocket floor as the face pick, and the right strip alone. Each previewed
# and committed: both one valid closed solid of the same volume, or both the
# same placed refusal in Fillet's words. The design is found as it is or in
# the report's archive (tests/fillet-web-reported-test.cmake); skipped
# without `cloud-1381/` under MITCAD_MITCAD_REPORTED. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_fillet_web_reported.cpp)
foreach(part IN ITEMS right_strip strips floors)
  add_test(NAME core.fillet_web_reported.${part}
    COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-web-reported-${part}" "-DPART=${part}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-web-reported-test.cmake")
  set_tests_properties(core.fillet_web_reported.${part} PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet web reported: skipped" TIMEOUT 1800)
endforeach()

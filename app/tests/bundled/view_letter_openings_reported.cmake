# SPDX-License-Identifier: MIT
# The openings of four raised letters "o" of a robot's label, meshed as the
# view meshes them, alone and in an assembly of 43 032 faces, as exported
# and with their edges' curves in space alone: both halves open (mitcad#7291,
# MitCad Cloud report #2577, `cloud-2577/` under MITCAD_MITCAD_REPORTED;
# skipped without it).
target_sources(test_app_view PRIVATE tests/view_letter_openings_reported.cpp)
target_link_libraries(test_app_view PRIVATE Qt6::Core mitcad_geometry_io mitcad_geometry TKPrim TKTopAlgo TKBRep)
add_test(NAME app.view_letter_openings_reported COMMAND test_app_view view_letter_openings_reported
  "${CMAKE_CURRENT_BINARY_DIR}/view-letter-openings-reported")
set_tests_properties(app.view_letter_openings_reported PROPERTIES TIMEOUT 300
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

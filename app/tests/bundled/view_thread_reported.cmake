# SPDX-License-Identifier: MIT
# A screw whose thread is long rational B-spline faces, meshed as the
# view's final tier does it, every face meshed and the meshing within its
# time (mitcad#4726, mitcad#7017, GitHub mitcad/Mitcad#1629, `github-1629/` under
# MITCAD_MITCAD_REPORTED, its STEP file unpacked into the build folder;
# skipped without it).
find_package(ZLIB REQUIRED)
target_sources(test_app_view PRIVATE tests/view_thread_reported.cpp)
target_link_libraries(test_app_view PRIVATE Qt6::Core mitcad_geometry_io mitcad_geometry ZLIB::ZLIB TKMesh TKTopAlgo
  TKBRep)
add_test(NAME app.view_thread_reported COMMAND test_app_view view_thread_reported
  "${CMAKE_CURRENT_BINARY_DIR}/view-thread-reported")
set_tests_properties(app.view_thread_reported PROPERTIES TIMEOUT 600
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
# A timed test (mitcad#4872): its limit is on the wall clock of a meshing
# spread over the processors, 1.5 s on a calm host and up to 8 s on one
# shared with the check's other tests. RUN_SERIAL with the
# label `timing` lets the test runner place it alone on a calm host, as
# docs/development.md asks of a speed check, instead of its learnt mark,
# which passes under load clear again.
set_tests_properties(app.view_thread_reported PROPERTIES RUN_SERIAL TRUE)
set_property(TEST app.view_thread_reported APPEND PROPERTY LABELS timing)

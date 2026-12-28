# SPDX-License-Identifier: MIT
# Manufacturing Check cancelled (mitcad#7292): a part with 200 holes checked
# in a model job by each method, the job cancelled at different moments, and
# the time until the check has ended.
target_sources(test_app_view PRIVATE tests/manufacturing_check_cancel.cpp)
target_link_libraries(test_app_view PRIVATE Qt6::Core mitcad_ffi mitcad_geometry_io)
add_test(NAME app.manufacturing_check_cancel COMMAND test_app_view manufacturing_check_cancel)
set_tests_properties(app.manufacturing_check_cancel PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_RESULT_STORE=off"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

# SPDX-License-Identifier: MIT
# The loop the window's thread shares with helping threads (mitcad#6489):
# every item once, no wait for a helper that never started.
target_sources(test_app_services PRIVATE tests/shared_loop.cpp framework/SharedLoop.hpp)
target_link_libraries(test_app_services PRIVATE Qt6::Core)
add_test(NAME app.shared_loop COMMAND test_app_services shared_loop)
set_tests_properties(app.shared_loop PROPERTIES
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

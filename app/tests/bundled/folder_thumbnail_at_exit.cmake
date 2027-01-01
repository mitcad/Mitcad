# SPDX-License-Identifier: MIT
# A process that ends right after it asked for a texture folder's first
# thumbnail (mitcad#7977). The materials' sources are in the bundle with
# ambientcg_zip.cmake.
target_sources(test_app_services PRIVATE tests/folder_thumbnail_at_exit.cpp)
add_test(NAME app.folder_thumbnail_at_exit COMMAND test_app_services folder_thumbnail_at_exit)
set_tests_properties(app.folder_thumbnail_at_exit PROPERTIES TIMEOUT 60
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

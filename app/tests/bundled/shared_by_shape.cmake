# SPDX-License-Identifier: MIT
# The view's edge and mesh copies found by their shape's data (mitcad#4664,
# view/SharedByShape.hpp): the same place, another place of the same data,
# objects let go and swept, many bodies.
# The bundle links Qt: on Windows its DLLs are found through PATH.
target_sources(test_app_view PRIVATE tests/shared_by_shape.cpp view/SharedByShape.hpp)
target_link_libraries(test_app_view PRIVATE TKPrim TKTopAlgo TKBRep)
add_test(NAME app.shared_by_shape COMMAND test_app_view shared_by_shape)
set_tests_properties(app.shared_by_shape PROPERTIES
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

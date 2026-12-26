# SPDX-License-Identifier: MIT
# The default material for new designs (mitcad#6570): the setting with the
# model, My library a folder of the test's own; a new design of every preset
# starts with it, and one deleted from the library is Steel again.
target_sources(test_app_services PRIVATE tests/new_design_material.cpp files/NewDesignMaterial.cpp
  files/NewDesignMaterial.hpp framework/AppSettings.cpp framework/AppSettings.hpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi Qt6::Core)
add_test(NAME app.new_design_material COMMAND test_app_services new_design_material)
set_tests_properties(app.new_design_material PROPERTIES TIMEOUT 60
  ENVIRONMENT "MITCAD_RESULT_STORE=off;MITCAD_DEFAULT_TOOL_LIBRARIES=0"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

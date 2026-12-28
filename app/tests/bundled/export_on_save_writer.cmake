# SPDX-License-Identifier: MIT
# Export on Save's files in the background (mitcad#7241): a save returns
# while its file is held back, the file has the state that was saved, two
# quick saves write the newest state once, a run given up leaves the older
# file.
target_sources(test_app_services PRIVATE tests/export_on_save_writer.cpp
  files/ExportOnSaveWriter.cpp files/ExportOnSaveWriter.hpp
  framework/ModelWorker.cpp framework/ModelWorker.hpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi mitcad_geometry Qt6::Core)
if(APPLE)
  target_link_libraries(test_app_services PRIVATE mitcad_mac_work)
endif()
add_test(NAME app.export_on_save_writer COMMAND test_app_services export_on_save_writer)
set_tests_properties(app.export_on_save_writer PROPERTIES TIMEOUT 60
  ENVIRONMENT "MITCAD_RESULT_STORE=off"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

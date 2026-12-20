# SPDX-License-Identifier: MIT
# The autosave keeps a drawing's 2D drafting (mitcad#5229): a drawing of
# 100 000 entities with an edit after the last save published as an
# autosave, its snapshot found through the session's metadata and read back
# through the bridge with its edit and its constraint.
target_sources(test_app_services PRIVATE tests/draft_autosave.cpp files/AutosaveFiles.cpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi Qt6::Core)
add_test(NAME app.draft_autosave COMMAND test_app_services draft_autosave)
set_tests_properties(app.draft_autosave PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_RESULT_STORE=off"
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

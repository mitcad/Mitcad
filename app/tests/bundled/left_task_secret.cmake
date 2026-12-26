# SPDX-License-Identifier: MIT
# A secret that a closed window's task brings while MitCad quits reaches the
# keychain (mitcad#6839): RemoteTask::finishOwn with no event loop running
# and a stand-in for the keychain.
target_sources(test_app_services PRIVATE tests/left_task_secret.cpp cloud/CloudSecrets.cpp cloud/CloudSecrets.hpp
  cloud/CloudService.cpp cloud/CloudService.hpp files/RemoteTask.cpp files/RemoteTask.hpp files/VersionQueue.cpp
  files/VersionQueue.hpp)
target_link_libraries(test_app_services PRIVATE mitcad_ffi Qt6::Core qt6keychain)
add_test(NAME app.left_task_secret COMMAND test_app_services left_task_secret)
set_tests_properties(app.left_task_secret PROPERTIES TIMEOUT 60
  ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")

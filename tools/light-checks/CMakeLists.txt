# SPDX-License-Identifier: MIT
# The light checks of a branch before its build (mitcad#5410, README.md):
# each test_<name>.py here runs its checks on small fixtures it writes (a
# git repository where it needs the branch's changes) as the ctest
# repo.light-checks-<name>. A new test file registers itself.
if(BUILD_TESTING AND NOT WIN32)
  find_package(Python3 COMPONENTS Interpreter QUIET)
  find_program(MITCAD_LIGHT_CHECKS_GIT git)
  if(Python3_Interpreter_FOUND AND MITCAD_LIGHT_CHECKS_GIT)
    file(GLOB mitcad_light_check_tests CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/test_*.py")
    foreach(test_file IN LISTS mitcad_light_check_tests)
      get_filename_component(stem "${test_file}" NAME_WE)
      string(REGEX REPLACE "^test_" "" name "${stem}")
      string(REPLACE "_" "-" name "${name}")
      add_test(NAME repo.light-checks-${name} COMMAND "${Python3_EXECUTABLE}" -I "${test_file}")
      set_tests_properties(repo.light-checks-${name} PROPERTIES ENVIRONMENT
        "PYTHONDONTWRITEBYTECODE=1;LIGHT_CHECKS_WORK=${CMAKE_CURRENT_BINARY_DIR}/self-test")
    endforeach()
    # The scans the checks reuse, beside their own files.
    set_tests_properties(repo.light-checks-reference-lint PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/tools/reference-move/reflib.py")
    set_tests_properties(repo.light-checks-ribbon-labels PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/tools/command-labels/command-labels.py;${PROJECT_SOURCE_DIR}/core/model/data/fonts/LiberationSans-Regular.ttf")
    # Every Windows UI test and their library (mitcad#6347).
    file(GLOB mitcad_windows_ui_scripts CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/tools/ui-windows-*.ps1")
    set_tests_properties(repo.light-checks-ui-windows-env PROPERTIES
      REQUIRED_FILES "${mitcad_windows_ui_scripts}")
    # The crates' registrations (mitcad#6474).
    set_tests_properties(repo.light-checks-crate-reads PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/core/CMakeLists.txt")
    # The labels' widths are measured in the repository's own font.
    set_tests_properties(repo.light-checks-ribbon-width PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/tools/command-labels/command-labels.py;${PROJECT_SOURCE_DIR}/core/model/data/fonts/LiberationSans-Regular.ttf")
  endif()
endif()

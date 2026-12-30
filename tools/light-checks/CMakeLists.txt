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
      # Not REGEX REPLACE "^test_": it takes both off test_test_links.
      string(SUBSTRING "${stem}" 5 -1 name)
      string(REPLACE "_" "-" name "${name}")
      add_test(NAME repo.light-checks-${name} COMMAND "${Python3_EXECUTABLE}" -I "${test_file}")
      set_tests_properties(repo.light-checks-${name} PROPERTIES ENVIRONMENT
        "PYTHONDONTWRITEBYTECODE=1;LIGHT_CHECKS_WORK=${CMAKE_CURRENT_BINARY_DIR}/self-test")
    endforeach()
    # Three processes share the tree's C++ files (mitcad#7158).
    set_tests_properties(repo.light-checks-cpp-slips-tree PROPERTIES PROCESSORS 3)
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
    # The geometry tests' shared headers, and the script that puts in a
    # test's includes (mitcad#6631).
    file(GLOB mitcad_geometry_test_headers CONFIGURE_DEPENDS
      "${PROJECT_SOURCE_DIR}/geometry/tests/*.hpp" "${PROJECT_SOURCE_DIR}/geometry/tests/port/*.hpp")
    set_tests_properties(repo.light-checks-geometry-test-headers PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/tools/geometry-test-includes.py;${mitcad_geometry_test_headers}")
    # The places it lists by name (mitcad#6630).
    set_tests_properties(repo.light-checks-test-kernels PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/core/import-replay/src/features.rs;${PROJECT_SOURCE_DIR}/core/import-replay/src/geometric.rs;${PROJECT_SOURCE_DIR}/core/import-replay/src/ops.rs;${PROJECT_SOURCE_DIR}/core/import-replay/src/refs.rs")
    # The model API's queries, followed through its sources (mitcad#6633).
    file(GLOB_RECURSE mitcad_model_api_sources CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/core/model-api/src/*.rs")
    set_tests_properties(repo.light-checks-query-commands PROPERTIES
      REQUIRED_FILES "${mitcad_model_api_sources}")
    # The labels' widths are measured in the repository's own font.
    set_tests_properties(repo.light-checks-ribbon-width PROPERTIES
      REQUIRED_FILES "${PROJECT_SOURCE_DIR}/tools/command-labels/command-labels.py;${PROJECT_SOURCE_DIR}/core/model/data/fonts/LiberationSans-Regular.ttf")
    # Every Linux shell script of the UI tests: a bundle's check reads the
    # ones of a branch that was cut before the check was there (mitcad#7593).
    file(GLOB mitcad_linux_ui_scripts CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/tools/ui-*.sh")
    list(FILTER mitcad_linux_ui_scripts EXCLUDE REGEX "/ui-(macos|windows)-[^/]*$")
    set_tests_properties(repo.light-checks-ui-work-folders PROPERTIES
      REQUIRED_FILES "${mitcad_linux_ui_scripts}")
    # Every UI test in Python and PowerShell (mitcad#7812).
    file(GLOB mitcad_python_ui_tests CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/tools/ui-*.py")
    set_tests_properties(repo.light-checks-ui-own-folders PROPERTIES
      REQUIRED_FILES "${mitcad_python_ui_tests};${mitcad_windows_ui_scripts}")
  endif()
endif()

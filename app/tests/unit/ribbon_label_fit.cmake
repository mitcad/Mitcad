# SPDX-License-Identifier: MIT
# Every label under a toolbar icon whole in every language where it is
# whole in English (mitcad#4800, mitcad#4842, mitcad#5039): the label of
# every command (pinned, a split button's variant, a default button), the
# short labels, the cut sheet's and the Render workspace's buttons. Reads
# the build's compiled catalogues (MITCAD_TEST_TRANSLATIONS_DIR), the default
# layout (:/layout/default.json, the resource of command_layout.cmake) and
# the commands' names and short labels as their definitions give them,
# listed at the build by tools/command-labels from app/ less its tests
# (MITCAD_TEST_COMMAND_LABELS); the labels are looked up as the toolbar
# looks them up.
target_sources(test_app PRIVATE tests/ribbon_label_fit.cpp framework/RibbonLabels.cpp framework/RibbonLabels.hpp
               framework/CommandLayout.cpp framework/CommandLayout.hpp)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  file(GLOB_RECURSE mitcad_command_label_sources CONFIGURE_DEPENDS
       "${CMAKE_CURRENT_SOURCE_DIR}/*.cpp" "${CMAKE_CURRENT_SOURCE_DIR}/*.hpp" "${CMAKE_CURRENT_SOURCE_DIR}/*.h"
       "${CMAKE_CURRENT_SOURCE_DIR}/*.mm")
  list(FILTER mitcad_command_label_sources EXCLUDE REGEX "/tests/")
  set(mitcad_command_labels "${CMAKE_CURRENT_BINARY_DIR}/command-labels.tsv")
  add_custom_command(
    OUTPUT "${mitcad_command_labels}"
    COMMAND "${CMAKE_COMMAND}" -E env PYTHONDONTWRITEBYTECODE=1
            "${Python3_EXECUTABLE}" -I "${PROJECT_SOURCE_DIR}/tools/command-labels/command-labels.py"
            "${CMAKE_CURRENT_SOURCE_DIR}" "${CMAKE_CURRENT_SOURCE_DIR}/resources/layout/default.json"
            --exclude "${CMAKE_CURRENT_SOURCE_DIR}/tests" --write "${mitcad_command_labels}"
    DEPENDS "${PROJECT_SOURCE_DIR}/tools/command-labels/command-labels.py"
            "${CMAKE_CURRENT_SOURCE_DIR}/resources/layout/default.json" ${mitcad_command_label_sources}
    COMMENT "Listing every command's name and short label for the toolbar label test"
    VERBATIM)
  add_custom_target(mitcad_command_labels DEPENDS "${mitcad_command_labels}")
  add_dependencies(test_app mitcad_command_labels)
  target_compile_definitions(test_app PRIVATE MITCAD_TEST_COMMAND_LABELS="${mitcad_command_labels}")
endif()
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")

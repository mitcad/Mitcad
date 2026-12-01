# SPDX-License-Identifier: MIT
# Every text the command panels look up in the context Choice translated
# there in every catalogue of languages.txt (mitcad#2737): the labels the
# sources name, listed at the build by tools/choice-labels (--labels, the
# scan of repo.choice-labels) from app/ less its tests, and the lists made
# from model data (the physical materials).
target_sources(test_app PRIVATE tests/choice_label_catalogues.cpp framework/Appearances.cpp framework/Appearances.hpp
               framework/Language.cpp framework/Language.hpp)
target_compile_definitions(test_app PRIVATE
  MITCAD_TEST_LANGUAGES_LIST="${CMAKE_CURRENT_SOURCE_DIR}/translations/languages.txt")
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  file(GLOB_RECURSE mitcad_choice_label_sources CONFIGURE_DEPENDS
       "${CMAKE_CURRENT_SOURCE_DIR}/*.cpp" "${CMAKE_CURRENT_SOURCE_DIR}/*.hpp" "${CMAKE_CURRENT_SOURCE_DIR}/*.mm")
  list(FILTER mitcad_choice_label_sources EXCLUDE REGEX "/tests/")
  set(mitcad_choice_labels "${CMAKE_CURRENT_BINARY_DIR}/choice-labels.txt")
  add_custom_command(
    OUTPUT "${mitcad_choice_labels}"
    COMMAND "${CMAKE_COMMAND}" -E env PYTHONDONTWRITEBYTECODE=1
            "${Python3_EXECUTABLE}" -I "${PROJECT_SOURCE_DIR}/tools/choice-labels/check-choice-labels.py"
            "${CMAKE_CURRENT_SOURCE_DIR}" --exclude "${CMAKE_CURRENT_SOURCE_DIR}/tests"
            --labels "${mitcad_choice_labels}"
    DEPENDS "${PROJECT_SOURCE_DIR}/tools/choice-labels/check-choice-labels.py" ${mitcad_choice_label_sources}
    COMMENT "Listing the texts the command panels look up in the context Choice"
    VERBATIM)
  add_custom_target(mitcad_choice_labels DEPENDS "${mitcad_choice_labels}")
  add_dependencies(test_app mitcad_choice_labels)
  target_compile_definitions(test_app PRIVATE MITCAD_TEST_CHOICE_LABELS="${mitcad_choice_labels}")
endif()

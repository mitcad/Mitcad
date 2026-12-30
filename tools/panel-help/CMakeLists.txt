# SPDX-License-Identifier: MIT
# The command panels' help (mitcad#4943), source scans without a build:
# every panel row has its tooltip (check-panel-tooltips.py, the folder app/
# less its unit tests), and each command's User Guide section that the
# panel's Help button opens is a heading the guide has once
# (check-guide-sections.py, app/commands/GuideSections.cpp against the
# guide's chapters docs/user-guide/*.md, mitcad#5699, and the unfinished
# features' in docs/user-guide/experimental/, mitcad#7998). The commands name
# what they read, each chapter file by its name, so that check-all's
# fingerprint reruns them when any of it changes.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  file(GLOB mitcad_guide_chapter_files CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/docs/user-guide/*.md"
       "${PROJECT_SOURCE_DIR}/docs/user-guide/experimental/*.md")
  list(SORT mitcad_guide_chapter_files)
  add_test(NAME repo.panel-tooltips
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-panel-tooltips.py"
                   "${PROJECT_SOURCE_DIR}/app" --exclude "${PROJECT_SOURCE_DIR}/app/tests")
  # The scan finds the rows without a tooltip planted in it, and only those.
  add_test(NAME repo.panel-tooltips-self-test
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-panel-tooltips.py" --self-test)
  add_test(NAME repo.guide-sections
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-guide-sections.py"
                   "${PROJECT_SOURCE_DIR}/app/commands/GuideSections.cpp" "${PROJECT_SOURCE_DIR}/app"
                   ${mitcad_guide_chapter_files})
  add_test(NAME repo.guide-sections-self-test
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-guide-sections.py" --self-test)
  set_tests_properties(repo.panel-tooltips repo.panel-tooltips-self-test repo.guide-sections
                       repo.guide-sections-self-test PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

# SPDX-License-Identifier: MIT
# The user guide's files stay small enough for GitHub to show (mitcad#5699):
# every file of the guide, its start docs/user-guide.md, its translations
# and its chapters docs/user-guide/*.md, is under the cap of
# check-guide-size.py. The files are named one by one, so that check-all's
# fingerprint reruns the test when one of them changes (a folder's Markdown
# files do not count for it).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  file(GLOB mitcad_guide_size_files CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/docs/user-guide.md"
       "${PROJECT_SOURCE_DIR}/docs/user-guide.*.md" "${PROJECT_SOURCE_DIR}/docs/user-guide/*.md"
       "${PROJECT_SOURCE_DIR}/docs/user-guide/experimental/*.md")
  list(SORT mitcad_guide_size_files)
  add_test(NAME repo.guide-size
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-guide-size.py"
                   ${mitcad_guide_size_files})
  # The check fails on a planted file over the cap, and only on that one.
  add_test(NAME repo.guide-size-self-test
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-guide-size.py" --self-test)
  # split-guide.py splits a guide written as one file into the chapter files
  # the same way every time; its self-test splits a small planted guide.
  add_test(NAME repo.guide-split-self-test
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/split-guide.py" --self-test)
  set_tests_properties(repo.guide-size repo.guide-size-self-test repo.guide-split-self-test
                       PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  # The three texts about the preference Ground first component (its
  # tooltip, its row in the preferences table and the components page) say
  # the same (mitcad#6289). The files it reads are declared for check-all's
  # fingerprint.
  add_test(NAME repo.guide-ground-first
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-ground-first-texts.py")
  set_tests_properties(repo.guide-ground-first PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1" REQUIRED_FILES
                       "${PROJECT_SOURCE_DIR}/app/view/ViewController.cpp;${PROJECT_SOURCE_DIR}/docs/user-guide/preferences-and-diagnostics.md;${PROJECT_SOURCE_DIR}/docs/user-guide/components-and-assemblies.md")
  # It fails on the older words of each text, and passes the right ones.
  add_test(NAME repo.guide-ground-first-self-test
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-ground-first-texts.py" --self-test)
  set_tests_properties(repo.guide-ground-first-self-test PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  # The Preferences paths of the UI reference name pages that exist, and the
  # page each setting is on (mitcad#5812). The files it reads are
  # declared one by one for check-all's fingerprint, as a folder's Markdown
  # files do not count for it.
  file(GLOB mitcad_ui_reference_files CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/docs/ui-reference/*.md")
  list(SORT mitcad_ui_reference_files)
  add_test(NAME repo.ui-reference-preferences
           COMMAND "${Python3_EXECUTABLE}" -I "${CMAKE_CURRENT_SOURCE_DIR}/check-ui-reference-preferences.py")
  set_tests_properties(repo.ui-reference-preferences PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1" REQUIRED_FILES
                       "${PROJECT_SOURCE_DIR}/app/view/PreferencePages.cpp;${mitcad_ui_reference_files}")
endif()

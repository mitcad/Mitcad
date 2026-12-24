# SPDX-License-Identifier: MIT
# Restore Defaults names every row of Preferences' placement table but the
# kept ones (mitcad#6407), read from its source in the tree. Plain Qt Core;
# PreferencePages.cpp is in test_app already (preference_pages.cmake).
target_sources(test_app PRIVATE tests/preference_restore_rows.cpp)
set_source_files_properties(tests/preference_restore_rows.cpp PROPERTIES
  COMPILE_DEFINITIONS "MITCAD_TEST_PREFERENCES_RESTORE=\"${CMAKE_CURRENT_SOURCE_DIR}/view/PreferencesRestore.cpp\"")

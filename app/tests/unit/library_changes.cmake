# SPDX-License-Identifier: MIT
# What a design's copy of a library item changes, marked and reset in the
# settings form (mitcad#7111). SettingsForm.cpp, SettingField.cpp and
# PrintKeys.cpp are in print_import_summary.cmake, ProfilePickerRows.cpp in
# profile_picker_rows.cmake.
target_sources(test_app PRIVATE tests/library_changes.cpp print/LibraryChanges.cpp print/LibraryChanges.hpp
               print/SlicerDefaultChoice.cpp print/SlicerDefaultChoice.hpp)

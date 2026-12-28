# SPDX-License-Identifier: MIT
# The headings of the pickers' lists at 4.5:1 or more against the list
# (mitcad#7265): a panel's and a dialog's drop-down and the searchable
# picker, on Qt's offscreen platform. browser/LibraryPicker.cpp is in
# test_app through library_picker_choice.cmake, Theme.cpp already.
target_sources(test_app PRIVATE tests/picker_heading_contrast.cpp framework/ChoiceHeading.cpp
               framework/ChoiceHeading.hpp print/ComboHeading.cpp print/ComboHeading.hpp
               framework/Command.cpp framework/Command.hpp)

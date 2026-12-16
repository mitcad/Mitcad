# SPDX-License-Identifier: MIT
# An open table whose options cannot be read and that has no rows shows
# why in place of the options (mitcad#4462). library/PartOptions.cpp
# (part_options.cmake), library/PartSuppliers.cpp (part_picker_data.cmake)
# and framework/Theme.cpp are in test_app already. OptionChooser.cpp includes no
# bridge header (rust/cxx.h is not on test_app's include path).
target_sources(test_app PRIVATE tests/option_chooser_unread.cpp library/OptionChooser.cpp library/OptionChooser.hpp)

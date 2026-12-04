# SPDX-License-Identifier: MIT
# Where Used… of a parameter (mitcad#3112): the rows in words, the
# parameters a value lets it choose from, the window on a source of the
# test's own (Qt Widgets on the offscreen platform).
target_sources(test_app PRIVATE tests/where_used.cpp
               framework/WhereUsedDialog.cpp framework/WhereUsedDialog.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp framework/Dialogs.cpp)

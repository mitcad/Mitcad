# SPDX-License-Identifier: MIT
# Replace Component with a STEP, IGES or circuit board file (mitcad#4113):
# Browse…'s filters and Linked to the file as the file allows, the dialog
# with a model of the test's own; plain Qt Widgets and the model messages'
# translation, no bridge.
target_sources(test_app PRIVATE tests/replace_component_files.cpp browser/ReplaceComponentDialog.cpp
               browser/ReplaceComponentDialog.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp)

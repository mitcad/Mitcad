# SPDX-License-Identifier: MIT
# Solid › Create › Wing Parts… (mitcad#7785): the dialog with a window of the
# test's own (reading, writing and nesting stubbed); plain Qt Widgets, the
# length units and the model messages' translation, no bridge.
target_sources(test_app PRIVATE tests/wing_parts_dialog.cpp files/WingPartsDialog.cpp files/WingPartsDialog.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp framework/NoticeLevel.cpp framework/NoticeLevel.hpp
               framework/ModelMessages.cpp framework/ModelMessages.hpp framework/ModelMessageTemplates.cpp)

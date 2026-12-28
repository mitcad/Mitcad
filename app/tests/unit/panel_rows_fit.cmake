# SPDX-License-Identifier: MIT
# A command panel's list columns and note buttons inside a narrow panel
# (mitcad#7196): plain Qt Widgets. framework/Icons.cpp and Theme.cpp are in
# test_app already, framework/NoticeLevel.cpp with notice_level.cmake.
target_sources(test_app PRIVATE tests/panel_rows_fit.cpp framework/FittedColumns.cpp framework/FittedColumns.hpp
               framework/NoteRow.cpp framework/NoteRow.hpp framework/FlowLayout.cpp framework/FlowLayout.hpp
               framework/NoteChart.cpp framework/NoteChart.hpp framework/NoteFigure.cpp framework/NoteFigure.hpp
               framework/NoteTable.cpp framework/NoteTable.hpp framework/UiSizes.cpp framework/UiSizes.hpp
               browser/DecimalAlign.cpp browser/DecimalAlign.hpp
               browser/DecimalAlignDelegate.cpp browser/DecimalAlignDelegate.hpp)

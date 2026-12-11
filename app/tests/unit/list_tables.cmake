# SPDX-License-Identifier: MIT
# CSV's row ends, the text table's columns and alignment: plain Qt Core.
# The cut list's, stock's and panels' tables in a mm and an inch design
# (mitcad#4287): CutListTables with the length texts and timber sections.
target_sources(test_app PRIVATE tests/list_tables.cpp build/ListTables.cpp build/ListTables.hpp
               build/CutListTables.cpp build/CutListTables.hpp build/TimberSections.cpp build/TimberSections.hpp
               framework/LengthUnits.cpp framework/LengthUnits.hpp)

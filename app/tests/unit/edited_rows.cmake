# SPDX-License-Identifier: MIT
# A list whose rows are edited one at a time (mitcad#7196): what a row keeps
# while another one is shown, and through adding, moving and removing rows.
# framework/Numbers.cpp is in test_app already, ParameterEdits.cpp with
# parameter_edits.cmake.
target_sources(test_app PRIVATE tests/edited_rows.cpp framework/EditedRows.cpp framework/EditedRows.hpp
               framework/ParameterEdits.cpp framework/ParameterEdits.hpp
               framework/Command.cpp framework/Command.hpp)

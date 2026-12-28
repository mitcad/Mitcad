# SPDX-License-Identifier: MIT
# A sketch's curve rows taken out of the Browser in one step (mitcad#6402;
# browser/DeleteRows.hpp, header only).
target_sources(test_app PRIVATE tests/delete_rows.cpp browser/DeleteRows.hpp)

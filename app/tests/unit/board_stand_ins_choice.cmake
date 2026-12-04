# SPDX-License-Identifier: MIT
# Insert Board's stand-ins and parts left out of the bill of materials
# (mitcad#3193): the choices of a board's options and the commands made
# of them.
target_sources(test_app PRIVATE tests/board_stand_ins_choice.cpp files/BoardInsert.cpp files/BoardInsert.hpp)

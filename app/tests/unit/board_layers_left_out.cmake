# SPDX-License-Identifier: MIT
# A linked board read again without layers that could not be built
# (mitcad#3161): the log's lines and the status bar's words of the answers.
target_sources(test_app PRIVATE tests/board_layers_left_out.cpp files/BoardInsert.cpp files/BoardInsert.hpp)

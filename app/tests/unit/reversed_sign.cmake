# SPDX-License-Identifier: MIT
# Extrude's Flip Start Offset (mitcad#3416): a value field's sign reversed in
# its expression's text, and on a command state.
target_sources(test_app PRIVATE tests/reversed_sign.cpp commands/ReversedSign.cpp commands/ReversedSign.hpp
               framework/Command.cpp framework/Command.hpp)

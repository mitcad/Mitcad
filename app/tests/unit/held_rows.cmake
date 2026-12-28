# SPDX-License-Identifier: MIT
# Rows made again while one of them is held down: the click counts and the
# new rows come after it (framework/HeldRows.hpp, the Start page's groups),
# also when a card's press ends as a drag (files/StartCardDrag.hpp).
# Qt Core, Gui and Widgets (framework/TestSync.cpp is feedback_draft.cmake's).
target_sources(test_app PRIVATE tests/held_rows.cpp framework/HeldRows.hpp files/StartCardDrag.hpp)

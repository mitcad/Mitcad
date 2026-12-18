# SPDX-License-Identifier: MIT
# The event loop's turns inside a long step on the UI thread, as an open's
# UI-thread part makes them (mitcad#5372): plain Qt Core.
target_sources(test_app PRIVATE tests/busy_turns.cpp framework/BusyTurns.cpp framework/BusyTurns.hpp)

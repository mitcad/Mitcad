# SPDX-License-Identifier: MIT
# Test Flight's gamepad (mitcad#6634): the reader with SDL functions of the
# test's own, and a library that is not there: tests/flight_gamepad.cpp.
target_sources(test_app PRIVATE tests/flight_gamepad.cpp platform/Gamepad.cpp platform/Gamepad.hpp)

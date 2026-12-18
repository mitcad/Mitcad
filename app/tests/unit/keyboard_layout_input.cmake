# SPDX-License-Identifier: MIT
# KeyPosition's native-code tables against the system's own US English,
# Russian and Ukrainian keyboard layouts (mitcad#5001,
# platform/KeyboardLayoutInput.hpp, cmake/KeyboardLayoutInput.cmake).
include("${PROJECT_SOURCE_DIR}/cmake/KeyboardLayoutInput.cmake")
target_sources(test_app PRIVATE tests/keyboard_layout_input.cpp framework/KeyPosition.cpp framework/KeyPosition.hpp)
mitcad_keyboard_layout_input(test_app)

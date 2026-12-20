# SPDX-License-Identifier: MIT
# A popup's text field and the system's input method (mitcad#5556): the
# popup activated where the system allows it, Qt's way in session 0, while
# another application is active, on Wayland and on macOS; Qt Widgets.
target_sources(test_app PRIVATE tests/popup_input_focus.cpp framework/PopupInputFocus.cpp
               framework/PopupInputFocus.hpp)

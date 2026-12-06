# SPDX-License-Identifier: MIT
# The three-finger scroll from a precision touchpad's reports (mitcad#3624):
# the frames and the slide (plain C++), the steps handed to a widget as pan
# gestures and the row's offer (Qt Gui and Widgets). On Windows the
# platform's own functions (the touchpad's presence, the system's setting)
# that the offer reads.
target_sources(test_app PRIVATE tests/precision_touchpad.cpp platform/PrecisionTouchpad.hpp
               platform/PrecisionTouchpadReports.hpp)
if(WIN32)
  target_sources(test_app PRIVATE platform/windows/PrecisionTouchpadWindows.cpp)
  target_link_libraries(test_app PRIVATE hid advapi32)
endif()

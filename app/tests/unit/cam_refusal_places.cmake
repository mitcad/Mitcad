# SPDX-License-Identifier: MIT
# A CAM refusal about a place (mitcad#3273): its words shown, its place kept
# for the view by the message band's entry and the hover latch: plain Qt
# Core.
target_sources(test_app PRIVATE tests/cam_refusal_places.cpp framework/MessageLog.cpp framework/MessageLog.hpp)

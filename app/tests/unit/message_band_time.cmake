# SPDX-License-Identifier: MIT
# Preferences › Display › Keep messages in the band (mitcad#6253): each
# choice's lifetimes (MessageLog), and a window's messages with their band
# (MessageCenter, MessageBand) held under the pointer. The message log
# comes with tests/unit/message_log.cmake, the levels with
# notice_level.cmake, the places with notice_places.cmake, the card with
# browser_roles.cmake and the sizes with ui_sizes.cmake.
target_sources(test_app PRIVATE tests/message_band_time.cpp framework/MessageBandTime.cpp
               framework/MessageBandTime.hpp framework/MessageBand.cpp framework/MessageBand.hpp)

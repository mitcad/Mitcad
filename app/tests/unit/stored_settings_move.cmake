# SPDX-License-Identifier: MIT
# The settings' move from an earlier macOS preferences domain (mitcad#3940):
# the native store, in domains of the test's own.
if(APPLE)
  target_sources(test_app PRIVATE tests/stored_settings_move.cpp platform/StoredSettingsMove.hpp
                 platform/macos/StoredSettingsMove.cpp)
  target_link_libraries(test_app PRIVATE "-framework CoreFoundation")
endif()

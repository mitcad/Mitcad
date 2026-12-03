# SPDX-License-Identifier: MIT
# The background sync's words and timing (mitcad#2348): plain Qt Core.
target_sources(test_app PRIVATE tests/background_sync.cpp files/BackgroundSyncText.cpp files/BackgroundSyncText.hpp)

# SPDX-License-Identifier: MIT
# Preferences › Display › Show hints in the message band (mitcad#4535): the
# preference, its settings transfer group, and the band's rules with hints
# kept out (a hint in the history only, every other message shown as
# before): plain Qt Core. The message log comes with
# tests/unit/message_log.cmake, the settings transfer with
# tests/unit/settings_transfer.cmake.
target_sources(test_app PRIVATE tests/message_band_hints.cpp framework/MessageBandHints.cpp
               framework/MessageBandHints.hpp)

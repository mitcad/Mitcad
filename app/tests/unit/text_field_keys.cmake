# SPDX-License-Identifier: MIT
# AltGr's characters stay a text field's, never a shortcut's (mitcad#5457),
# from synthetic key events: plain Qt Widgets.
target_sources(test_app PRIVATE tests/text_field_keys.cpp framework/TextFieldKeys.cpp framework/TextFieldKeys.hpp
               framework/PreviewHold.cpp framework/PreviewHold.hpp)

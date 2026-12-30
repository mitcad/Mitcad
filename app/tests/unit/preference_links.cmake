# SPDX-License-Identifier: MIT
# A field's preference link (mitcad#3246): the mapping from fields to
# settings, the button's texts and keys, the window it opens Preferences in,
# and a setting shown on a test page (opened sub-tab, painted label, focus).
# Qt Widgets on the offscreen platform; the button's sources and the ones it
# calls (the chrome style, the card's flat button, the theme's icons and
# colors, the command definitions, Preferences' search).
target_sources(test_app PRIVATE tests/preference_links.cpp framework/PreferenceLinks.cpp
               framework/PreferenceLinks.hpp framework/KeyboardStop.cpp framework/KeyboardStop.hpp
               framework/ChoiceTileButton.cpp framework/ChoiceTileButton.hpp
               framework/PreferencesSearch.cpp framework/PreferencesSearch.hpp
               framework/Command.cpp framework/ChromeStyle.cpp framework/ChromeStyle.hpp framework/GlassCard.cpp
               framework/GlassCard.hpp framework/WindowStyle.cpp framework/WindowStyle.hpp framework/TestSync.cpp
               framework/TestSync.hpp framework/Dialogs.cpp framework/Dialogs.hpp)
if(WIN32)
  # WindowStyle's frame and TestSync's sync key, as in the app.
  target_sources(test_app PRIVATE platform/windows/WindowsFrame.cpp platform/windows/WindowsTestSync.cpp)
  target_link_libraries(test_app PRIVATE dwmapi)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X keyboard mapping in framework/TestSync.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()

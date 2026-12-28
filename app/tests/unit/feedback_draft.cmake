# SPDX-License-Identifier: MIT
# Send Feedback's draft across a sign-in (mitcad#3295): the form follows the
# route in place and keeps what the user wrote and chose. Qt Widgets on the
# offscreen platform; the form's own sources and the ones it calls that
# test_app has not had (the card's buttons, the chrome style, the UI tests'
# sync, the sizes).
target_sources(test_app PRIVATE tests/feedback_draft.cpp report/ReportDialogs.cpp report/ReportDialogs.hpp
               report/FeedbackRefine.cpp report/FeedbackRefine.hpp framework/GlassCard.cpp
               framework/GlassCard.hpp framework/ChromeStyle.cpp framework/ChromeStyle.hpp
               framework/WindowStyle.cpp framework/WindowStyle.hpp framework/TestSync.cpp
               framework/TestSync.hpp framework/UiSizes.cpp framework/UiSizes.hpp framework/FitToScreen.cpp
               framework/FitToScreen.hpp framework/BusyMark.cpp framework/BusyMark.hpp)
if(WIN32)
  # WindowStyle's frame and TestSync's sync key, as in the app.
  target_sources(test_app PRIVATE platform/windows/WindowsFrame.cpp platform/windows/WindowsTestSync.cpp)
  target_link_libraries(test_app PRIVATE dwmapi)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X keyboard mapping in framework/TestSync.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()

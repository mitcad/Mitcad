# SPDX-License-Identifier: MIT
# The shared picker's choice after the click (mitcad#5955): a chooser that
# deletes the picker's parent or opens a modal box runs after the list's
# own event has returned. Qt Widgets on the offscreen platform; the
# picker's own sources and the ones it calls that test_app has not had
# (the UI tests' sync, the sizes).
target_sources(test_app PRIVATE tests/library_picker_choice.cpp browser/LibraryPicker.cpp
               browser/LibraryPicker.hpp framework/TestSync.cpp framework/TestSync.hpp
               framework/VisibleTextGuard.cpp framework/VisibleTextGuard.hpp framework/UiSizes.cpp
               framework/UiSizes.hpp)
if(WIN32)
  # TestSync's sync key, as in the app.
  target_sources(test_app PRIVATE platform/windows/WindowsTestSync.cpp)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X keyboard mapping in framework/TestSync.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()

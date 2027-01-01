# SPDX-License-Identifier: MIT
# Design Policy within a low screen (GitHub mitcad/Mitcad#2121): the dialog
# itself on the offscreen platform, its policy query answered by the test.
target_sources(test_app PRIVATE tests/policy_dialog_fit.cpp browser/PolicyDialog.cpp browser/PolicyDialog.hpp
               files/NewDesignPreset.cpp files/NewDesignPreset.hpp framework/AppSettings.cpp
               framework/AppSettings.hpp framework/Dialogs.cpp framework/Dialogs.hpp framework/FitToScreen.cpp
               framework/FitToScreen.hpp framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp framework/TestSync.cpp framework/TestSync.hpp)
if(WIN32)
  # TestSync's sync key, as in the app.
  target_sources(test_app PRIVATE platform/windows/WindowsTestSync.cpp)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X keyboard mapping in framework/TestSync.cpp.
  target_link_libraries(test_app PRIVATE X11::xcb)
endif()

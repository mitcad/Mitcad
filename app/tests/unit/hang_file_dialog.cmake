# SPDX-License-Identifier: MIT
# The hang marker's line for a hang inside a file dialog (mitcad#6553).
# framework/Dialogs.cpp, which test_app has for every test, needs the hang
# marker's sources too.
target_sources(test_app PRIVATE tests/hang_file_dialog.cpp framework/Dialogs.cpp framework/Dialogs.hpp
               framework/HangWatchdog.cpp framework/HangWatchdog.hpp
               framework/HangDumpHelper.cpp framework/HangDumpHelper.hpp
               framework/AccessibilityClients.cpp framework/AccessibilityClients.hpp
               framework/AccessibleTree.cpp framework/AccessibleTree.hpp
               framework/SessionLog.cpp framework/SessionLog.hpp
               mcp/AssistantSetup.cpp mcp/AssistantSetup.hpp)
if(WIN32)
  target_link_libraries(test_app PRIVATE dbghelp ole32 psapi)
endif()

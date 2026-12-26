# SPDX-License-Identifier: MIT
# A crash report of a signal another process sent (mitcad#6836): on Linux
# and macOS this test starts itself again as the process that is ended;
# report/ReportText.cpp is in test_app already.
target_sources(test_app PRIVATE tests/crash_sent_signal.cpp)
if(UNIX)
  target_sources(test_app PRIVATE report/CrashHandler.cpp report/CrashHandler.hpp)
endif()

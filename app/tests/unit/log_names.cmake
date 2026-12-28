# SPDX-License-Identifier: MIT
# The users' names in a report's log (mitcad#6885): marked where they are
# logged (mcp/LogNames.hpp), masked by report/ReportText.cpp. That and
# mcp/LogRing.cpp are in test_app already, as are most sources of the
# application's own lines the test reads (place_dialogs.cmake,
# cloud_links.cmake, start_browser.cmake); the others are listed here.
target_sources(test_app PRIVATE tests/log_names.cpp files/BoardInsert.cpp files/BoardInsert.hpp
               drawings/DraftXrefReport.cpp drawings/DraftXrefReport.hpp drawings/DraftRecoverReport.cpp
               drawings/DraftRecoverReport.hpp)

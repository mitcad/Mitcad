# SPDX-License-Identifier: MIT
# The places the UI tests click by are logged for them only (mitcad#6626).
# The sheet's sources come with drawing_sheet_view.cmake, the log ring with
# debug_log.cmake.
target_sources(test_app PRIVATE tests/ui_places_logged.cpp)

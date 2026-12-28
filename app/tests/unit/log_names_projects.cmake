# SPDX-License-Identifier: MIT
# The project lists' names in a report's log (mitcad#7044): the sources it
# reads are in test_app already (log_names.cmake, project_rows.cmake,
# project_browser.cmake).
target_sources(test_app PRIVATE tests/log_names_projects.cpp)

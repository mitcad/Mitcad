# SPDX-License-Identifier: MIT
# The two-extruder print project of a reported four-plate design
# (mitcad#5785), found in h2d-3mf-project-settings-0930/ (or ticket-5785/)
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (h2d-project-settings-reported-test.py): the plates' export to Bambu
# Studio names a bed surface every filament prints on, numbers the
# filaments (filament_self_index), writes the process's values per nozzle
# variant for every variant and keeps the four plates' objects (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.h2d_project_settings_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/h2d-project-settings-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/h2d-project-settings-reported")
  set_tests_properties(cli.h2d_project_settings_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "h2d project settings reported: skipped")
endif()

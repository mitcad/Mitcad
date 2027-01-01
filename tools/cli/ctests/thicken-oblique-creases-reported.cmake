# SPDX-License-Identifier: MIT
# Thicken of a band whose free edge crosses the box's edges at an angle, on
# the reporter's design of MitCad Cloud report #2824 (mitcad#8161), found by its
# content id in cloud-2824/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (thicken-oblique-creases-reported-test.py; skipped without the design; the
# rebuilt band is geometry.thicken_oblique_creases).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.thicken_oblique_creases_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/thicken-oblique-creases-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/thicken-oblique-creases-reported")
  set_tests_properties(cli.thicken_oblique_creases_reported PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "thicken oblique creases reported: skipped")
  if(WIN32)
    set_property(TEST cli.thicken_oblique_creases_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

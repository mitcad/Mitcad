# SPDX-License-Identifier: MIT
# An extrusion up to an object keeps the way it went in the MitCad that saved
# the design (mitcad#7491, MitCad Cloud report 2642), on the reporter's design
# found by its content id in cloud-2642/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (extrude-direction-reported-test.py): as opened, edited,
# with a longer offset, flipped, and saved beside a new extrusion, which goes
# toward its object; the features after it keep what they refer to (skipped
# without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.extrude_direction_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extrude-direction-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/extrude-direction-reported")
  set_tests_properties(cli.extrude_direction_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "extrude direction reported: skipped")
  if(WIN32)
    set_property(TEST cli.extrude_direction_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

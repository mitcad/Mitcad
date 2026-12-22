# SPDX-License-Identifier: MIT
# The bodies of a design's history converted only when the replay asks for
# them and released once it has gone past them (mitcad#5976): the reported
# design of MitCad Cloud report #1997, found in cloud-1997/ under
# MITCAD_MITCAD_REPORTED, imported with the trace on
# (f3d-converted-bodies-released-test.py). The trace says fewer bodies were
# converted while reading than there are and that the replay released the
# conversions of the states behind it; the history has its 27 states, every
# stored body has a body of the import matching it by volume, and no item
# falls back. Before, every state's body the replay asks for was converted
# while reading and kept to the end of the import, through the imports of
# the documents a package's design refers to and every try. Skipped without
# the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.f3d_converted_bodies_released
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/f3d-converted-bodies-released-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/f3d-converted-bodies-released")
  set_tests_properties(cli.f3d_converted_bodies_released PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "f3d converted bodies released: skipped")
endif()

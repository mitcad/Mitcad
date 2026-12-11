# SPDX-License-Identifier: MIT
# A Chamfer of two tangent edges along a narrow sloped face, Tangent Chain
# off, on the reporter's design of MitCad Cloud report #1463 (mitcad#4087),
# found by its content id in cloud-1463/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (chamfer-ramp-vanishing-end-reported-test.py): at 0.2 and
# 0.5 one valid solid with bevels on exactly those two edges, ending flat
# where the sloped face narrows to nothing at the top; with Tangent Chain
# on at 0.5 built or refused in words; each of the two edges alone at 0.2
# and 0.5 bevelled on that edge only, ending flat where it meets the other
# (mitcad#4156) (skipped without the design; the rebuilt corner is
# geometry.chamfer_ramp_vanishing_end).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.chamfer_ramp_vanishing_end_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/chamfer-ramp-vanishing-end-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/chamfer-ramp-vanishing-end-reported")
  set_tests_properties(cli.chamfer_ramp_vanishing_end_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "chamfer ramp vanishing end reported: skipped")
  if(WIN32)
    set_property(TEST cli.chamfer_ramp_vanishing_end_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

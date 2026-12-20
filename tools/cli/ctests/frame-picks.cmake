# SPDX-License-Identifier: MIT
# Straight curve features as lines, points as axis directions, a Y Axis and
# a circular edge for Coordinate System (mitcad#5478, MitCad Cloud report
# #2114) with the geometry kernel (frame-picks-test.py): the reported case
# rebuilt with commands, Plane Through Two Edges of two Straight Curve
# Through Points through the three points and following d4 and d9, the
# frames of the curves, of the points and of X and Y, a curve of several
# pieces and a spline refused in words, a disc's rim as a frame; and the
# reporter's design in cloud-2114/ under MITCAD_MITCAD_REPORTED the same way
# when it is there.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.frame_picks
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/frame-picks-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/frame-picks")
  set_tests_properties(cli.frame_picks PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.frame_picks APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

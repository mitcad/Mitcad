# SPDX-License-Identifier: MIT
# 2D Chamfer along a sloped edge chain (a line and an ellipse rising along
# a ramp beside a wall) on the reporter's design of MitCad Cloud report
# #1463 (mitcad#4157), found by its content id in cloud-1463/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (cam-sloped-chamfer-reported-test.py): 0.5 mm with the design's chamfer
# mill, its tip rising along the chain, and the stock simulation cutting
# the part only where the chamfer is (skipped without the design; the
# rebuilt ramp is in core/cam's chamfer_slope_tests).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.cam_sloped_chamfer_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/cam-sloped-chamfer-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/cam-sloped-chamfer-reported")
  set_tests_properties(cli.cam_sloped_chamfer_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "cam sloped chamfer reported: skipped")
  if(WIN32)
    set_property(TEST cli.cam_sloped_chamfer_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

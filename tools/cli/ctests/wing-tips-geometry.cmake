# SPDX-License-Identifier: MIT
# The six wingtips on symmetric and cambered, tapered and twisted panels
# (mitcad#7196; wing-tips-geometry-test.py) with the real kernel: volumes
# against tools/wing-tips-reference.py, no slits, tangent where docs/wings.md
# says so. geometry.wing_tips has the airfoils' own trailing edge,
# geometry.wing_tips_sharp a sharp one; the first also has the ticket's
# reference wing and a panel with an elliptical chord.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(edge standard sharp)
    set(name geometry.wing_tips)
    if(edge STREQUAL "sharp")
      string(APPEND name "_sharp")
    endif()
    add_test(NAME ${name}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-tips-geometry-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --edge ${edge}
              --work "${CMAKE_CURRENT_BINARY_DIR}/wing-tips-${edge}")
    set_tests_properties(${name} PROPERTIES TIMEOUT 100
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()

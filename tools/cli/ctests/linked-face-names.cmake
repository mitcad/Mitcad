# SPDX-License-Identifier: MIT
# A linked design read again records its faces' names without measuring the
# faces (mitcad#7297, GitHub mitcad/Mitcad#2022; linked-face-names-test.py):
# the report's part of cubes rounded with continuity to curvature, a plate of
# plain holes as the control, and a part linked with its components and a
# threaded rod, a test each, changed after the assembly was saved and opened
# with its results in the store. Each linked body records the names the
# part's own `faces` query lists, in its order, and has the part's surfaces,
# areas, boxes, volume and counts. It prints the time of the links in each
# opening beside that of measuring their faces and judges neither.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part spline holes components)
    set(timeout 100)
    if(APPLE AND part STREQUAL "spline")
      # This case reopens the curvature-continuous part three times. On the
      # release Mac the complete sequence can exceed 100 seconds even alone.
      set(timeout 180)
    endif()
    add_test(NAME cli.linked_face_names.${part}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/linked-face-names-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/linked-face-names-${part}"
              --part ${part})
    set_tests_properties(cli.linked_face_names.${part} PROPERTIES TIMEOUT ${timeout}
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
endif()

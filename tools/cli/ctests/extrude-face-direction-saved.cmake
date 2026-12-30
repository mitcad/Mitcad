# SPDX-License-Identifier: MIT
# An extrusion of a body face up to a plane behind it, its offset longer than
# the way to it, in a design stamped as saved before MitCad 0.97
# (mitcad#7495; extrude-face-direction-saved-test.py, the design made there,
# with the real kernel): it ends in front of the face, as it did, opened,
# edited without a change, and saved and opened again beside a new one, which
# goes toward the plane.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.extrude_face_direction_saved
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extrude-face-direction-saved-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/extrude-face-direction-saved")
  set_tests_properties(cli.extrude_face_direction_saved PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.extrude_face_direction_saved APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

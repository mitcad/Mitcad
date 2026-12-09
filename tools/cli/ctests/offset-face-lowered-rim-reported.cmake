# SPDX-License-Identifier: MIT
# Offset Face lowering the rim of a patterned shelled cylinder 2 mm
# (mitcad#3852, GitHub mitcad/Mitcad#1342) on the reporter's design, found
# by its content id in github-1342/ under MITCAD_MITCAD_REPORTED, with the
# real kernel (offset-face-lowered-rim-reported-test.py): the preview,
# the committed feature and Recompute All ok and timed, one valid solid
# less the ring the rim sweeps, the rim 2 mm lower with its name, every
# face name of the body kept; Press Pull with Continue set to Offset and
# Tangent Chain off the same (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.offset_face_lowered_rim_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/offset-face-lowered-rim-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/offset-face-lowered-rim-reported")
  set_tests_properties(cli.offset_face_lowered_rim_reported PROPERTIES TIMEOUT 1800
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "offset face lowered rim reported: skipped")
  if(WIN32)
    set_property(TEST cli.offset_face_lowered_rim_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

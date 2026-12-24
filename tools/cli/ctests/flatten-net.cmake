# SPDX-License-Identifier: MIT
# Flatten through OCCT (mitcad#6260, flatten-net-test.py): a whole cone
# surface to its apex laid flat as one sector through a seam on its free base
# edge, on the XY plane and in place; a cone with plane triangles as one net
# with two fold lines on BEND_DOWN once the edge between the triangles is
# cut, following its source; a box without its lid as a cross; a ball's face
# refused.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.flatten_net
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/flatten-net-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/flatten-net")
  set_tests_properties(cli.flatten_net PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.flatten_net APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# SPDX-License-Identifier: MIT
# Shell, no face removed, Sharp, of the two stress corpus items of a cone
# whose top's rim and a round notch on it are chamfered (mitcad#5337, S4776
# and S2371, built with the model's commands from the items' numbers): the
# chamfered body one valid solid; the shell one valid hollow solid, or
# refused with a message in words; the shell under 60 s and no hang; on a
# failure the shell trace (MITCAD_SHELL_TRACE) is printed
# (shell-chamfered-notch-on-cone-rim-stress-items-test.py; the reduced body
# is geometry.shell_chamfered_notch_on_cone_rim).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.shell_chamfered_notch_on_cone_rim_stress_items
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-chamfered-notch-on-cone-rim-stress-items-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/shell-chamfered-notch-on-cone-rim-stress-items")
  set_tests_properties(cli.shell_chamfered_notch_on_cone_rim_stress_items PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.shell_chamfered_notch_on_cone_rim_stress_items APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

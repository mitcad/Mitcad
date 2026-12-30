# SPDX-License-Identifier: MIT
# Shell on the reporter's planter of MitCad Cloud report #2555 (mitcad#7190),
# the design in cloud-2555/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (shell-honeycomb-planter-reported-test.py): `rounded`, after its 252 edges
# are rounded, the top removed at 2 mm inside builds one valid solid with
# Tangent Chain off; `refused`, the same with it on or with a 4 mm floor is
# refused in words at once; `sharp`, before they are rounded, builds with the
# 4 mm floor (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part rounded refused sharp)
    add_test(NAME cli.shell_honeycomb_planter_reported.${part}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/shell-honeycomb-planter-reported-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>" --part ${part}
              --work "${CMAKE_CURRENT_BINARY_DIR}/shell-honeycomb-planter-reported")
    set_tests_properties(cli.shell_honeycomb_planter_reported.${part} PROPERTIES TIMEOUT 300
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "shell honeycomb planter reported: skipped")
    if(WIN32)
      set_property(TEST cli.shell_honeycomb_planter_reported.${part} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()

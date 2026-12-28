# SPDX-License-Identifier: MIT
# What is made of a Wing Structure (mitcad#7196) with the real kernel,
# wing-manufacturing-test.py: a rib's DXF outline and holes, the balsa ribs
# nested by material and thickness, STEP and 3MF, the Bill of Materials, the
# mass without the wing and with it as a physical body, and a hole and a
# fillet on a rib and a spar through an edit, against
# tools/wing-structure-reference.py.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_manufacturing
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-manufacturing-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wing-manufacturing")
  set_tests_properties(cli.wing_manufacturing PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.wing_manufacturing APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# SPDX-License-Identifier: MIT
# A fillet that cannot be built, through mitcad-cli mcp (mitcad#7909, GitHub
# #2099): the reported post's foot refused and put right by one array of
# sizes, rebuilt once (mcp-fillet-foot-test.py); its edges not tried one at a
# time once the request has taken too long (mcp-fillet-alone-time-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  # The refusals apart, as they are the slow parts and run beside the others.
  foreach(part quick refused sweep)
    add_test(NAME mcp.fillet_foot_${part}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-fillet-foot-test.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-fillet-foot-${part}" --part ${part})
    set_tests_properties(mcp.fillet_foot_${part} PROPERTIES TIMEOUT 300
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  endforeach()
  add_test(NAME mcp.fillet_alone_time
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-fillet-alone-time-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-fillet-alone-time")
  set_tests_properties(mcp.fillet_alone_time PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

# SPDX-License-Identifier: MIT
# A crossed knurl's build time against a modelled thread's (mitcad#4861;
# knurl-thread-time-test.py): the crossed knurl with raised points of pitch
# 1.0 on a shaft 20 across and 30 long takes at most the time of a modelled
# M20x2.5 thread on the same shaft in the same run (once more when it is
# over, the shorter times counting), and the knurled shaft has the volume
# of the standard's geometry. The same knurl on 15 mm of a third shaft (a
# band that ends inside its face, mitcad#4994) takes at most the thread's
# time too. The knurl's phases are printed.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.knurl_thread_time
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/knurl-thread-time-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/knurl-thread-time")
  set_tests_properties(cli.knurl_thread_time PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.knurl_thread_time APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# SPDX-License-Identifier: MIT
# A knurl on a head after a modelled thread on its stud, as in MitCad Cloud
# report #2576 (mitcad#7290, knurl-after-thread-reported-test.py): made with
# the thread 23 mm long, 22 mm and 23 mm again, after Recompute All and
# reopening, and with the knurl before the thread, each one valid solid with
# the whole band knurled. The test builds the component itself and is never
# skipped; the reporter's own file, in cloud-2576/ under
# MITCAD_MITCAD_REPORTED, goes through the same where it is stored.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.knurl_after_thread_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/knurl-after-thread-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/knurl-after-thread-reported")
  set_tests_properties(cli.knurl_after_thread_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.knurl_after_thread_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

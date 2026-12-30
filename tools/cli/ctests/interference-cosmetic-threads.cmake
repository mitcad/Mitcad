# SPDX-License-Identifier: MIT
# Mating cosmetic threads in the interference check (mitcad#6575): the ring
# they share excused and nothing else, threads that differ told, linked,
# nested and turned rods as their copies, one its design's root places
# away from its origin (mitcad#7255), rods copied by a pattern and a
# mirror (mitcad#6615), also at another size (mitcad#7033), rods joined to
# a head and scaled, linked (mitcad#7418) and the design's own
# (mitcad#7420), a taper pipe thread that a head partly closes
# (mitcad#7638), kept checks opened again
# (interference-cosmetic-threads-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.interference_cosmetic_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/interference-cosmetic-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/interference-cosmetic-threads")
  set_tests_properties(cli.interference_cosmetic_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

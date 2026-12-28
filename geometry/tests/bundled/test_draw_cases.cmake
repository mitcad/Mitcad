# SPDX-License-Identifier: MIT
# DRAW scripts on the DRAWEXE of the build's OCCT port (mitcad#7077, Linux;
# docs/development.md, "DRAW cases on the built port"): it is there with
# MITCAD_OCCT_DRAW alone, and every test but the stand-in's is skipped
# without it (exit status 77). Scripts; no program of the bundles runs.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  find_package(Python3 COMPONENTS Interpreter QUIET)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND Python3_Interpreter_FOUND)
  set(draw_tools "${PROJECT_SOURCE_DIR}/tools/draw-cases")
  get_filename_component(draw_occt "${OpenCASCADE_DIR}/../.." ABSOLUTE)
  set(draw_program "none")
  if(MITCAD_OCCT_DRAW)
    set(draw_program "${draw_occt}/tools/opencascade/draw.sh")
    if(NOT EXISTS "${draw_program}")
      message(FATAL_ERROR "MITCAD_OCCT_DRAW: the installed OCCT has no ${draw_program}")
    endif()
  endif()
  # DRAWEXE starts without a display, rounds a box and runs on this OCCT.
  add_test(NAME geometry.draw_runs
    COMMAND "${Python3_EXECUTABLE}" "${draw_tools}/draw_cases.py" runs --draw "${draw_program}"
      --work "${CMAKE_CURRENT_BINARY_DIR}/draw/runs" --occt-lib "${draw_occt}/lib")
  # The same two on synthetic cases of our own, one that passes and one that
  # fails against its table; and the runner alone, with a stand-in for
  # DRAWEXE, in every build.
  add_test(NAME geometry.draw_self_test
    COMMAND "${Python3_EXECUTABLE}" "${draw_tools}/test_draw_cases.py" --draw "${draw_program}"
      --work "${CMAKE_CURRENT_BINARY_DIR}/draw/self-test")
  add_test(NAME geometry.draw_runner
    COMMAND "${Python3_EXECUTABLE}" "${draw_tools}/test_draw_cases.py"
      --work "${CMAKE_CURRENT_BINARY_DIR}/draw/runner")
  # What the tests that start DRAWEXE are run again for: the port, whose hash
  # changes with every patch. A cluster node that runs them needs the system's
  # Tcl/Tk 8.6 and the cases' folders, as the machine of the run does.
  set(draw_port "")
  if(EXISTS "${OpenCASCADE_DIR}/vcpkg_abi_info.txt")
    file(SHA256 "${OpenCASCADE_DIR}/vcpkg_abi_info.txt" draw_port)
  endif()
  set(draw_environment "PYTHONDONTWRITEBYTECODE=1;MITCAD_OCCT_PORT=${draw_port}")
  set_tests_properties(geometry.draw_runs PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 120
    ENVIRONMENT "${draw_environment}" REQUIRED_FILES "${draw_tools}/runs.tcl")
  set_tests_properties(geometry.draw_self_test PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 300
    ENVIRONMENT "${draw_environment}"
    REQUIRED_FILES "${draw_tools}/self-test;${draw_tools}/draw_cases.py;${draw_tools}/shared-case.tcl;${draw_tools}/occt-case.tcl;${draw_tools}/occt-judge.tcl")

  # The two folders of cases against the tables stored beside them, eight
  # cases at once (PROCESSORS and JOBS of draw_cases.py agree), in parts of
  # about equal time, a test each, so that none holds a check up and the
  # nodes share them. draw_test(<shared|occt> <the test's last part> <I/N>
  # <time limit> <peak of memory> [options of draw_cases.py])
  function(draw_test kind name part timeout peak)
    set(scripts "${draw_tools}/${kind}-case.tcl")
    if(kind STREQUAL "occt")
      list(APPEND scripts "${draw_tools}/occt-judge.tcl")
    endif()
    add_test(NAME geometry.draw_${kind}.${name}
      COMMAND "${Python3_EXECUTABLE}" "${draw_tools}/draw_cases.py" ${kind} --draw "${draw_program}"
        --work "${CMAKE_CURRENT_BINARY_DIR}/draw/${kind}/${name}" --part ${part} ${ARGN})
    set_tests_properties(geometry.draw_${kind}.${name} PROPERTIES SKIP_RETURN_CODE 77
      TIMEOUT ${timeout} PROCESSORS 8
      ENVIRONMENT "${draw_environment};MITCAD_TEST_PEAK=${peak}" REQUIRED_FILES "${scripts}")
  endfunction()
  # In every check: about a minute each.
  set(draw_number 0)
  foreach(draw_part IN ITEMS a b c d e f)
    math(EXPR draw_number "${draw_number} + 1")
    draw_test(shared ${draw_part} ${draw_number}/6 900 3000M --long skip --limit 300)
  endforeach()
  # In the twice-daily category, a line each in tools/test-categories.tsv
  # (letters, since numbered parts would need a family declared there): the
  # long cases (draw-long.txt beside them) and OCCT's groups. Eight at once a
  # long case took 1.4 to 3.1 times what it takes alone, and one of 15 minutes
  # alone belongs in the list: 45 minutes a case.
  draw_test(shared long 1/1 7200 8000M --long only --limit 2700)
  set(draw_number 0)
  foreach(draw_part IN ITEMS a b c d e f g h)
    math(EXPR draw_number "${draw_number} + 1")
    draw_test(occt ${draw_part} ${draw_number}/8 3600 3000M)
  endforeach()
  set_tests_properties(geometry.draw_runner PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()

# SPDX-License-Identifier: MIT
# The time scale of a slower machine (mitcad#2683): MITCAD_TEST_TIME_SCALE
# in the environment when the build is configured, a whole number from 1 to
# 100 (1 when unset or empty), multiplies every ctest's TIMEOUT, so that a
# slower machine's full check does not fail on its speed alone. A test
# without a TIMEOUT gets ctest's default of 1500 s times the factor; a
# TIMEOUT of 0 (no limit) stays. With the factor 1 no test is touched.
#
# ctest has no factor of its own, and a test's TIMEOUT wins over every
# default it takes, so the factor is applied here, when the build is
# configured: tools/check-all.sh configures every run with its variable. The
# factor applied is written to <build>/test-time-scale.txt, which
# mitcad-testrun compares with the variable of its own run (a build
# configured with another factor is named in its report). The tests that
# check their own speed and the corpus children read the variable when they
# run (docs/development.md, "A slower machine").
#
# Setting a test's property from another directory needs CMake 3.28; with
# an older CMake the timeouts stay as they are, with a warning.
include_guard(GLOBAL)

# _mitcad_directory_tests(<dir> <out>): "<dir>|<test>" for every test of DIR
# and of its subdirectories.
function(_mitcad_directory_tests dir out)
  get_property(tests DIRECTORY "${dir}" PROPERTY TESTS)
  set(found "")
  foreach(test IN LISTS tests)
    list(APPEND found "${dir}|${test}")
  endforeach()
  get_property(subdirectories DIRECTORY "${dir}" PROPERTY SUBDIRECTORIES)
  foreach(subdirectory IN LISTS subdirectories)
    _mitcad_directory_tests("${subdirectory}" sub_found)
    list(APPEND found ${sub_found})
  endforeach()
  set(${out} "${found}" PARENT_SCOPE)
endfunction()

# mitcad_scale_test_timeouts(): every test's TIMEOUT times the factor; after
# every add_subdirectory and test registration, so that it sees every test.
function(mitcad_scale_test_timeouts)
  set(scale "$ENV{MITCAD_TEST_TIME_SCALE}")
  if(scale STREQUAL "")
    set(scale 1)
  elseif(NOT scale MATCHES "^([1-9][0-9]?|100)$")
    message(FATAL_ERROR "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"${scale}\"")
  endif()
  if(scale GREATER 1 AND CMAKE_VERSION VERSION_LESS 3.28)
    message(WARNING "MITCAD_TEST_TIME_SCALE is ${scale}, but scaling the tests' timeouts needs CMake 3.28 "
                    "(this is ${CMAKE_VERSION}): they stay as they are")
    set(scale 1)
  endif()
  file(WRITE "${CMAKE_BINARY_DIR}/test-time-scale.txt" "${scale}\n")
  if(scale EQUAL 1)
    return()
  endif()
  _mitcad_directory_tests("${CMAKE_SOURCE_DIR}" entries)
  set(scaled 0)
  set(kept "")
  foreach(entry IN LISTS entries)
    string(FIND "${entry}" "|" bar REVERSE)
    string(SUBSTRING "${entry}" 0 ${bar} dir)
    math(EXPR after "${bar} + 1")
    string(SUBSTRING "${entry}" ${after} -1 test)
    get_property(timeout TEST "${test}" DIRECTORY "${dir}" PROPERTY TIMEOUT)
    # An unset property leaves the variable undefined, and an unquoted
    # undefined name in if() is the word itself ("timeout"), which is not
    # empty: the value is compared quoted (mitcad#2835).
    if("${timeout}" STREQUAL "")
      set(timeout 1500)
    endif()
    if(NOT "${timeout}" MATCHES "^[0-9]+$")
      # A generator expression or a fraction: left as it is, and named.
      list(APPEND kept "${test}")
      continue()
    endif()
    math(EXPR timeout "${timeout} * ${scale}")
    set_property(TEST "${test}" DIRECTORY "${dir}" PROPERTY TIMEOUT "${timeout}")
    math(EXPR scaled "${scaled} + 1")
  endforeach()
  message(STATUS "Test time scale ${scale} (MITCAD_TEST_TIME_SCALE): the timeouts of ${scaled} tests "
                 "${scale} times as long")
  if(kept)
    list(JOIN kept ", " kept)
    message(STATUS "Test time scale: timeouts not whole seconds, not scaled: ${kept}")
  endif()
endfunction()

# The check script's time scale and its log head (tools/test-time-scale.sh).
if(BUILD_TESTING AND NOT WIN32)
  find_program(BASH_EXECUTABLE bash)
  if(BASH_EXECUTABLE)
    add_test(NAME repo.test-time-scale
             COMMAND "${BASH_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/../tools/test-time-scale.sh" --self-test)
  endif()
endif()

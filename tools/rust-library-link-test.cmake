# SPDX-License-Identifier: MIT
# The Rust library's second name in the build folder (mitcad#7757,
# cmake/LinkOrCopy.cmake), on small files dated to 2020:
#
# - it is cargo's file itself, not a copy written beside it;
# - a library cargo built again is taken, and is newer than what was linked
#   with the one before, also when cargo's file is old;
# - one with the same contents changes nothing: nothing is linked again.
#
#   cmake -DWORK=<folder> -P tools/rust-library-link-test.cmake
#
# The ctest repo.rust_library_link (Linux and macOS).
cmake_minimum_required(VERSION 3.24)
file(MAKE_DIRECTORY "${WORK}")
set(cargo "${WORK}/cargo.a")
set(built "${WORK}/built.a")
set(failures 0)

function(date_to_2020 file)
  execute_process(COMMAND touch -t 202006151200 "${file}" COMMAND_ERROR_IS_FATAL ANY)
endfunction()

# As cargo leaves it: another file put in the old one's place.
function(cargo_builds contents)
  file(WRITE "${WORK}/new.a" "${contents}")
  date_to_2020("${WORK}/new.a")
  file(RENAME "${WORK}/new.a" "${cargo}")
endfunction()

# Runs the script, then: is BUILT cargo's file (LINKED), dated to 2020 (OLD),
# with the CONTENTS?
function(expect description linked old contents)
  execute_process(
    COMMAND "${CMAKE_COMMAND}" "-DSOURCE=${cargo}" "-DTARGET=${built}"
            -P "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../cmake/LinkOrCopy.cmake"
    RESULT_VARIABLE status)
  execute_process(COMMAND test "${cargo}" -ef "${built}" RESULT_VARIABLE other_file)
  set(is_linked FALSE)
  if(other_file EQUAL 0)
    set(is_linked TRUE)
  endif()
  file(TIMESTAMP "${built}" year "%Y")
  set(is_old FALSE)
  if(year EQUAL 2020)
    set(is_old TRUE)
  endif()
  file(READ "${built}" got)
  if(status EQUAL 0 AND is_linked STREQUAL linked AND is_old STREQUAL old AND got STREQUAL contents)
    message("ok   ${description}")
  else()
    message("FAIL: ${description}: status ${status}, cargo's file ${is_linked}, "
            "its old time ${is_old}, contents ${got}")
    math(EXPR failures "${failures} + 1")
    set(failures ${failures} PARENT_SCOPE)
  endif()
endfunction()

cargo_builds("before")
execute_process(COMMAND "${CMAKE_COMMAND}" "-DSOURCE=${cargo}" "-DTARGET=${built}"
                -P "${CMAKE_CURRENT_LIST_DIR}/../cmake/LinkOrCopy.cmake")
cargo_builds("one")
expect("a library built again is linked, and is new" TRUE FALSE "one")
date_to_2020("${built}")
expect("the same file is left as it is" TRUE TRUE "one")
cargo_builds("one")
expect("one with the same contents changes nothing" FALSE TRUE "one")
cargo_builds("two")
expect("the next change is linked, and is new" TRUE FALSE "two")

if(failures)
  message(FATAL_ERROR "${failures} checks of the Rust library's link failed")
endif()

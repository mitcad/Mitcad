# SPDX-License-Identifier: MIT
# Gives the file SOURCE a second name TARGET without writing its contents
# again (mitcad#7757, cmake/RustLibraryLink.cmake): a hard link, and a copy
# only where the file system has none (another disk).
#
#   cmake -DSOURCE=<file> -DTARGET=<file> -P cmake/LinkOrCopy.cmake
#
# A TARGET with the same contents stays as it is, its time too, so that
# nothing is linked again for it (as `cmake -E copy_if_different`). A new one
# gets the time of now: SOURCE may be an older build's file that cargo took
# out again, and what was linked since would look newer than it. The time is
# SOURCE's too then, as they are one file; cargo compares its sources with a
# file of its own, not with this one.
#
# For hosts with `test` (Linux, macOS).
cmake_minimum_required(VERSION 3.24)

foreach(name SOURCE TARGET)
  if(NOT ${name})
    message(FATAL_ERROR "LinkOrCopy.cmake needs -D${name}=<file>")
  endif()
endforeach()
if(NOT EXISTS "${SOURCE}")
  message(FATAL_ERROR "${SOURCE} is not there")
endif()

if(EXISTS "${TARGET}")
  # The same file already: told without reading it.
  execute_process(COMMAND test "${SOURCE}" -ef "${TARGET}" RESULT_VARIABLE other_file)
  if(other_file EQUAL 0)
    return()
  endif()
  execute_process(COMMAND "${CMAKE_COMMAND}" -E compare_files "${SOURCE}" "${TARGET}"
                  RESULT_VARIABLE differs OUTPUT_QUIET ERROR_QUIET)
  if(differs EQUAL 0)
    return()
  endif()
endif()

# (An older TARGET is removed first, not written into.)
file(CREATE_LINK "${SOURCE}" "${TARGET}" RESULT failed COPY_ON_ERROR)
if(NOT failed EQUAL 0)
  message(FATAL_ERROR "cannot link or copy ${SOURCE} to ${TARGET}: ${failed}")
endif()
file(TOUCH_NOCREATE "${TARGET}")

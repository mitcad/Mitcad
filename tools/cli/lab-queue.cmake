# SPDX-License-Identifier: MIT
# The lab queue of a corpus (mitcad#2739). A corpus test asserts that each
# file it checks comes in fully parametric: no item falls back (comes in as
# the bodies stored in the file). A file known to fall back tests nothing,
# so it leaves the test and waits in the corpus folder's `lab-queue.txt`
# (beside its index, kept with the files, never in the repository) for the
# import lab; the test skips it and prints one line on the queue. A line
# per file, its fields separated by tabs:
#
#   <file>	<its fallback items>	<the date it was queued>	<what is known>
#
# <file> is the file as the test names it on its own lines (an .ipt's
# folder and name, a FreeCAD document's folder and name, a design's content
# id, a reference model's id); lines starting with `#` are comments. A file
# leaves the queue when the import lab gets it fully parametric: its line
# goes, and its narrow test (that file, its exact expectations) comes with
# the fix (docs/development.md, "The lab queue").
#
#   include(lab-queue.cmake)
#   lab_queue_read(<out> <folder>...)   the files queued in the folders
#   lab_queue_line(<prefix> <file>...)  the test's line on those it left out

# The files queued in the folders' lab-queue.txt files (each one at most
# once).
function(lab_queue_read out)
  set(queued "")
  foreach(folder IN LISTS ARGN)
    if(NOT EXISTS "${folder}/lab-queue.txt")
      continue()
    endif()
    file(READ "${folder}/lab-queue.txt" text)
    # Semicolons and brackets would split the lines of a CMake list.
    string(REPLACE ";" "," text "${text}")
    string(REPLACE "[" "(" text "${text}")
    string(REPLACE "]" ")" text "${text}")
    string(REPLACE "\r" "" text "${text}")
    string(REPLACE "\n" ";" lines "${text}")
    foreach(line IN LISTS lines)
      if(line MATCHES "^[ \t]*(#|$)")
        continue()
      endif()
      string(REGEX REPLACE "\t.*$" "" name "${line}")
      string(STRIP "${name}" name)
      if(name)
        list(APPEND queued "${name}")
      endif()
    endforeach()
  endforeach()
  if(queued)
    list(REMOVE_DUPLICATES queued)
  endif()
  set(${out} "${queued}" PARENT_SCOPE)
endfunction()

# The one line on the files a run left out for the queue.
function(lab_queue_line prefix)
  set(left_out ${ARGN})
  list(LENGTH left_out count)
  if(count GREATER 0)
    list(JOIN left_out ", " names)
    message("${prefix}: ${count} files in the lab queue (they fall back to stored bodies), not checked: ${names}")
  endif()
endfunction()

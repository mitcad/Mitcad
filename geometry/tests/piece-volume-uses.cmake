# SPDX-License-Identifier: MIT
# What becomes of a piece of a body in geometry/src/replace.cpp (kept, left
# out, inside the body or outside it) is decided by piece_volume and
# shared_volume, never by the quick integration alone, whose error on
# free-form faces can be more than a thin piece has (mitcad#7198). Reads the
# source: every line that takes a quick volume must be one of these.
#
#   cmake -DSOURCE=<replace.cpp> -P piece-volume-uses.cmake
file(READ "${SOURCE}" text)
# Brackets and semicolons would join and divide a CMake list's items.
string(REPLACE ";" "," text "${text}")
string(REPLACE "[" "(" text "${text}")
string(REPLACE "]" ")" text "${text}")
string(REGEX MATCHALL "[^\n]*(volume_of\\(|volume_inside\\([^\n]*false\\))[^\n]*" uses "${text}")
set(known
  # piece_volume itself, and volume_inside where the caller chose.
  "const double quick = volume_of\\(piece\\)"
  "return precise \\? precise_volume\\(\\*common\\) : volume_of\\(\\*common\\)"
  # inside_share: only for a cell the quick integration measures.
  "inside = volume_inside\\(body, cell, false\\)"
  # replace_by_slab: checked by quick_volume_uncertain right after.
  "whole_cells \\? precise_volume\\(cell.solid\\) : volume_of\\(cell.solid\\)"
  # Whether there is any volume at all, either sign.
  "std::abs\\(volume_of\\((s.Current\\(\\)|taken->occt\\(\\)|added->occt\\(\\)|removed->occt\\(\\))\\)\\) > none"
  # The size a share is taken of.
  "const double whole = std::max\\("
  # The trace.
  "std::snprintf\\(")
list(LENGTH uses count)
if(count LESS 8)
  message(FATAL_ERROR "found ${count} uses of the quick volume in ${SOURCE}: the search no longer reads it")
endif()
foreach(use IN LISTS uses)
  set(found FALSE)
  foreach(pattern IN LISTS known)
    if(use MATCHES "${pattern}")
      set(found TRUE)
    endif()
  endforeach()
  if(NOT found)
    message(SEND_ERROR "a quick volume decides here, use piece_volume or shared_volume: ${use}")
  endif()
endforeach()

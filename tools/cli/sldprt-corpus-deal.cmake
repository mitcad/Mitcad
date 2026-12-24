# SPDX-License-Identifier: MIT
# How the .sldprt corpus is dealt to its tests (mitcad#6059), for
# sldprt-corpus.cmake and the tests' registration: by the times of
# sldprt-corpus-times.txt, not by the files' sizes, which say little about
# them. A test runs two or more imports at once and takes about half its
# imports' time, never less than its longest; on a machine whose cores are
# all busy it takes up to twice its imports' time.

# A part of this many seconds or more is slow: imported by the
# sldprt.corpus_slow.* tests, twice a day.
set(SLDPRT_SLOW_SECONDS 30)
# The number of sldprt.corpus.* tests: 24 to 40 s of imports each, so that
# one stays under 100 s on a busy machine too.
set(SLDPRT_CORPUS_TESTS 48)

# The number of sldprt.corpus_slow.* tests for these slow parts: two parts
# each at most, so that a test takes about its longest part's time, and no
# test without a part (none at all without a slow part, mitcad#6195).
function(sldprt_corpus_slow_tests out)
  # (ARGC counts `out` too: (parts + 1) / 2, rounded up.)
  math(EXPR tests "${ARGC} / 2")
  set(${out} ${tests} PARENT_SCOPE)
endfunction()

# Reads the times: sldprt_timed_slow and sldprt_timed_other (ids, the
# longest first), and for each id sldprt_seconds_<id> and sldprt_bytes_<id>.
function(sldprt_corpus_times_read file)
  file(STRINGS "${file}" lines REGEX "^[0-9a-f]")
  set(keys "")
  foreach(line IN LISTS lines)
    if(NOT line MATCHES "^([0-9a-f]+) ([0-9]+) ([0-9]+)$")
      message(FATAL_ERROR "${file}: not \"<id> <bytes> <seconds>\": ${line}")
    endif()
    set(id "${CMAKE_MATCH_1}")
    set(bytes "${CMAKE_MATCH_2}")
    set(seconds "${CMAKE_MATCH_3}")
    string(LENGTH "${id}" id_length)
    if(NOT id_length EQUAL 8)
      message(FATAL_ERROR "${file}: an id has 8 hex digits: ${line}")
    endif()
    if(DEFINED seen_${id})
      message(FATAL_ERROR "${file}: ${id} is listed twice")
    endif()
    set(seen_${id} TRUE)
    set(sldprt_seconds_${id} "${seconds}" PARENT_SCOPE)
    set(sldprt_bytes_${id} "${bytes}" PARENT_SCOPE)
    list(APPEND keys "${seconds}:${id}")
  endforeach()
  list(SORT keys COMPARE NATURAL ORDER DESCENDING)
  set(slow "")
  set(other "")
  foreach(key IN LISTS keys)
    string(REGEX MATCH "^([0-9]+):(.*)$" unused "${key}")
    if(CMAKE_MATCH_1 LESS SLDPRT_SLOW_SECONDS)
      list(APPEND other "${CMAKE_MATCH_2}")
    else()
      list(APPEND slow "${CMAKE_MATCH_2}")
    endif()
  endforeach()
  set(sldprt_timed_slow "${slow}" PARENT_SCOPE)
  set(sldprt_timed_other "${other}" PARENT_SCOPE)
endfunction()

# Deals ids (the longest first) to `tests` tests, each to the one with the
# least time so far: sldprt_dealt_<k> (ids) and sldprt_dealt_<k>_seconds.
function(sldprt_corpus_deal tests)
  foreach(k RANGE 1 ${tests})
    set(dealt_${k} "")
    set(sum_${k} 0)
  endforeach()
  foreach(id IN LISTS ARGN)
    set(least 1)
    foreach(k RANGE 1 ${tests})
      if(sum_${k} LESS sum_${least})
        set(least ${k})
      endif()
    endforeach()
    list(APPEND dealt_${least} "${id}")
    math(EXPR sum_${least} "${sum_${least}} + ${sldprt_seconds_${id}}")
  endforeach()
  foreach(k RANGE 1 ${tests})
    set(sldprt_dealt_${k} "${dealt_${k}}" PARENT_SCOPE)
    set(sldprt_dealt_${k}_seconds "${sum_${k}}" PARENT_SCOPE)
  endforeach()
endfunction()

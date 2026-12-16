# SPDX-License-Identifier: MIT
# The rows of f3d.corpus_designs (f3d-designs.cmake), one file per design in
# tools/cli/f3d-designs/ (mitcad#4252): parallel branches that add or change
# designs then touch files of their own, not one shared list. The test reads
# the folder each time it runs (a new design is checked without a
# re-configure; the configure step reads it too, for the parts' timeouts,
# and runs again by itself when a row file is added or changed), and a row
# file that cannot be read fails its own design, named by its file; the
# other designs are still checked.
#
# A row file is `<id>.txt`, <id> the design's content id (the first 8 hex
# digits of its SHA-256), or `<id>-outside.txt`: the same content checked
# from its copy outside any reference folder, where `<id>.txt` with
# `reference folder: yes` checks the folder's copy (mitcad#4243; the row's
# id is then `<id>-outside`). Lines starting with `#` are comments (what the
# design is and what its items needed, with the tickets); the others are
# `<key>: <value>`, each key at most once:
#
#   parametric: <items>         the items that come in parametric (required)
#   inferred: <items>           items whose modelling inputs may be inferred
#                               from the history instead of read
#   time limit: <seconds>       the import takes no longer (seconds in a
#                               release build, SLOWER times that otherwise)
#   volume tolerance: <ratio>   every body stored in the file has a body in
#                               the import within this relative volume, and
#                               every body the file hides is hidden
#   retried: <items>            items that may be parametric after a retry
#                               on the file's exact state
#   replay matches: yes         the replay's own final bodies match those
#                               the file stores, face counts included (the
#                               report's `replay_result` "matching", not
#                               "differs"; mitcad#4313)
#   surface deviation: <mm>     every body stored in the file has a body in
#                               the import whose surface lies within this
#                               distance of the stored body's (the body
#                               comparison's largest distance between the
#                               surfaces, the report's `max_deviation`;
#                               mitcad#4677); without it, every distance
#                               the comparison measured is within the
#                               import's geometric tolerance (0.01 mm,
#                               mitcad#4794), so a row gives it only for a
#                               known difference beyond, its ticket named
#   face difference: <faces>    the final bodies' face counts differ from
#                               those of the bodies stored in the file by
#                               at most this many faces in all (the sum
#                               over the stored bodies; mitcad#4794): a
#                               known difference, its cause and ticket
#                               named in the row's comments; 0, the
#                               file's face counts, when left out. A body
#                               with fewer faces than the file's by no
#                               more than the file's splits and slivers
#                               (the report's `file_split_faces`,
#                               mitcad#4832) has the file's faces
#   reference folder: yes     the design is checked from its copy in a
#                               reference folder (`<design> vN.refs` beside
#                               the design it was made for), whose derives
#                               find that design there; other copies of the
#                               same content are not it (mitcad#4185)
#   out of the test: <why>      the design is not checked (one line on the
#                               test's output names it); the rest of the row
#                               stays for its return
#   check time: <seconds>       the design's known-good time in a bundle
#                               check (its child's wall time in a debug
#                               build beside the other tests; whole
#                               seconds; never raised to fit a slowed
#                               design): the designs are split into the
#                               ctests f3d.corpus_designs.1 to .N by it and
#                               each part's TIMEOUT comes from it
#                               (mitcad#4782); F3D_DESIGN_DEFAULT_SECONDS
#                               when left out
#   check memory: <MiB>         the design's known-good peak memory in a
#                               check (whole MiB, no unit; the largest of
#                               the 10.12.2026 checks, never a later, grown
#                               peak), given for a design whose
#                               import needs over 2 GiB: a part's children
#                               may commit twice its designs' largest
#                               (f3d-designs.cmake), as the test runner
#                               gives a corpus test with a history; a part
#                               without its own history yet would otherwise
#                               get 4 GiB, too little for them (mitcad#4782)
#
# <items> are comma separated, no spaces: an item's name or its place on the
# timeline, `#<index>` (names a user gave items stay out of the rows,
# mitcad#719). Adding a design adds its row file, changing one edits it,
# removing one removes it; nothing else names the designs.
#
#   include(f3d-design-rows.cmake)
#   f3d_design_rows_read(<folder> [<id>])
#
# reads every row file of <folder> (or only <id>'s) and sets, in the
# caller's scope:
#
#   f3d_designs              the rows read, by id: `<id>|<parametric>|
#                            <inferred>|<time limit>|<volume tolerance>|
#                            <retried>|<replay matches>|<surface
#                            deviation>|<check time>|<face difference>`
#                            (empty fields for keys not given; `yes` for
#                            replay matches)
#   f3d_check_memory         `<id>:<MiB>` of the rows with `check memory`
#   f3d_in_reference_folder  the ids with `reference folder: yes`
#   f3d_out_of_test          the ids with `out of the test`, not in
#                            f3d_designs
#   f3d_row_problems         one line per row file that cannot be read,
#                            naming the file (its design is in none of the
#                            lists above)
#
#   f3d_design_parts(<parts> <rows>...)
#
# deals the rows (as f3d_designs holds them) into <parts> parts of about the
# same time by their check times (mitcad#4782): the longest design first,
# each into the part with the least time so far (the lowest number on a
# tie; designs of the same time by their ids), then gives a part left empty
# or with one design the shortest design of the part with the most (while
# one has more than two). Sets, in the caller's scope, for k from 1 to
# <parts>:
#
#   f3d_part_<k>             the rows of part k
#   f3d_part_<k>_seconds     the sum of their check times
#   f3d_part_<k>_longest     the longest of their check times
#   f3d_part_<k>_timeout     the part's ctest TIMEOUT from them
#                            (f3d_design_part_timeout)
#
#   f3d_design_deal(<parts> <rows>...)
#
# what the configure step (each part's TIMEOUT) and each part's run (its own
# designs) both call, so that they deal alike: the rows less the designs in
# the lab queue of the corpus folders the environment names (never checked,
# so not dealt; mitcad#2739), dealt by f3d_design_parts. Sets the same
# variables and f3d_queued_rows, the rows left out.
#
#   f3d_design_folders(<out>)
#
# the folders MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP name, with the
# reported files' folders beside them (mitcad#1175).
#
#   f3d_design_body_checks(<report> <id> <surface deviation> <face difference>)
#
# checks a design's final bodies in its import report (the JSON of
# mitcad-cli import-f3d --report) against the bodies stored in the file, as
# the row's fields give them (mitcad#4794): every distance between their
# surfaces the comparison measured (`max_deviation`) within <surface
# deviation> mm, each stored body measured; with <surface deviation> empty,
# within the report's `geometric_tolerance` (0.01 mm), bodies not measured
# left out; and their face counts (`mitcad_faces` against `file_faces`)
# apart by at most <face difference> faces in all (empty: 0), a body with
# fewer faces than the file's by no more than its `file_split_faces` (the
# file's splits and slivers, mitcad#4832) not apart. Sets, in the
# caller's scope, f3d_body_problems (one line per failure, starting with
# <id>) and f3d_body_notes (a face difference smaller than the row's, to
# lower the row; not a failure).
#
#   f3d_design_files_table(<out> <table> MEMORY <id:MiB>... ROWS <rows>...)
#
# the table of the designs' expected times and peaks that the parallel run
# reads (MITCAD_CORPUS_FILES: a line each, the id, seconds and peak bytes,
# tab-separated; mitcad#4837): <table>, the test runner's from the
# designs' last runs (empty without one), and for each of <rows> not in it
# a line from its row: its `check time:` (F3D_DESIGN_DEFAULT_SECONDS when
# left out) and its `check memory:` from the MEMORY entries (as
# f3d_check_memory holds them), else F3D_DESIGN_DEFAULT_PEAK_MIB, as a
# design without that key stays under 2 GiB. The runner starts the longest
# first by it and holds a child beside others back only while the memory
# available does not exceed its reserve by the child's expected peak: with
# no table every child was expected at the limit per child (4 GiB or more
# here), and on the cluster's nodes, with 2 to 5 GiB available beside their
# 2 GiB reserve, a part's designs ran one after another and the part past
# its TIMEOUT, which counts two at once.

include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")

# One row file: sets f3d_row_id, f3d_row, f3d_row_reference, f3d_row_out and
# f3d_row_problem in the caller's scope.
function(f3d_design_row_read path shown)
  set(f3d_row_id "" PARENT_SCOPE)
  set(f3d_row "" PARENT_SCOPE)
  set(f3d_row_reference FALSE PARENT_SCOPE)
  set(f3d_row_out FALSE PARENT_SCOPE)
  set(f3d_row_memory "" PARENT_SCOPE)
  set(f3d_row_problem "" PARENT_SCOPE)
  set(hex "[0-9a-f]")
  get_filename_component(name "${path}" NAME)
  if(IS_DIRECTORY "${path}" OR NOT name MATCHES "^(${hex}${hex}${hex}${hex}${hex}${hex}${hex}${hex}(-outside)?)\\.txt$")
    set(f3d_row_problem "${shown}: not a row file (a row file is named by its design's content id, 8 hex digits, and .txt, or -outside.txt)"
        PARENT_SCOPE)
    return()
  endif()
  set(id "${CMAKE_MATCH_1}")
  if(NOT EXISTS "${path}")
    set(f3d_row_problem "${shown}: no such row file" PARENT_SCOPE)
    return()
  endif()
  file(READ "${path}" text)
  # Semicolons, brackets and backslashes would split or join the lines of a
  # CMake list; no value holds them (a comment may).
  string(REPLACE "\r" "" text "${text}")
  string(REPLACE "\\" "<backslash>" text "${text}")
  string(REPLACE ";" "<semicolon>" text "${text}")
  string(REPLACE "[" "<bracket>" text "${text}")
  string(REPLACE "]" "<bracket>" text "${text}")
  string(REPLACE "\n" ";" lines "${text}")
  set(items_pattern "^[^ \t,|<]+(,[^ \t,|<]+)*$")
  set(seen "")
  set(number 0)
  foreach(key IN ITEMS parametric inferred limit volumes retried reference out replay deviation seconds memory faces)
    set(value_${key} "")
  endforeach()
  foreach(line IN LISTS lines)
    math(EXPR number "${number} + 1")
    if(line MATCHES "^[ \t]*(#|$)")
      continue()
    endif()
    set(at "${shown} line ${number}")
    if(NOT line MATCHES "^([a-z][a-z ]*[a-z]):(.*)$")
      set(f3d_row_problem "${at}: neither a comment (# ...) nor a key and its value (<key>: <value>)" PARENT_SCOPE)
      return()
    endif()
    set(key "${CMAKE_MATCH_1}")
    string(STRIP "${CMAKE_MATCH_2}" value)
    list(FIND seen "${key}" twice)
    if(twice GREATER -1)
      set(f3d_row_problem "${at}: \"${key}\" a second time" PARENT_SCOPE)
      return()
    endif()
    list(APPEND seen "${key}")
    if(key STREQUAL "parametric" OR key STREQUAL "inferred" OR key STREQUAL "retried")
      if(NOT value MATCHES "${items_pattern}")
        set(f3d_row_problem "${at}: \"${key}\" is not a list of items separated by commas without spaces"
            PARENT_SCOPE)
        return()
      endif()
      set(value_${key} "${value}")
    elseif(key STREQUAL "time limit")
      if(NOT value MATCHES "^[1-9][0-9]*$")
        set(f3d_row_problem "${at}: \"time limit\" is not a whole number of seconds" PARENT_SCOPE)
        return()
      endif()
      set(value_limit "${value}")
    elseif(key STREQUAL "volume tolerance")
      if(NOT value MATCHES "^[0-9]+(\\.[0-9]+)?([eE]-?[0-9]+)?$")
        set(f3d_row_problem "${at}: \"volume tolerance\" is not a number (such as 1e-6)" PARENT_SCOPE)
        return()
      endif()
      set(value_volumes "${value}")
    elseif(key STREQUAL "reference folder")
      if(NOT value STREQUAL "yes")
        set(f3d_row_problem "${at}: \"reference folder\" is \"yes\" or left out" PARENT_SCOPE)
        return()
      endif()
      set(value_reference TRUE)
    elseif(key STREQUAL "replay matches")
      if(NOT value STREQUAL "yes")
        set(f3d_row_problem "${at}: \"replay matches\" is \"yes\" or left out" PARENT_SCOPE)
        return()
      endif()
      set(value_replay "yes")
    elseif(key STREQUAL "surface deviation")
      if(NOT value MATCHES "^[0-9]+(\\.[0-9]+)?([eE]-?[0-9]+)?$")
        set(f3d_row_problem "${at}: \"surface deviation\" is not a number of millimetres (such as 0.01)"
            PARENT_SCOPE)
        return()
      endif()
      set(value_deviation "${value}")
    elseif(key STREQUAL "check time")
      if(NOT value MATCHES "^[1-9][0-9]?[0-9]?[0-9]?[0-9]?[0-9]?$")
        set(f3d_row_problem "${at}: \"check time\" is not a whole number of seconds (1 to 999999)" PARENT_SCOPE)
        return()
      endif()
      set(value_seconds "${value}")
    elseif(key STREQUAL "check memory")
      if(NOT value MATCHES "^[1-9][0-9]?[0-9]?[0-9]?[0-9]?[0-9]?$")
        set(f3d_row_problem "${at}: \"check memory\" is not a whole number of MiB (1 to 999999)" PARENT_SCOPE)
        return()
      endif()
      set(value_memory "${value}")
    elseif(key STREQUAL "face difference")
      if(NOT value MATCHES "^(0|[1-9][0-9]?[0-9]?[0-9]?[0-9]?[0-9]?)$")
        set(f3d_row_problem "${at}: \"face difference\" is not a whole number of faces (0 to 999999)" PARENT_SCOPE)
        return()
      endif()
      set(value_faces "${value}")
    elseif(key STREQUAL "out of the test")
      if(value STREQUAL "")
        set(f3d_row_problem "${at}: \"out of the test\" says why" PARENT_SCOPE)
        return()
      endif()
      set(value_out TRUE)
    else()
      set(f3d_row_problem "${at}: unknown key \"${key}\" (f3d-design-rows.cmake lists the keys)" PARENT_SCOPE)
      return()
    endif()
  endforeach()
  if(value_parametric STREQUAL "")
    set(f3d_row_problem "${shown}: no \"parametric\" line" PARENT_SCOPE)
    return()
  endif()
  if(value_reference AND id MATCHES "-outside$")
    set(f3d_row_problem "${shown}: \"reference folder\" in the row of a copy outside any reference folder"
        PARENT_SCOPE)
    return()
  endif()
  set(f3d_row_id "${id}" PARENT_SCOPE)
  set(f3d_row
      "${id}|${value_parametric}|${value_inferred}|${value_limit}|${value_volumes}|${value_retried}|${value_replay}|${value_deviation}|${value_seconds}|${value_faces}"
      PARENT_SCOPE)
  if(value_reference)
    set(f3d_row_reference TRUE PARENT_SCOPE)
  endif()
  set(f3d_row_memory "${value_memory}" PARENT_SCOPE)
  if(value_out)
    set(f3d_row_out TRUE PARENT_SCOPE)
  endif()
endfunction()

function(f3d_design_rows_read folder)
  set(designs "")
  set(memory "")
  set(reference "")
  set(out "")
  set(problems "")
  get_filename_component(folder_name "${folder}" NAME)
  if(ARGC GREATER 1)
    set(paths "${folder}/${ARGV1}.txt")
  elseif(IS_DIRECTORY "${folder}")
    file(GLOB paths LIST_DIRECTORIES true "${folder}/*")
    list(SORT paths)
  else()
    set(paths "")
    list(APPEND problems "${folder}: no folder of row files")
  endif()
  foreach(path IN LISTS paths)
    get_filename_component(name "${path}" NAME)
    f3d_design_row_read("${path}" "${folder_name}/${name}")
    if(NOT f3d_row_problem STREQUAL "")
      list(APPEND problems "${f3d_row_problem}")
    elseif(f3d_row_out)
      list(APPEND out "${f3d_row_id}")
    else()
      list(APPEND designs "${f3d_row}")
      if(f3d_row_reference)
        list(APPEND reference "${f3d_row_id}")
      endif()
      if(NOT f3d_row_memory STREQUAL "")
        list(APPEND memory "${f3d_row_id}:${f3d_row_memory}")
      endif()
    endif()
  endforeach()
  set(f3d_check_memory "${memory}" PARENT_SCOPE)
  set(f3d_designs "${designs}" PARENT_SCOPE)
  set(f3d_in_reference_folder "${reference}" PARENT_SCOPE)
  set(f3d_out_of_test "${out}" PARENT_SCOPE)
  set(f3d_row_problems "${problems}" PARENT_SCOPE)
endfunction()

# The check time of a design whose row gives none (a design added without
# it): about that of a middling design.
set(F3D_DESIGN_DEFAULT_SECONDS 30)

function(f3d_design_parts parts)
  if(NOT parts MATCHES "^[1-9][0-9]*$")
    message(FATAL_ERROR "f3d_design_parts: the parts are a whole number from 1, not \"${parts}\"")
  endif()
  # Sort keys: 2000000 less the seconds (seven digits for 1 to 999999 s, so
  # that the longest sorts first as text), then the id.
  set(keys "")
  foreach(row IN LISTS ARGN)
    string(REPLACE "|" ";" fields "${row}")
    list(GET fields 0 id)
    list(LENGTH fields field_count)
    set(seconds "")
    if(field_count GREATER 8)
      list(GET fields 8 seconds)
    endif()
    if(seconds STREQUAL "")
      set(seconds ${F3D_DESIGN_DEFAULT_SECONDS})
    endif()
    set(row_${id} "${row}")
    set(seconds_${id} ${seconds})
    math(EXPR inverted "2000000 - ${seconds}")
    list(APPEND keys "${inverted} ${id}")
  endforeach()
  list(SORT keys)
  foreach(k RANGE 1 ${parts})
    set(load_${k} 0)
    set(longest_${k} 0)
    set(part_${k} "")
  endforeach()
  foreach(key IN LISTS keys)
    string(REGEX REPLACE "^[0-9]+ " "" id "${key}")
    set(best 1)
    foreach(k RANGE 1 ${parts})
      if(load_${k} LESS load_${best})
        set(best ${k})
      endif()
    endforeach()
    math(EXPR load_${best} "${load_${best}} + ${seconds_${id}}")
    if(seconds_${id} GREATER longest_${best})
      set(longest_${best} ${seconds_${id}})
    endif()
    list(APPEND part_${best} "${row_${id}}")
  endforeach()
  # No part empty or with a single design while another has more than two:
  # such a part takes the shortest design of the part with the most designs
  # (the lowest number on a tie; a part's rows are in the order dealt, the
  # shortest last). A design longer than a part's share (6de035fa) is then
  # not alone in its part.
  foreach(k RANGE 1 ${parts})
    list(LENGTH part_${k} count)
    while(count LESS 2)
      set(donor 0)
      set(donor_count 2)
      foreach(j RANGE 1 ${parts})
        list(LENGTH part_${j} j_count)
        if(j_count GREATER donor_count)
          set(donor ${j})
          set(donor_count ${j_count})
        endif()
      endforeach()
      if(donor EQUAL 0)
        break()
      endif()
      list(POP_BACK part_${donor} moved)
      string(REGEX REPLACE "\\|.*" "" moved_id "${moved}")
      math(EXPR load_${donor} "${load_${donor}} - ${seconds_${moved_id}}")
      math(EXPR load_${k} "${load_${k}} + ${seconds_${moved_id}}")
      if(seconds_${moved_id} GREATER longest_${k})
        set(longest_${k} ${seconds_${moved_id}})
      endif()
      list(APPEND part_${k} "${moved}")
      math(EXPR count "${count} + 1")
    endwhile()
  endforeach()
  foreach(k RANGE 1 ${parts})
    set(f3d_part_${k} "${part_${k}}" PARENT_SCOPE)
    set(f3d_part_${k}_seconds ${load_${k}} PARENT_SCOPE)
    set(f3d_part_${k}_longest ${longest_${k}} PARENT_SCOPE)
    # The part's TIMEOUT: see f3d_design_part_timeout.
    f3d_design_part_timeout(timeout ${load_${k}} ${longest_${k}})
    set(f3d_part_${k}_timeout ${timeout} PARENT_SCOPE)
  endforeach()
endfunction()

# A part's ctest TIMEOUT from its designs' known-good check times
# (mitcad#4782): its expected wall time, its longest design or half its
# designs' summed time, whichever is longer (the test runner gives a corpus
# test of two or more files at least two children at once), half as much
# more for the load and 60 s for the part's start:
# ceil(1.5 * max(longest, sum / 2)) + 60. In whole seconds, rounded up:
# (3 * max(2 * longest, sum) + 3) / 4 + 60.
#
# Half as much more, not a quarter (mitcad#5073): in the bundle checks of
# 14.-15.12.2026 the designs without a slowed item took a median 1.39
# times their check time (the parts share the cluster's nodes, and the
# checks of the final bodies came after the check times), and replaying
# the parts' deal with each design's measured times (about 1000 child
# times, the parts ending 5 s before their TIMEOUT) passed all eight parts
# in 27 % of the checks at a quarter more, in 88 % at half as much more,
# with the designs slowed for real out of the test (their rows name their
# tickets). Those still fail their parts at half as much more: with them
# in, half of the replays failed (part 7, whose design took 3.4 times its
# check time, 44 %), and a part out of its time names its designs with
# their times so far (f3d-designs.cmake).
function(f3d_design_part_timeout out sum longest)
  math(EXPR twice "2 * ${longest}")
  if(twice LESS sum)
    set(twice ${sum})
  endif()
  math(EXPR timeout "(3 * ${twice} + 3) / 4 + 60")
  set(${out} ${timeout} PARENT_SCOPE)
endfunction()

function(f3d_design_folders out)
  set(folders "")
  foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
    if(DEFINED ENV{${variable}})
      string(REPLACE ";" ":" value "$ENV{${variable}}")
      string(REPLACE ":" ";" value "${value}")
      foreach(folder IN LISTS value)
        if(IS_DIRECTORY "${folder}")
          list(APPEND folders "${folder}")
          get_filename_component(parent "${folder}" DIRECTORY)
          file(GLOB reported LIST_DIRECTORIES true "${parent}/*-reported")
          foreach(r IN LISTS reported)
            if(IS_DIRECTORY "${r}")
              list(APPEND folders "${r}")
            endif()
          endforeach()
        endif()
      endforeach()
    endif()
  endforeach()
  if(folders)
    list(REMOVE_DUPLICATES folders)
  endif()
  set(${out} "${folders}" PARENT_SCOPE)
endfunction()

# The expected peak of a design whose row gives no `check memory:` (given
# for an import over 2 GiB), MiB.
set(F3D_DESIGN_DEFAULT_PEAK_MIB 2048)

# (The given table is a plain argument, not a keyword's value: an empty one
# after a keyword warned of policy CMP0174 in every part's log.)
function(f3d_design_files_table out given_table)
  cmake_parse_arguments(PARSE_ARGV 2 arg "" "" "MEMORY;ROWS")
  set(text "${given_table}")
  string(REPLACE "\r" "" given_text "${text}")
  string(REPLACE "\n" ";" given_lines "${given_text}")
  set(known "")
  foreach(line IN LISTS given_lines)
    if(line MATCHES "^([^\t]+)\t")
      list(APPEND known "${CMAKE_MATCH_1}")
    endif()
  endforeach()
  if(NOT text STREQUAL "" AND NOT text MATCHES "\n$")
    string(APPEND text "\n")
  endif()
  foreach(row IN LISTS arg_ROWS)
    string(REPLACE "|" ";" fields "${row}")
    list(GET fields 0 id)
    list(FIND known "${id}" at)
    if(at GREATER -1)
      continue()
    endif()
    list(LENGTH fields field_count)
    set(seconds "")
    if(field_count GREATER 8)
      list(GET fields 8 seconds)
    endif()
    if(seconds STREQUAL "")
      set(seconds ${F3D_DESIGN_DEFAULT_SECONDS})
    endif()
    set(mib ${F3D_DESIGN_DEFAULT_PEAK_MIB})
    foreach(entry IN LISTS arg_MEMORY)
      if(entry MATCHES "^([^:]+):([0-9]+)$")
        if(CMAKE_MATCH_1 STREQUAL id)
          set(mib ${CMAKE_MATCH_2})
        endif()
      endif()
    endforeach()
    math(EXPR bytes "${mib} * 1048576")
    string(APPEND text "${id}\t${seconds}\t${bytes}\n")
    list(APPEND known "${id}")
  endforeach()
  set(${out} "${text}" PARENT_SCOPE)
endfunction()

function(f3d_design_deal parts)
  f3d_design_folders(folders)
  lab_queue_read(queued ${folders})
  set(kept "")
  set(left_out "")
  foreach(row IN LISTS ARGN)
    string(REGEX REPLACE "\\|.*" "" id "${row}")
    # (An `-outside` entry is queued with its content id.)
    string(REGEX REPLACE "-outside$" "" content "${id}")
    list(FIND queued "${content}" at)
    if(at GREATER -1)
      list(APPEND left_out "${row}")
    else()
      list(APPEND kept "${row}")
    endif()
  endforeach()
  f3d_design_parts(${parts} ${kept})
  foreach(k RANGE 1 ${parts})
    set(f3d_part_${k} "${f3d_part_${k}}" PARENT_SCOPE)
    set(f3d_part_${k}_seconds "${f3d_part_${k}_seconds}" PARENT_SCOPE)
    set(f3d_part_${k}_longest "${f3d_part_${k}_longest}" PARENT_SCOPE)
    set(f3d_part_${k}_timeout "${f3d_part_${k}_timeout}" PARENT_SCOPE)
  endforeach()
  set(f3d_queued_rows "${left_out}" PARENT_SCOPE)
endfunction()

function(f3d_design_body_checks report id deviation face_difference)
  set(problems "")
  set(notes "")
  # The surfaces (mitcad#4677): within the row's `surface deviation:`, each
  # stored body measured. Without it (mitcad#4794), every distance measured
  # within the import's geometric tolerance: a body the comparison did not
  # measure (of over 300 faces, or past its minute) is not checked so.
  set(required TRUE)
  set(named "")
  if(deviation STREQUAL "")
    set(required FALSE)
    string(JSON deviation ERROR_VARIABLE tolerance_missing GET "${report}" designs 0 geometric_tolerance)
    if(tolerance_missing OR deviation STREQUAL "")
      set(deviation 0.01)
    endif()
    set(named " (the import's geometric tolerance, as the row gives no surface deviation)")
  endif()
  if(face_difference STREQUAL "")
    set(face_difference 0)
  endif()
  string(JSON body_count ERROR_VARIABLE bodies_missing LENGTH "${report}" designs 0 bodies)
  if(bodies_missing OR body_count EQUAL 0)
    if(required)
      list(APPEND problems "${id}: no stored body compared")
    endif()
    set(f3d_body_problems "${problems}" PARENT_SCOPE)
    set(f3d_body_notes "" PARENT_SCOPE)
    return()
  endif()
  math(EXPR last_body "${body_count} - 1")
  set(face_sum 0)
  set(face_bodies "")
  foreach(b RANGE ${last_body})
    string(JSON file GET "${report}" designs 0 bodies ${b} file)
    string(JSON dmax ERROR_VARIABLE dmax_missing GET "${report}" designs 0 bodies ${b} max_deviation)
    if(dmax_missing OR dmax STREQUAL "")
      if(required)
        list(APPEND problems "${id}: the stored body ${file} has no surface deviation measured")
      endif()
    elseif(dmax GREATER deviation)
      list(APPEND problems "${id}: the body of ${file} lies up to ${dmax} mm from the stored one, more than ${deviation} mm${named}")
    elseif(required)
      # (A body whose comparison ran out of time (mitcad#4992): measured
      # when every face of both bodies had a point measured, each side's
      # points coming one on each face first; not measured otherwise.)
      string(JSON every_face ERROR_VARIABLE part_missing GET "${report}" designs 0 bodies ${b} deviation_in_part every_face)
      if(NOT part_missing AND NOT every_face)
        string(JSON part_measured GET "${report}" designs 0 bodies ${b} deviation_in_part measured)
        string(JSON part_points GET "${report}" designs 0 bodies ${b} deviation_in_part points)
        list(APPEND problems "${id}: the stored body ${file} was measured in part only (${part_measured} of ${part_points} points, not every face) before the comparison's time ran out")
      endif()
    endif()
    # The face counts (mitcad#4794): a body with none on either side (no
    # body in the import for it) is the volume check's.
    string(JSON file_faces ERROR_VARIABLE file_faces_missing GET "${report}" designs 0 bodies ${b} file_faces)
    string(JSON own_faces ERROR_VARIABLE own_faces_missing GET "${report}" designs 0 bodies ${b} mitcad_faces)
    if(file_faces_missing OR own_faces_missing OR file_faces STREQUAL "" OR own_faces STREQUAL "")
      continue()
    endif()
    # (Fewer faces than the file's by no more than its splits and slivers,
    # `file_split_faces`, are the file's: those the replay need not make,
    # mitcad#4832. Fewer still: apart by the faces past them.)
    string(JSON splits ERROR_VARIABLE splits_missing GET "${report}" designs 0 bodies ${b} file_split_faces)
    if(splits_missing OR splits STREQUAL "")
      set(splits 0)
    endif()
    if(own_faces GREATER file_faces)
      math(EXPR apart "${own_faces} - ${file_faces}")
    else()
      math(EXPR apart "${file_faces} - ${splits} - ${own_faces}")
      if(apart LESS 0)
        set(apart 0)
      endif()
    endif()
    if(NOT apart EQUAL 0)
      math(EXPR face_sum "${face_sum} + ${apart}")
      if(splits EQUAL 0)
        list(APPEND face_bodies "${file} ${own_faces} faces, the file's ${file_faces}")
      else()
        list(APPEND face_bodies "${file} ${own_faces} faces, the file's ${file_faces} (${splits} of them its splits and slivers)")
      endif()
    endif()
  endforeach()
  # (Joined with commas: a semicolon would split the line in two.)
  string(REPLACE ";" ", " face_shown "${face_bodies}")
  if(face_sum GREATER face_difference)
    list(APPEND problems "${id}: the final bodies' face counts differ from the stored ones' by ${face_sum} faces in all, more than the row's face difference (${face_difference}): ${face_shown}")
  elseif(face_sum LESS face_difference)
    list(APPEND notes "${id}: the final bodies' face counts differ from the stored ones' by ${face_sum} faces in all, fewer than the row's face difference (${face_difference}): lower the row")
  endif()
  set(f3d_body_problems "${problems}" PARENT_SCOPE)
  set(f3d_body_notes "${notes}" PARENT_SCOPE)
endfunction()

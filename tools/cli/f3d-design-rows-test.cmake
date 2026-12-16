# SPDX-License-Identifier: MIT
# The row files of f3d.corpus_designs (mitcad#4252; f3d-design-rows.cmake),
# with no corpus:
#
# - every row file in tools/cli/f3d-designs/ reads, each a row of ten
#   fields under its own id (the tenth its `face difference`, mitcad#4794);
# - in a folder of good and broken row files, the good rows read exactly
#   and each broken file is one problem naming it, the others unaffected;
#   one design's row alone reads as in the whole folder;
# - the designs are dealt into parts by their check times (mitcad#4782):
#   the longest first into the part with the least time, every design in
#   exactly one part, a row without a check time counted at the default;
#   no part left with one design while another has more than two; the
#   lab-queued designs (and their copies outside) left out of the deal;
#   each part's limit from its longest design or half its sum, half as
#   much more and 60 s (mitcad#5073); the repository's rows into the eight parts of
#   f3d.corpus_designs.1 to .8 with each design once, every part's limit
#   under the former 1500 s of the whole test;
# - the final bodies' checks (f3d_design_body_checks, mitcad#4794) on
#   reports of a few bodies: the face counts' difference in all against
#   the row's `face difference` (0 without it; a smaller one a note, not a
#   failure; fewer faces than the file's by no more than its splits and
#   slivers, `file_split_faces`, not apart, mitcad#4832), each surface distance within the row's `surface deviation`
#   with every body measured, else within the report's geometric
#   tolerance with bodies not measured left out;
# - the parallel run's table of the designs' expected times and peaks
#   (mitcad#4837): the test runner's lines kept, each design it lacks from
#   its row's check time and check memory, or the defaults;
# - f3d-designs.cmake with such a folder (ROWS) and a corpus folder holding
#   one design checks that design (its import is tried, with a mitcad-cli
#   that is not there) and fails with the broken files named; as part 1 of
#   two it does the same, named by its part, and as part 2 it has no design
#   and passes; with none of
#   the designs found it fails too (a broken row is not hidden by a skip),
#   and without the corpus variables it skips as before. (Not on Windows,
#   whose corpus variables the script does not read with drive letters.)
#
#   cmake -DWORK=<dir> -P f3d-design-rows-test.cmake

cmake_minimum_required(VERSION 3.24)
include("${CMAKE_CURRENT_LIST_DIR}/f3d-design-rows.cmake")

set(failures "")

# The repository's rows.
f3d_design_rows_read("${CMAKE_CURRENT_LIST_DIR}/f3d-designs")
if(f3d_row_problems)
  string(REPLACE ";" "\n    " shown "${f3d_row_problems}")
  list(APPEND failures "the repository's row files do not all read:\n    ${shown}")
endif()
list(LENGTH f3d_designs count)
list(LENGTH f3d_out_of_test out_count)
if(count EQUAL 0)
  list(APPEND failures "no design read from the repository's row files")
endif()
foreach(row IN LISTS f3d_designs)
  string(REPLACE "|" ";" fields "${row}")
  list(LENGTH fields field_count)
  list(GET fields 0 id)
  if(NOT field_count EQUAL 10 OR NOT EXISTS "${CMAKE_CURRENT_LIST_DIR}/f3d-designs/${id}.txt")
    list(APPEND failures "the row ${row} is not ten fields under its own row file")
  endif()
endforeach()
message("f3d design rows: ${count} designs in the repository's row files, ${out_count} out of the test")

# The repository's rows in the eight parts (as tools/cli/CMakeLists.txt
# deals them): each design in exactly one part.
f3d_design_parts(8 ${f3d_designs})
set(dealt "")
set(limits "")
foreach(k RANGE 1 8)
  list(APPEND dealt ${f3d_part_${k}})
  list(APPEND limits ${f3d_part_${k}_timeout})
  # No part's limit reaches the 1500 s of the one test they replace.
  if(NOT f3d_part_${k}_timeout LESS 1500)
    list(APPEND failures "part ${k}'s limit ${f3d_part_${k}_timeout} s is not under the former 1500 s of the whole test")
  endif()
endforeach()
list(JOIN limits ", " limits)
message("f3d design rows: the eight parts' limits ${limits} s")
list(LENGTH dealt dealt_count)
list(SORT dealt)
set(all_rows "${f3d_designs}")
list(SORT all_rows)
if(NOT dealt STREQUAL all_rows)
  list(APPEND failures "the repository's ${count} designs are not each in one of the eight parts (${dealt_count} dealt)")
endif()

# Good and broken row files.
file(REMOVE_RECURSE "${WORK}")
set(rows "${WORK}/rows")
file(MAKE_DIRECTORY "${rows}")
file(WRITE "${rows}/0000000a.txt"
     "# SPDX-License-Identifier: MIT\n"
     "# A good row with every key.\n"
     "parametric: #0,#1,Extrude2\n"
     "inferred: #1\n"
     "time limit: 60\n"
     "check time: 120\n"
     "check memory: 3000\n"
     "volume tolerance: 1e-6\n"
     "retried: #2\n"
     "replay matches: yes\n"
     "surface deviation: 0.01\n"
     "face difference: 17\n"
     "reference folder: yes\n")
file(WRITE "${rows}/0000000b.txt"
     "# A broken time limit.\n"
     "parametric: #0\n"
     "time limit: soon\n")
file(WRITE "${rows}/0000000c.txt"
     "# Out of the test.\n"
     "parametric: #0,#1\n"
     "out of the test: two items fall back\n")
file(WRITE "${rows}/0000000d.txt"
     "parametric: #0\n"
     "parametrc: #1\n")
file(WRITE "${rows}/0000000e.txt"
     "# No parametric line.\n"
     "inferred: #1\n")
file(WRITE "${rows}/0000000f.txt"
     "# A comment with a semicolon; [brackets] and a backslash \\\n"
     "parametric: #3\r\n")
file(WRITE "${rows}/00000010.txt"
     "parametric: #0, #1\n")
file(WRITE "${rows}/00000011.txt"
     "# Replay matches is yes or left out.\n"
     "parametric: #0\n"
     "replay matches: no\n")
file(WRITE "${rows}/00000012.txt"
     "# A surface deviation is a number of millimetres.\n"
     "parametric: #0\n"
     "surface deviation: 0.01 mm\n")
file(WRITE "${rows}/00000013.txt"
     "# A check time is whole seconds.\n"
     "parametric: #0\n"
     "check time: 2.5\n")
file(WRITE "${rows}/00000014.txt"
     "# A check memory is a whole number of MiB, without a unit.\n"
     "parametric: #0\n"
     "check memory: 3000 MiB\n")
file(WRITE "${rows}/00000015.txt"
     "# A face difference is a whole number of faces, not a ratio.\n"
     "parametric: #0\n"
     "face difference: 0.5\n")
file(WRITE "${rows}/notarow.cmake" "parametric: #0\n")

f3d_design_rows_read("${rows}")
set(expected_designs "0000000a|#0,#1,Extrude2|#1|60|1e-6|#2|yes|0.01|120|17" "0000000f|#3||||||||")
if(NOT f3d_designs STREQUAL expected_designs)
  list(APPEND failures "the good rows read as \"${f3d_designs}\", not \"${expected_designs}\"")
endif()
if(NOT f3d_in_reference_folder STREQUAL "0000000a")
  list(APPEND failures "the reference folder's designs read as \"${f3d_in_reference_folder}\", not 0000000a")
endif()
if(NOT f3d_out_of_test STREQUAL "0000000c")
  list(APPEND failures "the designs out of the test read as \"${f3d_out_of_test}\", not 0000000c")
endif()
if(NOT f3d_check_memory STREQUAL "0000000a:3000")
  list(APPEND failures "the designs' check memory read as \"${f3d_check_memory}\", not 0000000a:3000")
endif()
list(LENGTH f3d_row_problems problem_count)
if(NOT problem_count EQUAL 10)
  list(APPEND failures "${problem_count} problems, not 10 (one per broken file): ${f3d_row_problems}")
endif()
foreach(broken IN ITEMS "0000000b.txt line 3" "0000000d.txt line 2" 0000000e.txt "00000010.txt line 1" "00000011.txt line 3"
                        "00000012.txt line 3" "00000013.txt line 3" "00000014.txt line 3" "00000015.txt line 3"
                        notarow.cmake)
  set(named FALSE)
  foreach(problem IN LISTS f3d_row_problems)
    if(problem MATCHES "^rows/${broken}: ")
      set(named TRUE)
    endif()
  endforeach()
  if(NOT named)
    list(APPEND failures "no problem names rows/${broken}: ${f3d_row_problems}")
  endif()
endforeach()
foreach(problem IN LISTS f3d_row_problems)
  if(problem MATCHES "0000000a|0000000c|0000000f")
    list(APPEND failures "a problem names a good row file: ${problem}")
  endif()
endforeach()

# One design's row alone, as a child of the parallel run reads it.
f3d_design_rows_read("${rows}" 0000000a)
if(NOT f3d_designs STREQUAL "0000000a|#0,#1,Extrude2|#1|60|1e-6|#2|yes|0.01|120|17" OR f3d_row_problems)
  list(APPEND failures "0000000a alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${rows}" 0000000b)
if(f3d_designs OR NOT f3d_row_problems MATCHES "^rows/0000000b.txt line 3: ")
  list(APPEND failures "0000000b alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${rows}" 00000099)
if(f3d_designs OR NOT f3d_row_problems MATCHES "^rows/00000099.txt: no such row file")
  list(APPEND failures "a design without a row file read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()

# The row of a copy outside any reference folder (mitcad#4243): its own id,
# in the folder and alone; with `reference folder: yes` it is a problem.
set(outside "${WORK}/outside")
file(MAKE_DIRECTORY "${outside}")
file(WRITE "${outside}/0000000a.txt" "parametric: #0\nreference folder: yes\n")
file(WRITE "${outside}/0000000a-outside.txt" "# The copy outside the folder.\nparametric: #0\n")
file(WRITE "${outside}/0000000b-outside.txt" "parametric: #0\nreference folder: yes\n")
f3d_design_rows_read("${outside}")
if(NOT f3d_designs STREQUAL "0000000a-outside|#0||||||||;0000000a|#0||||||||"
   OR NOT f3d_in_reference_folder STREQUAL "0000000a"
   OR NOT f3d_row_problems MATCHES "^outside/0000000b-outside.txt: ")
  list(APPEND failures "the outside rows read as \"${f3d_designs}\" (reference folder \"${f3d_in_reference_folder}\") "
                       "with \"${f3d_row_problems}\"")
endif()
f3d_design_rows_read("${outside}" 0000000a-outside)
if(NOT f3d_designs STREQUAL "0000000a-outside|#0||||||||" OR f3d_row_problems)
  list(APPEND failures "0000000a-outside alone read as \"${f3d_designs}\" with \"${f3d_row_problems}\"")
endif()

# The designs dealt into parts by their check times (mitcad#4782): the
# longest first, each into the part with the least time so far (the lowest
# number on a tie), designs of the same time by their ids; a row without a
# check time counts F3D_DESIGN_DEFAULT_SECONDS (30).
set(timed "000000d6|#0|||||||30" "000000d1|#0|||||||100" "000000d3|#0|||||||50" "000000d5|#0|||||||"
          "000000d2|#0|||||||90" "000000d4|#0|||||||40")
f3d_design_parts(2 ${timed})
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d4|#0|||||||40;000000d5|#0|||||||"
   OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90;000000d3|#0|||||||50;000000d6|#0|||||||30"
   OR NOT f3d_part_1_seconds EQUAL 170 OR NOT f3d_part_2_seconds EQUAL 170)
  list(APPEND failures "two parts dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s) and \"${f3d_part_2}\" "
                       "(${f3d_part_2_seconds} s)")
endif()
# Their limits: the longest design decides both (100 and 90 s against half
# of 170 s): ceil(1.5 * 100) + 60 and ceil(1.5 * 90) + 60 (mitcad#5073).
if(NOT f3d_part_1_longest EQUAL 100 OR NOT f3d_part_2_longest EQUAL 90
   OR NOT f3d_part_1_timeout EQUAL 210 OR NOT f3d_part_2_timeout EQUAL 195)
  list(APPEND failures "two parts' longest designs ${f3d_part_1_longest} and ${f3d_part_2_longest} s, "
                       "limits ${f3d_part_1_timeout} and ${f3d_part_2_timeout} s, not 100 and 90 s, 210 and 195 s")
endif()
f3d_design_parts(1 ${timed})
# One part: half the sum (170 s) decides over the longest (100 s).
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d2|#0|||||||90;000000d3|#0|||||||50;000000d4|#0|||||||40;000000d5|#0|||||||;000000d6|#0|||||||30"
   OR NOT f3d_part_1_seconds EQUAL 340 OR NOT f3d_part_1_longest EQUAL 100 OR NOT f3d_part_1_timeout EQUAL 315)
  list(APPEND failures "one part dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s, longest ${f3d_part_1_longest} s, "
                       "limit ${f3d_part_1_timeout} s)")
endif()
# More parts than designs: the rest are empty, with the start time only.
f3d_design_parts(4 "000000d1|#0|||||||100" "000000d2|#0|||||||90")
if(NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100" OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90"
   OR NOT f3d_part_3 STREQUAL "" OR NOT f3d_part_4 STREQUAL "" OR NOT f3d_part_4_seconds EQUAL 0
   OR NOT f3d_part_4_timeout EQUAL 60)
  list(APPEND failures "four parts of two designs dealt as \"${f3d_part_1}\", \"${f3d_part_2}\", \"${f3d_part_3}\", "
                       "\"${f3d_part_4}\" (the last one's limit ${f3d_part_4_timeout} s)")
endif()
# A design longer than a part's share is not left alone in its part: the
# deal gives 000000e1 (300 s) a part of its own, which then takes the
# shortest design (6 s) of the first part with the most designs.
set(long_one "000000e1|#0|||||||300" "000000e2|#0|||||||10" "000000e3|#0|||||||9" "000000e4|#0|||||||8"
             "000000e5|#0|||||||7" "000000e6|#0|||||||6" "000000e7|#0|||||||5")
f3d_design_parts(3 ${long_one})
if(NOT f3d_part_1 STREQUAL "000000e1|#0|||||||300;000000e6|#0|||||||6"
   OR NOT f3d_part_2 STREQUAL "000000e2|#0|||||||10;000000e5|#0|||||||7"
   OR NOT f3d_part_3 STREQUAL "000000e3|#0|||||||9;000000e4|#0|||||||8;000000e7|#0|||||||5"
   OR NOT f3d_part_1_seconds EQUAL 306 OR NOT f3d_part_2_seconds EQUAL 17 OR NOT f3d_part_3_seconds EQUAL 22
   OR NOT f3d_part_1_timeout EQUAL 510 OR NOT f3d_part_2_timeout EQUAL 75 OR NOT f3d_part_3_timeout EQUAL 77)
  list(APPEND failures "three parts with one long design dealt as \"${f3d_part_1}\" (${f3d_part_1_seconds} s, "
                       "${f3d_part_1_timeout} s), \"${f3d_part_2}\" (${f3d_part_2_seconds} s, ${f3d_part_2_timeout} s), "
                       "\"${f3d_part_3}\" (${f3d_part_3_seconds} s, ${f3d_part_3_timeout} s)")
endif()

# The deal leaves the lab-queued designs out (their copies outside the
# reference folder too) and names them; the others are dealt as before.
set(queue_corpus "${WORK}/queue-corpus")
file(MAKE_DIRECTORY "${queue_corpus}")
file(WRITE "${queue_corpus}/lab-queue.txt" "# file\titems\tdate\twhat\n000000e1\tFillet1\t2026-12-14\tfalls back\n")
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  set(had_${variable} FALSE)
  if(DEFINED ENV{${variable}})
    set(had_${variable} TRUE)
    set(saved_${variable} "$ENV{${variable}}")
  endif()
endforeach()
set(ENV{MITCAD_F3D_CORPUS} "${queue_corpus}")
unset(ENV{MITCAD_F3D_BACKUP})
f3d_design_deal(2 "000000e1|#0|||||||300" "000000e1-outside|#0|||||||300" ${timed})
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  if(had_${variable})
    set(ENV{${variable}} "${saved_${variable}}")
  else()
    unset(ENV{${variable}})
  endif()
endforeach()
if(NOT f3d_queued_rows STREQUAL "000000e1|#0|||||||300;000000e1-outside|#0|||||||300"
   OR NOT f3d_part_1 STREQUAL "000000d1|#0|||||||100;000000d4|#0|||||||40;000000d5|#0|||||||"
   OR NOT f3d_part_2 STREQUAL "000000d2|#0|||||||90;000000d3|#0|||||||50;000000d6|#0|||||||30")
  list(APPEND failures "the deal with 000000e1 in the lab queue left out \"${f3d_queued_rows}\" and dealt \"${f3d_part_1}\" "
                       "and \"${f3d_part_2}\"")
endif()

# The limit itself, rounded up to whole seconds: 1.5 * 3 = 4.5 -> 5,
# 1.5 * 16 / 2 = 12, 1.5 * 1 = 1.5 -> 2 (mitcad#5073).
foreach(case IN ITEMS "5 3 65" "16 3 72" "1 1 62" "0 0 60")
  string(REPLACE " " ";" case "${case}")
  list(GET case 0 sum)
  list(GET case 1 longest)
  list(GET case 2 expected)
  f3d_design_part_timeout(timeout ${sum} ${longest})
  if(NOT timeout EQUAL expected)
    list(APPEND failures "a part of ${sum} s, its longest design ${longest} s, has the limit ${timeout} s, not ${expected} s")
  endif()
endforeach()

# The final bodies against the stored ones (mitcad#4794), on reports of two
# stored bodies: the first 12 faces where the file has 10 (0.0078125 mm
# apart where measured, a binary fraction the JSON reader gives back as
# written), the second 19 against 20 and not measured, a third with no body
# in the import. A difference of 3 faces in all.
set(bodies_json
    "{\"file\":\"B1\",\"file_faces\":10,\"mitcad_faces\":12,\"max_deviation\":0.0078125},"
    "{\"file\":\"B2\",\"file_faces\":20,\"mitcad_faces\":19},"
    "{\"file\":\"B3\",\"file_faces\":8}")
string(CONCAT faces_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":[" ${bodies_json} "]}]}")
# (A row without either key: the file's face counts, the geometric tolerance.)
f3d_design_body_checks("${faces_report}" d1 "" "")
if(NOT f3d_body_problems MATCHES "^d1: the final bodies' face counts differ from the stored ones' by 3 faces in all, more than the row's face difference \\(0\\): B1 12 faces, the file's 10, B2 19 faces, the file's 20$"
   OR f3d_body_notes)
  list(APPEND failures "a 3-face difference with no face difference in the row gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()
# (Its known difference: nothing; a larger one in the row: a note to lower it.)
f3d_design_body_checks("${faces_report}" d1 "" 3)
if(f3d_body_problems OR f3d_body_notes)
  list(APPEND failures "a 3-face difference with face difference 3 gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()
f3d_design_body_checks("${faces_report}" d1 "" 5)
if(f3d_body_problems OR NOT f3d_body_notes MATCHES "^d1: .* by 3 faces in all, fewer than the row's face difference \\(5\\): lower the row$")
  list(APPEND failures "a 3-face difference with face difference 5 gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
endif()
# (The file's splits and slivers, mitcad#4832: 80 faces against the file's
# 97 of which 17 are its splits and slivers are the file's faces; 79 are
# one face apart, 98 one too.)
foreach(case IN ITEMS "80 0" "90 0" "79 1" "98 1")
  string(REPLACE " " ";" case "${case}")
  list(GET case 0 own)
  list(GET case 1 expected)
  string(CONCAT split_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":["
         "{\"file\":\"B1\",\"file_faces\":97,\"mitcad_faces\":${own},\"file_split_faces\":17,\"max_deviation\":0.001}"
         "]}]}")
  f3d_design_body_checks("${split_report}" d2 "" "")
  if(expected EQUAL 0 AND (f3d_body_problems OR f3d_body_notes))
    list(APPEND failures "${own} faces against the file's 97 with 17 splits and slivers gave \"${f3d_body_problems}\" and \"${f3d_body_notes}\"")
  endif()
  if(expected EQUAL 1 AND NOT f3d_body_problems MATCHES "^d2: the final bodies' face counts differ from the stored ones' by 1 faces in all, more than the row's face difference \\(0\\): B1 ${own} faces, the file's 97 \\(17 of them its splits and slivers\\)$")
    list(APPEND failures "${own} faces against the file's 97 with 17 splits and slivers gave \"${f3d_body_problems}\"")
  endif()
endforeach()
# (The row's surface deviation: every stored body measured, within it.)
f3d_design_body_checks("${faces_report}" d1 0.005 3)
list(LENGTH f3d_body_problems deviation_count)
if(NOT deviation_count EQUAL 3
   OR NOT f3d_body_problems MATCHES "d1: the body of B1 lies up to 0.0078125 mm from the stored one, more than 0.005 mm"
   OR NOT f3d_body_problems MATCHES "d1: the stored body B2 has no surface deviation measured"
   OR NOT f3d_body_problems MATCHES "d1: the stored body B3 has no surface deviation measured")
  list(APPEND failures "a surface deviation of 0.005 mm gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("${faces_report}" d1 0.01 3)
if(NOT f3d_body_problems STREQUAL "d1: the stored body B2 has no surface deviation measured;d1: the stored body B3 has no surface deviation measured")
  list(APPEND failures "a surface deviation of 0.01 mm gave \"${f3d_body_problems}\"")
endif()
# (Without it: the report's geometric tolerance, bodies not measured left out.)
string(REPLACE "\"geometric_tolerance\":0.01" "\"geometric_tolerance\":0.00390625" tight_report "${faces_report}")
f3d_design_body_checks("${tight_report}" d1 "" 3)
if(NOT f3d_body_problems STREQUAL "d1: the body of B1 lies up to 0.0078125 mm from the stored one, more than 0.00390625 mm (the import's geometric tolerance, as the row gives no surface deviation)")
  list(APPEND failures "a geometric tolerance of 0.00390625 mm gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("{\"designs\":[{\"bodies\":[]}]}" d2 "" "")
if(f3d_body_problems OR f3d_body_notes)
  list(APPEND failures "a report without bodies and a row without either key gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("{\"designs\":[{\"bodies\":[]}]}" d2 0.01 "")
if(NOT f3d_body_problems STREQUAL "d2: no stored body compared")
  list(APPEND failures "a report without bodies and a surface deviation in the row gave \"${f3d_body_problems}\"")
endif()
# (A body whose comparison ran out of time, mitcad#4992: with the row's
# surface deviation, measured when every face of both had a point measured,
# not otherwise; without it, its distances are checked as measured.)
string(CONCAT part_report "{\"designs\":[{\"geometric_tolerance\":0.01,\"bodies\":["
       "{\"file\":\"B1\",\"file_faces\":31,\"mitcad_faces\":31,\"max_deviation\":0.0625,"
       "\"deviation_in_part\":{\"measured\":560,\"points\":1350,\"every_face\":true}},"
       "{\"file\":\"B2\",\"file_faces\":59,\"mitcad_faces\":59,\"max_deviation\":0.000005,"
       "\"deviation_in_part\":{\"measured\":561,\"points\":1350,\"every_face\":false}}"
       "]}]}")
f3d_design_body_checks("${part_report}" d3 0.07 "")
if(NOT f3d_body_problems STREQUAL "d3: the stored body B2 was measured in part only (561 of 1350 points, not every face) before the comparison's time ran out")
  list(APPEND failures "bodies measured in part with a surface deviation in the row gave \"${f3d_body_problems}\"")
endif()
f3d_design_body_checks("${part_report}" d3 "" "")
if(NOT f3d_body_problems STREQUAL "d3: the body of B1 lies up to 0.0625 mm from the stored one, more than 0.01 mm (the import's geometric tolerance, as the row gives no surface deviation)")
  list(APPEND failures "bodies measured in part without a surface deviation in the row gave \"${f3d_body_problems}\"")
endif()

# The runner's table of the designs' expected times and peaks (mitcad#4837):
# the test runner's lines as given (the last one ended), then a line for
# each design it lacks, from its row: the check time (else the default
# 30 s) and the check memory (else 2048 MiB), in bytes.
f3d_design_files_table(table "000000d1\t95.50\t734003200\r\n000000d2\t12.00\t1000"
                       MEMORY "000000d1:3000" "000000d3:2500"
                       ROWS "000000d1|#0|||||||100" "000000d2|#0|||||||90" "000000d3|#0|||||||50"
                            "000000d5|#0|||||||" "000000d3-outside|#0|||||||40")
set(expected_table "000000d1\t95.50\t734003200\r\n000000d2\t12.00\t1000\n000000d3\t50\t2621440000\n"
                   "000000d5\t30\t2147483648\n000000d3-outside\t40\t2147483648\n")
string(CONCAT expected_table ${expected_table})
if(NOT table STREQUAL expected_table)
  list(APPEND failures "the runner's table of the designs read \"${table}\", not \"${expected_table}\"")
endif()
# Without the test runner's table: every design from its row.
f3d_design_files_table(table "" MEMORY ROWS "000000d1|#0|||||||100")
if(NOT table STREQUAL "000000d1\t100\t2147483648\n")
  list(APPEND failures "the runner's table of one design without a given table read \"${table}\"")
endif()

# The whole test with a broken row file beside a design it finds.
if(CMAKE_HOST_WIN32)
  message("f3d design rows: the run of f3d-designs.cmake left out on Windows")
else()
  set(corpus "${WORK}/corpus")
  file(MAKE_DIRECTORY "${corpus}")
  file(WRITE "${corpus}/design.f3d" "not a design, only its content id counts here\n")
  file(SHA256 "${corpus}/design.f3d" sum)
  string(SUBSTRING "${sum}" 0 8 good)
  set(run_rows "${WORK}/run-rows")
  file(MAKE_DIRECTORY "${run_rows}")
  file(WRITE "${run_rows}/${good}.txt" "# The design in the corpus folder.\nparametric: #0\n")
  file(WRITE "${run_rows}/0000000b.txt" "parametric: #0\ntime limit: soon\n")
  set(script "${CMAKE_CURRENT_LIST_DIR}/f3d-designs.cmake")
  set(no_cli "${WORK}/no-mitcad-cli")

  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR out MATCHES "f3d designs: skipped")
    list(APPEND failures "with a broken row file the test passed or skipped (exit ${status}):\n${out}")
  endif()
  if(NOT out MATCHES "run-rows/0000000b.txt line 2: ")
    list(APPEND failures "the test's failure does not name the broken row file:\n${out}")
  endif()
  if(NOT out MATCHES "${good}: import-f3d failed")
    list(APPEND failures "the design beside the broken row file was not checked:\n${out}")
  endif()

  # As two parts (mitcad#4782): the one design in part 1, which fails with
  # its part named and the broken row file too; part 2 has no design and
  # passes, the broken row file left to part 1.
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-part-1" "-DROWS=${run_rows}" -DPART=1 -DPARTS=2
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  # (Its one design without a check time counts 30 s: its limit is
  # ceil(1.5 * 30) + 60 = 105 s, mitcad#5073.)
  if(status EQUAL 0 OR NOT out MATCHES "f3d designs: part 1 of 2: 1 designs, 30 s of check time \\(limit 105 s\\): ${good}"
     OR NOT out MATCHES "f3d designs \\(part 1 of 2\\):" OR NOT out MATCHES "run-rows/0000000b.txt line 2: "
     OR NOT out MATCHES "${good}: import-f3d failed")
    list(APPEND failures "part 1 of 2 did not check its design and fail with its part and the broken row file named "
                         "(exit ${status}):\n${out}")
  endif()
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-part-2" "-DROWS=${run_rows}" -DPART=2 -DPARTS=2
            -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: part 2 of 2: 0 designs" OR NOT out MATCHES "no design to check"
     OR out MATCHES "0000000b")
    list(APPEND failures "part 2 of 2, without a design, did not pass by itself (exit ${status}):\n${out}")
  endif()

  # None of the designs found: the broken row still fails the test.
  file(RENAME "${run_rows}/${good}.txt" "${run_rows}/0000000a.txt")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_BACKUP --unset=MITCAD_TEST_TIME_SCALE
            "MITCAD_F3D_CORPUS=${corpus}"
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-none" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(status EQUAL 0 OR out MATCHES "f3d designs: skipped" OR NOT out MATCHES "run-rows/0000000b.txt line 2: ")
    list(APPEND failures "with none of the designs found, a broken row file did not fail the test (exit ${status}):\n${out}")
  endif()

  # Without the corpus variables (as on a machine without the designs): skipped as before.
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=MITCAD_F3D_CORPUS --unset=MITCAD_F3D_BACKUP
            "${CMAKE_COMMAND}" "-DCLI=${no_cli}" "-DWORK=${WORK}/run-skip" "-DROWS=${run_rows}" -P "${script}"
    RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  if(NOT status EQUAL 0 OR NOT out MATCHES "f3d designs: skipped")
    list(APPEND failures "without the corpus variables the test did not skip (exit ${status}):\n${out}")
  endif()
endif()

if(failures)
  string(REPLACE ";" "\n  " shown "${failures}")
  message(FATAL_ERROR "f3d design rows:\n  ${shown}")
endif()
message("f3d design rows: ok")

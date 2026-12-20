# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# mitcad-cli convert --recover of a damaged DXF file (mitcad#5229): a
# synthetic plate written here (two lines and a circle, in millimeters) cut
# inside its circle, its ENTITIES section's end and the EOF lost, so that
# the last line is a group code without its value. convert refuses it;
# convert --recover reads the two lines, says what it mended in words on
# standard output and where each fault was on standard error, and writes
# the design; the damaged file stays as it was.
#
# cmake -DCLI=<mitcad-cli> -DWORK=<folder> -P drafting-recover-test.cmake

foreach(var CLI WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "drafting-recover-test.cmake needs -D${var}=...")
  endif()
endforeach()
file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")

# The plate cut inside its circle: a group code and its value a line each.
set(groups [=[0|SECTION|2|HEADER|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|8|0|10|0|20|0|30|0|11|100|21|0|31|0
0|LINE|8|0|10|100|20|0|30|0|11|100|21|50|31|0
0|CIRCLE|8|0|10]=])
string(REPLACE "|" "\n" plate "${groups}")
# No line break after the last code: with one the reader takes an empty
# value, and the file is not damaged enough to be refused.
file(WRITE "${WORK}/cut.dxf" "${plate}")
file(SHA256 "${WORK}/cut.dxf" before)

# check(<json> <what> <expected> <json path>...): the value at the path.
function(check json what expected)
  string(JSON value ERROR_VARIABLE failure GET "${json}" ${ARGN})
  if(failure OR NOT "${value}" STREQUAL "${expected}")
    message(FATAL_ERROR "${what}: '${ARGN}' is '${value}', '${expected}' expected ${failure}:\n${json}")
  endif()
endfunction()

# Without --recover the file is refused.
execute_process(COMMAND "${CLI}" convert "${WORK}/cut.dxf" "${WORK}/cut.mitcad"
                RESULT_VARIABLE status OUTPUT_VARIABLE ignored ERROR_VARIABLE errors)
if(status EQUAL 0)
  message(FATAL_ERROR "convert of the cut file was not refused:\n${ignored}")
endif()
if(EXISTS "${WORK}/cut.mitcad")
  message(FATAL_ERROR "convert wrote ${WORK}/cut.mitcad of a file it refused")
endif()

# With it: the two lines read, the circle cut short left out.
execute_process(COMMAND "${CLI}" convert "${WORK}/cut.dxf" "${WORK}/cut.mitcad" --recover --json
                RESULT_VARIABLE status OUTPUT_VARIABLE answer ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert --recover --json: exit status '${status}':\n${answer}\n${errors}")
endif()
check("${answer}" "the entities read" "2" entities)
check("${answer}" "the lines read" "2" read LINE)
check("${answer}" "the entities recovered" "2" recovered entities)
check("${answer}" "Audit's fixes" "ON" recovered audit fixed)
if(NOT EXISTS "${WORK}/cut.mitcad")
  message(FATAL_ERROR "convert --recover wrote no ${WORK}/cut.mitcad")
endif()

# The summary a person reads, and the details on standard error.
execute_process(COMMAND "${CLI}" convert "${WORK}/cut.dxf" "${WORK}/cut.mitcad" --recover
                RESULT_VARIABLE status OUTPUT_VARIABLE summary ERROR_VARIABLE errors)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "convert --recover: exit status '${status}':\n${summary}\n${errors}")
endif()
foreach(text "Recovered 2 entities: " "1 section closed where it broke off"
             "1 entry cut short by the file's end left out" "the missing end of the file made"
             "Wrote ${WORK}/cut.mitcad")
  string(FIND "${summary}" "${text}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "convert --recover does not say '${text}':\n${summary}")
  endif()
endforeach()
string(FIND "${errors}" "recovered: " at)
if(at EQUAL -1)
  message(FATAL_ERROR "convert --recover gives no details on standard error:\n${errors}")
endif()

# The damaged file is never written.
file(SHA256 "${WORK}/cut.dxf" after)
if(NOT before STREQUAL after)
  message(FATAL_ERROR "convert --recover changed ${WORK}/cut.dxf")
endif()

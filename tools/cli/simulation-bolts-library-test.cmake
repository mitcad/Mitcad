# SPDX-License-Identifier: MIT
# Find Bolts on a library fastener (mitcad#3355) through mitcad-cli: a
# fastener library of one size made by the generator (tools/libraries) in
# a folder of the build tree and recorded as v1.0.0, fetched into a cache;
# two plates 30 x 30 x 8 (z from -8 to 0 and from -16 to -8) with a 5.5 mm
# clearance hole, and an ISO 4762 M5x20 inserted (linked) in its own
# coordinates: its head from z = 0 to 5 on the upper plate, its shank down
# to z = -20 through both. A study of the three bodies finds one bolt,
# Bolt1 on the screw, with the library item's size M5x20, the coarse pitch
# 0.8, its pretension section in the upper plate's middle (z = -4) across
# the shank toward the head, and the proposed preload: 70 % of a class 8.8
# bolt's 640 MPa over the M5 stress area (14.1825 mm2), 6354 N. Nothing
# goes over the network. The same screw inserted away from its component's
# origin is found where its occurrence places it (mitcad#3883).
#
# cmake -DCLI=<mitcad-cli> -DPYTHON=<python3> -DGENERATOR=<make-fastener-library.py>
#       -DWORK=<folder> -P simulation-bolts-library-test.cmake

foreach(var CLI PYTHON GENERATOR WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "simulation-bolts-library-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(library "${WORK}/mitcad-parts")
set(ENV{MITCAD_LIBRARIES_DIR} "${WORK}/cache")
set(ENV{GIT_CONFIG_NOSYSTEM} 1)
set(ENV{GIT_CONFIG_GLOBAL} "${WORK}/gitconfig")

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")

# The library: the socket head cap screws of size M5.
execute_process(COMMAND "${PYTHON}" "${GENERATOR}" --cli "${CLI}" --out "${library}" --sizes M5
                        --standards iso4762 --version 1.0.0 --commit --no-render
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the generator failed (${status}):\n${out}${err}")
endif()
execute_process(COMMAND "${CLI}" library fetch "${library}"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "mitcad-cli library fetch failed (${status}):\n${out}${err}")
endif()

# The plates (Box1 F1, Box2 F2), their hole (Cylinder1 F3), the screw.
file(TO_CMAKE_PATH "${library}" url)
set(part "\"id\": \"mitcad-parts\", \"url\": \"${url}\", \"rev\": \"v1.0.0\"")
set(plate "\"type\": \"box\", \"corner\": [-15, -15], \"length\": 30, \"width\": 30, \"height\": 8, \"operation\": \"new_body\"")
file(WRITE "${WORK}/bolts.json" "[
  {\"cmd\": \"add_feature\", \"def\": {${plate},
    \"plane\": {\"origin\": [0, 0, -8], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]}}},
  {\"cmd\": \"add_feature\", \"def\": {${plate},
    \"plane\": {\"origin\": [0, 0, -16], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]}}},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"cylinder\",
    \"plane\": {\"origin\": [0, 0, 1], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]},
    \"center\": [0, 0], \"diameter\": 5.5, \"height\": -22, \"operation\": \"cut\", \"participants\": [\"F1.b0\", \"F2.b0\"]}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M5x20\"}},
  {\"expect\": {\"bodies\": 3}},
  {\"cmd\": \"add_simulation_study\", \"name\": \"Joint\", \"bodies\": [\"F1.b0\", \"F2.b0\", \"ISO 4762 M5x20\"],
    \"auto_contacts\": false},
  {\"cmd\": \"find_simulation_bolts\", \"name\": \"Joint\"},
  {\"expect\": {\"query\": {\"query\": \"simulation_studies\"}, \"tolerance\": 1e-5, \"result\": [{\"name\": \"Joint\",
    \"bolts\": [{\"name\": \"Bolt1\", \"bolt\": \"body\",
               \"section\": {\"origin\": [0, 0, -4], \"direction\": [0, 0, 1]},
               \"preload\": \"force\", \"force\": 6354, \"automatic\": true,
               \"nominal\": {\"source\": \"library\", \"designation\": \"M5x20\", \"diameter\": 5,
                           \"length\": 20, \"pitch\": 0.8}}]}]}}
]")
execute_process(COMMAND "${CLI}" run "${WORK}/bolts.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the library bolt was not found as expected (${status}):\n${out}${err}")
endif()
message(STATUS "One bolt M5x20 found on the library screw through two plates")

# The same screw inserted away from its component's origin (mitcad#3883):
# moved to (40, 0, 10), its head from z = 10 to 15 on the upper of two
# plates around x = 40 (z from 2 to 10 and from -6 to 2), its shank down
# to z = -10 through both. The study takes the screw where its occurrence
# places it: one bolt M5x20 with its section in the upper plate's middle
# on the moved axis, (40, 0, 6). In the component's own coordinates the
# shank would pass through no plate and no bolt would be found.
set(moved_plate "\"type\": \"box\", \"corner\": [25, -15], \"length\": 30, \"width\": 30, \"height\": 8, \"operation\": \"new_body\"")
file(WRITE "${WORK}/bolts-moved.json" "[
  {\"cmd\": \"add_feature\", \"def\": {${moved_plate},
    \"plane\": {\"origin\": [0, 0, 2], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]}}},
  {\"cmd\": \"add_feature\", \"def\": {${moved_plate},
    \"plane\": {\"origin\": [0, 0, -6], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]}}},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"cylinder\",
    \"plane\": {\"origin\": [0, 0, 11], \"normal\": [0, 0, 1], \"x_axis\": [1, 0, 0]},
    \"center\": [40, 0], \"diameter\": 5.5, \"height\": -22, \"operation\": \"cut\", \"participants\": [\"F1.b0\", \"F2.b0\"]}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M5x20\"},
    \"transform\": {\"translation\": [40, 0, 10]}},
  {\"expect\": {\"bodies\": 3}},
  {\"cmd\": \"add_simulation_study\", \"name\": \"Joint\", \"bodies\": [\"F1.b0\", \"F2.b0\", \"ISO 4762 M5x20\"],
    \"auto_contacts\": false},
  {\"cmd\": \"find_simulation_bolts\", \"name\": \"Joint\"},
  {\"expect\": {\"query\": {\"query\": \"simulation_studies\"}, \"tolerance\": 1e-5, \"result\": [{\"name\": \"Joint\",
    \"bolts\": [{\"name\": \"Bolt1\", \"bolt\": \"body\",
               \"section\": {\"origin\": [40, 0, 6], \"direction\": [0, 0, 1]},
               \"preload\": \"force\", \"force\": 6354, \"automatic\": true,
               \"nominal\": {\"source\": \"library\", \"designation\": \"M5x20\", \"diameter\": 5,
                           \"length\": 20, \"pitch\": 0.8}}]}]}}
]")
execute_process(COMMAND "${CLI}" run "${WORK}/bolts-moved.json"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the moved library bolt was not found where it is placed (${status}):\n${out}${err}")
endif()
message(STATUS "One bolt M5x20 found on the moved library screw through two plates")

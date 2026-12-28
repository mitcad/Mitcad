# SPDX-License-Identifier: MIT
# The pneumatic cylinder designs of MitCad's libraries (mitcad#4955), kept
# as command scripts in tools/libraries/pneumatic-cylinders:
# script_designs.py builds them into a library of the build tree (every
# feature and every configuration row computed), `library check` passes and
# the manifest lists their designations and frames; each design is in the
# folder of its category (pneumatic-cylinders, pneumatic-mountings). Then:
#
# - the physical materials (pneumatic-cylinders-materials-test.py,
#   mitcad#6271): every body of every design has its own, an inserted
#   cylinder weighs what its aluminum and steel do, and Update Link from
#   the designs without materials keeps what was set by hand;
# - each cylinder linked with its options (stroke-15552.json,
#   stroke-6432.json, stroke-21287.json): its frames, the rod's on the Rod,
#   each where it should be and pointing as docs/libraries.md says; its rod
#   driven in its flexible occurrence to the stroke, out of the front along
#   +z (the Rod's box before and after, mitcad#5108), and refused past it;
#   the stroke made longer, the limit with it;
# - a cylinder placed on a plate by its rear frame, a rod clevis and a
#   flange beside it (mount-a.json, the rod clevis's frames' places and
#   directions checked, its pin frame along the pin); the frames' joint origins read from the
#   inserts' answers, the rod's on the Rod; the clevis joined to the rod
#   end's frame and the flange to the front frame, nothing overlapping, the
#   clevis following the rod when it is driven and stopping at the stroke
#   (mount-b.json.in); a motion study driving the rod for the flexible
#   occurrence moves the clevis and holds at the stroke (study.json.in);
# - the foot and the flange for the bores 32, 63 and 125 put on a profile by
#   build_mount without a mount setup step (mount-profile.json, mitcad#6095):
#   each on the face with its holes, the profile's holes at the standard's
#   spacing and in the screw size its holes are for.
#
# The library and everything saved from it go to the folder the test runner
# made for this test alone (TMPDIR, `mitcad-test-...`: on the machine the
# test runs on, removed after it), else to WORK (mitcad#7524). The seconds
# of each part go into the check's log.
#
# cmake -DCLI=<mitcad-cli> -DPYTHON=<python3> -DLIBRARIES=<tools/libraries>
#       -DSCRIPTS=<tools/cli/tests/pneumatic-cylinders> -DWORK=<folder> -P pneumatic-cylinders-library-test.cmake

foreach(var CLI PYTHON LIBRARIES SCRIPTS WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "pneumatic-cylinders-library-test.cmake needs -D${var}=...")
  endif()
endforeach()

# A check node reaches the build folder over the network, where the test at
# times waited 10 s and more for the designs it saves and opens again, on top
# of 22 s of processor time (mitcad#7524).
if(DEFINED ENV{TMPDIR})
  file(TO_CMAKE_PATH "$ENV{TMPDIR}" own)
  string(REGEX REPLACE "/+$" "" own "${own}")
  if(own MATCHES "/mitcad-test-[^/]*$" AND IS_DIRECTORY "${own}")
    set(WORK "${own}/pneumatic-cylinders-library")
  endif()
endif()

set(library "${WORK}/library")
# Each design goes into the folder of its category.
set(designs "${library}/pneumatic-cylinders")
set(mountings "${library}/pneumatic-mountings")
set(ENV{GIT_CONFIG_NOSYSTEM} 1)
set(ENV{GIT_CONFIG_GLOBAL} "${WORK}/gitconfig")
set(ENV{PYTHONDONTWRITEBYTECODE} 1)

function(cli expect)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err
                  WORKING_DIRECTORY "${here}")
  if(expect STREQUAL "ok" AND NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  endif()
  set(out "${out}${err}" PARENT_SCOPE)
endfunction()

# Notes the seconds since the last call (or the start) under `label`, for
# the line at the end that tells which part of a slow run was slow.
string(TIMESTAMP part_began "%s" UTC)
set(parts "")
function(part_done label)
  string(TIMESTAMP now "%s" UTC)
  math(EXPR seconds "${now} - ${part_began}")
  set(part_began "${now}" PARENT_SCOPE)
  set(parts "${parts}${label} ${seconds} s, " PARENT_SCOPE)
endfunction()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")
set(here "${WORK}")

# The library: the eight designs built from their scripts, without previews.
set(ids iso15552-cylinder iso6432-cylinder iso21287-cylinder iso15552-foot iso15552-flange
        iso15552-rear-clevis iso15552-rod-clevis iso15552-rod-eye)
cli(ok library init "${library}" --id test-pneumatic-cylinders --name "Pneumatic cylinders test")
execute_process(COMMAND "${PYTHON}" "${LIBRARIES}/script_designs.py" --cli "${CLI}" --out "${library}"
                        --designs "${LIBRARIES}/pneumatic-cylinders" --work "${WORK}" --no-render
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "script_designs.py failed (${status}):\n${out}${err}")
endif()
foreach(id IN LISTS ids)
  if(NOT out MATCHES "made ${id} ")
    message(FATAL_ERROR "script_designs.py did not make ${id}:\n${out}${err}")
  endif()
  if(id MATCHES "-cylinder$")
    set(folder "${designs}")
  else()
    set(folder "${mountings}")
  endif()
  if(NOT EXISTS "${folder}/${id}.mitcad")
    message(FATAL_ERROR "${folder}/${id}.mitcad is missing:\n${out}${err}")
  endif()
endforeach()
cli(ok library check "${library}")
if(NOT out MATCHES "8 components, no errors")
  message(FATAL_ERROR "the library's check:\n${out}")
endif()
file(READ "${library}/mitcad-library.json" manifest)
foreach(pattern "\"designation\": \"ISO 15552 cylinder {Bore}x{Stroke}\""
                "\"designation\": \"ISO 6432 cylinder {Bore}x{Stroke}\""
                "\"designation\": \"ISO 21287 compact cylinder {Bore}x{Stroke}\""
                "\"name\": \"Pneumatics/Cylinders\"" "\"name\": \"Pneumatics/Cylinder mountings\""
                "\"kind\": \"shaft\"" "\"kind\": \"hole\"" "\"kind\": \"face\"")
  string(FIND "${manifest}" "${pattern}" at)
  if(at EQUAL -1)
    message(FATAL_ERROR "the manifest has no ${pattern}:\n${manifest}")
  endif()
endforeach()
part_done("the designs built and checked")

# A physical material on every body, the masses of an inserted cylinder and
# Update Link from the designs without materials (mitcad#6271).
execute_process(COMMAND "${PYTHON}" "${CMAKE_CURRENT_LIST_DIR}/pneumatic-cylinders-materials-test.py"
                        --cli "${CLI}" --library "${library}" --designs "${LIBRARIES}/pneumatic-cylinders"
                        --work "${WORK}/materials"
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the materials (${status}):\n${out}${err}")
endif()
message(STATUS "${out}")
part_done("the materials")

# Each cylinder linked with its options: frames, drive and stroke limits.
set(here "${designs}")
foreach(script stroke-15552 stroke-6432 stroke-21287)
  cli(ok run "${SCRIPTS}/${script}.json")
endforeach()
part_done("the strokes")

# A cylinder on a plate, a rod clevis and a flange beside it; the frames'
# joint origins from the inserts' answers.
# Run in the library's folder, which holds the cylinders' folder and the
# mountings'; saved there, so that the links read the same files.
set(here "${library}")
set(placed "${library}/placed.mitcad")
set(answers "${WORK}/placed-answers.json")
cli(ok run "${SCRIPTS}/mount-a.json" --save "${placed}" --answers "${answers}")
file(READ "${answers}" answers_text)
string(JSON steps LENGTH "${answers_text}")
math(EXPR last_step "${steps} - 1")
foreach(i RANGE ${last_step})
  string(JSON kind TYPE "${answers_text}" ${i})
  if(NOT kind STREQUAL "OBJECT")
    continue()
  endif()
  string(JSON name ERROR_VARIABLE no_name GET "${answers_text}" ${i} name)
  string(JSON frames ERROR_VARIABLE no_frames GET "${answers_text}" ${i} frames)
  if(no_name OR no_frames)
    continue()
  endif()
  string(JSON count LENGTH "${frames}")
  if(count EQUAL 0)
    continue()
  endif()
  math(EXPR last_frame "${count} - 1")
  foreach(k RANGE ${last_frame})
    string(JSON frame_name GET "${frames}" ${k} name)
    string(JSON feature GET "${frames}" ${k} feature)
    string(JSON occurrence GET "${frames}" ${k} occurrence)
    string(MAKE_C_IDENTIFIER "${name}_${frame_name}" key)
    set(frame_${key} "${feature}")
    set(occurrence_${key} "${occurrence}")
  endforeach()
  string(JSON body ERROR_VARIABLE no_body GET "${answers_text}" ${i} bodies 0)
  if(NOT no_body)
    string(MAKE_C_IDENTIFIER "${name}" key)
    set(body_${key} "${body}")
  endif()
endforeach()
foreach(key Cylinder_front Cylinder_rod Rod_clevis_rod Flange_cylinder)
  if(NOT DEFINED frame_${key})
    message(FATAL_ERROR "the inserts' answers have no frame ${key}:\n${answers_text}")
  endif()
endforeach()
if(NOT DEFINED body_Rod_clevis)
  message(FATAL_ERROR "the rod clevis' insert names no body:\n${answers_text}")
endif()
# The rod end's frame rides on the Rod (mitcad#4955), the covers' on the
# cylinder.
if(NOT occurrence_Cylinder_rod STREQUAL "Cylinder:1/Rod:1")
  message(FATAL_ERROR "the rod end's frame is on ${occurrence_Cylinder_rod}, not on Cylinder:1/Rod:1")
endif()
if(NOT occurrence_Cylinder_front STREQUAL "Cylinder:1")
  message(FATAL_ERROR "the front frame is on ${occurrence_Cylinder_front}, not on Cylinder:1")
endif()

set(CLEVIS_OCCURRENCE "${occurrence_Rod_clevis_rod}")
set(CLEVIS_FRAME "${frame_Rod_clevis_rod}")
set(CLEVIS_BODY "${body_Rod_clevis}")
set(ROD_OCCURRENCE "${occurrence_Cylinder_rod}")
set(ROD_FRAME "${frame_Cylinder_rod}")
set(FLANGE_OCCURRENCE "${occurrence_Flange_cylinder}")
set(FLANGE_FRAME "${frame_Flange_cylinder}")
set(FRONT_FRAME "${frame_Cylinder_front}")
foreach(script mount-b study)
  configure_file("${SCRIPTS}/${script}.json.in" "${WORK}/${script}.json" @ONLY)
endforeach()

# Joined and driven, then a motion study.
set(joined "${library}/joined.mitcad")
cli(ok run "${WORK}/mount-b.json" --open "${placed}" --save "${joined}")
cli(ok run "${WORK}/study.json" --open "${joined}")
part_done("the cylinder on a plate, joined and driven")

# The foot and the flange on a profile by Mount Component (mitcad#6095): a
# 120 x 120 tube with 5 mm walls, the 50.8 x 50.8 x 3.175 one of
# build_tube.mitcad made wide enough for the largest flange's holes.
file(READ "${SCRIPTS}/../build_tube.mitcad" tube)
string(REPLACE "50.8" "120" tube "${tube}")
string(REPLACE "25.4" "60" tube "${tube}")
string(REPLACE "22.225" "55" tube "${tube}")
string(REPLACE "3.175" "5" tube "${tube}")
file(WRITE "${library}/tube.mitcad" "${tube}")
cli(ok run "${SCRIPTS}/mount-profile.json" --open "${library}/tube.mitcad")
part_done("the mountings on a profile")
# ("measured: " takes the line into the check's log, passed or not;
# mitcad#7524's review reads it.)
message(STATUS "measured: ${parts}in ${WORK}")
message(STATUS "pneumatic cylinders library: ok")

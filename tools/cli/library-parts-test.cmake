# SPDX-License-Identifier: MIT
# Library designs of several parts (mitcad#2909) through mitcad-cli: a
# synthetic case of two boxes, the bodies Shell and Lid, made with `run`;
# a library made with `library init`, the case added with `library add
# --part` (the manifest's parts), `library check` on it, its index written
# (`library index`); the library recorded, fetched, the case inserted (two components, one per part) and
# the parts list (a row of each); then a part naming a body the design
# lacks and a --part that cannot be read. Nothing goes over the network.
#
# cmake -DCLI=<mitcad-cli> -DGIT=<git> -DWORK=<folder> -P library-parts-test.cmake

foreach(var CLI GIT WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "library-parts-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(library "${WORK}/test-cases")
set(ENV{MITCAD_LIBRARIES_DIR} "${WORK}/cache")
set(ENV{GIT_CONFIG_NOSYSTEM} 1)
set(ENV{GIT_CONFIG_GLOBAL} "${WORK}/gitconfig")

# expect: ok (status 0), fail (1) or usage (2).
function(cli expect)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(expect STREQUAL "ok" AND NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  elseif(expect STREQUAL "fail" AND NOT status EQUAL 1)
    message(FATAL_ERROR "mitcad-cli ${ARGN} should fail with 1 (${status}):\n${out}${err}")
  elseif(expect STREQUAL "usage" AND NOT status EQUAL 2)
    message(FATAL_ERROR "mitcad-cli ${ARGN} should be refused with 2 (${status}):\n${out}${err}")
  endif()
  set(out "${out}${err}" PARENT_SCOPE)
endfunction()

function(git)
  execute_process(COMMAND "${GIT}" -C "${library}" -c "user.name=Library Test" -c "user.email=test@example.invalid"
                          ${ARGN}
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err OUTPUT_STRIP_TRAILING_WHITESPACE)
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "git ${ARGN} failed (${status}):\n${out}${err}")
  endif()
endfunction()

function(expect pattern what)
  if(NOT out MATCHES "${pattern}")
    message(FATAL_ERROR "${what}:\n${out}")
  endif()
endfunction()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")

# The case: a shell 40 x 30 x 20 and a lid 40 x 30 x 5 beside it, with a
# mount frame under the shell.
file(WRITE "${WORK}/make.json" "[
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"box\", \"plane\": \"xy\", \"corner\": [0, 0], \"length\": 40,
   \"width\": 30, \"height\": 20, \"operation\": \"new_body\"}},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"box\", \"plane\": \"xy\", \"corner\": [0, 40], \"length\": 40,
   \"width\": 30, \"height\": 5, \"operation\": \"new_body\"}},
  {\"cmd\": \"rename_body\", \"uid\": \"F1.b0\", \"name\": \"Shell\"},
  {\"cmd\": \"rename_body\", \"uid\": \"F2.b0\", \"name\": \"Lid\"},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"joint_origin\",
   \"geometry\": {\"origin\": [20, 15, 0], \"normal\": [0, 0, -1], \"x_axis\": [1, 0, 0]},
   \"mount\": {\"name\": \"foot\", \"kind\": \"face\"}}},
  {\"expect\": {\"bodies\": 2}}
]")
cli(ok run "${WORK}/make.json" --save "${WORK}/case.mitcad")

# The library, the case added with its two parts.
cli(ok library init "${library}" --id test-cases --name "Test cases" --license CC0-1.0 --author "Case makers")
cli(ok library add "${library}" "${WORK}/case.mitcad" --id case --name "Carry case" --category cases
    --part "shell:Shell=Shell" --part "lid:Lid=Lid")
file(READ "${library}/mitcad-library.json" manifest)
string(JSON count LENGTH "${manifest}" components 0 parts)
if(NOT count EQUAL 2)
  message(FATAL_ERROR "the case lists ${count} parts, not 2:\n${manifest}")
endif()
foreach(entry "0|shell|Shell" "1|lid|Lid")
  string(REPLACE "|" ";" entry "${entry}")
  list(GET entry 0 i)
  list(GET entry 1 id)
  list(GET entry 2 name)
  string(JSON got_id GET "${manifest}" components 0 parts ${i} id)
  string(JSON got_name GET "${manifest}" components 0 parts ${i} name)
  string(JSON body GET "${manifest}" components 0 parts ${i} bodies 0)
  if(NOT "${got_id} ${got_name} ${body}" STREQUAL "${id} ${name} ${name}")
    message(FATAL_ERROR "part ${i}: ${got_id} ${got_name} ${body}, not ${id} ${name} ${name}")
  endif()
endforeach()
cli(ok library check "${library}")
expect("test-cases: 1 components?, no errors" "the check of the case's parts")
# The library's index of its designs (mitcad#6102), which the check takes
# and the version below has.
cli(ok library index "${library}")
expect("test-cases: the index of 1 design written, " "the library's index")
file(READ "${library}/mitcad-library-index.json" index)
string(JSON frame GET "${index}" designs "cases/case.mitcad" frames 0 name)
if(NOT frame STREQUAL "foot")
  message(FATAL_ERROR "the index has the case's frame ${frame}, not foot:\n${index}")
endif()
cli(ok library check "${library}")

# Recorded, fetched, the case inserted: a component of each part.
if(NOT EXISTS "${library}/.git")
  git(init -q)
endif()
git(add -A)
git(commit -q -m "Cases 1.0")
git(tag v1.0.0)
cli(ok library fetch "${library}")
file(TO_CMAKE_PATH "${library}" url)
file(WRITE "${WORK}/insert.json" "[
  {\"cmd\": \"insert_component\", \"library\": {\"id\": \"test-cases\", \"url\": \"${url}\", \"rev\": \"v1.0.0\",
   \"component\": \"case\"}},
  {\"expect\": {\"bodies\": 2}}
]")
cli(ok run "${WORK}/insert.json" --save "${WORK}/assembly.mitcad")
cli(ok parts "${WORK}/assembly.mitcad")
expect("1  Carry case Shell  \\(test-cases " "the parts list's shell")
expect("1  Carry case Lid  \\(test-cases " "the parts list's lid")

# A part naming a body the design lacks: written, and named by the check.
cli(ok library add "${library}" "${WORK}/case.mitcad" --id case2 --name "Case two" --category cases
    --part "base=Shell" --part "cover=Handle")
expect("the part cover names the body Handle, which the design does not name" "library add's check")
cli(fail library check "${library}")
expect("the part cover names the body Handle" "the check of a part without its body")
# A --part that cannot be read.
cli(usage library add "${library}" "${WORK}/case.mitcad" --id case3 --part "nobodies")
expect("library add --part is <id>\\[:<name>\\]=<body>" "a --part without bodies")

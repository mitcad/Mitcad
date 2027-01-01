# SPDX-License-Identifier: MIT
# Component libraries (mitcad#64, mitcad#63) through mitcad-cli: the
# fasteners of a small parts library (mitcad-parts) made by the generator
# (tools/libraries) in a folder of the build tree and recorded as v1.0.0, a
# head diameter changed for v1.1.0, the library fetched from its folder
# into a cache, shown and searched; parts inserted at v1.0.0 in sizes (linked and copied), the
# parts list, the comparison of the versions, the design reopened at its
# recorded version, then updated to v1.1.0 and to another size. My Part
# Numbers (mitcad#6168): a list of two sizes imported, exported, in the
# parts list and removed. Nothing goes over the network. The library of
# every size is library-every-size-test.cmake's.
#
# cmake -DCLI=<mitcad-cli> -DGIT=<git> -DPYTHON=<python3> -DGENERATOR=<make-fastener-library.py>
#       -DWORK=<folder> -P library-test.cmake

foreach(var CLI GIT PYTHON GENERATOR WORK)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "library-test.cmake needs -D${var}=...")
  endif()
endforeach()

set(library "${WORK}/mitcad-parts")
set(ENV{MITCAD_LIBRARIES_DIR} "${WORK}/cache")
set(ENV{GIT_CONFIG_NOSYSTEM} 1)
set(ENV{GIT_CONFIG_GLOBAL} "${WORK}/gitconfig")

function(cli expect)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(expect STREQUAL "ok" AND NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  elseif(expect STREQUAL "fail" AND NOT status EQUAL 1)
    message(FATAL_ERROR "mitcad-cli ${ARGN} should fail with 1 (${status}):\n${out}${err}")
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
  set(out "${out}" PARENT_SCOPE)
endfunction()

function(expect pattern what)
  if(NOT out MATCHES "${pattern}")
    message(FATAL_ERROR "${what}:\n${out}")
  endif()
endfunction()

# Where the test's time goes (mitcad#7010): the seconds since its start at
# the end of each part, in its log.
string(TIMESTAMP started "%s")
function(done part)
  string(TIMESTAMP now "%s")
  math(EXPR seconds "${now} - ${started}")
  message(STATUS "${seconds} s: ${part}")
endfunction()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")

# The library, v1.0.0: two sizes of three standards.
execute_process(COMMAND "${PYTHON}" "${GENERATOR}" --cli "${CLI}" --out "${library}" --sizes M5,M6
                        --standards iso4762,iso4032,iso7089 --version 1.0.0 --commit --jobs 3
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the generator failed (${status}):\n${out}${err}")
endif()
expect("mitcad-parts 1.0.0: 3 components" "the generator's summary")
done("the small library made")
cli(ok library check "${library}")
expect("mitcad-parts: 3 components, no errors" "the library's check")
foreach(file mitcad-library.json LICENSE SOURCES.md README.md previews/iso4762.png .mitcad/project.json)
  if(NOT EXISTS "${library}/${file}")
    message(FATAL_ERROR "the generator wrote no ${file}")
  endif()
endforeach()
file(READ "${library}/mitcad-library.json" manifest)
string(JSON license GET "${manifest}" license)
if(NOT license STREQUAL "MIT")
  message(FATAL_ERROR "the library's licence: ${license}")
endif()
# The fasteners keep their own licence.
string(JSON license GET "${manifest}" components 0 license)
if(NOT license STREQUAL "CC0-1.0")
  message(FATAL_ERROR "the fasteners' licence: ${license}")
endif()
# Each fastener lists its mount frame (mitcad#1197), the design's (library
# check compares them): a screw goes into a hole (shaft), a nut and a
# washer onto a shaft or a hole's rim (hole), fixed.
foreach(entry "iso4762|shaft" "iso4032|hole" "iso7089|hole")
  string(REPLACE "|" ";" entry "${entry}")
  list(GET entry 0 id)
  list(GET entry 1 kind)
  string(JSON count LENGTH "${manifest}" components)
  math(EXPR last "${count} - 1")
  set(found "")
  foreach(i RANGE ${last})
    string(JSON component GET "${manifest}" components ${i} id)
    if(component STREQUAL id)
      set(found ${i})
    endif()
  endforeach()
  if(found STREQUAL "")
    message(FATAL_ERROR "the library has no ${id}")
  endif()
  string(JSON mounts ERROR_VARIABLE missing GET "${manifest}" components ${found} mounts)
  if(missing)
    message(FATAL_ERROR "${id} lists no mount frames")
  endif()
  string(JSON name GET "${mounts}" 0 name)
  string(JSON listed GET "${mounts}" 0 kind)
  string(JSON joint GET "${mounts}" 0 joint)
  if(NOT "${name} ${listed} ${joint}" STREQUAL "seat ${kind} rigid")
    message(FATAL_ERROR "${id}'s mount frame: ${name} ${listed} ${joint}, not seat ${kind} rigid")
  endif()
endforeach()

# v1.1.0: the M5 screws' heads 8.7 mm wide.
file(READ "${library}/screws/iso4762.mitcad" design)
string(REPLACE "\"dk\": \"8.5 mm\"" "\"dk\": \"8.7 mm\"" changed "${design}")
if(changed STREQUAL design)
  message(FATAL_ERROR "no M5 head diameter to change in iso4762.mitcad")
endif()
file(WRITE "${library}/screws/iso4762.mitcad" "${changed}")
git(commit -q -am "Wider M5 heads")
git(tag v1.1.0)

# Fetched from the folder, shown and searched.
cli(ok library fetch "${library}")
expect("Fetched library MitCad parts \\(mitcad-parts\\)" "the fetch")
expect("Versions: v1.1.0 \\([0-9a-f]+\\), v1.0.0" "the versions after the fetch")
cli(ok library show mitcad-parts --rev v1.0.0)
expect("iso4762 Hexagon socket head cap screw \\(ISO 4762 / DIN 912\\): screws/iso4762.mitcad, [0-9]+ sizes \\(default M5x16\\)"
       "the library's components")
cli(ok library search "din 912" --license CC0-1.0)
expect("mitcad-parts/iso4762" "the search for DIN 912")
cli(ok library search washer --license CC-BY-4.0)
if(out MATCHES "iso7089")
  message(FATAL_ERROR "the licence filter let a CC0 part through:\n${out}")
endif()
cli(ok library list --json)
expect("\"id\":\"mitcad-parts\"" "the list of libraries")

# Parts inserted at v1.0.0: a screw M5x16 and a washer M6 linked, a nut M5
# copied. The screws' volumes are those of the head, shank and socket less
# the head's top edge rounded (radius 0.06 dk: 2 pi (dk/2 - 0.2234 r)
# r^2 (1 - pi/4)) and the thread's tip chamfer (45 degrees from the
# diameter d - 1.182532 P: the ring a cone takes off the shank's end):
# M5x16 563.2433 - 1.4506 - 1.6464; at v1.1.0 (dk 8.7 mm) 576.7522 -
# 1.5554 - 1.6464; M6x20 971.7737 - 2.3620 - 3.0784 (mitcad#526).
file(TO_CMAKE_PATH "${library}" url)
set(part "\"id\": \"mitcad-parts\", \"url\": \"${url}\", \"rev\": \"v1.0.0\"")
file(WRITE "${WORK}/insert.json" "[
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M5x16\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4032\", \"config\": \"M5\"},
   \"link\": false, \"transform\": {\"translation\": [0, 0, -12]}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7089\", \"config\": \"M6\"},
   \"transform\": {\"translation\": [30, 0, 0]}},
  {\"expect\": {\"body\": \"ISO 4762 M5x16\", \"volume\": 560.1463214427537, \"tolerance\": 1e-6}},
  {\"expect\": {\"bodies\": 3}}
]")
cli(ok run "${WORK}/insert.json" --save "${WORK}/assembly.mitcad")
cli(ok parts "${WORK}/assembly.mitcad")
expect("1  ISO 4762 M5x16  \\(mitcad-parts v1\\.0\\.0 \\([0-9a-f]+\\), CC0-1\\.0, linked\\)" "the parts list's screw")
expect("1  ISO 4032 M5  \\(mitcad-parts v1\\.0\\.0 \\([0-9a-f]+\\), CC0-1\\.0, copy\\)" "the parts list's nut")
expect("1  ISO 7089 M6  " "the parts list's washer")

# My Part Numbers (mitcad#6168): the screw's number and one of its size
# M6x20 under its other standard, of a supplier no library knows; a
# designation no library has is not saved; the same file again changes
# nothing; the export; the parts list's articles; the supplier removed.
set(ENV{MITCAD_PRINT_LIBRARY_DIR} "${WORK}/print-library")
file(WRITE "${WORK}/numbers.csv" "Component,Supplier,Part Number,Pieces in Pack
ISO 4762 M5x16,Screw Shop,0061 5 16,200
DIN 912 M6x20,Screw Shop,0061 6 20,
ISO 4762 M6x21,Screw Shop,0061 6 21,
")
cli(ok library numbers check "${WORK}/numbers.csv")
expect("2 new, 0 changed, 0 the same, 1 not matched.*nothing saved" "the check of the list")
cli(ok library numbers)
expect("My Part Numbers: 0" "a check saves nothing")
cli(ok library numbers import "${WORK}/numbers.csv")
expect("2 new, 0 changed, 0 the same, 1 not matched\n  line 4: ISO 4762 M6x21: " "the import of the list")
cli(ok library numbers import "${WORK}/numbers.csv")
expect("0 new, 0 changed, 2 the same, 1 not matched" "the same list again")
cli(ok library numbers list)
expect("My Part Numbers: 2\n  Screw Shop: 2" "the list's suppliers")
cli(ok library numbers export)
expect("ISO 4762 M5x16,Screw Shop,0061 5 16,,200," "the export")
expect("DIN 912 M6x20,Screw Shop,0061 6 20,,," "the export's other row")
cli(ok parts "${WORK}/assembly.mitcad" --json)
expect("Screw Shop 0061 5 16 \\(my number\\)" "the user's number in the parts list")
cli(ok library numbers remove "Screw Shop")
expect("Removed 2 part numbers of Screw Shop" "the supplier's removal")
cli(ok parts "${WORK}/assembly.mitcad" --json)
if(out MATCHES "Screw Shop")
  message(FATAL_ERROR "a removed number is still in the parts list:\n${out}")
endif()

# What v1.1.0 changes for the screw.
cli(ok library diff mitcad-parts v1.0.0 v1.1.0 --url "${url}" --part iso4762:M5x16 --part iso7089:M6)
expect("iso4762 M5x16: M5x16: dk 8\\.5 mm -> 8\\.7 mm" "the comparison of the versions")
expect("iso7089 M6: no changes" "the comparison of an unchanged part")

# Opened again, the screw stays at v1.0.0.
cli(ok info "${WORK}/assembly.mitcad")
expect("volume 560\\.146 mm3" "the screw at its recorded version")

# Updated to v1.1.0, then to another size.
file(WRITE "${WORK}/update.json" "[
  {\"cmd\": \"update_library_parts\", \"changes\": [{\"component\": \"ISO 4762 M5x16\", \"rev\": \"v1.1.0\"}]},
  {\"expect\": {\"body\": \"ISO 4762 M5x16\", \"volume\": 573.55034687, \"tolerance\": 1e-6}},
  {\"cmd\": \"update_library_parts\", \"changes\": [{\"component\": \"ISO 4762 M5x16\", \"config\": \"M6x20\"}]},
  {\"expect\": {\"body\": \"ISO 4762 M6x20\", \"volume\": 966.3332369294, \"tolerance\": 1e-6}}
]")
cli(ok run "${WORK}/update.json" --open "${WORK}/assembly.mitcad" --save "${WORK}/updated.mitcad")
cli(ok parts "${WORK}/updated.mitcad")
expect("1  ISO 4762 M6x20  \\(mitcad-parts v1\\.1\\.0" "the updated parts list")
# A copied part does not follow the library.
file(WRITE "${WORK}/copy.json" "[
  {\"cmd\": \"update_library_parts\", \"changes\": [{\"component\": \"ISO 4032 M5\", \"rev\": \"v1.1.0\"}]}
]")
cli(fail run "${WORK}/copy.json" --open "${WORK}/assembly.mitcad")
expect("is a copy of a library part" "an update of a copy")
done("the small library's versions, parts, numbers and updates")

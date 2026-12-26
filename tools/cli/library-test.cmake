# SPDX-License-Identifier: MIT
# Component libraries (mitcad#64, mitcad#63) through mitcad-cli: the
# fasteners of a small parts library (mitcad-parts) made by the generator
# (tools/libraries) in a folder of the build tree and recorded as v1.0.0, a
# head diameter changed for v1.1.0, the library fetched from its folder
# into a cache, shown and searched; parts inserted at v1.0.0 in sizes (linked and copied), the
# parts list, the comparison of the versions, the design reopened at its
# recorded version, then updated to v1.1.0 and to another size; then
# the library of every size, M1.6 to M24
# (mitcad#900), its smallest and largest rows inserted, with the inch hex
# cap screws, hex nuts and plain washers (mitcad#3195): the 1/4-20 UNC
# screw of 2 in (50.8 mm) and its nut and washer seated in a plate's hole
# by their mount frames, and a blind rivet nut M5 (mitcad#4346) with its
# screw in a sheet's mounting hole. An M6x20 of stainless steel 18-8 with
# its article and the inch fasteners' materials (mitcad#6333). My Part
# Numbers (mitcad#6168): a list of two sizes imported, exported, in the
# parts list and removed. Nothing goes
# over the network.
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
expect("Fetched library Mitcad parts \\(mitcad-parts\\)" "the fetch")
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

# Every size (mitcad#900): the five standards M1.6 to M24 made, checked
# and fetched into a cache of their own; the smallest and largest new
# rows of each standard inserted. The screws' volumes as above (head,
# shank and socket less the head's rounding and the tip's chamfer; ISO
# 4017's hexagon less its top edges chamfered 0.06 s at 45 degrees:
# perimeter c^2 / 2 - 2 sqrt(3) c^3 / 3), the nuts' (bored at their
# threads' minor diameter d - 1.0825317547 P, mitcad#6716) and the washers'
# exact. A DIN-only row of each kind (mitcad#949) is named by its DIN standard:
# DIN 912 M6x8, DIN 933's own head M10x20, DIN 934's M10. The inch
# fasteners (mitcad#3195) and the blind rivet nuts (mitcad#4346) are made
# with them. The screws of mitcad#6122: ISO 4014's volume as ISO 4017's;
# ISO 14579's as ISO 4762's with a six-pointed star (sqrt(3) (A/2)^2) for
# the hexagon; the countersunk head's a rim of k - (dk - d)/2, the 90-degree
# cone and the shank less the tip's chamfer and the drive: the star, the
# slot across rim and cone, or two crossing wings (each the trapezoid from
# mc to gc wide and tc deep, mc/5 thick) less their common square. The hex
# cap screws' volumes as ISO 4017's (their thread's tip chamfer from d -
# 1.182532 P, P = 1 in / threads per inch), the nuts' and washers' exact,
# all in inches times 25.4 mm.
set(all "${WORK}/all-sizes/mitcad-parts")
set(ENV{MITCAD_LIBRARIES_DIR} "${WORK}/cache-all")
execute_process(COMMAND "${PYTHON}" "${GENERATOR}" --cli "${CLI}" --out "${all}" --version 1.0.0 --no-render
                        --commit --jobs 3
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the generator failed with every size (${status}):\n${out}${err}")
endif()
expect("mitcad-parts 1.0.0: 24 components" "the generator's summary with every size")
done("the library of every size made")
cli(ok library check "${all}")
expect("mitcad-parts: 24 components, no errors" "the check of every size")
cli(ok library fetch "${all}")
cli(ok library show mitcad-parts --rev v1.0.0)
# Kept for the inch fasteners and the rivet nuts below, after the searches.
set(shown "${out}")
# The metric fasteners' rows in the materials they are sold in
# (mitcad#6242), with the
# fine pitch sizes of ISO 12474, ISO 8676 and ISO 8673.
expect("iso4762 Hexagon socket head cap screw \\(ISO 4762 / DIN 912\\): screws/iso4762.mitcad, 4800 sizes \\(default M5x16\\)"
       "the socket head screws' sizes")
expect("iso4017 Hexagon head screw, thread to the head \\(ISO 4017 / DIN 933\\): screws/iso4017.mitcad, 3990 sizes \\(default M5x20\\)"
       "the hexagon head screws' sizes")
expect("iso10642 Hexagon socket countersunk head screw \\(ISO 10642 / DIN 7991\\): screws/iso10642.mitcad, 726 sizes \\(default M5x16\\)"
       "the countersunk screws' sizes")
expect("iso4032 Hexagon nut \\(ISO 4032 / DIN 934\\): nuts/iso4032.mitcad, 320 sizes \\(default M5\\)" "the nuts' sizes")
expect("iso7089 Plain washer \\(ISO 7089 / DIN 125\\): washers/iso7089.mitcad, 56 sizes \\(default M5\\)"
       "the washers' sizes")
# The screws of mitcad#6003.
foreach(entry
    "iso4029 Hexagon socket set screw, cup point \\(ISO 4029 / DIN 916\\): screws/iso4029\\.mitcad, 356 sizes \\(default M5x10\\)"
    "iso4026 Hexagon socket set screw, flat point \\(ISO 4026 / DIN 913\\): screws/iso4026\\.mitcad, 356 sizes \\(default M5x10\\)"
    "iso4027 Hexagon socket set screw, cone point \\(ISO 4027 / DIN 914\\): screws/iso4027\\.mitcad, 356 sizes \\(default M5x10\\)"
    "iso4028 Hexagon socket set screw, dog point \\(ISO 4028 / DIN 915\\): screws/iso4028\\.mitcad, 340 sizes \\(default M5x12\\)"
    "iso7380-1 Hexagon socket button head screw \\(ISO 7380-1\\): screws/iso7380-1\\.mitcad, 343 sizes \\(default M5x20\\)"
    "pan-head-screw Pan head screw \\(ISO 7045 / DIN 7985 / ISO 1580 / DIN 85 / ISO 14583\\): screws/pan-head-screw\\.mitcad, 1228 sizes \\(default M5x12 Phillips\\)"
    "iso7379 Hexagon socket head shoulder screw \\(ISO 7379\\): screws/iso7379\\.mitcad, 95 sizes \\(default 8x20\\)"
    "iso7049 Tapping screw, pan head, cross recess \\(ISO 7049 / DIN 7981\\): screws/iso7049\\.mitcad, 360 sizes \\(default ST3\\.5x19\\)"
    "iso7050 Tapping screw, countersunk head, cross recess \\(ISO 7050 / DIN 7982\\): screws/iso7050\\.mitcad, 336 sizes \\(default ST3\\.5x19\\)"
    "iso4014 Hexagon head bolt, partial thread \\(ISO 4014\\): screws/iso4014\\.mitcad, 1122 sizes \\(default M5x40\\)"
    "countersunk-head-screw Countersunk head screw \\(ISO 7046-1 / ISO 2009 / ISO 14581\\): screws/countersunk-head-screw\\.mitcad, 880 sizes \\(default M5x12 Phillips\\)"
    "iso14579 Hexalobular socket head cap screw \\(ISO 14579\\): screws/iso14579\\.mitcad, 1127 sizes \\(default M5x16\\)"
    "din464 Knurled thumb screw, high \\(DIN 464\\): screws/din464\\.mitcad, 123 sizes \\(default M5x16\\)"
    "din653 Knurled thumb screw, low \\(DIN 653\\): screws/din653\\.mitcad, 123 sizes \\(default M5x16\\)")
  expect("${entry}" "the new screws' sizes")
endforeach()
# Found by their words (mitcad#6003): every word of a search in the
# component's texts.
cli(ok library search "grub screw")
foreach(id iso4029 iso4026 iso4027 iso4028)
  expect("mitcad-parts/${id}" "the search for grub screw")
endforeach()
if(out MATCHES "iso4017|iso4762")
  message(FATAL_ERROR "the search for grub screw found other screws:\n${out}")
endif()
cli(ok library search "set screw")
foreach(id iso4017 iso4029 iso4026 iso4027 iso4028)
  expect("mitcad-parts/${id}" "the search for set screw")
endforeach()
cli(ok library search "torx M5")
foreach(id pan-head-screw countersunk-head-screw iso14579)
  expect("mitcad-parts/${id}" "the search for torx M5")
endforeach()
if(out MATCHES "iso4762|iso4029|iso7380")
  message(FATAL_ERROR "the search for torx M5 found other screws:\n${out}")
endif()
# The head types' groups under General fasteners/Screws: each screw in
# Screws (its home) and in its head type's group.
# (Each string(JSON) reads its whole text, 1.7 MB of rows for the manifest:
# its parts are taken out once and read from there.)
file(READ "${all}/mitcad-library.json" manifest)
set(groups "")
string(JSON categories GET "${manifest}" categories)
string(JSON count LENGTH "${categories}")
math(EXPR last "${count} - 1")
foreach(i RANGE ${last})
  string(JSON cid GET "${categories}" ${i} id)
  string(JSON name GET "${categories}" ${i} name)
  string(APPEND groups "${cid}=${name};")
endforeach()
foreach(group "screws=General fasteners/Screws" "socket-head-screws=General fasteners/Screws/Socket head"
              "hexagon-head-screws=General fasteners/Screws/Hexagon head"
              "countersunk-screws=General fasteners/Screws/Countersunk"
              "button-head-screws=General fasteners/Screws/Button head"
              "pan-head-screws=General fasteners/Screws/Pan head" "set-screws=General fasteners/Screws/Set screws"
              "shoulder-screws=General fasteners/Screws/Shoulder screws"
              "tapping-screws=General fasteners/Screws/Tapping screws"
              "thumb-screws=General fasteners/Screws/Thumb screws")
  if(NOT groups MATCHES "(^|;)${group};")
    message(FATAL_ERROR "the library has no group ${group}: ${groups}")
  endif()
endforeach()
string(JSON count LENGTH "${manifest}" components)
math(EXPR last "${count} - 1")
set(homes "")
foreach(i RANGE ${last})
  string(JSON component GET "${manifest}" components ${i})
  string(JSON id GET "${component}" id)
  string(JSON type TYPE "${component}" category)
  if(type STREQUAL "ARRAY")
    string(JSON first GET "${component}" category 0)
    string(JSON second GET "${component}" category 1)
    string(APPEND homes "${id}=${first},${second};")
  endif()
endforeach()
foreach(entry "iso4762=screws,socket-head-screws" "iso4017=screws,hexagon-head-screws"
              "iso4029=screws,set-screws" "iso4028=screws,set-screws" "pan-head-screw=screws,pan-head-screws"
              "iso7049=screws,tapping-screws" "din653=screws,thumb-screws" "iso4014=screws,hexagon-head-screws"
              "countersunk-head-screw=screws,countersunk-screws" "iso14579=screws,socket-head-screws")
  if(NOT homes MATCHES "(^|;)${entry};")
    message(FATAL_ERROR "the groups of ${entry}: ${homes}")
  endif()
endforeach()
# The inch fasteners (mitcad#3195): 1/4 to 3/4 in, UNC and UNF, each in
# three materials (mitcad#6333).
set(out "${shown}")
expect("inch-hex-cap-screw Hex cap screw, inch \\(ASME B18\\.2\\.1\\): screws/inch-hex-cap-screw\\.mitcad, 390 sizes \\(default 1/4-20 UNC x 1 in\\)"
       "the inch hex cap screws' sizes")
expect("inch-hex-nut Hex nut, inch \\(ASME B18\\.2\\.2\\): nuts/inch-hex-nut\\.mitcad, 42 sizes \\(default 1/4-20 UNC\\)"
       "the inch hex nuts' sizes")
expect("inch-plain-washer Plain washer, inch \\(ASME B18\\.22\\.1\\): washers/inch-plain-washer\\.mitcad, 42 sizes \\(default 1/4 Narrow\\)"
       "the inch plain washers' sizes")
# The blind rivet nuts (mitcad#4346): M4 to M10, two grips each, steel and
# aluminum.
expect("rivet-nut-flat Blind rivet nut, flat head: rivet-nuts/rivet-nut-flat\\.mitcad, 20 sizes \\(default M5 0\\.5-3 Steel\\)"
       "the flat head rivet nuts' sizes")
expect("rivet-nut-reduced Blind rivet nut, reduced head: rivet-nuts/rivet-nut-reduced\\.mitcad, 20 sizes \\(default M5 0\\.5-3 Steel\\)"
       "the reduced head rivet nuts' sizes")
done("the library of every size checked, fetched, shown and searched")
file(TO_CMAKE_PATH "${all}" url)
set(part "\"id\": \"mitcad-parts\", \"url\": \"${url}\", \"rev\": \"v1.0.0\"")
file(WRITE "${WORK}/all-sizes.json" "[
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M1.6x2.5\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M24x200\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4017\", \"config\": \"M1.6x2\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4017\", \"config\": \"M24x150\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso10642\", \"config\": \"M14x25\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso10642\", \"config\": \"M20x100\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4032\", \"config\": \"M1.6\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4032\", \"config\": \"M24\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7089\", \"config\": \"M1.6\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7089\", \"config\": \"M24\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M6x8\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4017\", \"config\": \"M10x20 DIN 933\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4032\", \"config\": \"M10 DIN 934\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-hex-cap-screw\", \"config\": \"1/4-20 UNC x 2 in\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-hex-cap-screw\", \"config\": \"3/4-10 UNC x 6 in\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-hex-nut\", \"config\": \"1/4-28 UNF\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-hex-nut\", \"config\": \"3/4-16 UNF\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-plain-washer\", \"config\": \"1/4 Narrow\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-plain-washer\", \"config\": \"3/4 Wide\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M8x1x20\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4017\", \"config\": \"M10x1.25x30\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4032\", \"config\": \"M12x1.5\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M6x10 A2-70\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4029\", \"config\": \"M5x10\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4026\", \"config\": \"M5x10\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4027\", \"config\": \"M5x10\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4028\", \"config\": \"M5x12\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7380-1\", \"config\": \"M5x20\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"pan-head-screw\", \"config\": \"M5x12 Phillips\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"pan-head-screw\", \"config\": \"M5x12 Slotted\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"pan-head-screw\", \"config\": \"M5x12 Torx\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7379\", \"config\": \"8x20\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7049\", \"config\": \"ST3.5x13\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7050\", \"config\": \"ST3.5x13\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"din464\", \"config\": \"M5x16\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"din653\", \"config\": \"M5x16\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4014\", \"config\": \"M8x40\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4014\", \"config\": \"M10x1.25x60\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"countersunk-head-screw\", \"config\": \"M5x12 Phillips\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"countersunk-head-screw\", \"config\": \"M5x12 Slotted\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"countersunk-head-screw\", \"config\": \"M5x12 Torx\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso14579\", \"config\": \"M5x16\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7379\", \"config\": \"6.5x20\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso7050\", \"config\": \"ST4.8x19 DIN 7982\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"pan-head-screw\", \"config\": \"M5x12 DIN 85 Slotted\"}},
  {\"expect\": {\"bodies\": 45}},
  {\"expect\": {\"body\": \"ISO 4014 M8x40\", \"volume\": 2766.7255635, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 8765 M10x1.25x60\", \"volume\": 6098.6088878, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 7046-1 M5x12\", \"volume\": 289.13566315, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 2009 M5x12\", \"volume\": 295.36951679, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 14581 M5x12\", \"volume\": 297.42653507, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 14579 M5x16\", \"volume\": 580.31930577, \"tolerance\": 1e-4}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ISO 4762 M6x10, A2-70\", \"appearance\": \"stainless_steel\",
                          \"material\": \"stainless_steel_a2_70\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ISO 12474 M8x1x20\", \"appearance\": \"black_oxide\", \"material\": \"steel_12_9\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ISO 1580 M5x12\", \"appearance\": \"zinc_plated\", \"material\": \"steel_4_8\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ASME B18.2.1 hex cap screw 1/4-20 UNC x 2 in\", \"appearance\": \"zinc_plated\",
                          \"material\": \"steel_grade_5\"}}},
  {\"expect\": {\"body\": \"ISO 4762 M1.6x2.5\", \"volume\": 14.810165764, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 4762 M24x200\", \"volume\": 110932.29771, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 4017 M1.6x2\", \"volume\": 13.481649188, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 4017 M24x150\", \"volume\": 84301.883326, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ISO 4032 M1.6\", \"volume\": 10.006071289, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ISO 4032 M24\", \"volume\": 16858.742153, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ISO 7089 M1.6\", \"volume\": 3.0889709766, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ISO 7089 M24\", \"volume\": 4118.6279689, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ASME B18.2.1 hex cap screw 1/4-20 UNC x 2 in\", \"volume\": 2019.8328831, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ASME B18.2.1 hex cap screw 3/4-10 UNC x 6 in\", \"volume\": 51653.228818, \"tolerance\": 1e-4}},
  {\"expect\": {\"body\": \"ASME B18.2.2 hex nut 1/4-28 UNF\", \"volume\": 468.45831997, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ASME B18.2.2 hex nut 3/4-16 UNF\", \"volume\": 7667.6034001, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ASME B18.22.1 type A plain washer 1/4 Narrow\", \"volume\": 260.73001409, \"tolerance\": 1e-6}},
  {\"expect\": {\"body\": \"ASME B18.22.1 type A plain washer 3/4 Wide\", \"volume\": 6363.3308416, \"tolerance\": 1e-6}}
]")
cli(ok run "${WORK}/all-sizes.json" --save "${WORK}/all-sizes.mitcad")
cli(ok parts "${WORK}/all-sizes.mitcad")
foreach(row "ISO 4762 M1\\.6x2\\.5" "ISO 4762 M24x200" "ISO 4017 M1\\.6x2" "ISO 4017 M24x150"
            "ISO 10642 M14x25" "ISO 10642 M20x100" "ISO 4032 M1\\.6" "ISO 4032 M24" "ISO 7089 M1\\.6"
            "ISO 7089 M24" "DIN 912 M6x8" "DIN 933 M10x20" "DIN 934 M10"
            "ASME B18\\.2\\.1 hex cap screw 1/4-20 UNC x 2 in" "ASME B18\\.2\\.1 hex cap screw 3/4-10 UNC x 6 in"
            "ASME B18\\.2\\.2 hex nut 1/4-28 UNF" "ASME B18\\.2\\.2 hex nut 3/4-16 UNF"
            "ASME B18\\.22\\.1 type A plain washer 1/4 Narrow" "ASME B18\\.22\\.1 type A plain washer 3/4 Wide"
            # mitcad#6003: the fine pitch sizes by their standards, a row
            # of another material, the new screws, the pan head screw's
            # drives by theirs.
            "ISO 12474 M8x1x20" "ISO 8676 M10x1\\.25x30" "ISO 8673 M12x1\\.5" "ISO 4762 M6x10, A2-70"
            "ISO 4029 M5x10" "ISO 4026 M5x10" "ISO 4027 M5x10" "ISO 4028 M5x12" "ISO 7380-1 M5x20"
            "ISO 7045 M5x12" "ISO 1580 M5x12" "ISO 14583 M5x12" "ISO 7379 8x20" "ISO 7049 ST3\\.5x13"
            "ISO 7050 ST3\\.5x13" "DIN 464 M5x16" "DIN 653 M5x16"
            # mitcad#6122.
            "ISO 4014 M8x40" "ISO 8765 M10x1\\.25x60" "ISO 7046-1 M5x12" "ISO 2009 M5x12" "ISO 14581 M5x12"
            "ISO 14579 M5x16" "ISO 7379 6\\.5x20" "DIN 7982 ST4\\.8x19" "DIN 85 M5x12")
  expect("1  ${row}  \\(mitcad-parts v1\\.0\\.0" "the parts list's ${row}")
endforeach()

# The materials of the strength classes (mitcad#6242): an ISO 4762 screw of
# steel 12.9 inserted into another design is made of the material Steel
# 12.9 with its yield strength (1100 MPa, not a plain steel's 250), linked
# by its row and with its options. Another row, and another Material in
# Edit Options (set_component_parameters, as the panel sends it, for a part
# of either kind), give it that class's material and look; each class's
# values are in the design. A
# nut's stainless class is a material of its own without a yield strength.
file(WRITE "${WORK}/materials.json" "[
  {\"cmd\": \"insert_component\", \"name\": \"Nut\", \"library\": {${part}, \"component\": \"iso4032\", \"config\": \"M6 A2-70\"}},
  {\"cmd\": \"insert_component\", \"name\": \"Row\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M6x20\"}},
  {\"cmd\": \"insert_component\", \"name\": \"Options\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M8x20\"},
   \"parameters\": {}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ISO 4762 M6x20\", \"material\": \"steel_12_9\", \"appearance\": \"black_oxide\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"}, \"none\": {\"material\": \"steel_8_8\"}}},
  {\"expect\": {\"query\": {\"query\": \"materials\"},
               \"some\": {\"id\": \"steel_12_9\", \"name\": \"Steel 12.9\", \"density\": 7.85,
                          \"properties\": {\"youngs_modulus\": 210000, \"poissons_ratio\": 0.3,
                                           \"yield_strength\": 1100, \"tensile_strength\": 1220}}}},
  {\"cmd\": \"set_component_parameters\", \"component\": \"Options\",
   \"parameters\": {\"Material\": \"'Stainless steel A2-70'\"}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"material\": \"stainless_steel_a2_70\", \"appearance\": \"stainless_steel\"}}},
  {\"cmd\": \"update_library_parts\", \"changes\": [{\"component\": \"Row\", \"config\": \"M6x20 8.8 zinc plated\"}]},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"material\": \"steel_8_8\", \"appearance\": \"zinc_plated\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"}, \"none\": {\"material\": \"steel_12_9\"}}},
  {\"expect\": {\"query\": {\"query\": \"materials\"},
               \"some\": {\"id\": \"steel_8_8\", \"name\": \"Steel 8.8\",
                          \"properties\": {\"yield_strength\": 640, \"tensile_strength\": 800}}}},
  {\"expect\": {\"query\": {\"query\": \"materials\"},
               \"some\": {\"id\": \"stainless_steel_a2_70\", \"name\": \"Stainless steel A2-70\",
                          \"properties\": {\"yield_strength\": 450, \"tensile_strength\": 700}}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ISO 4032 M6, A2-70\", \"material\": \"stainless_steel_a2_70_nut\"}}},
  {\"cmd\": \"set_component_parameters\", \"component\": \"Row\",
   \"parameters\": {\"Material\": \"'Steel 10.9, zinc plated'\"}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"material\": \"steel_10_9\", \"appearance\": \"zinc_plated\"}}}
]")
done("the smallest and largest rows inserted")
cli(ok run "${WORK}/materials.json" --save "${WORK}/materials.mitcad")

# The materials of mitcad#6333: the reported M6 x 20 screw in stainless
# steel 18-8 with the 70,000 psi (482 MPa) that its supplier states, not
# A2-70's 700 MPa, and its supplier's article in the parts list; an inch
# hex cap screw of Grade 8 with SAE J429's strengths and its yellow look; a
# nut's grade is a material of its own.
file(WRITE "${WORK}/inch-materials.json" "[
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M6x20 18-8\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-hex-cap-screw\",
   \"config\": \"1/4-20 UNC x 1 in Grade 8 zinc yellow-chromate plated\"}},
  {\"cmd\": \"insert_component\", \"library\": {${part}, \"component\": \"inch-hex-nut\", \"config\": \"1/4-20 UNC\"}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ISO 4762 M6x20, 18-8\", \"material\": \"stainless_steel_18_8\",
                          \"appearance\": \"stainless_steel\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ASME B18.2.1 hex cap screw 1/4-20 UNC x 1 in, Grade 8 zinc yellow-chromate plated\",
                          \"material\": \"steel_grade_8\", \"appearance\": \"zinc_yellow_chromate\"}}},
  {\"expect\": {\"query\": {\"query\": \"bodies\"},
               \"some\": {\"name\": \"ASME B18.2.2 hex nut 1/4-20 UNC\", \"material\": \"steel_grade_5_nut\",
                          \"appearance\": \"zinc_plated\"}}},
  {\"expect\": {\"query\": {\"query\": \"materials\"},
               \"some\": {\"id\": \"stainless_steel_18_8\", \"name\": \"Stainless steel 18-8\",
                          \"properties\": {\"tensile_strength\": 482}}}},
  {\"expect\": {\"query\": {\"query\": \"materials\"},
               \"some\": {\"id\": \"steel_grade_8\", \"name\": \"Steel Grade 8\",
                          \"properties\": {\"yield_strength\": 896, \"tensile_strength\": 1034}}}},
  {\"expect\": {\"query\": {\"query\": \"parts_list\"}, \"at\": \"rows\",
               \"some\": {\"supplier_parts\": [{\"supplier\": \"mcmaster\", \"part_number\": \"91292A137\",
                                              \"material\": \"18-8\", \"finish\": \"plain\"}]}}}
]")
cli(ok run "${WORK}/inch-materials.json" --save "${WORK}/inch-materials.mitcad")

# The choosers of Insert from Library and Edit Options ask the `configure`
# query for a library part at every choice. ISO 4762 has 4800 rows, ISO
# 10642 726: the answer may take as many times longer (7), never as many
# times each value tried (48): a bound between, against the other's in the
# same process.
file(WRITE "${WORK}/configure.json" "[
  {\"expect\": {\"query\": {\"query\": \"configure\", \"library\": {${part}, \"component\": \"iso10642\"},
                           \"values\": {\"Material\": \"Stainless steel A4\"}}, \"result\": {\"row\": \"M5x16 A4\"}}},
  {\"expect\": {\"query\": {\"query\": \"configure\", \"library\": {${part}, \"component\": \"iso4762\"},
                           \"values\": {\"Material\": \"Stainless steel A2-70\"}}, \"result\": {\"row\": \"M5x16 A2-70\"}}}
]")
done("the materials")
cli(ok run "${WORK}/configure.json" --timings)
string(REGEX MATCHALL "Timing steps\\[[0-9]+\\] [^\n]*: [0-9]+\\.[0-9]+ ms" steps "${out}")
list(LENGTH steps step_count)
if(NOT step_count EQUAL 2)
  message(FATAL_ERROR "configure.json logged ${step_count} step times, not 2:\n${out}")
endif()
set(times "")
foreach(step IN LISTS steps)
  string(REGEX REPLACE ".*: ([0-9]+)\\.[0-9]+ ms$" "\\1" ms "${step}")
  list(APPEND times ${ms})
endforeach()
list(GET times 0 small)
list(GET times 1 large)
# "measured: " takes the line into the check's log, passed or not
# (measured_lines in the check script).
message(STATUS "measured: the choosers' answer for ISO 10642's 726 rows ${small} ms, for ISO 4762's 4800 rows ${large} ms")
math(EXPR most "(${small} + 1) * 20")
if(large GREATER most)
  message(FATAL_ERROR "the choosers' answer for ISO 4762 took ${large} ms, over 20 times ISO 10642's ${small} ms")
endif()
# The ratio passes when both are slow, so a fixed limit too (mitcad#6366).
# A dialog that opens within half a second does not feel like a wait. A
# cluster node full of other tests runs a single-threaded one up to three
# times as slow as an idle one (docs/development.md, the timing alarm), so
# 3 x 500 ms; the bundle check of 23.12.2026 took 352 ms.
include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")
test_time_scale_limit(limit_ms 1500 limit_text UNIT " ms")
if(large GREATER limit_ms)
  message(FATAL_ERROR "the choosers' answer for ISO 4762 took ${large} ms, over its limit of ${limit_text}")
endif()

# The reported case (mitcad#3195, GitHub mitcad/Mitcad#933): the 1/4-20
# UNC hex cap screw of 2 in seated by its mount frame `seat` in a plate's
# hole of 0.281 in (7.1374 mm, the normal clearance), its head on the
# plate's top (z 10); the washer's and the nut's frames on the hole's other
# end, the nut one washer thickness (0.065 in, 1.651 mm) further. Each a
# rigid joint to the hole, on its axis (20, 20); the centres of mass: the
# screw's from its head, shank and chamfers, the washer's and the nut's
# their middles.
file(WRITE "${WORK}/inch-mounts.json" "[
  {\"cmd\": \"create_component\", \"name\": \"Plate\"},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"box\", \"plane\": \"xy\", \"corner\": [0, 0], \"length\": 40, \"width\": 40,
   \"height\": 10, \"operation\": \"new_body\"}},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"cylinder\", \"plane\": \"xy\", \"center\": [20, 20], \"diameter\": 7.1374,
   \"height\": 10, \"operation\": \"cut\", \"participants\": [\"F1.b0\"]}},
  {\"cmd\": \"activate_component\", \"component\": \"Root\"},
  {\"cmd\": \"insert_component\", \"name\": \"Bolt\",
   \"library\": {${part}, \"component\": \"inch-hex-cap-screw\", \"config\": \"1/4-20 UNC x 2 in\"},
   \"mount\": {\"frame\": \"seat\", \"at\": {\"occurrence\": \"Plate:1\", \"geometry\": {\"body\": \"F1.b0\", \"face\": \"F2:side0\"},
                                       \"toward\": [0, 0, 1]}}},
  {\"cmd\": \"insert_component\", \"name\": \"Washer\",
   \"library\": {${part}, \"component\": \"inch-plain-washer\", \"config\": \"1/4 Narrow\"},
   \"mount\": {\"frame\": \"seat\", \"at\": {\"occurrence\": \"Plate:1\", \"geometry\": {\"body\": \"F1.b0\", \"face\": \"F2:side0\"},
                                       \"toward\": [0, 0, -1]}}},
  {\"cmd\": \"insert_component\", \"name\": \"Nut\",
   \"library\": {${part}, \"component\": \"inch-hex-nut\", \"config\": \"1/4-20 UNC\"},
   \"mount\": {\"frame\": \"seat\", \"at\": {\"occurrence\": \"Plate:1\", \"geometry\": {\"body\": \"F1.b0\", \"face\": \"F2:side0\"},
                                       \"toward\": [0, 0, -1]}, \"offset\": 1.651}},
  {\"expect\": {\"bodies\": 4}},
  {\"expect\": {\"occurrence\": \"Bolt:1\", \"body\": \"ASME B18.2.1 hex cap screw 1/4-20 UNC x 2 in\",
               \"center\": [20, 20, -9.6996912], \"tolerance\": 1e-3}},
  {\"expect\": {\"occurrence\": \"Washer:1\", \"body\": \"ASME B18.22.1 type A plain washer 1/4 Narrow\",
               \"center\": [20, 20, -0.8255], \"tolerance\": 1e-3}},
  {\"expect\": {\"occurrence\": \"Nut:1\", \"body\": \"ASME B18.2.2 hex nut 1/4-20 UNC\",
               \"center\": [20, 20, -4.429125], \"tolerance\": 1e-3}},
  {\"expect\": {\"query\": {\"query\": \"joints\"}, \"result\": {\"joints\": [{\"kind\": \"rigid\", \"solved\": true},
               {\"kind\": \"rigid\", \"solved\": true}, {\"kind\": \"rigid\", \"solved\": true}]}}}
]")
cli(ok run "${WORK}/inch-mounts.json" --save "${WORK}/inch-mounts.mitcad")

# The reported case (mitcad#6003): a cup point set screw M3x4 seated by its
# frame `seat` (on its axis at the socket's end) in a Pulley's set screw
# hole, the hub's tap drill M3 radial along x (the pulley's angle 0) in the
# hub's middle: the hub from z 9 (1 mm flange, 7 mm toothed width, 1 mm
# flange) to 16, so the hole's axis at y 0, z 12.5. The screw goes in from
# the hub's outside (toward +x), its axis on the hole's: its box 3 mm
# across about y 0 and z 12.5, a rigid joint.
file(WRITE "${WORK}/set-screw-mount.json" "[
  {\"cmd\": \"create_component\", \"name\": \"Pulley\"},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"pulley\", \"kind\": \"toothed\", \"profile\": \"gt2_2mm\",
   \"plane\": \"xy\", \"center\": [0, 0], \"angle\": 0, \"teeth\": 20, \"belt_width\": 6, \"clearance\": 1,
   \"flanges\": {\"sides\": \"both\", \"diameter\": 18, \"thickness\": 1}, \"hub\": {\"diameter\": 16, \"length\": 7},
   \"bore\": {\"type\": \"plain\", \"diameter\": 5},
   \"set_screws\": {\"count\": 1, \"thread\": {\"designation\": \"M3x0.5\"}}, \"operation\": \"new_body\"}},
  {\"cmd\": \"activate_component\", \"component\": \"Root\"},
  {\"cmd\": \"insert_component\", \"name\": \"Set screw\",
   \"library\": {${part}, \"component\": \"iso4029\", \"config\": \"M3x4\"},
   \"mount\": {\"frame\": \"seat\", \"at\": {\"occurrence\": \"Pulley:1\",
                                       \"geometry\": {\"body\": \"F1.b0\", \"face\": \"F1:set_screw(1)\"},
                                       \"toward\": [1, 0, 0]}}},
  {\"expect\": {\"bodies\": 2}},
  {\"expect\": {\"occurrence\": \"Set screw:1\", \"body\": \"ISO 4029 M3x4\",
               \"min\": [null, -1.5, 11], \"max\": [null, 1.5, 14], \"tolerance\": 1e-3}},
  {\"expect\": {\"query\": {\"query\": \"joints\"}, \"result\": {\"joints\": [{\"kind\": \"rigid\", \"solved\": true}]}}}
]")
cli(ok run "${WORK}/set-screw-mount.json" --save "${WORK}/set-screw-mount.mitcad")

# The blind rivet nuts (mitcad#4346): the flat head M5 for walls 0.5 to 3
# mm seated by its frame `seat` in a 2 mm sheet's 7 mm mounting hole (the
# Hole's Rivet Nut M5), its head on the sheet's top; an ISO 4762 M5x16
# screw in the same hole, its head on the rivet nut's (1 mm higher). The
# rivet nut's volume: the head (10 x 1), the body (7 x 11.5) less the
# bore (the M5 thread's minor diameter 4.134 through 12.5, mitcad#6716).
file(WRITE "${WORK}/rivet-nut-mounts.json" "[
  {\"cmd\": \"create_component\", \"name\": \"Sheet\"},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"box\", \"plane\": \"xy\", \"corner\": [0, 0], \"length\": 40, \"width\": 40,
   \"height\": 2, \"operation\": \"new_body\"}},
  {\"cmd\": \"add_feature\", \"def\": {\"type\": \"cylinder\", \"plane\": \"xy\", \"center\": [20, 20], \"diameter\": 7,
   \"height\": 2, \"operation\": \"cut\", \"participants\": [\"F1.b0\"]}},
  {\"cmd\": \"activate_component\", \"component\": \"Root\"},
  {\"cmd\": \"insert_component\", \"name\": \"Rivet nut\",
   \"library\": {${part}, \"component\": \"rivet-nut-flat\", \"config\": \"M5 0.5-3 Steel\"},
   \"mount\": {\"frame\": \"seat\", \"at\": {\"occurrence\": \"Sheet:1\", \"geometry\": {\"body\": \"F1.b0\", \"face\": \"F2:side0\"},
                                       \"toward\": [0, 0, 1]}}},
  {\"cmd\": \"insert_component\", \"name\": \"Screw\",
   \"library\": {${part}, \"component\": \"iso4762\", \"config\": \"M5x16\"},
   \"mount\": {\"frame\": \"seat\", \"at\": {\"occurrence\": \"Sheet:1\", \"geometry\": {\"body\": \"F1.b0\", \"face\": \"F2:side0\"},
                                       \"toward\": [0, 0, 1]}, \"offset\": 1}},
  {\"expect\": {\"bodies\": 3}},
  {\"expect\": {\"body\": \"Blind rivet nut M5 flat head, grip 0.5-3 mm, Steel\", \"volume\": 353.33349277,
               \"tolerance\": 1e-4}},
  {\"expect\": {\"query\": {\"query\": \"joints\"}, \"result\": {\"joints\": [{\"kind\": \"rigid\", \"solved\": true},
               {\"kind\": \"rigid\", \"solved\": true}]}}}
]")
cli(ok run "${WORK}/rivet-nut-mounts.json" --save "${WORK}/rivet-nut-mounts.mitcad")
done("the choosers and the mounted fasteners")

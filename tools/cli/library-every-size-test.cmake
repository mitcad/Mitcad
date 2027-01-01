# SPDX-License-Identifier: MIT
# The fastener library of every size (mitcad#900) through mitcad-cli:
# mitcad-parts made by the generator (tools/libraries) in a folder of the
# build tree and recorded as v1.0.0, M1.6 to M24, checked and fetched from
# its folder into a cache, its sizes, searches and groups; the smallest and
# largest rows inserted, with the inch hex cap screws, hex nuts and plain
# washers (mitcad#3195): the 1/4-20 UNC screw of 2 in (50.8 mm) and its nut
# and washer seated in a plate's hole by their mount frames, a set screw in
# a pulley's hole (mitcad#6003), and a blind rivet nut M5 (mitcad#4346) with
# its screw in a sheet's mounting hole. The strength classes' materials
# (mitcad#6242), an M6x20 of stainless steel 18-8 with its article and the
# inch fasteners' materials (mitcad#6333), the option choosers' answer for
# ISO 4762's 4800 rows and its time (mitcad#6366). Nothing goes over the
# network. A library's versions and updates are library-test.cmake's.
#
# The library, its cache and the saved designs go to the folder the test
# runner made for this test alone (TMPDIR, `mitcad-test-...`: on the machine
# the test runs on, removed after it), else to WORK (mitcad#7629). The
# library alone goes to the archive MADE at the end, for
# library-every-size-threads-test.py (mitcad#7715).
#
# cmake -DCLI=<mitcad-cli> -DPYTHON=<python3> -DGENERATOR=<make-fastener-library.py>
#       -DWORK=<folder> -DMADE=<archive> -P library-every-size-test.cmake

foreach(var CLI PYTHON GENERATOR WORK MADE)
  if(NOT DEFINED ${var})
    message(FATAL_ERROR "library-every-size-test.cmake needs -D${var}=...")
  endif()
endforeach()

# A check node reaches the build folder over the network, where the test at
# times waited 10 s and more for the designs that the generator saves and
# opens again, on top of 36 s of processor time (mitcad#7629).
if(DEFINED ENV{TMPDIR})
  file(TO_CMAKE_PATH "$ENV{TMPDIR}" own)
  string(REGEX REPLACE "/+$" "" own "${own}")
  if(own MATCHES "/mitcad-test-[^/]*$" AND IS_DIRECTORY "${own}")
    set(WORK "${own}/library-every-size")
  endif()
endif()

set(ENV{MITCAD_LIBRARIES_DIR} "${WORK}/cache")
set(ENV{GIT_CONFIG_NOSYSTEM} 1)
set(ENV{GIT_CONFIG_GLOBAL} "${WORK}/gitconfig")
# No part numbers of the machine's user in the parts lists (mitcad#6168).
set(ENV{MITCAD_PRINT_LIBRARY_DIR} "${WORK}/print-library")

function(cli expect)
  execute_process(COMMAND "${CLI}" ${ARGN} RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
  if(expect STREQUAL "ok" AND NOT status EQUAL 0)
    message(FATAL_ERROR "mitcad-cli ${ARGN} failed (${status}):\n${out}${err}")
  elseif(expect STREQUAL "fail" AND NOT status EQUAL 1)
    message(FATAL_ERROR "mitcad-cli ${ARGN} should fail with 1 (${status}):\n${out}${err}")
  endif()
  set(out "${out}${err}" PARENT_SCOPE)
endfunction()

function(expect pattern what)
  if(NOT out MATCHES "${pattern}")
    message(FATAL_ERROR "${what}:\n${out}")
  endif()
endfunction()

# Where the test's time goes (mitcad#7010): the seconds since its start at
# the end of each part, in its log; `parts` has them for the check's log.
string(TIMESTAMP started "%s")
set(parts "")
function(done part)
  string(TIMESTAMP now "%s")
  math(EXPR seconds "${now} - ${started}")
  message(STATUS "${seconds} s: ${part}")
  set(parts "${parts}${part} at ${seconds} s, " PARENT_SCOPE)
endfunction()

file(REMOVE_RECURSE "${WORK}")
file(MAKE_DIRECTORY "${WORK}")
file(WRITE "${WORK}/gitconfig" "")

# Every size (mitcad#900): the five standards M1.6 to M24 made, checked
# and fetched into a cache of their own; the smallest and largest new
# rows of each standard inserted. The screws' volumes: the head, shank and
# socket less the head's top edge rounded (radius r = 0.06 dk:
# 2 pi (dk/2 - 0.2234 r) r^2 (1 - pi/4)) and the thread's tip chamfer (45
# degrees from the diameter d - 1.182532 P: the ring a cone takes off the
# shank's end); ISO 4017's hexagon less its top edges chamfered 0.06 s at
# 45 degrees (perimeter c^2 / 2 - 2 sqrt(3) c^3 / 3); the nuts' (bored at
# their threads' minor diameter d - 1.0825317547 P, mitcad#6716) and the
# washers' exact.
# Made with --strict: a thread or a head's edge that the generator had to
# leave out ends it (mitcad#7715: the tapping screws' sizes but one had none).
# A DIN-only row of each kind (mitcad#949) is named by its DIN standard:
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
execute_process(COMMAND "${PYTHON}" "${GENERATOR}" --cli "${CLI}" --out "${all}" --version 1.0.0 --no-render
                        --commit --jobs 3 --strict
                RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the generator failed with every size (${status}):\n${out}${err}")
endif()
expect("mitcad-parts 1.0.0: 27 components" "the generator's summary with every size")
done("the library of every size made")
cli(ok library check "${all}")
expect("mitcad-parts: 27 components, no errors" "the check of every size")
cli(ok library fetch "${all}")
cli(ok library show mitcad-parts --rev v1.0.0)
# Kept for the inch fasteners and the rivet nuts below, after the searches.
set(shown "${out}")
# A component of each kind with its count of rows and its default, so that the
# library carries them through; every component's are compared by
# fastener-tables-test.py.
expect("iso4762 Hexagon socket head cap screw \\(ISO 4762 / DIN 912\\): screws/iso4762.mitcad, 4800 sizes \\(default M5x16\\)"
       "the socket head screws' sizes")
# Found by their words (mitcad#6003): every word of a search in the
# component's texts.
cli(ok library search "torx M5")
foreach(id pan-head-screw countersunk-head-screw iso14579)
  expect("mitcad-parts/${id}" "the search for torx M5")
endforeach()
if(out MATCHES "iso4762|iso4029|iso7380")
  message(FATAL_ERROR "the search for torx M5 found other screws:\n${out}")
endif()
# A head type's group under General fasteners/Screws: its screw in Screws
# (its home) and in the group.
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
foreach(group "screws=General fasteners/Screws" "socket-head-screws=General fasteners/Screws/Socket head")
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
foreach(entry "iso4762=screws,socket-head-screws" "iso14579=screws,socket-head-screws")
  if(NOT homes MATCHES "(^|;)${entry};")
    message(FATAL_ERROR "the groups of ${entry}: ${homes}")
  endif()
endforeach()
# The inch fasteners (mitcad#3195): 1/4 to 3/4 in, UNC and UNF, each in
# three materials (mitcad#6333).
set(out "${shown}")
expect("inch-hex-cap-screw Hex cap screw, inch \\(ASME B18\\.2\\.1\\): screws/inch-hex-cap-screw\\.mitcad, 390 sizes \\(default 1/4-20 UNC x 1 in\\)"
       "the inch hex cap screws' sizes")
# The blind rivet nuts (mitcad#4346): M4 to M10, two grips each, steel and
# aluminum.
expect("rivet-nut-flat Blind rivet nut, flat head: rivet-nuts/rivet-nut-flat\\.mitcad, 20 sizes \\(default M5 0\\.5-3 Steel\\)"
       "the flat head rivet nuts' sizes")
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
cli(ok run "${WORK}/materials.json")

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
cli(ok run "${WORK}/inch-materials.json")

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
# How long an answer takes, not how full the machine is (W-791): of each
# step the smaller of its wall time and the processor time that the process
# used in it, all threads together, as WorkClock counts for the geometry
# tests (docs/development.md, "A full machine"). Work that keeps a processor
# busy uses no less of it than the wall clock shows, so choosers that are too
# slow are over the limit by both; only the wait for a processor falls away.
# (The answer is worked out in the process itself: it starts no other and
# sleeps nowhere, which this would not see.) Where the system gives no
# processor time, or none has passed on its clock, the wall time counts.
#
# From the log of configure.json's run: into MEASURED both times of both
# answers, into FAULT what is too slow, empty when nothing is.
function(judge_choosers log limit_ms limit_text measured fault)
  string(REGEX MATCHALL
         "Timing script steps\\[[0-9]+\\] expect configure: [0-9]+\\.[0-9]+ ms, processor (none|[0-9]+\\.[0-9]+ ms)"
         steps "${log}")
  list(LENGTH steps step_count)
  if(NOT step_count EQUAL 2)
    message(FATAL_ERROR "configure.json logged ${step_count} step times, not 2:\n${log}")
  endif()
  set(times "")
  set(texts "")
  foreach(step IN LISTS steps)
    string(REGEX MATCH ": ([0-9]+)\\.[0-9]+ ms, processor (none|[0-9]+)" found "${step}")
    set(ms "${CMAKE_MATCH_1}")
    set(processor "${CMAKE_MATCH_2}")
    if(processor STREQUAL "none")
      list(APPEND texts "${ms} ms (processor time not known)")
    else()
      list(APPEND texts "${ms} ms (processor ${processor} ms)")
      if(processor GREATER 0 AND processor LESS ms)
        set(ms "${processor}")
      endif()
    endif()
    list(APPEND times "${ms}")
  endforeach()
  list(GET times 0 small)
  list(GET times 1 large)
  list(GET texts 0 small_text)
  list(GET texts 1 large_text)
  set(${measured} "the choosers' answer for ISO 10642's 726 rows ${small_text}, for ISO 4762's 4800 rows ${large_text}"
      PARENT_SCOPE)
  set(${fault} "" PARENT_SCOPE)
  math(EXPR most "(${small} + 1) * 20")
  if(large GREATER most)
    set(${fault} "the choosers' answer for ISO 4762 took ${large_text}, over 20 times ISO 10642's ${small_text}"
        PARENT_SCOPE)
  elseif(large GREATER limit_ms)
    # The ratio passes when both are slow, so a fixed limit too (mitcad#6366).
    set(${fault} "the choosers' answer for ISO 4762 took ${large_text}, over its limit of ${limit_text}" PARENT_SCOPE)
  endif()
endfunction()

# The judgement itself, on logs made up in the form of script.rs: each the
# two answers' times and what the fault must say ("-": no fault).
foreach(case
    "286.10 ms, processor 270.00 ms|2900.40 ms, processor 750.20 ms|-"           # waited for a processor
    "896.00 ms, processor 250.00 ms|749.00 ms, processor 740.00 ms|-"
    "300.00 ms, processor 290.00 ms|1650.00 ms, processor 1620.00 ms|its limit"  # slow by its own work
    "300.00 ms, processor 900.00 ms|1650.00 ms, processor 5200.00 ms|its limit"  # the same on several threads
    "300.00 ms, processor none|1650.00 ms, processor none|its limit"
    "300.00 ms, processor 0.00 ms|1650.00 ms, processor 0.00 ms|its limit"       # a clock that stands still
    "900.00 ms, processor 40.00 ms|1000.00 ms, processor 990.00 ms|over 20 times")
  string(REPLACE "|" ";" case "${case}")
  list(GET case 0 small)
  list(GET case 1 large)
  list(GET case 2 wanted)
  judge_choosers("Timing script steps[0] expect configure: ${small}\nTiming script steps[1] expect configure: ${large}\n"
                 1500 "1500 ms" measured fault)
  if((wanted STREQUAL "-" AND NOT fault STREQUAL "") OR (NOT wanted STREQUAL "-" AND NOT fault MATCHES "${wanted}"))
    message(FATAL_ERROR "the choosers' times ${small} and ${large} were judged \"${fault}\", expected: ${wanted}")
  endif()
endforeach()

# Each step's wall and processor time are logged with MITCAD_LOG_TIMING.
set(log_timing "$ENV{MITCAD_LOG_TIMING}")
set(ENV{MITCAD_LOG_TIMING} 1)
cli(ok run "${WORK}/configure.json")
set(ENV{MITCAD_LOG_TIMING} "${log_timing}")
# A dialog that opens within half a second does not feel like a wait. The
# processor time grows too where a node is full of other tests, up to three
# times an idle one's (docs/development.md, "A full machine"), so 3 x 500 ms;
# the bundle check of 23.12.2026 took 352 ms.
include("${CMAKE_CURRENT_LIST_DIR}/test-time-scale.cmake")
test_time_scale_limit(limit_ms 1500 limit_text UNIT " ms")
judge_choosers("${out}" ${limit_ms} "${limit_text}" measured fault)
# "measured: " takes the line into the check's log, passed or not
# (measured_lines in the check script).
message(STATUS "measured: ${measured}")
if(NOT fault STREQUAL "")
  message(FATAL_ERROR "${fault}")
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
cli(ok run "${WORK}/inch-mounts.json")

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
cli(ok run "${WORK}/set-screw-mount.json")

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
cli(ok run "${WORK}/rivet-nut-mounts.json")
done("the choosers and the mounted fasteners")
execute_process(COMMAND "${CMAKE_COMMAND}" -E tar cf "${MADE}" mitcad-parts WORKING_DIRECTORY "${WORK}/all-sizes"
                RESULT_VARIABLE status ERROR_VARIABLE err)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the library was not put into ${MADE} (${status}):\n${err}")
endif()
# ("measured: " takes the line into the check's log, passed or not: a slow
# run's part is known after the next check has overwritten the test's log.)
message(STATUS "measured: ${parts}in ${WORK}")

# SPDX-License-Identifier: MIT
cmake_minimum_required(VERSION 3.24)
# A measured propeller modelled (mitcad#6074): the script modelled.json of
# the private folder that MITCAD_PROPELLER_DATA names lofts one of the
# propellers of Deters, Ananda and Selig (AIAA 2014-2151, 2014) from its
# measured chord, twist and section, has MitCad find its blades on the
# bodies, and holds thrust, power and efficiency, standing and in flight,
# to the wind tunnel's. The measurements are not in the repository.
# Skipped without the folder.
#
# cmake -DCLI=<mitcad-cli> -P propeller-measured-test.cmake

if(NOT DEFINED CLI)
  message(FATAL_ERROR "propeller-measured-test.cmake needs -DCLI=...")
endif()
file(TO_CMAKE_PATH "$ENV{MITCAD_PROPELLER_DATA}" folder)
if(folder STREQUAL "" OR NOT EXISTS "${folder}/modelled.json")
  message("propeller measured: skipped (MITCAD_PROPELLER_DATA has no modelled.json)")
  return()
endif()
execute_process(COMMAND "${CLI}" run "${folder}/modelled.json" RESULT_VARIABLE status)
if(NOT status EQUAL 0)
  message(FATAL_ERROR "the modelled propeller is off its measurement (exit status ${status})")
endif()

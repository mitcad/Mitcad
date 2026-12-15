# SPDX-License-Identifier: MIT
# Where the round trip of the emboss patterned across a revolved body's seam
# spends its time (mitcad#4915): cli.script_round_trip.circular_pattern_emboss_across_seam
# (script-round-trip-tests.cmake) builds the design twice, and its circular
# pattern's glued join of the copies (mitcad#3815) took 35 to 43 s a build.
# It runs with the model's feature times (MITCAD_LOG_TIMING: `Timing
# evaluate <feature>: <ms> ms`) and the booleans' trace (MITCAD_BOOLEAN_TRACE:
# a `boolean-trace: glued-join total=… glued=… overlaps=… volumes=…
# same_surfaces=…` line per glued join, with each phase's seconds) on, so
# that every check's log of it says which feature and which phase of the
# join take the time. Neither changes a result; the round trip compares
# features, parameters, bodies and face names, not standard error.
if(TEST cli.script_round_trip.circular_pattern_emboss_across_seam)
  set_property(TEST cli.script_round_trip.circular_pattern_emboss_across_seam APPEND PROPERTY
    ENVIRONMENT "MITCAD_LOG_TIMING=1" "MITCAD_BOOLEAN_TRACE=1")
endif()

# SPDX-License-Identifier: MIT
# Reads the logs of OCCT's cases with OCCT's own _check_log and prints each
# one's status, for draw_cases.py's `occt`. MITCAD_DRAW_LOGS names a file with
# a line per case: group, grid, case and log, separated by tabs.
proc mitcad_draw_judge {} {
  global env
  set listed [open $env(MITCAD_DRAW_LOGS)]
  fconfigure $listed -encoding utf-8
  while {[gets $listed line] >= 0} {
    lassign [split $line "\t"] group grid casename log
    set file [open $log]
    fconfigure $file -encoding utf-8
    set text [read $file]
    close $file
    _check_log $env(MITCAD_DRAW_TESTS) $group $grid $casename 0 $text summary
    # "CASE <group> <grid> <case>: <status> (<why>)"
    set status [string range $summary [string length "CASE $group $grid $casename: "] end]
    puts "JUDGED\t$group/$grid/$casename\t[string trim [regsub -all {\s+} $status { }]]"
  }
  close $listed
}
if {[catch {mitcad_draw_judge} mitcad_draw_message]} {
  puts "Tcl error: $mitcad_draw_message"
  flush stdout
  exit 1
}
flush stdout
exit 0

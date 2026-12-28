# SPDX-License-Identifier: MIT
# Runs the script MITCAD_DRAW_SCRIPT names, at the global level, for
# draw_cases.py's `shared`, and prints how it ended: "DRAW CASE ENDED
# <status>", 1 after a Tcl error, else what the script gave `exit`, or 0.
# DRAWEXE's own exit status says nothing: whatever `exit` is given, the
# interpreter's destructor ends the process with 0 (Draw_Interpretor.cxx).
fconfigure stdout -buffering line
rename exit mitcad_draw_exit
proc exit {{status 0}} {
  # On a line of its own, also after a `puts -nonewline`.
  puts "\nDRAW CASE ENDED $status"
  flush stdout
  mitcad_draw_exit $status
}
if {[catch {source -encoding utf-8 $env(MITCAD_DRAW_SCRIPT)} mitcad_draw_message mitcad_draw_options]} {
  if {[dict get $mitcad_draw_options -code] == 1} {
    puts "Tcl error: $mitcad_draw_message"
    puts [dict get $mitcad_draw_options -errorinfo]
    exit 1
  }
}
exit 0

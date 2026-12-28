# SPDX-License-Identifier: MIT
# geometry.draw_runs: DRAWEXE makes a box, rounds one of its edges and checks
# the shape. draw_cases.py reads the RESULT lines.
puts "RESULT batch [batch]"
pload MODELING
box b 10 10 10
explode b e
blend r b 2 b_1
puts "RESULT valid [string match {*seems to be valid*} [checkshape r]]"
puts "RESULT faces [llength [explode r f]]"
regexp {Mass\s*:\s*([-+0-9.eE]+)} [vprops r] line volume
puts "RESULT volume $volume"
# The OCCT it runs on, from the libraries this process has loaded.
set kernel ""
set maps [open /proc/self/maps]
while {[gets $maps line] >= 0} {
  if {[regexp {\s(/.*/libTKernel\.so\S*)$} $line all kernel]} { break }
}
close $maps
puts "RESULT kernel $kernel"
flush stdout
exit 0

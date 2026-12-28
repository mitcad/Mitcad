# SPDX-License-Identifier: MIT
# The rounded cube has seven faces, not the six asked for here: fails.
pload MODELING
box b 10 10 10
explode b e
blend r b 2 b_1
set faces [llength [explode r f]]
puts "RESULT faces $faces"
if {$faces != 6} { error "$faces faces, not 6" }

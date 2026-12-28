# SPDX-License-Identifier: MIT
# A cube of 10 with one edge rounded by 2: passes.
pload MODELING
box b 10 10 10
explode b e
blend r b 2 b_1
puts "RESULT valid [string match {*seems to be valid*} [checkshape r]]"
puts "RESULT faces [llength [explode r f]]"
regexp {Mass\s*:\s*([-+0-9.eE]+)} [vprops r] line volume
puts "RESULT volume $volume"

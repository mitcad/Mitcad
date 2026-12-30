# SPDX-License-Identifier: MIT
# 7907-shape-and-crossings-checks-stopped-by-a-user-break (mitcad#7907): the check of a shape
# (BRepCheck_Analyzer), the check of its sub-shapes crossing each other (BOPAlgo_ArgumentAnalyzer)
# and the distance of two curves, each stopped 0.5 s after it began by a user break of its
# progress range, on one thread and on all: every stopped-soon (within 3 s of the break) is 1.
# Shape: plane faces with a comb of 1500 slim teeth along the diagonal, whose box of every long
# edge meets those of all the others, 4.5 million pairs. Crossings: 2048 free-form faces, each
# crossed with itself (one took 0.03 s), and one comb, whose millions of pairs are chosen and
# sorted first. Distance: two curves with 1500 corners, over 2 million pairs of pieces.
# mitcadcheckbreak is port patch 7907's DRAW command (without the patch: no such command).
pload MODELING
proc comb {name teeth z} {
  set c [expr {sqrt(0.5)}]
  set pitch 0.05
  set at {}
  for {set k 0} {$k < $teeth} {incr k} {
    set s [expr {$k * $pitch}]
    set m [expr {$s + 0.5 * $pitch}]
    lappend at $s 0.0 $s 200.0 $m 200.0 $m 0.0
  }
  set s [expr {$teeth * $pitch}]
  lappend at $s 0.0 $s -1.0 0.0 -1.0
  set args [list ${name}w]
  foreach {s t} $at {
    lappend args [expr {$c * ($s + $t)}] [expr {$c * ($t - $s)}] $z
  }
  lappend args 0 0 $z
  uplevel #0 [list polyline {*}$args]
  uplevel #0 [list mkplane $name ${name}w]
}
proc knots {degree poles} {
  set spans [expr {$poles - $degree}]
  set out [list $degree [expr {$spans + 1}]]
  for {set k 0} {$k <= $spans} {incr k} {
    lappend out $k [expr {$k == 0 || $k == $spans ? $degree + 1 : 1}]
  }
  return $out
}
# A free-form face of 100 x 100 in waves of 10; `layers` 2: it runs back over itself, the
# second layer 0.003 above and below the first in waves of 10.
proc waves {name n layers} {
  set nu [expr {$n * $layers}]
  set args [list $name {*}[knots 3 $nu] {*}[knots 3 $n]]
  for {set j 0} {$j < $n} {incr j} {
    for {set i 0} {$i < $nu} {incr i} {
      set back [expr {$i >= $n}]
      set x [expr {100.0 * ($back ? $nu - 1 - $i : $i) / ($n - 1)}]
      set y [expr {100.0 * $j / ($n - 1)}]
      set z [expr {2.0 * sin($x * 0.62831853) * sin($y * 0.62831853)}]
      if {$back} { set z [expr {$z + 0.003 * sin($x * 0.62831853 + 0.3)}] }
      lappend args $x $y $z 1
    }
  }
  uplevel #0 [list bsplinesurf {*}$args]
  uplevel #0 [list mkface $name $name]
}
# `doublings` times: the shape and itself moved, together.
proc pile {name shape doublings} {
  uplevel #0 [list copy $shape $name]
  set step 10.0
  for {set k 0} {$k < $doublings} {incr k} {
    uplevel #0 [list copy $name ${name}_up]
    uplevel #0 [list ttranslate ${name}_up 0 0 $step]
    uplevel #0 [list compound $name ${name}_up ${name}_two]
    uplevel #0 [list copy ${name}_two $name]
    set step [expr {2.0 * $step}]
  }
}
# A polyline of `poles` points as one curve with a corner at each.
proc corners {name poles y} {
  set args [list $name {*}[knots 1 $poles]]
  for {set i 0} {$i < $poles} {incr i} {
    lappend args [expr {0.5 * $i}] [expr {$y + sin(0.9 * $i)}] [expr {cos(0.7 * $i)}] 1
  }
  uplevel #0 [list bsplinecurve {*}$args]
  uplevel #0 [list mkedge $name $name]
}
proc stopped {what args} {
  foreach parallel {0 1} {
    brunparallel $parallel
    if {[info commands mitcadcheckbreak] eq ""} {
      puts "RESULT $what-parallel-$parallel stopped-soon 0"
      continue
    }
    set out [uplevel #0 [list mitcadcheckbreak 0.5 {*}$args]]
    set took -1
    regexp {check ([0-9.e+-]+) s} $out -> took
    puts "NOTE $what parallel-$parallel: $out"
    puts "RESULT $what-parallel-$parallel stopped-soon [expr {[string match *stopped* $out] && $took >= 0.5 && $took < 3.5 ? 1 : 0}]"
  }
}
comb c 1500 0.0
pile all c 3
stopped shape-one-face shape c
stopped shape-eight-faces shape all
waves f 60 1
pile many f 11
stopped crossings-many-faces crossings many
stopped crossings-one-comb crossings c
corners a 1500 0.0
corners b 1500 6.0
stopped distance distance a b
# Not stopped: what a check without a progress range finds.
comb small 20 0.0
puts "RESULT small checkshape [string match {*seems to be valid*} [checkshape small]]"
if {[info commands mitcadcheckbreak] ne ""} {
  puts "RESULT small shape [lindex [mitcadcheckbreak -1 shape small] end]"
  puts "RESULT small crossings [lindex [mitcadcheckbreak -1 crossings small] end]"
}

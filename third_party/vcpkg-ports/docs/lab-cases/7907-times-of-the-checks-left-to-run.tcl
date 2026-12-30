# SPDX-License-Identifier: MIT
# 7907-times-of-the-checks-left-to-run (mitcad#7907): how long the checks take that nobody
# stops: what a cancel left computing before the patch. Each is given 10 s ("stopped" at 10 s:
# it takes longer). RESULT asks-in-time: no second passes between two questions for the break.
# fold: one face that runs back over itself 0.003 apart and crosses itself along some twenty
# lines, the search inside one face (IntPatch_PrmPrmIntersection over one surface).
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
proc timed {what args} {
  if {[info commands mitcadcheckbreak] eq ""} {
    puts "RESULT $what asks-in-time 0"
    return
  }
  set out [uplevel #0 [list mitcadcheckbreak 10 {*}$args]]
  set gap -1
  regexp {two questions ([0-9.e+-]+) s} $out -> gap
  puts "NOTE $what: $out"
  puts "RESULT $what asks-in-time [expr {$gap >= 0 && $gap < 1.0 ? 1 : 0}]"
}
brunparallel 1
comb c 1500 0.0
timed shape shape c
waves f 60 1
pile many f 11
timed crossings crossings many
waves fold 60 2
timed fold crossings fold
corners a 1500 0.0
corners b 1500 6.0
timed distance distance a b

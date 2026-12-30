# SPDX-License-Identifier: MIT
# 7902-part-turn-that-ends-in-a-tip (mitcad#7902): a section that ends on the axis in a tip
# (an ellipse over a cone, a cone, a ball), turned by 360, 90 and 270 degrees, one face moved
# with sharp joins.
#   <tip>-tip-0.5, -bottom-1.0, -below-0.2: expected valid 1, five faces, one shell, one
#     degenerated edge as long as the turn, the turn's share of the whole turn's volume.
#   <tip>-first-<d>, -last-<d>: a flat end moved by 0.2 out and in: valid 1 with the volume
#     expected (the slab beside the end, integrated), or none: moved out, the axis may lie
#     inside the body, and the pole inside the face.
#   loose: a vertex with a tolerance over 0.001 mm, expected 0. (A piece of a section missing
#     at the pole was once hidden in a vertex 0.1 mm wide, and the body still passed the check.)
pload MODELING
proc D {args} { uplevel #0 $args }
set mypi [expr {acos(-1.)}]
proc body {tip turn} {
  set r [expr {$tip eq "ball" ? sqrt(200.) : 15.}]
  set b [expr {$tip eq "ellipse" ? 25. : $r}]
  switch $tip {
    ellipse { D ellipse sc 0 0 0 0 -1 0 1 0 0 15 10; D mkedge se sc 0 pi/2 }
    ball { D circle sc 0 0 -5 0 -1 0 1 0 0 15; D mkedge se sc [expr {asin(1. / 3.)}] [expr {acos(-1.) / 2.}] }
    cone { D polyline se $r 0 0 0 0 10 }
  }
  D polyline sr 0 0 10 0 0 -10 $b 0 -10 $r 0 0
  D wire sw se sr
  D mkplane sp sw
  D revol s sp 0 0 0 0 0 1 $turn
}
# The section's radius at the height z.
proc radius {tip z} {
  if {$z < 0.} { return [expr {$tip eq "ellipse" ? 15. - $z : $tip eq "ball" ? sqrt(200.) : 15.}] }
  switch $tip {
    ellipse { return [expr {15. * sqrt(max(0., 1. - $z * $z / 100.))}] }
    ball { return [expr {sqrt(max(0., 225. - ($z + 5.) * ($z + 5.)))}] }
    cone { return [expr {15. - 1.5 * $z}] }
  }
}
# What a flat end moved by d takes in: the part of the whole turn within d of the end's half
# plane, on its side of the axis.
proc slab {tip d} {
  global mypi
  set sum 0.
  foreach {from to} {-10. 0. 0. 10.} {
    set n 4000
    for {set i 0} {$i < $n} {incr i} {
      # (closer together towards the tip, where the radius falls steeply)
      set a [expr {double($i) / $n}]
      set b [expr {double($i + 1) / $n}]
      set za [expr {$to - ($to - $from) * (1. - $a) * (1. - $a)}]
      set zb [expr {$to - ($to - $from) * (1. - $b) * (1. - $b)}]
      set r [radius $tip [expr {0.5 * ($za + $zb)}]]
      set area [expr {$r > $d ? 0.5 * ($d * sqrt($r * $r - $d * $d) + $r * $r * asin($d / $r)) : 0.25 * $mypi * $r * $r}]
      set sum [expr {$sum + $area * ($zb - $za)}]
    }
  }
  return $sum
}
proc face_of {which turn} {
  foreach f [D explode s f] {
    lassign [D bounding $f] x1 y1 z1 x2 y2 z2
    if {$z1 > -1} { set is tip } elseif {$z2 < -9} { set is bottom } elseif {$z2 < 1} { set is below } else {
      # (the turn starts on the half plane y = 0, x > 0)
      set is [expr {$y2 - $y1 < 0.1 && $x2 > 1. ? "first" : "last"}]
    }
    if {$is eq $which} { return $f }
  }
  return ""
}
proc valid {s} { return [string match {*seems to be valid*} [D checkshape $s]] }
proc loose {s} {
  if {![regexp {Vertex\s*:\s*Min\s*\S+\s*Max\s*(\S+)} [D maxtolerance $s] all most]} { return - }
  return [expr {$most > 1e-3}]
}
proc move {f d} {
  D offsetparameter 1e-7 p i
  D offsetload s 0
  D offsetonface $f $d
  D unset -nocomplain r
  catch {D offsetperform r} said
  return $said
}
foreach tip {ellipse cone ball} {
  foreach {which d} {tip 0.5 bottom 1.0 below 0.2} {
    set whole -
    foreach turn {360 90 270} {
      set n $tip-$which-$d-$turn
      body $tip $turn
      set f [face_of $which $turn]
      if {$f eq ""} { puts "RESULT $n no such face"; continue }
      set said [move $f $d]
      if {![D isdraw r]} { puts "RESULT $n none"; puts "why [string trim $said]"; continue }
      set v [lindex [D vprops r 1e-7] 2]
      if {$turn == 360} { set whole $v }
      set want [expr {$whole eq "-" ? "-" : [format %.4f [expr {$whole * $turn / 360.}]]}]
      puts "RESULT $n valid [valid r] loose [loose r] faces [llength [D explode r f]] shells [llength [D explode r sh]] volume [format %.4f $v] expected $want"
    }
  }
  body $tip 360
  set whole [lindex [D vprops s 1e-7] 2]
  set slab [slab $tip 0.2]
  foreach turn {90 270} {
    foreach which {first last} {
      foreach d {0.2 -0.2} {
        set n $tip-$which-$d-$turn
        body $tip $turn
        set f [face_of $which $turn]
        if {$f eq ""} { puts "RESULT $n no such face"; continue }
        set said [move $f $d]
        if {![D isdraw r]} { puts "RESULT $n none"; puts "why [string trim $said]"; continue }
        set want [expr {$whole * $turn / 360. + ($d > 0 ? $slab : -$slab)}]
        puts "RESULT $n valid [valid r] loose [loose r] faces [llength [D explode r f]] volume [format %.3f [lindex [D vprops r 1e-7] 2]] expected [format %.3f $want]"
      }
    }
  }
}
exit

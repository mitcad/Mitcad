# SPDX-License-Identifier: MIT
# DRAW helpers for the bodies an import writes with MITCAD_IMPORT_DUMP (with
# MITCAD_IMPORT_TRACE): an item's operation run again on the file's own state before it,
# and its faces measured against the file's state after it (mitcad#4865, mitcad#4933,
# mitcad#5047; core/import/docs/f3d-history.md). The files are
# `<number>-<item>.<which>.<n>.bin` (`which`: state-before, state-after, replay-before,
# replay-after, taken). Run in DRAWEXE with the port's chain (the OCCT lab's `draw`), e.g.:
#
#   source <checkout>/tools/import-dump/draw-helpers.tcl
#   set dir <the dump folder>
#   set n [pick_body sb $dir 38-Fillet11 state-before {{x y z} ...}]  ;# edge middles
#   D binrestore $dir/38-Fillet11.state-after.$n.bin sa
#   edge_at e0 sb x y z
#   D mitcadblend f sb <radius> e0
#   faces_in f f sa sb x0 y0 z0 x1 y1 z1   ;# f's faces in the box against sa
pload MODELING
proc D {args} { uplevel #0 $args }

# The edge of `body` whose middle (box centre) lies nearest (x y z); its name in `out`;
# returns the distance.
proc edge_at {out body x y z} {
  set best ""
  set bd 1e100
  foreach e [D explode $body e] {
    lassign [D bounding $e] x0 y0 z0 x1 y1 z1
    set d [expr {hypot(hypot(($x0 + $x1) / 2.0 - $x, ($y0 + $y1) / 2.0 - $y), ($z0 + $z1) / 2.0 - $z)}]
    if {$d < $bd} { set bd $d; set best $e }
  }
  D copy $best $out
  return $bd
}

proc dist {a b} {
  D dset _dd_val 1e100
  D distmini _dd $a $b
  return [D dval _dd_val]
}

proc kind_of {f} {
  if {[catch {D mksurface _ks $f}]} { return ? }
  set k ?
  set txt [D dump _ks]
  regexp {(Plane|[A-Za-z]+Surface)} $txt -> k
  if {$k eq "RectangularTrimmedSurface" || $k eq "OffsetSurface"} {
    regexp {basis[^\n]*\n[^A-Za-z]*([A-Za-z]+Surface|Plane)} $txt -> k2
    if {[info exists k2]} { set k "$k/$k2" }
  }
  return $k
}

proc area_of {f} {
  regexp {Mass\s*:\s*([-+0-9.eE]+)} [D sprops $f] -> a
  return [expr {abs($a)}]
}

# Samples face f on an n x n grid of its parameter box, keeps the points on the face
# (within 1e-6), returns {max mean count px py pz} of their distances to `shape`.
proc face_dev {f shape {n 9}} {
  D mksurface _fs $f
  lassign [D xbounds $f] u0 u1 v0 v1
  set mx 0.0
  set sum 0.0
  set cnt 0
  set at {0 0 0}
  for {set i 0} {$i < $n} {incr i} {
    for {set j 0} {$j < $n} {incr j} {
      set u [expr {$u0 + ($u1 - $u0) * ($i + 0.5) / $n}]
      set v [expr {$v0 + ($v1 - $v0) * ($j + 0.5) / $n}]
      D svalue _fs $u $v _px _py _pz
      set px [D dval _px]; set py [D dval _py]; set pz [D dval _pz]
      D vertex _pv $px $py $pz
      if {[dist _pv $f] > 1e-6} { continue }
      set d [dist _pv $shape]
      set sum [expr {$sum + $d}]
      incr cnt
      if {$d > $mx} { set mx $d; set at [list $px $py $pz] }
    }
  }
  set mean [expr {$cnt ? $sum / $cnt : 0.0}]
  return [list $mx $mean $cnt {*}$at]
}

proc box_meets {f x0 y0 z0 x1 y1 z1} {
  lassign [D bounding $f] a0 b0 c0 a1 b1 c1
  return [expr {$a1 >= $x0 && $a0 <= $x1 && $b1 >= $y0 && $b0 <= $y1 && $c1 >= $z0 && $c0 <= $z1}]
}

# Faces of `shape` meeting the box: kind, area, box, max/mean distance to `other`
# (sampled), and to `before` (0: an old face left as it was).
proc faces_in {tag shape other before x0 y0 z0 x1 y1 z1} {
  set k 0
  foreach f [D explode $shape f] {
    incr k
    if {![box_meets $f $x0 $y0 $z0 $x1 $y1 $z1]} { continue }
    lassign [face_dev $f $other] mx mean cnt px py pz
    lassign [face_dev $f $before 5] bmx
    set b [lmap v [D bounding $f] {format %.3f $v}]
    puts [format "FACE %s #%d %-28s area %9.4f off %.4f (mean %.4f, %d pts) at (%.3f %.3f %.3f) from-before %.4f box %s" \
      $tag $k [kind_of $f] [area_of $f] $mx $mean $cnt $px $py $pz $bmx $b]
  }
}

proc measures {tag shape} {
  if {[catch {D checkshape $shape} c]} { set c "" }
  puts "RESULT valid_$tag [expr {[string match {*seems to be valid*} $c] ? 1 : 0}]"
  regexp {Mass\s*:\s*([-+0-9.eE]+)} [D vprops $shape] -> m
  puts "RESULT volume_$tag [format %.4f $m]"
  regexp {FACE\s*:\s*([0-9]+)} [D nbshapes $shape] -> nf
  puts "RESULT faces_$tag $nf"
}

# The body of the dumped `which` bodies (item, folder) holding the edges at `mids` best;
# restored as `out`.
proc pick_body {out dir item which mids} {
  set best -1
  set bd 1e100
  for {set n 0} {[file exists $dir/$item.$which.$n.bin]} {incr n} {
    D binrestore $dir/$item.$which.$n.bin _pb
    set s 0.0
    foreach m $mids { set s [expr {$s + [edge_at _pe _pb {*}$m]}] }
    if {$s < $bd} { set bd $s; set best $n }
  }
  D binrestore $dir/$item.$which.$best.bin $out
  puts "BODY $out = $item.$which.$best (edges off by [format %.5f $bd] in all)"
  return $best
}

# The faces and edges at the vertex of `body` nearest (x y z).
proc vertex_report {tag body x y z} {
  set best ""
  set bd 1e100
  foreach v [D explode $body v] {
    lassign [D bounding $v] x0 y0 z0
    set d [expr {hypot(hypot($x0 - $x, $y0 - $y), $z0 - $z)}]
    if {$d < $bd} { set bd $d; set best $v }
  }
  lassign [D bounding $best] x0 y0 z0 x1 y1 z1
  set px [expr {($x0 + $x1) / 2}]; set py [expr {($y0 + $y1) / 2}]; set pz [expr {($z0 + $z1) / 2}]
  puts [format "VERTEX %s at (%.4f %.4f %.4f), %.4f from the point asked" $tag $px $py $pz $bd]
  foreach f [D explode $body f] {
    if {![box_meets $f [expr {$px - 1e-4}] [expr {$py - 1e-4}] [expr {$pz - 1e-4}] [expr {$px + 1e-4}] [expr {$py + 1e-4}] [expr {$pz + 1e-4}]]} { continue }
    if {[catch {dist $best $f} d] || $d > 1e-5} { continue }
    set b [lmap v [D bounding $f] {format %.3f $v}]
    puts [format "  VFACE %-28s area %9.4f box %s" [kind_of $f] [area_of $f] $b]
  }
  foreach e [D explode $body e] {
    if {![box_meets $e [expr {$px - 1e-4}] [expr {$py - 1e-4}] [expr {$pz - 1e-4}] [expr {$px + 1e-4}] [expr {$py + 1e-4}] [expr {$pz + 1e-4}]]} { continue }
    if {[catch {dist $best $e} d] || $d > 1e-5} { continue }
    set b [lmap v [D bounding $e] {format %.3f $v}]
    set ck degenerate
    set l 0
    catch {
      D mkcurve _vc $e
      regexp {(Line|Circle|Ellipse|BSplineCurve|BezierCurve|TrimmedCurve|OffsetCurve)} [D dump _vc] -> ck
      regexp {Mass\s*:\s*([-+0-9.eE]+)} [D lprops $e] -> l
    }
    puts [format "  VEDGE %-14s length %.4f box %s" $ck $l $b]
  }
}

# The vertex of edge `e` other than `v` (by distance), as `out`.
proc far_vertex {out e v} {
  foreach w [D explode $e v] {
    if {[dist $w $v] > 1e-6} { D copy $w $out; return 1 }
  }
  return 0
}

# Whether face f is the envelope of a ball of radius r touching face `faco` and passing
# through edge `pivot`: at sampled points P with normal N, the centre C = P -+ r N (the side
# nearer r from faco); prints the largest |dist(C, faco) - r| and |dist(C, pivot) - r|.
proc ball_check {tag f faco pivot r {n 7}} {
  D mksurface _bs $f
  lassign [D xbounds $f] u0 u1 v0 v1
  set ef 0.0; set ep 0.0; set cnt 0; set epv {}
  for {set i 0} {$i < $n} {incr i} {
    for {set j 0} {$j < $n} {incr j} {
      set u [expr {$u0 + ($u1 - $u0) * ($i + 0.5) / $n}]
      set v [expr {$v0 + ($v1 - $v0) * ($j + 0.5) / $n}]
      D svalue _bs $u $v _x _y _z _ux _uy _uz _vx _vy _vz
      foreach q {_x _y _z _ux _uy _uz _vx _vy _vz} { set $q [D dval $q] }
      D vertex _bp $_x $_y $_z
      if {[dist _bp $f] > 1e-6} { continue }
      set nx [expr {$_uy * $_vz - $_uz * $_vy}]
      set ny [expr {$_uz * $_vx - $_ux * $_vz}]
      set nz [expr {$_ux * $_vy - $_uy * $_vx}]
      set nl [expr {sqrt($nx * $nx + $ny * $ny + $nz * $nz)}]
      if {$nl < 1e-12} { continue }
      set best 1e100
      foreach s {1 -1} {
        D vertex _bc [expr {$_x + $s * $r * $nx / $nl}] [expr {$_y + $s * $r * $ny / $nl}] [expr {$_z + $s * $r * $nz / $nl}]
        set df [expr {abs([dist _bc $faco] - $r)}]
        if {$df < $best} { set best $df; set dp [expr {abs([dist _bc $pivot] - $r)}] }
      }
      if {$best > $ef} { set ef $best }
      if {$dp > $ep} { set ep $dp }
      lappend epv [format %.4f $dp]
      incr cnt
    }
  }
  puts [format "BALL %s %d pts: off the common face's ball %.5f, off the sharp edge's %.5f (%s)" $tag $cnt $ef $ep [join [lrange $epv 0 11] " "]]
}

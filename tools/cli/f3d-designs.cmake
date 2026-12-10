# SPDX-License-Identifier: MIT
# Single .f3d designs checked item by item (mitcad#311): each found by its
# content id (the first 8 hex digits of its SHA-256) under the folders of
# MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP (each one folder or several
# separated by ':' or ';') and the folders beside them whose names end in
# `-reported` (files reported with import faults, kept apart; mitcad#1175),
# imported with mitcad-cli import-f3d with the import trace on. Per design:
#
# - the items named parametric come in parametric, and no item falls back
#   (comes in as the file's stored bodies; the file's own base features
#   aside, which are stored bodies in the file too): a design known to
#   fall back is listed by its id in the lab queue of the MITCAD_F3D_CORPUS
#   and MITCAD_F3D_BACKUP folders (or of a reported folder beside them)
#   and skipped (lab-queue.cmake, mitcad#2739); nor do the stored bodies
#   replace the replay's at its end (`replay_result` "replaced",
#   mitcad#3318);
# - no parametric item went through a retry on the file's exact state,
#   and every modelling input was read, none inferred from the history
#   (but those of the items a design names as inferred, a third field);
# - reading the file and applying its appearances take less time than
#   replaying its items (the appearances made a design of hundreds of face
#   appearances 16 times slower to open: 25 s reading them and 159 s
#   applying them against 8 s of replay);
# - where a design gives a time limit (a fourth field, seconds in a release
#   build, SLOWER times that in a debug build), the import takes no longer
#   (mitcad#642): about ten times its usual time, so that only a large
#   regression fails, as the recompute speed tests do;
# - where a design gives a volume tolerance (a fifth field, relative), every
#   body stored in the file has a body in the import whose volume is within
#   it, and every body the file hides is hidden (mitcad#1175).
# - where a design names items in a sixth field, those items may be
#   parametric after a retry on the file's exact state (an item whose
#   replay deviates within the tolerance but whose operation builds only on
#   the file's state; mitcad#1336): they must come in parametric, as any
#   other item named parametric.
#
# With SLOWER the imports also try an item from its own start, the route
# tried first, SLOWER times as long (mitcad-cli import-f3d
# --own-start-time-scale, mitcad#847): an item that gives its state that
# way hangs on that time (30 s, half of the item's), and a debug build's
# path pattern that takes 18 s by itself ran past it when the designs
# started at once beside the rest of the corpus step on a busy machine.
# The item's other routes keep their times: an item that falls back spends
# each of them in full, and with all of them scaled a sweep that passes
# over itself took 362 s instead of 95 s.
#
# Skipped when none of the designs is found.
#
# With RUNNER (mitcad_run_parallel) each design is checked in a child
# process of its own, several at once (MITCAD_CORPUS_JOBS, not 1; the
# longest first by the designs' own times when the test runner gives them,
# mitcad#832); each child is this script with DESIGN and DESIGN_FILE. A
# child may commit the larger of MITCAD_CORPUS_MEMORY and 4G (a design's
# import has taken over 2G) and has no time limit of its own (the designs'
# limits above and ctest's TIMEOUT hold); each child gets SLOWER, for
# its time limit and its own-start time. (With the designs at once, a
# thread's sizing offset ran past its 2 s of wall time beside the others
# and the thread took another route, on whose faces db73863f's Fillet4
# failed. Since mitcad#874 the import's time limits are on a clock that
# leaves the load out, the offset's 2 s SLOWER times as long, and a
# definition cut short at its share goes on on its worker.)
#
# On a slower machine SLOWER is MITCAD_TEST_TIME_SCALE times more
# (mitcad#2683): the designs' limits and their own-start time alike.
#
#   cmake -DCLI=<mitcad-cli> -DWORK=<dir> [-DSLOWER=<factor>] [-DRUNNER=<mitcad_run_parallel>]
#         -P f3d-designs.cmake

cmake_minimum_required(VERSION 3.24)

# <id>|<items parametric, comma separated>[|<items whose inputs may be
# inferred>[|<time limit, seconds in a release build>[|<volume tolerance of
# the final bodies, relative>[|<items that may be parametric after a retry on
# the file's exact state>]]]] (the field of the items allowed to fall back
# went with mitcad#2739: no item may); an item may be named by its place on the timeline, `#<index>` (in every list
# since mitcad#719: names a user gave items stay out of this file).
set(designs
    # A circuit board with a pole round it (150 items, 78 occurrences):
    # its fillet between the pole's chamfer and a band 0.3 mm high where
    # flats cut the pole runs over the flats: built with them filled and cut
    # out again (mitcad#311). Nothing falls back.
    "e3c34193|Revolve1,Revolve2,Revolve3,Fillet5,Extrude8,Extrude11,Sketch12,Plane1,Fillet9,Fillet10"
    # An assembly of a housing, a plug screwed into it, a nut and a tool
    # (145 items, 7 components; mitcad#379): the plug's thread found its
    # angle in the plug's own bodies, not in the housing's internal thread
    # round it. The revolution cut into the threaded bore is parametric: the
    # bore's cylinders, which the file keeps as cones of 1e-13 rad, are read
    # as cylinders (mitcad#389). A rounding along the thread (item 109) is
    # parametric since the walk past a seam of mitcad#235. The housing's
    # corner rounded with 20 (item 74) and the rounding at the thread's
    # chamfer (item 142) are parametric since the port's patches 0720 and
    # 0721 (mitcad#343). The foot of a post under a block (item 120)
    # takes its circle's arcs from the one edge the file names, its tangent
    # chain no longer running on into the block's convex long edges where
    # they touch the circle (mitcad#439). The thread's rounding up to the
    # groove's floor (item 27) is parametric with port patch 0803 and the
    # faster measurement against the flanks' splines (mitcad#442). The
    # rounding of a key's two lens ends (item 137) is parametric since the
    # port's patches 0821 and 0822 (mitcad#343); its inputs count as
    # inferred, as the file lost one of its four edge references, which is
    # left out. The rounding of the thread's chamfer cone down to the root
    # (item 143) is parametric since the port's patches 0860 and 0861
    # (mitcad#441). The rounding along the tetracore's closed chain of 36
    # edges (item 88) is parametric since the port's patch 0870 (mitcad#343).
    # The rounding of the thread's crest on the tetracore (item 133) is
    # parametric since the thread lies on screw surfaces and a rounding
    # walks its pieces as one face; item 143 keeps its corner with port
    # patch 0910 (mitcad#343). The nut's thread swept along the crest of the
    # plug's thread (item 9), a profile taller than the pitch passing over
    # itself six times, is parametric since mitcad#2836: the profile at the
    # crossing of its plane nearest to it, the first of two equally near,
    # and the screw motion built in exact pieces (3.5 s; before, its
    # definitions ran out of the item's time). The cut after the sweep (item
    # 17) builds the file's new faces; the body it leaves is 1.1e-3 off its
    # state by volume (17.5 mm³: the sweep's faces lie up to 8.3 um off the
    # stored ones) but on it within the geometric tolerance, and is
    # parametric since mitcad#2879, the body carrying its difference on. The
    # join on the outline the sweep leaves on the nut's top (item 19) is
    # parametric with no base feature after it since mitcad#2921 (its
    # linked curves projections of the replay's edges); f3d.sweep_carried
    # checks it while the design is queued. In the lab queue (mitcad#2739):
    # an extrusion whose profile's curve the sketch no longer has falls
    # back, and a rounding of a bump on the nut's rim (item 137) falls back
    # on the replay's body, read on the file's exact state (mitcad#3056).
    "db73863f|Thread1,Revolve4,Fillet6,#9,#17,#19|Axis1,C-Pattern1,Extrude3,Extrude6,Fillet4,Fillet5,GeometricRelationship1,Plane1,Plane2,Plane3,Thread1,Thread2"
    # A grid-unit chute (27 items; mitcad#641): a base, a frame, a chute of
    # stacked rings and a catch, every size a count of grid cells. The
    # pastes and the derive keep their bodies in base features of their
    # own, the frame's slots are patterned from a paste, an align places
    # the derived slot, the rings' count is a parameter's and their pattern
    # runs against its axis, and an extrusion starts on a face. The derive
    # (item 2) of a design the file does not hold, static in the source
    # too, is parametric since mitcad#3993: a base feature of the bodies
    # the file stores for it, as for the file's own base feature. Inferred: the align's motion (its geometry
    # is not decoded), the slot's thin cut (its profile's sketch is not
    # decoded: the last sketch before it) and a cut of faces up to an
    # object (the side the history settles).
    "b35176e6|#2,Extrude3,Align1,CopyPasteBodies1,R-Pattern4,Combine2,Fillet7,Extrude4,Extrude5,Chamfer2,Extrude8,Sweep4,R-Pattern3,Extrude9,Extrude10,Extrude11,CopyPasteBodies2,Move5,Extrude14,Extrude15,Chamfer3|Align1,Extrude4,Extrude11"
    # A bin with a pattern of 372 ribs along a path (21 items, mitcad#642):
    # a stored body was healed from its base, the states of all the
    # pattern's copies built in a chain (4 359 s to open); the face merge of
    # its cut by an extrusion going down was invalid (port patch 1040, then
    # Extrude9 and the rounding Fillet4 after it come in parametric); healing
    # its large stored bodies searched their long wires' edges by number
    # (port patch 1050). The extrusion before the pattern looks ahead no
    # further than its own state (it built two of the copies' states), the
    # faces' measures skip the faces far from a change, a cut down the wall
    # that lies on its state by its faces tries no other definitions, and
    # the pattern, which does not translate, is not tried again from its
    # last copy but one (mitcad#658). The last cut keeps the combined body's
    # 18 lumps together and is parametric. Reading it converts only the
    # bodies of the states the replay asks for, not those of the copies'
    # 372 states (mitcad#675). It opens in about 44 s in a release build
    # (37 s while the pattern fell back);
    # the limit catches the chain of states coming back.
    # Combine2 omits 31 stale selections of copies the file no longer has,
    # with inferred inputs; the other 17 are kept as its tools and their
    # consumed history bodies are retired (mitcad#674). The pattern is
    # parametric (mitcad#673): its path decoded at the right place, the
    # original placed on the closed outline by its ribs' centre, the copies
    # turned along it and joined to the body as the file keeps one.
    # Nothing falls back.
    "b832916a|Extrude8,Fillet3,PathPattern3,Extrude9,Extrude10,Extrude11,Extrude12,Chamfer1,Fillet4,Extrude18,Extrude19,Fillet5,Chamfer6,R-Pattern3,Combine2,Extrude20|Extrude7,Combine2|375"
    # A drum of six components written by a 2026 writer (68 items,
    # mitcad#719): its parameters (class version 10) give the sizes, the
    # tapped holes' modelled threads come in on their own states and are
    # repeated by the pattern of the holes, holes are placed at their
    # distances from two edges or on a shaft at a distance from its end, a
    # pattern of faces (#24) takes the rounding added after its faces were
    # selected (inferred inputs), and
    # patterns about arcs and edges go the stored axis' way round. The
    # shaft's and the lid's holes tapped with taper pipe threads (NPT, ISO
    # 7-1 Rc) come in with their tapered bores, and the patterns of the
    # shaft's are parametric: the row pattern (#32) copies plain bores, as
    # the file does, the holes' threads left out (inferred), the circular
    # pattern (C-Pattern8) tapered copies (mitcad#733). The modelled
    # threads take the angles their states show, and the patterns' copies
    # turn with them. Nothing falls back.
    # The holes whose inputs are not all read (unknown) are named with the
    # inferred ones; the items the user named are given by their places.
    "3282222f|Extrude1,Extrude2,Extrude3,Extrude4,Extrude5,Extrude9,Extrude10,Hole1,Hole2,Hole3,Hole5,Hole6,Hole7,Hole8,C-Pattern2,C-Pattern6,#24,#32,C-Pattern8,#38,#39,#41,#42,#43,#44,#46,#48,#49,#50,#51,#53,#54,#55,#56,#57|Plane2,Plane3,Hole2,Hole3,Hole5,Hole6,Hole7,Hole8,#24,#32,#41,#43,#49"
    # A reported drill index (27 items, mitcad#1175): a blank cut and pasted
    # into its own component, which the file keeps as the blank (hidden)
    # and a copy of it, then 15 holes in the copy's flange, a boss with
    # embossed sizes and holes. The paste comes in as a copy in place (no
    # base feature before the holes), the holes parametric, the hidden blank
    # hidden, and both bodies have the stored volumes. The holes' places
    # are where the history removes material (inferred). The sizes run
    # round a circle below it (the text-path constraint's placements,
    # mitcad#1177): the sketch (#6) gives the text along its path, and the
    # emboss (#24) selects the text's 59 letters (read), with no base
    # feature after it.
    "528e5029|#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#24,#25,#26|#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#25,#26||1e-6"
    # A bracket of three components with its reference designs (98 items,
    # mitcad#343, mitcad#1336, mitcad#1341, mitcad#1345). The pin's foot
    # (#51) is rounded where the sides of the plate's rounded end, tangent to
    # the pin, end it (port patch 0911): parametric on the replay, the pin
    # and the plate's end one face (the join of a closed face with an open
    # piece of its surface) and the rounding's ends cut by the corner (port
    # patch 1290). The fin's top (#87, port patches 0980, 1020 and 1300 to
    # 1302) is rounded on the replay's body, its edges read by their names,
    # and runs on past the vertices at the fin's end face, which goes on
    # from the top tangentially, cut by that face (port patch 1310). The
    # fin's end (#89, radius 1) is rounded on the replay's body: its sides'
    # roundings walk on past the top over the end face's surface beyond the
    # profile stretch it is made of (port patch 1311). The rounding of the
    # plate's side outlines (#91, radius 0.3) is rounded on the replay's
    # body: its walk along an earlier rounding of the plate's top edge ends
    # in a point where that rounding vanishes into the side, and that end
    # keeps the walk's parameter (port patch 1320). A cut in another
    # component (#66), an extrusion of a face of that component's body, goes
    # on 0.0043 mm into the plate's face at y = 11.75 (its part in the
    # plate's component, #97): the part's profile is that face as #66 found
    # it, a sketch made before #66's cut (mitcad#1347), so the plate gets the
    # file's shallow step there. The step ends the tangent chain of the
    # rounding after #91 (#92, radius 0.3) at the step's edge, as the
    # file's does: without it the rounding ran on round the corner below,
    # up to 0.12 mm off the file's, and #95, which rounds the step's edges,
    # had no edge there to round. #92's edges are read by their names and
    # #95 builds on the replay's body.
    # The rounding of #30 (radius 3 along a wall's foot on a rod, past the
    # wall's concave arcs of 1.25) closes each corner with the arc's own
    # rolling ball, as the file does (port patch 1380, mitcad#1371);
    # parametric and verified, its edges and #31's inferred from the
    # history (the file's edge along the rod is two edges at x = 0, the
    # replay's one). With #30 built, the replay reaches #38 on its own body,
    # whose torus face lies on a trimmed surface (port patch 1381), and #92
    # on its own body: the same faces as the file's within 1e-6 mm, on
    # surfaces parametrized otherwise. There #92's rounding (0.3) ends over
    # the sloped face and a groove's cylinder of 13.5 at x = 7, z = 20,
    # whose edge's ellipse runs past the end of its first period: the end
    # takes its crossing in the edge's period (port patch 1460,
    # mitcad#1395), and #92 builds on the replay's body without the retry
    # on the file's state 62.
    "5ef2dbd5|#30,#51,#87,#89,#91,#92,#95,#97|#5,#11,#24,#30,#31,#39,#85,#86,#90"
    # A ring with fins at eight mouths (45 items). Its outer rim's rounding
    # (#35) runs over the mouths, the fins' crests touching the top (port
    # patch 1210, mitcad#1204); the inner rim's (#36) rolls on the top's far
    # edges before #35's blend, over slivers of a few micrometres at the
    # crests (port patch 1230, mitcad#1215). Since the faces on one surface
    # are joined after each feature (mitcad#1261), the inner cylinder is one
    # face whose seam lies under a crest, and #36's turn over the sliver
    # there carries its contact past the seam (port patch 1370, mitcad#1370).
    # A rounding of three edges (#30) and the circular pattern after it (#31)
    # fell back until the port patches of mitcad#2038 and mitcad#2031 (1805
    # rounds corners, so most likely 1805): both are parametric now.
    "49ccc315|#30,#31,#34,#35,#36"
    # A segment of a ring with a manifold and a lid on it (38 items, three
    # components placed by occurrences, mitcad#2094). Holes drill up from
    # the segment's flat face into passages along it: a hole of the
    # passage's diameter ends 0.000015 mm short of the passage's axis, 0.0097
    # mm beside it (#22), where OCCT's exact cut lost the section and cut
    # the whole hole; the cut is retried with a fuzzy value. A rectangular
    # pattern of a circular pattern of the dimples (#17) comes in from its
    # own start where it has the time, else on the file's state before it.
    # The dimples' drill dent is placed where the history removes material
    # (#15, inferred). Nothing falls back. The final bodies are within 1e-4
    # of the stored volumes (a tolerance that stood in the field of retried
    # items, where it checked nothing, until mitcad#2739).
    "f43a378e|#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#22,#23,#25,#26,#27,#28,#29,#30,#31,#33,#34,#35,#36,#37|#15||1e-4"
    # A turned foot (12 items, mitcad#3106): a disc with a tapered ring on
    # it, the ring's inner rim rounded with 1, a groove revolved into its
    # outer side, then the edge between the groove and the strip 0.28 wide
    # left of the ring's top rounded with 1 (#11). The ball rolls off the
    # strip, over the earlier rounding, and comes to rest on the ring's
    # inner wall (rolled_past.hpp); before, the strip's plane was continued
    # and the rounding took 2 mm³ away where the file takes 53, and the
    # item fell back. Nothing falls back; the final body is the stored
    # volume within 1e-6.
    "bd357d92|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11|||1e-6"
    # A sub-assembly kept in its parent's reference folder (17 items,
    # mitcad#3120): five documents of its own beside it (a terminal block
    # of eight parts all named alike, a circuit board of 250 parts, three
    # plates), a ground, captured positions, four joints from the plates
    # and the board to the block's parts, a sketch on a face of a block
    # part and a rigid group. Its documents were not found (the folder it
    # is in was not searched), the block's eight parts came in as one
    # component, and 201 positions of board parts the board document no
    # longer has were left out: one item partial, the joints on fixed
    # frames. All parametric now; the file stores no bodies of its own.
    "c344e751|#1,#3,#4,#5,#8,#10,#11,#13,#14,#16"
    # A rail with a row of slots (4 items, mitcad#3327): the slots' sketch
    # lies on the rail's face, its row held centred on a projected edge by
    # a midpoint the file's own sketch does not meet (the row stays centred
    # on a longer rail than the extrusion now makes). The midpoint comes in
    # inactive, the sketch whole and parametric; the cut through the slots
    # matches the stored body. The cut's profile records (#3) are those of
    # the longer rail too (its end edge splits the last slot's sides), so
    # they match the sketch's regions only in part: its inputs are not all
    # read.
    "912faa9d|#0,#1,#2,#3|#3||1e-6"
    # A plate made as an electronics board (2 timeline items, mitcad#3162):
    # the board item comes as its board's extrusion (mitcad#3002) and its
    # outline sketch, whose sketch feature no timeline item lists, as a
    # sketch item before it. The sketch lies on the board component's XY
    # origin plane, which only that feature's plane input names; it came in
    # on a fixed plane in its place. On the origin plane now; nothing falls
    # back and the board's body is the stored volume within 1e-6.
    "5663f213|#1,#2|||1e-6"
    # A plate made as an electronics board with one package on it (2
    # timeline items, mitcad#3516): the package's body is the extrusion of
    # its outline sketch in the package's component, which the design's
    # table of item parts lists with the board item; it came in as the
    # stored body at the end of the replay. The extrusion now comes as a
    # part of the board's (#4) with its outline sketch before it (#3), on
    # its feature's plane; the replay matches the stored bodies within 1e-6.
    "0b7982f1|#1,#2,#3,#4|||1e-6"
    # An earlier version of the sub-assembly c344e751, kept in another
    # parent's reference folder (15 items, mitcad#3670): five documents of
    # their own beside it, a ground, four captured positions, four joints
    # from the plates and the board to the terminal block's parts and a
    # sketch on a face of a block part. Before mitcad#3120 its documents
    # were not found, the joints and three positions were left out and the
    # last position came in partial. All parametric now (the second
    # position, which a later one replaces, skipped); the file stores no
    # bodies of its own.
    "f9782289|#1,#3,#4,#5,#8,#10,#11,#13,#14"
    # A frame of profiles with two assembly relationships (11 items,
    # mitcad#3674; the same file in three folders): the profiles are
    # copied by two occurrence patterns, and the second relationship ties a
    # part inside an inserted sub-assembly to them. The patterns' copies'
    # placements were read as the copied profiles' own (one shown 620 mm
    # up, the other where its last copy is), and the sub-assembly's paths
    # to its parts as its own; with them the first relationship came in
    # partial (a plane listed before a point also read as two axes) and
    # the second was left out. Both are constraint sets now, every row
    # holding where the file places the occurrences; their rows' flips and
    # offset signs are chosen there (inferred). The other items place
    # occurrences or name other documents (skipped).
    "c342bfa7|#6,#9|#6,#9"
    # A knob revolved about its axis (19 items, mitcad#3689, the first link
    # of the fallback chain): a counterbore leaves the top a ring 0.5 wide
    # whose outer edge is a sharp edge to a strip of a chamfer, an earlier
    # rounding of 10 going on from the strip tangentially. The ring's inner
    # rim rounded with 1 (#10) ran over the ring and the strip onto that
    # rounding (41.75 mm³ taken away, the file 3.2757) and fell back; the
    # ball rolls on the ring's outer edge now (port patch 3689), as the
    # file's does. Every item parametric, the replay the stored bodies.
    "b73d0e72|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18|||1e-4"
    # A cabinet assembly of five documents of its own beside it (14 items,
    # mitcad#3937): a captured position (#3), a rigid group (#9) and four
    # assembly relationships (#5, #7, #10, #13) between a rail, a spacer
    # and parts inside a sub-assembly. The relationships' rows were
    # measured where the replay had the occurrences before each item: the
    # part inside the sub-assembly where the file places it at its end, the
    # rail where the earlier captured position holds it, every row between
    # them 254 mm off (two items partial, two left out). They are measured
    # where the file places both sides right after the item now: all 12
    # rows constraints, none on fixed geometry; their flips and offset
    # signs are chosen there (inferred). The inserts and the pattern place
    # occurrences, two rigid groups move nothing of their own (skipped).
    "57d68164|#3,#5,#7,#9,#10,#13|#5,#7,#10,#13"
    # Its earlier sibling (14 items, mitcad#3964): six assembly
    # relationships (#2, #5, #7, #9, #10, #12) put a rail in a box, a
    # device and a driver on the rail beside two spacers; inserts, a rigid
    # group and a pattern of the driver and a spacer. The device and the
    # driver are inserted designs whose moves the file keeps only in the
    # placement objects of the paths inside them, their own objects at
    # their inserts: the import had them there, and 8 of 15 rows did not
    # hold (78, 145 and 347 mm off; two items partial, three left out).
    # Placed by the paths inside now, all 15 rows are constraints; their
    # flips and offset signs are chosen where the file places the
    # occurrences (inferred).
    "6de035fa|#2,#5,#7,#9,#10,#12|#2,#5,#7,#9,#10,#12"
    # A plate with a boss under it whose foot is rounded with 2 (25 items,
    # mitcad#3944, the fifth link of the fillet and chamfer fallback chain):
    # the foot's rounding touches the plate's bottom exactly where the
    # outline's edge runs, splitting it there. The outline rounded with 0.5
    # (#21) was refused as a rounding running into material standing in its
    # band (0 from the edge) and fell back; the ball rolls on over the foot's
    # rounding now, the geometry kernel's own rounding, tried once first
    # where the material in the band has only rounded feet touching the
    # edge. Every item parametric.
    "3a5fe9db|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#22,#23,#24|||1e-4"
    # A button head screw M6 x 30 from a fastener library (12 items,
    # mitcad#3924, the first link of the other chain): a revolved blank, a
    # hexagon socket, a fillet under the head (#7) and a partial cosmetic
    # thread M6x1 6g on the shank (#8). The file sizes the shank to the
    # thread's major diameter, 0.058 mm in, and moves the fillet under the
    # head with it at its radius; the thread moved the shank alone, left a
    # step 0.058 mm wide at the fillet and fell back. The fillet is deleted,
    # the shank moved and the edge rounded again with its radius now.
    # Every item parametric, the replay the stored bodies.
    "8319d124|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11|||1e-6")
list(APPEND designs
    # A post's cap (16 items, mitcad#3959, the sixth link of the fillet and
    # chamfer fallback chain): six patterned ribs on the post reach 1.75
    # from the cap's rim, the post's side 2.25; the rim rounded with 1.5
    # (#10, reaching 2.142 along the cap's underside) was refused as running
    # into material standing in its band and fell back. The ribs' parts past
    # the post's surface are taken away and joined again after the rounding
    # now, their sides grown up to it, as in the file. Every item parametric.
    "6e96826d|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15|||1e-4")
list(APPEND designs
    # A tube with a tube arm and a thin triangular web joined along its side
    # (28 items, mitcad#3982, the fifth link of the other chain): the web's
    # flat face is tangent to the tube's cylinder along the cylinder's seam
    # line. OCCT's merge after that join left the edge there with the same
    # curve twice on the tube's face (a seam of no width), and the cut
    # through the tube below the arm (#10) removed nothing ("does not cut
    # into any participant body") and fell back. The boolean gives such an
    # edge one curve now. The cut's direction (#10) is the flipped one of
    # the decoded definition, Plane2's (#15) the plane its tangent plane
    # turns from (inferred).
    # Fillet2 (#14) and Fillet4 (#27) stay out: the file's history states
    # from Fillet2 on are not rebuilt (mitcad#3992).
    "9e53857a|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#15,#16,#17,#18,#19,#20,#21,#22,#23,#24,#25,#26|#10,#15")
list(APPEND designs
    # An assembly of ten documents of its own that are not beside it (62
    # items, mitcad#3988, the fifth link of the sketch-dims chain): rows of
    # its relationships between profiles of one document left empty here
    # agree only to the file's own precision, 1.1e-4 to 2.5e-4 mm and the
    # profiles' faces 5e-8 rad from square. They were left out as not
    # holding, or as a set the joint solver could not hold; they hold within
    # the import's geometric tolerance now, and the solver holds redundant
    # rows as well as they agree: with the sides inside the missing
    # documents placed by the file (mitcad#3923), the first seven
    # relationships come in whole (#3 to #19, their flips and offset signs
    # chosen where the file places the occurrences: inferred), 21 of 44 rows
    # against 8. The positions inside the missing documents stay out, and
    # the rows whose solve moves the frame (mitcad#4006).
    "cef73ed5|#3,#5,#8,#10,#12,#15,#17,#19,#22,#32,#61|#3,#5,#8,#10,#12,#17,#19")
list(APPEND designs
    # A post with a flange 1 thick at its foot (28 items, mitcad#3990, the
    # seventh link of the fillet and chamfer fallback chain): the post's
    # foot on the flange is chamfered 1, which takes the flange's top away,
    # and the flange's bottom rim is then rounded with 2 (#17), taller than
    # the flange's side. The kernel's ball ran past the side's top edge
    # over the chamfer into the corner at the post (89.95 mm³ taken away)
    # and the rounding fell back to a ring that cut the chamfer (32.33, the
    # file 20.70); the ball rolls on the side's top edge now (port patch
    # 3689), as the file's does. Every item parametric but the component's
    # occurrence (#8) and the fastener (#25), which only place occurrences.
    "52b938d4|#0,#1,#2,#3,#4,#5,#6,#7,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#22,#23,#24,#26,#27|||1e-4")
list(APPEND designs
    # A dial's housing (34 items, mitcad#4030, the ninth link of the other
    # chain): two signs of straight lines were texts of a sketch on its
    # bottom, deleted after the three extrusions that use them (a 0.5 mm
    # cut, #22; a 3 mm cut deepening it, #25; 2 mm bodies of their own,
    # #26). The file has no profile of theirs; each reads its profile from
    # its result in the history, in the sketch's plane (inferred), with the
    # file's distance and operation.
    "56c97389|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#22,#23,#24,#25,#26,#27,#28,#29,#30,#31,#32,#33|#22,#25,#26")
list(APPEND designs
    # A clip with two barbed legs 3 wide (26 items, mitcad#4029, the
    # fifteenth link of the fillet and chamfer fallback chain): each leg's
    # tip is rounded with 2 at its outer corner (#5), then with 2 at its
    # inner corner (#6). The second ball rolls over the tip's strip and the
    # first rounding onto the barb's slanted side, both consumed; the first
    # rounding reaches 3.7 from the edge, past the contact of 2, and the
    # dressup refused the kernel's right body as taking away a face out of
    # its reach (mitcad#1953's check), a wrong route's body coming in. A face
    # under the dressup's own new faces is kept now. Every item parametric;
    # Extrude5's (#24) direction inferred from the history, as before.
    "09c282ac|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21,#22,#23,#24,#25|#24||1e-4")
list(APPEND designs
    # A square box with rounded corners and a lid rim (18 items,
    # mitcad#4027, the seventh link of the sketch-dims chain): the rim's
    # sketch (#8) offsets the box's inner outline 3 mm inward, a closed
    # chain of four lines, four corner arcs and eight 2 mm arcs between
    # them that vanish at that distance. The offset took only the curves
    # with a result, as a chain they do not make, and its solve put a
    # corner on the far crossing of a line and an arc, 24 mm off; the sketch
    # came in partly, its constraints inactive. With the whole source chain
    # and the vanished arcs listed as dropped (mitcad#4004) it comes in
    # whole. Every item parametric, the replay the stored bodies.
    "a953a62a|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17|||1e-6"
    # Its later version (22 items): the same rim sketch (#8), and four
    # threads (#18 to #21) after it. Every item parametric, the final body's
    # volume the stored one's.
    "9d25940d|#0,#1,#2,#3,#4,#5,#6,#7,#8,#9,#10,#11,#12,#13,#14,#15,#16,#17,#18,#19,#20,#21|||1e-6")

# Seconds as the trace gives them (two decimals) in hundredths.
function(hundredths seconds out)
  string(REPLACE "." "" digits "${seconds}")
  string(REGEX REPLACE "^0+([0-9])" "\\1" digits "${digits}")
  set(${out} "${digits}" PARENT_SCOPE)
endfunction()

# A size as MITCAD_CORPUS_MEMORY gives it (bytes, or with K, M or G) in
# MiB; 0 for none.
function(size_mib text out)
  string(TOUPPER "${text}" text)
  if(text MATCHES "^([0-9]+)([KMG]?)I?B?$")
    set(value "${CMAKE_MATCH_1}")
    if(CMAKE_MATCH_2 STREQUAL "G")
      math(EXPR value "${value} * 1024")
    elseif(CMAKE_MATCH_2 STREQUAL "K")
      math(EXPR value "${value} / 1024")
    elseif(CMAKE_MATCH_2 STREQUAL "")
      math(EXPR value "${value} / 1048576")
    endif()
    set(${out} "${value}" PARENT_SCOPE)
  else()
    set(${out} 0 PARENT_SCOPE)
  endif()
endfunction()

set(folders "")
if(DEFINED DESIGN)
  # A child of the parallel run: the one design, its file found already.
  set(found_ids "${DESIGN}")
  set(path_${DESIGN} "${DESIGN_FILE}")
endif()
foreach(variable MITCAD_F3D_CORPUS MITCAD_F3D_BACKUP)
  if(DEFINED ENV{${variable}})
    string(REPLACE ";" ":" value "$ENV{${variable}}")
    string(REPLACE ":" ";" value "${value}")
    foreach(folder IN LISTS value)
      if(IS_DIRECTORY "${folder}")
        list(APPEND folders "${folder}")
        # The reported files beside it (mitcad#1175).
        get_filename_component(parent "${folder}" DIRECTORY)
        file(GLOB reported LIST_DIRECTORIES true "${parent}/*-reported")
        foreach(r IN LISTS reported)
          if(IS_DIRECTORY "${r}")
            list(APPEND folders "${r}")
          endif()
        endforeach()
      endif()
    endforeach()
  endif()
endforeach()
if(folders)
  list(REMOVE_DUPLICATES folders)
endif()
if(NOT folders AND NOT DEFINED DESIGN)
  message("f3d designs: skipped (MITCAD_F3D_CORPUS and MITCAD_F3D_BACKUP name no folder)")
  return()
endif()

# The designs that fall back wait in the lab queue of the folders, not
# checked (mitcad#2739; a child of the parallel run gets a design that is
# not queued).
if(NOT DEFINED DESIGN)
  include("${CMAKE_CURRENT_LIST_DIR}/lab-queue.cmake")
  lab_queue_read(queued ${folders})
  set(checked "")
  set(left_out "")
  foreach(design IN LISTS designs)
    string(REPLACE "|" ";" fields "${design}")
    list(GET fields 0 id)
    list(FIND queued "${id}" at)
    if(at GREATER -1)
      list(APPEND left_out "${id}")
    else()
      list(APPEND checked "${design}")
    endif()
  endforeach()
  set(designs "${checked}")
  lab_queue_line("f3d designs" ${left_out})
  if(NOT designs)
    message("f3d designs: no design to check")
    return()
  endif()
endif()

# The designs' ids, then each file's id until all are found.
set(wanted "")
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(APPEND wanted "${id}")
endforeach()
if(DEFINED DESIGN)
  set(folders "")
else()
  set(found_ids "")
endif()
foreach(folder IN LISTS folders)
  file(GLOB_RECURSE files "${folder}/*.f3d")
  list(SORT files)
  foreach(f IN LISTS files)
    # (A name with a semicolon falls apart in the list: not looked at.)
    if(NOT EXISTS "${f}" OR IS_DIRECTORY "${f}")
      continue()
    endif()
    file(SHA256 "${f}" sum)
    string(SUBSTRING "${sum}" 0 8 id)
    list(FIND wanted "${id}" at)
    list(FIND found_ids "${id}" seen)
    if(at GREATER -1 AND seen EQUAL -1)
      list(APPEND found_ids "${id}")
      set(path_${id} "${f}")
    endif()
  endforeach()
endforeach()
if(NOT found_ids)
  message("f3d designs: skipped (none of ${wanted} under ${folders})")
  return()
endif()
# A slower machine (MITCAD_TEST_TIME_SCALE, mitcad#2683): SLOWER that many
# times more, for the designs' time limits and their own-start time alike.
# Once, here: a design's child gets the product as its SLOWER.
set(time_scale "$ENV{MITCAD_TEST_TIME_SCALE}")
if(NOT DEFINED DESIGN AND NOT time_scale STREQUAL "" AND NOT time_scale STREQUAL "1")
  if(NOT time_scale MATCHES "^([1-9][0-9]?|100)$")
    message(FATAL_ERROR "MITCAD_TEST_TIME_SCALE must be a whole number from 1 to 100, not \"${time_scale}\"")
  endif()
  if(NOT DEFINED SLOWER)
    set(SLOWER 1)
  endif()
  math(EXPR SLOWER "${SLOWER} * ${time_scale}")
  message("f3d designs: time scale ${time_scale} (MITCAD_TEST_TIME_SCALE): limits and own-start time ${SLOWER} times")
endif()

file(MAKE_DIRECTORY "${WORK}")
set(jobs "$ENV{MITCAD_CORPUS_JOBS}")
if(DEFINED RUNNER AND NOT DEFINED DESIGN AND NOT jobs STREQUAL "1")
  # Each design in a child process of its own; the runner prints their
  # lines in this order and "FAILED <id>: ..." for a child that failed.
  set(memory "$ENV{MITCAD_CORPUS_MEMORY}")
  if(NOT memory STREQUAL "none" AND NOT memory STREQUAL "0")
    size_mib("${memory}" memory)
    if(memory LESS 4096)
      set(memory 4096)
    endif()
    set(memory "${memory}M")
  endif()
  set(list "${WORK}/designs.txt")
  file(WRITE "${list}" "")
  set(not_found "")
  foreach(design IN LISTS designs)
    string(REPLACE "|" ";" fields "${design}")
    list(GET fields 0 id)
    list(FIND found_ids "${id}" at)
    if(at EQUAL -1)
      list(APPEND not_found "${id}")
      continue()
    endif()
    set(slower "")
    if(DEFINED SLOWER)
      set(slower "\t-DSLOWER=${SLOWER}")
    endif()
    file(APPEND "${list}" "${id}\t${CMAKE_COMMAND}\t-DCLI=${CLI}\t-DWORK=${WORK}${slower}\t-DDESIGN=${id}\t"
                          "-DDESIGN_FILE=${path_${id}}\t-P\t${CMAKE_CURRENT_LIST_FILE}\n")
  endforeach()
  foreach(id IN LISTS not_found)
    message("f3d designs: ${id} not found, not checked")
  endforeach()
  execute_process(COMMAND "${RUNNER}" --memory "${memory}" --file-timeout 0 "${list}"
                  RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE out)
  string(REGEX REPLACE "\n$" "" shown "${out}")
  message("${shown}")
  if(NOT status EQUAL 0)
    message(FATAL_ERROR "f3d designs: a design failed (FAILED lines above), or ${RUNNER} could not run them "
                        "(exit ${status})")
  endif()
  return()
endif()
set(problems "")
foreach(design IN LISTS designs)
  string(REPLACE "|" ";" fields "${design}")
  list(GET fields 0 id)
  list(GET fields 1 parametric)
  set(inferred "")
  set(limit "")
  set(volumes "")
  list(LENGTH fields field_count)
  if(field_count GREATER 2)
    list(GET fields 2 inferred)
  endif()
  if(field_count GREATER 3)
    list(GET fields 3 limit)
    if(limit AND DEFINED SLOWER)
      math(EXPR limit "${limit} * ${SLOWER}")
    endif()
  endif()
  if(field_count GREATER 4)
    list(GET fields 4 volumes)
  endif()
  set(retried "")
  if(field_count GREATER 5)
    list(GET fields 5 retried)
  endif()
  string(REPLACE "," ";" parametric "${parametric}")
  string(REPLACE "," ";" inferred "${inferred}")
  string(REPLACE "," ";" retried "${retried}")
  list(FIND found_ids "${id}" at)
  if(at EQUAL -1)
    if(NOT DEFINED DESIGN)
      message("f3d designs: ${id} not found, not checked")
    endif()
    continue()
  endif()
  set(own_start "")
  if(DEFINED SLOWER)
    set(own_start --own-start-time-scale "${SLOWER}")
  endif()
  string(TIMESTAMP started "%s")
  execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env MITCAD_IMPORT_TRACE=1 MITCAD_DRESSUP_TRACE=1
            "${CLI}" import-f3d "${path_${id}}" --report "${WORK}/${id}.json" ${own_start}
    OUTPUT_FILE "${WORK}/${id}.txt" ERROR_FILE "${WORK}/${id}.trace" RESULT_VARIABLE status)
  string(TIMESTAMP ended "%s")
  math(EXPR took "${ended} - ${started}")
  if(limit AND took GREATER limit)
    list(APPEND problems "${id}: the import took ${took} s, more than its limit of ${limit} s")
  endif()
  if(NOT status EQUAL 0)
    list(APPEND problems "${id}: import-f3d failed (${status})")
    continue()
  endif()
  file(READ "${WORK}/${id}.json" report)
  string(JSON count LENGTH "${report}" designs 0 items)
  math(EXPR last "${count} - 1")
  set(fell "")
  foreach(i RANGE ${last})
    string(JSON name GET "${report}" designs 0 items ${i} name)
    string(JSON type GET "${report}" designs 0 items ${i} type)
    string(JSON outcome GET "${report}" designs 0 items ${i} outcome)
    string(JSON retry ERROR_VARIABLE retry_missing GET "${report}" designs 0 items ${i} exact_retry)
    string(JSON provenance ERROR_VARIABLE provenance_missing GET "${report}" designs 0 items ${i}
           input_provenance)
    string(JSON index GET "${report}" designs 0 items ${i} index)
    list(FIND parametric "${name}" named)
    if(named EQUAL -1)
      list(FIND parametric "#${index}" named)
    endif()
    if(named GREATER -1 AND NOT outcome STREQUAL "parametric")
      list(APPEND problems "${id}: ${name} ${outcome}, not parametric")
    endif()
    if(outcome STREQUAL "fallback" AND NOT type STREQUAL "BaseFeature")
      # Named by its place on the timeline, `#<i>`: a name a user gave the
      # item stays out of the test's lines.
      list(APPEND fell "#${index}")
    endif()
    list(FIND retried "${name}" may_retry)
    if(may_retry EQUAL -1)
      list(FIND retried "#${index}" may_retry)
    endif()
    if(outcome STREQUAL "parametric" AND NOT retry_missing AND may_retry EQUAL -1)
      list(APPEND problems "${id}: ${name} is parametric after a retry on the file's exact state")
    endif()
    list(FIND inferred "${name}" may_infer)
    if(may_infer EQUAL -1)
      list(FIND inferred "#${index}" may_infer)
    endif()
    if(outcome STREQUAL "parametric" AND NOT provenance_missing AND NOT provenance STREQUAL "read"
       AND may_infer EQUAL -1)
      list(APPEND problems "${id}: ${name}'s inputs ${provenance}, not read")
    endif()
  endforeach()
  # Fully parametric (mitcad#2739): a design whose items fall back goes to
  # the lab queue.
  if(fell)
    string(REPLACE ";" ", " shown "${fell}")
    list(APPEND problems "${id}: items fall back (not in the lab queue): ${shown}")
  endif()
  # Nor do the stored bodies replace the replay's at its end where they
  # differ (mitcad#3318): the final bodies then match the file's because
  # they are its own, and the design is not replayed.
  string(JSON replay_result ERROR_VARIABLE replay_missing GET "${report}" designs 0 replay_result)
  if(NOT replay_missing AND replay_result STREQUAL "replaced" AND NOT fell)
    string(JSON replay_message GET "${report}" designs 0 replay_message)
    list(APPEND problems "${id}: the stored bodies replace the replay's (not in the lab queue): ${replay_message}")
  endif()
  # The final bodies against those stored in the file, and the bodies the
  # file hides (mitcad#1175).
  if(volumes)
    string(JSON body_count LENGTH "${report}" designs 0 bodies)
    if(body_count EQUAL 0)
      list(APPEND problems "${id}: no stored body compared")
    else()
      math(EXPR last_body "${body_count} - 1")
      foreach(b RANGE ${last_body})
        string(JSON file GET "${report}" designs 0 bodies ${b} file)
        string(JSON dv ERROR_VARIABLE dv_missing GET "${report}" designs 0 bodies ${b} volume_difference)
        if(dv_missing)
          list(APPEND problems "${id}: the stored body ${file} has no body in the import")
          continue()
        endif()
        string(REGEX REPLACE "^-" "" dv_abs "${dv}")
        if(dv_abs GREATER volumes)
          list(APPEND problems "${id}: the body of ${file} differs in volume by ${dv} (relative), more than ${volumes}")
        endif()
      endforeach()
    endif()
    string(JSON hidden ERROR_VARIABLE hidden_missing GET "${report}" designs 0 appearances hidden)
    string(JSON hidden_set ERROR_VARIABLE hidden_set_missing GET "${report}" designs 0 appearances hidden_set)
    if(hidden_missing)
      set(hidden 0)
    endif()
    if(hidden_set_missing)
      set(hidden_set 0)
    endif()
    if(NOT hidden EQUAL hidden_set)
      list(APPEND problems "${id}: ${hidden_set} of the file's ${hidden} hidden bodies hidden")
    endif()
  endif()
  # The phases' times from the trace.
  file(STRINGS "${WORK}/${id}.trace" reading REGEX "file read: inputs found in [0-9.]+ s")
  file(STRINGS "${WORK}/${id}.trace" items REGEX "^import: \\[[0-9.]+\\] item [0-9]+:")
  file(STRINGS "${WORK}/${id}.trace" faces REGEX "^import: appearance of face .* in [0-9.]+ s$")
  if(NOT reading OR NOT items)
    list(APPEND problems "${id}: the trace has no reading time or no items")
    continue()
  endif()
  list(GET reading 0 reading)
  string(REGEX REPLACE ".* in ([0-9.]+) s.*" "\\1" reading "${reading}")
  # The replay's time is the trace's last time stamp, where the last item
  # ends: the last item's own line is where it starts, 0.00 s in a design
  # of three items whose last one, its only body, took 0.06 s (its reading,
  # 0.01 s under load, then counted as longer than the replay).
  # The largest stamp: workers' lines may come out of order. Only the stamps
  # themselves are listed: whole lines hold unbalanced brackets (an item's
  # inputs as JSON), inside which CMake does not split a list, so lines ran
  # together and most stamps were lost.
  file(READ "${WORK}/${id}.trace" trace_text)
  string(REGEX MATCHALL "\nimport: \\[[0-9.]+\\]" stamps "${trace_text}")
  set(replay "0.00")
  set(replay_max 0)
  foreach(line IN LISTS stamps)
    string(REGEX REPLACE "^\nimport: \\[([0-9.]+)\\]$" "\\1" stamp "${line}")
    hundredths("${stamp}" stamp_cs)
    if(stamp_cs GREATER replay_max)
      set(replay_max ${stamp_cs})
      set(replay "${stamp}")
    endif()
  endforeach()
  set(applying 0)
  foreach(line IN LISTS faces)
    string(REGEX REPLACE ".* in ([0-9.]+) s$" "\\1" s "${line}")
    hundredths("${s}" s)
    math(EXPR applying "${applying} + ${s}")
  endforeach()
  hundredths("${reading}" reading_cs)
  hundredths("${replay}" replay_cs)
  math(EXPR beside "${reading_cs} + ${applying}")
  message("f3d designs: ${id}: ${took} s in all, reading ${reading} s, replay ${replay} s, appearances "
          "${applying} cs; falling back: ${fell}")
  if(beside GREATER replay_cs)
    list(APPEND problems "${id}: reading (${reading} s) and the appearances (${applying} cs) took longer than the replay (${replay} s)")
  endif()
endforeach()
if(problems)
  string(REPLACE ";" "\n  " problems "${problems}")
  message(FATAL_ERROR "f3d designs:\n  ${problems}")
endif()

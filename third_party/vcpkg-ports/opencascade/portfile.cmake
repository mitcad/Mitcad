# SPDX-License-Identifier: MIT
# vcpkg's opencascade port (microsoft/vcpkg at the baseline in vcpkg.json)
# with Mitcad's patches 0006 and later (see ../README.md).

# MitCad (mitcad#7077): the feature `draw` builds OCCT's test program DRAWEXE
# with this port's options and patches, against the system's Tcl/Tk 8.6
# (vcpkg has Tcl 9 only). MITCAD_TCLTK_ROOT, an environment variable that
# MitCad's CMakeLists.txt sets, names the prefix they are installed under.
# Looked for before anything is downloaded or built, and only with the
# feature: OCCT itself would leave Tk out without a word.
set(MITCAD_DRAW_OPTIONS "")
if("draw" IN_LIST FEATURES)
    set(TCLTK_ROOT "$ENV{MITCAD_TCLTK_ROOT}")
    if(TCLTK_ROOT STREQUAL "")
        set(TCLTK_ROOT "/usr")
    endif()
    if(VCPKG_TARGET_ARCHITECTURE STREQUAL "arm64")
        set(TCLTK_MULTIARCH "aarch64-linux-gnu")
    else()
        set(TCLTK_MULTIARCH "x86_64-linux-gnu")
    endif()
    set(TCLTK_MISSING "")
    foreach(library IN ITEMS tcl tk)
        string(TOUPPER "${library}" LIBRARY_UPPER)
        set(TCLTK_INCLUDE_DIR "")
        foreach(folder IN ITEMS include/tcl8.6 include/tk8.6 include)
            if(TCLTK_INCLUDE_DIR STREQUAL "" AND EXISTS "${TCLTK_ROOT}/${folder}/${library}.h")
                # Another version's header (a Tcl 9 in include) does not count.
                file(STRINGS "${TCLTK_ROOT}/${folder}/${library}.h" TCLTK_VERSION_LINE
                    REGEX "^#[ \t]*define[ \t]+${LIBRARY_UPPER}_VERSION[ \t]+\"8\\.6\"")
                if(TCLTK_VERSION_LINE)
                    set(TCLTK_INCLUDE_DIR "${TCLTK_ROOT}/${folder}")
                endif()
            endif()
        endforeach()
        set(TCLTK_LIBRARY_DIR "")
        foreach(folder IN ITEMS "lib/${TCLTK_MULTIARCH}" lib64 lib)
            if(TCLTK_LIBRARY_DIR STREQUAL "" AND EXISTS "${TCLTK_ROOT}/${folder}/lib${library}8.6.so")
                set(TCLTK_LIBRARY_DIR "${TCLTK_ROOT}/${folder}")
            endif()
        endforeach()
        if(TCLTK_INCLUDE_DIR STREQUAL "")
            string(APPEND TCLTK_MISSING "\n  ${library}.h of version 8.6 in include/tcl8.6, include/tk8.6 or include")
        endif()
        if(TCLTK_LIBRARY_DIR STREQUAL "")
            string(APPEND TCLTK_MISSING "\n  lib${library}8.6.so in lib/${TCLTK_MULTIARCH}, lib64 or lib")
        endif()
        list(APPEND MITCAD_DRAW_OPTIONS
            "-D3RDPARTY_${LIBRARY_UPPER}_INCLUDE_DIR=${TCLTK_INCLUDE_DIR}"
            "-D3RDPARTY_${LIBRARY_UPPER}_LIBRARY_DIR=${TCLTK_LIBRARY_DIR}"
            "-D3RDPARTY_${LIBRARY_UPPER}_LIBRARY=${TCLTK_LIBRARY_DIR}/lib${library}8.6.so")
    endforeach()
    if(NOT TCLTK_MISSING STREQUAL "")
        message(FATAL_ERROR "opencascade[draw] (MITCAD_OCCT_DRAW) needs Tcl/Tk 8.6 with its headers. "
            "Not found under ${TCLTK_ROOT}:${TCLTK_MISSING}\n"
            "On Ubuntu and Debian: sudo apt install tcl8.6-dev tk8.6-dev. "
            "Elsewhere name its prefix with -DMITCAD_TCLTK_ROOT=<folder>, or turn MITCAD_OCCT_DRAW off.")
    endif()
    list(APPEND MITCAD_DRAW_OPTIONS -DBUILD_MODULE_Draw=ON -DUSE_TK=ON)
endif()

string(REPLACE "." "_" VERSION_STR "V${VERSION}")
vcpkg_from_github(
    OUT_SOURCE_PATH SOURCE_PATH
    REPO Open-Cascade-SAS/OCCT
    REF "${VERSION_STR}"
    SHA512 bbe7099071cbf5397940ebc6e66ec05f8023d5e5aae6142870e14b93aa6f8f94c30980ef421e717f0fbfbc23b3520c3ccfe8a939c4caba3ccbf325060e26eb52
    HEAD_REF master
    PATCHES
        0001-cmake-keep-build-use-vcpkg-explicit.patch
        0002-cmake-load-exported-package-dependencies.patch
        0003-image-remove-freeimage-msvc-autolink.patch
        0004-cmake-add-additional-path-extraction-for-OpenCASCADE.patch
        0005-drop-bin-letter.patch
        0006-shapeupgrade-unifysamedomain-seam-search-by-vertex.patch
        0007-brepcheck-analyzer-no-search-in-face.patch
        0008-brepcheck-wire-seam-edges-once-per-face.patch
        0009-bopalgo-face-face-adaptors-once-per-face.patch
        0010-brepblend-surfrst-line-on-both-restrictions.patch
        0011-chfi3d-fillet-edge-overflow.patch
        0012-chfi3d-closed-stripe-end-on-vertex.patch
        0013-chfi3d-overflow-across-faces-and-overlapping-roundings.patch
        0014-chfi3d-contact-along-face-edge.patch
        0015-brepblend-surfrst-smaller-step-on-failed-reframing.patch
        0016-chfi3d-rounding-rolls-on-anothers-contact-line.patch
        0017-chfi3d-contact-along-face-edge-ends-at-vertices.patch
        0018-chfi3d-corner-where-the-end-face-is-split-in-one-plane.patch
        0019-chfi3d-undone-moresurfdata-corner-fails.patch
        0020-chfi3d-crash-fixes.patch
        0021-chfi3d-corner-of-contour-closed-at-sharp-vertex.patch
        0022-chfi3d-round-edges-asked-for-near-tangent.patch
        0023-chfi3d-meeting-point-of-periodic-contact-lines.patch
        0024-chfi3d-order-of-periodic-kpart-surfaces.patch
        0025-chfi3d-end-cut-by-faces-around-a-cylinder-corner.patch
        0026-chfi3d-onsame-end-cut-by-several-faces.patch
        0030-standard-failed-allocation-throws.patch
        0031-osd-threadpool-failed-allocations-to-launching-thread.patch
        0032-ncollection-containers-intact-when-allocation-fails.patch
        0033-brepcheck-edge-curve-adaptor-per-context.patch
        0034-osd-signal-handler-recursive-mutex.patch
        0050-chfi3d-kpart-end-runs-into-end-face.patch
        0051-chfi3d-rolling-on-across-surfdatas.patch
        0052-chfi3d-rolling-start-beside-tangent-face.patch
        0053-chfi3d-corner-after-overflow-onto-face-beyond.patch
        0054-chfi3d-contact-along-a-part-of-a-face-edge.patch
        0055-chfi3d-kpart-blend-cut-by-face-beyond.patch
        0056-chfi3d-corner-cutting-the-last-two-walked-pieces.patch
        0057-chfi3d-kpart-gaps-in-order-across-closed-lines.patch
        0058-chfi3d-rounding-rolls-on-a-convex-far-edge.patch
        0059-chfi3d-kpart-blend-cut-by-the-face-at-the-end.patch
        0060-shapefix-intersecting-edges-once-per-face.patch
        0070-chfi3d-kpart-cut-to-end-where-the-narrow-face-vanishes.patch
        0071-chfi3d-kpart-cut-by-several-faces-beyond.patch
        0072-chfi3d-kpart-cuts-on-closed-spines.patch
        0073-chfi3d-kpart-pieces-over-a-hole-are-one-face.patch
        0074-chfi3d-walked-blend-cut-by-the-face-at-the-end.patch
        0075-blendfunc-constrad-rolling-ball-section.patch
        0076-chfi3d-extension-rolls-on-the-faces-own-surface.patch
        0077-chfi3d-walk-past-the-spine-ends-before-a-singular-section.patch
        0090-chfi3d-double-interference-at-vertex-kind.patch
        0091-topopebrepbuild-point-uses-within-array.patch
        0100-brepoffset-faces-vanishing-within-the-offset.patch
        0110-shapeupgrade-unifysamedomain-chain-not-concatenated.patch
        0120-brepcheck-face-wire-boxes-of-conics-past-their-range.patch
        0121-brepcheck-shell-orientation-edges-listed-once-per-face.patch
        0130-chfi3d-rounding-vanishing-at-a-tangent-end.patch
        0140-chfi3d-contact-along-a-closed-face-edge.patch
        0141-chfi3d-onsame-end-second-contact-beyond-the-edge.patch
        0142-chfi3d-kpart-cut-by-faces-beyond-that-grow.patch
        0143-chfi3d-chamfer-corner-beyond-the-common-face.patch
        0144-chfi3d-closed-contact-split-at-the-edges-vertex.patch
        0145-chfi3d-kpart-pieces-in-their-faces-periods.patch
        0146-chfi3d-kpart-pieces-one-face-round-a-closed-spine.patch
        0147-chfi3d-onsame-end-prolonged-along-a-seam.patch
        0148-chfi3d-chamfer-as-wide-as-a-ledge-along-a-line-and-an-arc.patch
        0149-chfi3d-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face.patch
        0150-chfi3d-onsame-corner-beside-a-split-face.patch
        0151-chfi3d-corner-on-an-end-face-split-in-one-plane.patch
        0152-chfi3d-closed-rolling-start-on-a-seam-vertex.patch
        0153-chfi3d-roundings-meeting-on-one-contact-line.patch
        0160-chfi3d-walked-blend-over-a-rounded-rim.patch
        0170-brepblend-surfrst-rolling-ball-and-pivot.patch
        0171-chfi3d-rolling-ball-turns-about-a-vertex.patch
        0172-chfi3d-rolled-blend-cut-by-the-face-at-the-end.patch
        0180-chfi3d-chains-stop-where-the-edges-turn.patch
        0190-chfi3d-consumed-face-round-a-closed-stripe.patch
        0200-chfi3d-walked-blend-about-a-standing-contact.patch
        0210-chfi3d-mitred-ends-at-a-short-sharp-edge.patch
        0211-chfi3d-end-cut-by-a-periodic-face-across-its-seam.patch
        0220-shapeupgrade-unifysamedomain-seams-half-a-period-apart.patch
        0230-chfi3d-contact-in-the-adjacent-face-period.patch
        0240-chfi3d-extension-on-the-faces-own-surface-away-from-its-seam.patch
        0241-chfi3d-roundings-meeting-across-a-notch.patch
        0250-chfi3d-walk-on-along-a-face-of-the-spine.patch
        0260-chfi3d-fillet-carried-across-a-notch-in-its-rim.patch
        0270-chfi3d-roundings-meeting-on-one-contact-line-of-a-face-going-on.patch
        0271-chfi3d-roundings-cut-by-each-other-where-their-contacts-cross.patch
        0280-chfi3d-onsame-end-where-the-face-at-the-end-turns-tangentially.patch
        0281-chfi3d-walk-round-the-vertex-past-a-short-edge.patch
        0282-chfi3d-end-cut-past-the-bounds-of-the-faces-at-the-end.patch
        0283-chfi3d-standing-end-piece-one-face-with-the-one-before.patch
        0290-chfi3d-walk-round-the-vertex-through-a-face-met-at-a-point.patch
        0291-chfi3d-end-past-the-spine-where-a-contact-ran-off-its-face.patch
        0300-chfi3d-prolonged-end-edge-across-the-opposite-faces-seam.patch
        0320-chfi3d-where-a-fillet-stops.patch
        0321-chfi3d-closed-rounding-consuming-its-face-ends-at-the-vertex.patch
        0322-chfi3d-open-stripe-end-at-the-vertex-of-the-edge-its-contact-runs-along.patch
        0330-chfi3d-which-corner-a-fillet-fails-at.patch
        0331-chfi3d-rounding-rolled-on-a-straight-edge-exactly.patch
        0340-chfi3d-onsame-end-cut-by-the-face-of-the-edge-the-ball-rolls-on.patch
        0341-chfi3d-rolling-blend-walked-again-across-a-seam-past-its-ends.patch
        0342-chfi3d-rounding-rolled-on-past-its-edge-cut-by-the-faces-at-the-ends.patch
        0350-chfi3d-regularity-only-where-the-faces-are-tangent.patch
        0351-chfi3d-closed-chain-consuming-a-face-all-round.patch
        0352-chfi3d-contact-on-a-face-beyond-at-an-acute-angle.patch
        0360-bopalgo-wiresplitter-tangent-edges-measured-at-one-distance.patch
        0380-chfi3d-chamfer-end-where-the-face-at-the-end-is-tangent-to-both-faces.patch
        0381-chfi3d-chamfer-guide-deformed-by-a-hundredth-of-its-distance-at-most.patch
        0390-chfi3d-rolling-ball-touches-the-next-edge-before-the-vertex.patch
        0391-brepblend-rstrst-rolling-ball-on-two-edges.patch
        0400-chfi3d-rounding-vanishing-at-its-end-stops-at-the-vertex.patch
        0401-chfi3d-end-cut-across-the-seam-line-of-a-periodic-face.patch
        0410-chfi3d-rounding-ending-in-the-face-it-runs-into.patch
        0420-chfi3d-kpart-round-a-closed-edge-on-a-face-with-a-stepped-seam.patch
        0430-chfi3d-rounding-rolls-before-another-roundings-face.patch
        0431-chfi3d-rolled-onsame-end-at-the-end-of-its-contact-curve.patch
        0432-chfi3d-roundings-crease-over-a-narrow-common-face.patch
        0440-chfi3d-contact-along-a-chain-of-edges-of-a-consumed-strip.patch
        0450-chfi3d-rounding-face-turning-tangentially-into-the-end-face.patch
        0460-chfi3d-onsame-end-on-an-edge-of-a-consumed-corner-face.patch
        0480-geomint-open-line-parts-beyond-its-vertices.patch
        0481-chfi3d-kpart-gap-across-a-closed-spines-start-split-there.patch
        0490-chfi3d-onsame-end-on-a-trimmed-face-past-its-bounds.patch
        0500-chfikpart-fillet-between-coaxial-surfaces-of-revolution.patch
        0501-chfi3d-kpart-cut-round-a-cut-out-under-an-overhanging-rim.patch
        0502-chfi3d-kpart-cut-by-the-end-face-over-a-gap.patch
        0503-chfi3d-two-roundings-meeting-on-an-edge-within-its-tolerance.patch
        0510-boptools-pcurve-into-the-period-inside-a-face-spanning-many.patch
        0511-inttools-fclass2d-every-copy-on-a-face-spanning-many-periods.patch
        0512-intcurvesurface-quadric-roots-sampled-by-knot-spans.patch
        0530-chfi3d-chamfer-guide-keeps-to-its-edges-at-the-blends-beside.patch
        0531-chfi3d-chamfer-wider-than-a-narrow-face-cut-by-the-faces-beyond.patch
        0540-chfi3d-rounding-running-on-into-an-earlier-roundings-tube.patch
        0550-chfi3d-end-over-pieces-where-the-end-faces-edge-is-in-two.patch
        0560-boptools-pcurve-checked-at-its-own-copy-in-the-face.patch
        0580-chfi3d-kpart-contact-along-a-concave-edge-off-its-face.patch
        0581-chfi3d-roundings-joined-across-a-rib-with-square-sides.patch
        0590-shapeupgrade-unifysamedomain-wire-repeating-itself-given-up.patch
        0591-adaptor3d-bspline-samples-within-the-adaptors-range.patch
        0592-shapeupgrade-unifysamedomain-planarity-once-per-surface.patch
        0593-extrema-genextps-grid-of-very-many-knot-spans-sampled-evenly.patch
        0600-chfi3d-onsame-end-cut-along-its-side-by-the-face-at-the-end.patch
        0620-chfi3d-contact-off-its-face-before-the-end-rolls-on-the-edge.patch
        0650-chfi3d-kpart-cut-by-a-long-chain-of-faces-beyond.patch
        0651-chfi3d-walk-from-a-seam-and-extension-ending-where-it-fails.patch
        0670-chfi3d-standing-ball-sphere-in-a-gap-between-pieces.patch
        0671-chfi3d-kpart-chamfer-cut-across-its-width-by-faces-beyond-at-both-ends.patch
        0680-shapeupgrade-unifysamedomain-faces-round-a-period-without-winding.patch
        0690-chfi3d-end-on-a-face-along-the-line-of-its-seam.patch
        0691-chfi3d-onsame-end-on-a-tangent-face-the-crossing-nearest-the-corner.patch
        0692-chfi3d-kpart-contact-end-within-a-vertex-tolerance-at-the-vertex.patch
        0720-chfi3d-face-at-the-end-passed-wholly-beyond-is-consumed.patch
        0721-chfi3d-onsame-prolonged-edge-own-curve-on-both-surfaces.patch
        0700-chfi3d-blends-cut-by-a-narrow-face-they-roll-over.patch
        0740-chfi3d-end-face-split-round-the-vertex-pieces-of-one-surface.patch
        0741-chfi3d-kpart-contact-end-at-a-vertex-on-the-edge-to-the-spines-end.patch
        0742-chfi3d-guide-past-an-open-end-along-the-end-edges-own-curve.patch
        0750-chfi3d-thread-crest-rounded-on-both-edges-cut-by-the-ends.patch
        0770-chfi3d-rolling-on-an-edge-into-the-end-vertex-where-it-vanishes.patch
        0771-chfi3d-contour-stops-where-the-rounding-vanishes.patch
        0772-chfi3d-stripes-joined-across-a-corner-of-the-solid.patch
        0790-chfi3d-tangent-end-face-cuts-the-blend-back-along-the-stripe.patch
        0800-chfi3d-onsame-cap-points-in-one-period-of-a-stored-cylinder.patch
        0801-chfi3d-tangent-faces-within-ten-times-the-edge-tolerance.patch
        0802-chfi3d-contact-on-its-own-edge-near-a-vertex-passes-it.patch
        0803-chfi3d-onsame-cap-leaving-the-prolongation-tangentially.patch
        0820-chfi3d-stripes-joined-across-a-corner-one-face-each.patch
        0821-chfi3d-lens-rounded-on-both-edges-s-shaped-section.patch
        0822-chfi3d-rounding-rolling-on-both-edges-into-a-lens-end.patch
        0840-chfi3d-contour-never-takes-its-own-edge-again.patch
        0860-chfi3d-contour-runs-on-into-a-near-tangent-edge-asked-for.patch
        0861-chfi3d-contact-at-the-vertex-where-the-blend-vanishes-cuts-the-own-edge.patch
        0880-chfi3d-start-across-a-strip-the-ball-cannot-touch.patch
        0890-chfi3d-onsame-end-across-a-sliver-at-the-vertex.patch
        0891-chfi3d-bridge-over-a-gap-round-a-closed-spine-and-across-its-start.patch
        0870-chfi3d-contact-off-a-narrow-face-across-its-tangent-edge-keeps-its-surface.patch
        0900-chfi3d-walked-onsame-piece-generated-by-the-spine-edges.patch
        0901-chfi3d-cap-intersection-ends-where-the-walk-first-passes-the-end.patch
        0902-chfi3d-rounding-vanishing-where-its-contact-crosses-onto-a-tangent-face.patch
        0903-chfi3d-rolling-contact-crossing-onto-the-next-spine-face-goes-on.patch
        0904-chfi3d-rounding-rolled-on-past-one-end-along-a-line-or-circle.patch
        0905-chfi3d-ball-turning-about-a-vertex-of-the-edges-it-rolls-on.patch
        0906-chfi3d-next-overflow-start-where-the-first-walk-fails.patch
        0907-brepblend-pivot-released-where-a-step-lands-on-the-tangency.patch
        0908-chfi3d-overflow-start-sampled-finer-where-none-is-found.patch
        0909-chfi3d-rounding-vanishing-a-hair-short-of-the-vertex-it-rolls-into.patch
        0920-chfi3d-radius-law-of-the-callers-along-a-contour.patch
        0910-chfi3d-onsame-cap-from-the-contacts-point-on-the-prolonged-edge.patch
        0911-chfi3d-onsame-end-where-the-face-at-the-end-goes-on-tangentially.patch
        0930-chfi3d-rounding-riding-anothers-contact-line-against-it.patch
        0931-chfi3d-seam-run-on-to-a-corners-cut-past-its-end.patch
        0932-chfi3d-walk-cut-before-a-singular-section-ends-there.patch
        0933-chfi3d-ends-joined-over-a-narrow-face-that-pokes-through-the-blend.patch
        0940-chfi3d-rounding-over-a-narrow-face-cut-by-the-face-beyond-its-concave-edge.patch
        0941-chfi3d-kpart-chain-crossings-in-the-period-after-the-gaps-start.patch
        0942-shapefix-intersecting-wires-cut-reported-only-where-cut.patch
        0950-chfi3d-roundings-consuming-the-face-between-them-meet-on-one-contact-edge.patch
        0951-chfi3d-rounding-ending-at-a-step-back-of-its-wall-closes-with-a-torus.patch
        0960-projlib-projection-boundary-bisection-stops-at-adjacent-parameters.patch
        0961-chfi3d-rounding-vanishing-where-its-walk-stopped-on-its-own-edge.patch
        0962-chfi3d-step-end-torus-cut-on-its-direct-frame-and-only-at-a-recess.patch
        0970-chfi3d-chain-past-a-wall-corner-tighter-than-the-ball-vertex-blend-and-torus.patch
        0980-chfi3d-rounding-across-slight-creases-of-its-faces-at-one-section.patch
        0990-chfi3d-rolled-end-cut-by-the-faces-at-the-end-past-the-balls-tangency.patch
        1000-chfi3d-chamfer-across-a-slight-concave-crease-over-a-narrow-face-grown-faces-continued.patch
        1001-chfi3d-guide-stretch-only-where-the-spine-turns-at-the-vertex.patch
        1010-chfi3d-kpart-closed-rim-gap-round-to-its-own-first-edge.patch
        1011-chfi3d-intersection-at-end-across-the-end-faces-seam-in-one-period.patch
        1020-chfi3d-kink-into-a-face-going-on-smoothly-into-the-end-face-also-at-a-pieces-start.patch
        1030-geomfill-guide-trihedron-ac-second-derivative-of-the-binormal.patch
        1040-shapeupgrade-unifysamedomain-signed-angle-to-a-reversed-axis.patch
        1050-shapefix-self-intersecting-wire-edges-read-once.patch
        1060-chfi3d-under-anothers-ball-not-past-its-other-face.patch
        1070-brepmesh-delabella-exact-signs.patch
        1080-brepmesh-delabella-exact-signs-in-place.patch
        1081-brepmesh-face-checker-wire-boxes.patch
        1090-chfi3d-sharp-edge-limited-only-by-a-common-point-on-it.patch
        1100-chfi3d-two-corner-common-points-at-a-vertex-of-the-pivot.patch
        1110-chfi3d-first-end-snapped-onto-a-closed-edges-vertex-on-a-periodic-face.patch
        1120-chfi3d-guide-wholly-past-an-end-of-the-spine-is-its-straight-extension.patch
        1130-brepoffset-offsets-tangent-past-the-end-keep-the-branch-along-the-crease.patch
        1140-chfi3d-cut-to-end-past-the-vertex-along-a-tangent-edge.patch
        1160-brepoffset-images-meeting-along-a-tangential-edge-meet-where-they-cross-its-offset.patch
        1170-chfi3d-cut-to-end-past-the-vertex-along-faces-meeting-on.patch
        1180-brepoffset-extended-edge-keeps-a-pcurve-on-its-curve-where-reprojection-fails.patch
        1190-brepoffset-offsets-tangent-inside-keep-the-branch-and-its-continuation.patch
        1200-brepoffset-c2-extension-across-a-tangential-side.patch
        1210-brepfilletapi-rounding-over-slot-mouths-touching-the-top-along-a-crest.patch
        1220-chfi3d-ball-pivots-about-a-crease-at-the-end.patch
        1230-chfi3d-rolls-before-a-blend-curving-away-as-fast-as-the-ball.patch
        1240-chfi3d-short-end-walked-on-until-both-contacts-leave.patch
        1270-shapefix-shell-closed-shell-found-as-faces-are-added.patch
        1280-bopalgo-stick-vertices-of-face-pairs-by-an-index.patch
        1281-brepclass3d-edge-faces-mapped-only-where-the-line-meets-an-edge.patch
        1282-brepclass3d-face-intersectors-made-beside-each-other.patch
        1283-intcurvesface-only-points-in-range-classified.patch
        1284-bopalgo-buildersolid-solid-edges-mapped-once-for-its-holes.patch
        1285-brepclass3d-point-classified-along-fixed-lines-once-the-segments-run-out.patch
        1290-chfi3d-cut-to-end-past-the-vertex-not-on-a-face-closed-round-its-axis.patch
        1300-chfi3d-concave-crease-beyond-judged-at-the-edge.patch
        1301-chfi3d-walk-ends-where-a-contact-reaches-the-next-analytic-piece.patch
        1302-chfi3d-narrow-parts-pieces-generated-by-their-spine-edges.patch
        1310-chfi3d-kpart-blend-runs-past-the-end-where-the-end-face-goes-on-tangentially.patch
        1311-chfi3d-onsame-end-walked-on-past-the-end-of-an-extruded-stretch.patch
        1320-blend-walking-vanishing-end-keeps-the-walk-parameter.patch
        1330-chfi3d-onsame-prolongation-along-a-seam-not-split-at-its-start.patch
        1331-chfi3d-onsame-opposite-contact-ending-on-the-prolonged-edge-cuts-it.patch
        1332-chfi3d-periodic-contact-end-kept-at-its-end-of-a-whole-period.patch
        1340-chfi3d-rounding-rides-on-a-part-of-another-contact.patch
        1350-chfi3d-rounding-over-a-slight-concave-crease-cut-by-the-face-beyond.patch
        1351-chfi3d-splitkpart-last-end-keeps-its-pieces-as-the-first.patch
        1352-chfi3d-kpart-past-end-piece-one-face-with-the-end-piece.patch
        1370-chfi3d-roll-over-a-sliver-past-the-seam-of-the-other-contacts-face.patch
        1390-blendfunc-constrad-centre-picks-the-ball-where-the-mid-point-lies-on-the-guides-axis.patch
        1400-chfi3d-convex-and-concave-roundings-crossing-before-a-smooth-common-end-overlap.patch
        1401-chfi3d-vanishing-end-on-a-periodic-faces-seam-kept-in-the-contacts-period.patch
        1402-chfi3d-end-walked-into-a-vanishing-end-taken-for-it-at-any-radius.patch
        1410-geomfill-constrainedfilling-field-not-judged-where-it-vanishes.patch
        1380-chfi3d-concave-chain-through-a-corner-tighter-than-the-ball-closed-by-the-corner-s-own-ball.patch
        1381-chfi3d-wide-surface-of-a-trimmed-surface-is-its-basis.patch
        1420-chfi3d-strip-edge-rolled-on-past-its-end-cut-by-a-transition-piece.patch
        1440-chfi3d-walk-guided-along-the-balls-centres-where-the-spine-folds.patch
        1460-chfi3d-end-crossing-of-a-periodic-edge-taken-in-the-edges-period.patch
        1470-chfi3d-periodic-contact-endpoints-snapped-before-splitting.patch
        1480-chfi3d-and-brepoffset-use-current-occt-apis.patch
        1490-chfi3d-walk-back-to-the-spines-first-end-stepped-by-its-own-stretch.patch
        1430-chfi3d-ball-rolled-on-a-convex-edge-into-the-end-face-cut-from-its-turn.patch
        1500-chfi3d-convex-chain-into-a-mitre-of-tighter-roundings-closed-by-their-balls-torus.patch
        1520-blendfunc-constrad-ball-staying-put-between-tubes-walked-in-the-guides-normal-plane.patch
        1521-chfi3d-ball-staying-put-at-a-plane-walked-its-point-contact-along-no-edge.patch
        1522-chfi3d-walked-blend-split-only-where-its-contacts-meet.patch
        1523-blendfunc-constrad-ball-staying-put-between-tubes-within-a-tolerance.patch
        1530-chfi3d-walk-onto-a-tight-tangent-face-at-the-end-rolls-on-cut-to-a-point.patch
        1540-chfi3d-tight-tangent-end-walked-and-cut-pieces-one-face.patch
        1560-chfi3d-rim-contact-split-where-it-runs-along-a-foot-roundings-edge.patch
        1570-chfi3d-point-end-on-an-edge-at-the-vertex-runs-the-seam-on.patch
        1571-chfi3d-kpart-cut-end-on-a-periodic-face-in-the-period-of-its-other-end.patch
        1572-chfi3d-kpart-cut-piece-on-the-end-edge-one-face-with-its-rest.patch
        1580-chfi3d-blend-run-on-past-the-end-over-both-faces-cut-by-the-faces-round-the-end.patch
        1581-chfi3d-end-cut-on-a-face-the-way-round-inside-it.patch
        1590-chfi3d-tight-corners-at-a-cylinders-rim-and-at-an-obtuse-wall-closed-by-the-rims-ball.patch
        1600-chfi3d-walk-ends-at-the-next-analytic-piece-only-where-both-contacts-reach-it.patch
        1601-chfi3d-two-stripes-meet-at-the-section-of-an-earlier-roundings-ball-that-stays-put.patch
        1610-chfi3d-standing-ball-section-where-the-normal-planes-pass-forwards.patch
        1611-chfi3d-two-corner-cut-on-a-periodic-pcurve-not-cut-to-its-period.patch
        1620-chfi3d-ball-turned-about-a-crease-at-its-end-vertex-into-the-end-face.patch
        1640-chfi3d-ride-on-a-contact-line-the-other-way-its-side-on-the-face-and-its-corners.patch
        1641-chfi3d-rider-ending-where-the-line-ends-on-the-arc-from-its-vertex.patch
        1642-chfi3d-face-consumed-between-rides-with-corners-at-both-ends.patch
        1650-chfi3d-rounding-of-an-edge-another-rolls-on-all-along-dropped.patch
        1651-chfi3d-corner-of-a-rolling-blend-and-a-blend-on-the-face-it-consumes.patch
        1652-chfi3d-contact-cut-to-one-point-by-the-corners-at-both-ends.patch
        1653-chfi3d-three-blends-cut-by-each-other-where-one-rolls-on-the-consumed-faces-edge.patch
        1654-chfi3d-plate-of-a-corner-with-a-rider-oriented-from-a-stripe-riding-on-no-line.patch
        1655-chfi3d-roundings-consuming-a-face-whose-edges-are-all-rounded-meet-on-one-contact-edge.patch
        1656-chfi3d-curve-left-by-a-stripe-cut-to-nothing-in-the-period-of-the-corner-surface.patch
        1657-chfi3d-corner-of-three-curves-marched-the-way-keeping-inside-the-contacts.patch
        1658-chfi3d-the-rounding-whose-contact-lies-nearer-its-edge-rides-a-ride-of-no-width-drops-the-rider.patch
        1659-chfi3d-corner-of-three-cut-by-each-other-where-a-stripe-is-cut-at-a-ride-line-at-both-ends.patch
        1661-brepfill-trim-shell-corner-each-seam-ends-where-it-crosses-the-other-side.patch
        1662-brepoffsetapi-pipe-shell-mitred-corners-from-a-ten-thousandth-radian.patch
        1663-brepfill-trim-shell-corner-mitre-along-the-bisector-plane-where-the-sides-intersection-breaks-up.patch
        1664-brepfill-sweep-sides-extended-past-a-corner-as-the-prisms-of-their-end-sections.patch
        1665-bopds-paves-of-an-edge-whose-blocks-do-not-chain.patch
        1666-brepfill-trim-shell-corner-round-along-the-bisector-plane-where-the-sides-intersection-breaks-up.patch
        1670-chfi3d-end-crossing-on-the-next-edge-of-the-faces-common-boundary.patch
        1680-chfi3d-corner-join-face-classifier-set-up-once-per-face.patch
        1690-brepblend-line-points-read-by-index-in-constant-time.patch
        1691-intcurvesurface-surface-polyhedra-made-once-per-face.patch
        1695-inttools-wline-decomposition-reads-no-point-past-the-line-ends.patch
        1700-chfi3d-walked-end-runs-on-over-the-flat-stretch-beyond-a-curved-wall.patch
        1082-brepmesh-delabella-cocircular-start-beyond-any-contour-edge.patch
        1703-chfi3d-regular-limit-normal-at-singular-end.patch
        1701-chfi3d-contact-of-no-length-joined-with-none-and-blends-in-no-solid-no-result.patch
        1710-chfi3d-overlapping-chains-judged-by-the-spine-edges-their-blends-are-on.patch
        1711-chfi3d-corner-parse-meeting-an-edge-twice-fails.patch
        0173-chfi3d-stripe-computed-again-with-occt-inverse-where-rolling-walk-fails.patch
        1720-chfi3d-rounding-rides-tangent-on-an-earlier-roundings-blend.patch
        1721-chfi3d-rounding-rides-tangent-on-an-earlier-roundings-blend-part-of-the-way.patch
        1722-chfi3d-tangent-ride-ending-at-a-corner-with-one-more-rounding.patch
        1723-chfi3d-tangent-ride-corner-of-three-blends.patch
        1724-chfi3d-tangent-ride-between-two-crossings.patch
        1725-chfi3d-tangent-ride-between-two-crossings-of-a-closed-rider.patch
        1726-chfi3d-under-anothers-ball-only-where-its-own-ball-is-found.patch
        1727-chfi3d-ride-onto-the-corner-at-the-other-stripes-other-end.patch
        1728-chfi3d-ride-on-the-other-stripe-at-an-end-where-the-face-between-narrows-to-nothing.patch
        1729-chfi3d-end-inside-the-stretch-another-blend-takes-away-fails.patch
        1730-chfi3d-kpart-contact-end-at-a-vertex-only-within-its-own-tolerance.patch
        1760-blendfunc-constrad-ball-beyond-its-support-walked-in-the-guides-normal-plane.patch
        1770-chfi3d-start-of-a-rounding-along-a-knife-edge.patch
        1780-chfi3d-convex-and-concave-roundings-crossing-before-ends-joined-by-a-sharp-edge.patch
        1781-chfi3d-corners-of-three-stripes-before-corners-of-two.patch
        1790-chfi3d-corner-where-a-knife-edge-runs-on-along-its-line-refused.patch
        1800-chfi3d-analytic-line-round-the-period-outside-a-blends-domain-passed-over.patch
        1801-chfi3d-corner-set-back-past-a-short-sharp-edge-walks-over-its-vertex.patch
        1802-brepblend-walk-whose-first-point-lies-on-a-restriction-ends-there.patch
        0871-chfi3d-stripe-end-curve-follows-a-run-walked-again.patch
        1803-chfi3d-border-from-a-point-walked-onto-leaves-it-at-no-set-angle.patch
        1804-brepmesh-polygons-crossing-at-a-cusp-of-a-wire-untangled.patch
        1810-hlr-polygonal-hiding-pass-in-parallel-through-a-grid-of-the-hiding-faces.patch
        1696-chfi3d-narrow-face-try-refused-by-its-analytic-pieces-walks-no-guide-past-the-spine.patch
        1850-chfi3d-rounding-wider-than-a-walls-top-rolls-on-its-inner-edge-cut-by-the-slope-past-its-end.patch
        1860-chfi3d-torus-corner-with-unequal-sides-runs-on-to-where-the-smaller-blend-crosses-it.patch
        1820-stepcafcontrol-sub-shape-names-skip-what-the-reader-left-unresolved.patch
        1830-chfi3d-end-cut-across-the-faces-beside-a-tangent-face.patch
        1840-tkopengl-lines-wider-than-a-pixel-in-a-core-profile-drawn-as-quads.patch
        1805-chfi3d-corner-of-one-rounding-sets-back-along-its-concave-edges-only.patch
        2031-tkopengl-window-less-egl-context-draws-into-its-default-fbo-not-the-back-buffer.patch
        2140-brepoffset-crease-fading-into-a-smooth-face-keeps-its-branch-alone.patch
        2141-chfi3d-trace-of-the-walk-of-a-rounding.patch
        2142-chfi3d-no-start-on-a-section-narrower-than-a-vanishing-end.patch
        2143-brepoffset-apex-cut-only-where-its-construction-has-a-solution.patch
        2170-bopalgo-wiresplitter-vertex-met-a-period-apart.patch
        2050-brepoffset-intersection-round-a-periodic-curve-trimmed-over-its-edges-across-the-origin.patch
        1870-brepblend-approximation-solves-sections-on-the-walked-ball.patch
        2228-chfi3d-rounding-whose-contact-line-folds-walked-in-pieces-the-twisted-one-filled-between-its-neighbours.patch
        2291-chfi3d-tight-rim-corner-obtuse-by-the-walls-normal-at-the-ball.patch
        2284-brepgprop-gauss-joints-of-a-faces-pcurves-integrated.patch
        2229-chfi3d-cap-leaving-the-end-face-across-a-tangent-edge-cut-by-the-face-beyond.patch
        2306-chfi3d-corner-of-four-chamfers-meeting-in-a-plane-closed-by-a-planar-face.patch
        2272-brepblend-walk-ending-on-both-restrictions-takes-a-closed-guides-end-only-near-it.patch
        2300-brepblend-no-twist-at-a-section-of-no-width.patch
        2301-chfi3d-contact-end-on-an-arc-not-taken-at-a-crossing-farther-away.patch
        2302-brepblend-walk-end-on-a-restriction-in-the-period-of-the-walk.patch
        2303-chfi3d-no-split-of-a-blend-at-a-minimum-of-noise-in-its-vanishing-end.patch
        2383-brepoffset-crease-split-in-several-edges-trimmed-once-and-oriented-in-each-face.patch
        2384-intwalk-walk-end-put-on-a-boundary-within-a-room-scaled-to-the-parameter-range.patch
        2415-brepoffset-seam-only-where-the-face-has-it-twice-and-an-intersection-chain-kept-whole.patch
        2365-chfi3d-kpart-cut-across-the-seam-of-a-holes-wall-under-the-blend.patch
        2418-brepoffset-crease-turning-inside-its-edge-joined-across-the-tangency-and-a-vanishing-tip-cut.patch
        2433-brepoffset-face-vanishing-beside-a-removed-face-closed-by-it.patch
        2463-brepoffset-arc-join-face-vanishing-beside-a-removed-face.patch
        2462-brepoffset-wall-strip-at-a-removed-face-met-tangentially.patch
        2457-brepoffset-spindle-torus-enlarged-up-to-its-apexes-and-no-shape-reported.patch
        2488-brepoffset-arc-join-tubes-and-corners-between-faces-of-different-offsets.patch
        2494-brepoffset-rounding-of-chained-sides-vanishing-beside-a-removed-face.patch
        2535-brepoffset-arc-join-wall-across-vanishing-faces-to-a-chain-of-cap-edges.patch
        2542-brepoffset-crease-split-at-a-sphere-pole-cut-there.patch
        2623-shapeupgrade-unifysamedomain-trim-on-the-periodic-bspline-made.patch
        2582-chfi3d-whole-rims-rounded-closing-a-cap-to-a-pole-or-taking-every-face-away.patch
        2539-hlr-polygonal-hiding-by-faces-seen-edge-on.patch
        2631-brepoffset-intersection-piece-nearest-to-its-edge-kept.patch
        2713-chfi3d-rounding-end-taking-a-narrow-face-away-ended-on-the-faces-beyond.patch
        2714-chfi3d-closed-contact-along-an-arc-of-its-faces-boundary-and-inside-it.patch
        2715-bopalgo-removefeatures-gap-closed-by-the-faces-beyond-the-adjacent-ones.patch
        2751-brepoffset-input-check-of-a-located-face-in-its-surfaces-frame.patch
        2768-chfi3d-rounding-end-at-a-crease-of-its-wall.patch
        2770-brepoffset-equal-cylinders-joined.patch
        2800-brepoffset-turned-over-piece-of-a-crease-and-seam-met-on-its-second-pcurve.patch
        2459-bopalgo-defeaturing-adjacent-face-extension-limit.patch
        2850-brepoffset-equal-cylinders-joined-arc-join.patch
        2698-brepoffset-kept-offset-on-the-cap-closed-where-the-vanishing-offset-meets-it.patch
        2858-chfi3d-meeting-point-of-two-periodic-contact-lines.patch
        2933-chfi3d-chamfer-end-section-at-reflex-vertex.patch
        2934-inttools-line-end-at-a-pole-keeps-the-lines-own-angle.patch
        2970-chfi3d-rounding-runs-on-over-a-notch-in-its-loop.patch
        2972-chfi3d-contour-stops-at-the-selected-edges-in-a-tangent-chain.patch
        2878-chfi3d-kpart-end-not-cut-to-a-point-on-a-rounded-edge.patch
        2971-draft-free-form-extruded-faces.patch
        3080-draft-vertex-placement-on-parallel-and-closed-curves.patch
        3038-chfi3d-rounds-and-chamfers-left-by-2970.patch
        2979-bop-crossings-near-the-closing-vertex-of-a-closed-edge.patch
        3037-boolean-near-seams-and-tangency.patch
        2993-chfi3d-guide-straight-past-an-end-span-on-the-spines-extension.patch
        3115-seam-crossed-by-a-feature-taken-away-merge-and-draft.patch
        3163-chfi3d-corner-of-two-chamfers-across-tangent-edges.patch
        3165-chfi3d-end-cut-across-a-seam-running-a-period-up.patch
        3056-chfi3d-overflow-section-near-its-faces.patch
        3304-chfi3d-end-cut-and-corner-across-a-stripe-split-at-a-seam.patch
        3305-chfi3d-under-anothers-ball-only-inside-its-other-contact.patch
        3172-blend-walk-end-on-a-seam-and-offset-cap-split-by-a-notch.patch
        3171-intcurvesurface-quadric-roots-next-to-an-end.patch
        3427-chfi3d-chamfer-guide-piece-of-a-notch-as-wide-as-its-radius.patch
        3425-chfi3d-variable-radius-past-a-reflex-vertex-at-its-end-radius.patch
        3296-hlr-polygonal-segments-of-a-triangulation-past-the-estimate.patch
        2968-brepoffset-branch-past-a-seam-added-only-where-new.patch
        3426-chfi3d-chamfer-across-a-hole-beside-its-edge.patch
        3433-chfi3d-rim-piece-shorter-than-a-step-between-a-seam-and-a-notch.patch
        3383-chfi3d-contact-on-an-edge-past-a-cut-away-extension-no-longer-on-it.patch
        3443-brepoffset-section-across-a-closed-sides-seam-beside-a-notch.patch
        3385-brepfilletapi-chamfer-says-where-it-fails.patch
        3482-chfi3d-walked-piece-keeps-its-start-inside-the-face-on-a-closed-spine.patch
        3442-brepoffset-offset-face-beside-a-closed-sides-seam.patch
        3384-brepoffset-connected-intersection-of-an-edge-without-an-image.patch
        3578-chfi3d-full-round-of-closed-chains-meeting-on-one-contact-line.patch
        3459-draft-defeatured-rim-vertex-and-drafted-rim-rounding.patch
        3576-brepoffset-edge-image-vanishing-inside-a-notchs-offset.patch
        3382-bop-seam-edge-along-a-tools-face-within-tolerance.patch
        3500-chfi3d-variable-radius-walk-on-a-short-wall-past-a-reflex-vertex.patch
        3574-chfi3d-variable-radius-law-without-swings-and-run-on-cut-at-a-regular-section.patch
        3470-chfi3d-chamfer-of-a-cone-rim-and-notch-beside-the-seam.patch
        3597-draft-side-extruded-off-the-pull-direction.patch
        2992-brepblend-walk-turning-about-a-still-point-of-the-edge-gets-its-transitions.patch
        3599-brepoffset-face-of-smooth-edges-loops-made-of-their-images.patch
        3375-chfi3d-stripe-ending-where-its-two-faces-meet-again.patch
        3689-chfi3d-ball-rolls-on-a-cliff-before-tangent-faces-beyond.patch
        3680-chfi3d-two-corner-of-ends-on-walls-either-side-of-a-short-piece.patch
        3484-chfi3d-bevel-corner-beside-a-torus-seam.patch
        3306-chfi3d-chamfer-across-tangent-edges-on-through-a-seam-vertex.patch
        3561-font-fallback-face-of-every-unicode-subset.patch
        3757-brepblend-step-leaving-a-face-over-a-cut-out.patch
        3708-chfi3d-plate-rounded-top-then-bottom-at-half-its-thickness-past-corners-of-that-radius.patch
        3749-chfi3d-walk-past-a-spline-face-again-on-its-tangent-run-on.patch
        3755-draft-closed-rim-whole-turn-and-seam-within-its-tolerance.patch
        3638-bop-section-line-beside-a-seam-within-tolerance.patch
        3788-chfi3d-rim-stripe-ending-at-a-torus-seam-beside-a-notch.patch
        3527-brepoffset-offset-of-a-rounded-twisted-loft.patch
        3780-chfi3d-chamfer-stopped-at-the-ends-of-its-edges-beside-a-rounded-rim.patch
        3725-brepoffset-shell-offsets-at-a-closed-sides-seam.patch
        3798-chfi3d-variable-rounding-vanishing-where-its-radius-is-zero.patch
        3782-chfi3d-rim-contour-ending-in-a-sliver-past-a-seam-vertex.patch
        3814-chfi3d-corner-ends-on-the-pivot-a-little-apart-met-at-one-point.patch
        3784-chfi3d-half-torus-rim-chamfer-beside-the-seam.patch
        3844-brepoffset-shell-offset-of-a-closed-chamfer-band-at-a-sides-seam.patch
        3816-chfi3d-rim-rounding-across-a-torus-seam-consuming-a-notch-edge.patch
        3843-draft-vertex-at-a-tangent-edge-not-encoded.patch
        3781-chfi3d-contact-past-a-short-edge-to-the-other-stripes-prolongation.patch
        3887-chfi3d-knife-edge-plane-cylinder-ball-on-the-faces-side.patch
        3876-chfi3d-rim-chamfer-with-the-notch-before-a-torus-seam.patch
        3863-chfi3d-rounding-end-past-a-narrow-ledge-capped.patch
        3897-breptools-mirror-copy-wires-in-reverse-order.patch
        3939-chfi3d-bevel-consuming-a-short-edge-between-converging-edges.patch
        3936-chfi3d-rounding-where-its-wall-closes-to-zero-height.patch
        3879-brepoffset-outward-offset-of-a-closed-chamfer-band-at-a-sides-seam.patch
        3711-chfi3d-end-across-a-tangent-seam-of-the-end-faces.patch
        3965-chfi3d-consumed-short-edge-beside-a-contact-starting-outside-the-face.patch
        3983-chfi3d-consumed-short-edge-whose-neighbours-traces-cross-outside-the-face.patch
        3972-chfi3d-chamfer-free-end-at-a-cut-breaking-its-loop.patch
        3818-bopalgo-removefeatures-trims-and-retry-stopped-by-a-user-break.patch
        3818-intpatch-singular-boundary-sampling.patch
        3739-chfi3d-seam-and-notch-edge-as-one-boundary-at-a-pieces-end.patch
        3991-brepoffset-thick-solid-faces-put-aside.patch
        3898-geomfill-gordon-rational-network-with-polynomial-curves-and-unequal-contact-weights.patch
        3765-chfi3d-contour-stops-where-its-faces-meet-again-tangent.patch
        4043-chfi3d-full-round-of-a-rim-whose-contacts-part-round-a-notch.patch
        4018-chfi3d-chamfer-of-a-tabs-foot-wider-than-the-tab-cut-by-its-sides.patch
        3880-brepoffset-faces-met-at-a-vertex-moved-apart-get-their-edge.patch
        4147-chfi3d-stripe-with-both-ends-at-one-vertex.patch
        4044-chfi3d-carried-end-corner-across-a-closed-sides-seam.patch
        4066-chfi3d-carried-end-seam-cut-apart-from-the-end-edge.patch
        4164-brepoffset-section-run-kept-past-a-seam-the-edge-does-not-cross.patch
        4171-chfi3d-rim-full-round-whose-stripes-part-at-other-points.patch
        4174-chfi3d-walked-blend-about-an-axis-is-a-torus.patch
        4161-chfi3d-bevels-meeting-on-one-contact-line-between-corners.patch
        4140-chfi3d-chamfer-guide-within-a-thousandth-of-its-distance-ends-bent-over-it.patch
        4180-intcurve-unresolved-tangency-zone-of-curves-apart.patch
        4194-brepoffset-thick-solid-step-of-a-removed-face.patch
        4214-brepfill-filling-approximation-keeps-tangency-along-g1-bounds.patch
        4019-breptools-bopalgo-seam-vertex-met-within-its-tolerance-on-the-face.patch
        4249-geombndlib-periodic-bspline-box-of-a-range-shorter-than-the-parametric-confusion.patch
        4265-chfi3d-rounding-end-cut-by-the-end-face-from-where-its-contact-left-the-wall.patch
        3686-chfi3d-rounding-through-a-chamfer-mitre.patch
        4257-brepoffset-thick-solid-of-a-notched-surface-of-extrusion.patch
        4292-chfi3d-chamfer-join-guide-forty-sizes-along-the-far-piece.patch
        3038b-chfi3d-tangent-edge-chamfer-start-into-each-face.patch
        4259-brepoffset-thick-solid-of-a-side-split-at-its-closure.patch
        4314-chfi3d-rounding-rolled-past-convex-edges-cut-by-the-faces-beyond.patch
        4364-brepfill-offset-wire-lone-circle-of-any-radius-needs-no-bisectors.patch
        3996-chfi3d-kpart-cut-across-a-seam-to-the-end-on-the-other-contact.patch
        4307-brepoffset-thick-solid-dome-through-a-slanted-side.patch
        4166-brepoffset-thick-solid-tangent-cap-crossed-past-its-edges.patch
        4353-chfi3d-rounding-end-faces-along-the-cut-from-edges-away-from-the-vertex.patch
        4424-brepoffset-closed-offset-of-a-notched-surface-of-extrusion.patch
        4423-brepoffset-variable-rounding-loop-inward-offset.patch
        4460-chfi3d-rounding-pieces-across-a-slight-crease-of-a-face-meet-where-the-ball-touches-both.patch
        4173-chfi3d-contact-circle-touching-its-faces-outer-edges-within-their-tolerance.patch
        4372-brepoffset-thick-solid-tangent-cap-crossed-inside-the-sides-offsets.patch
        4439-chfi3d-rounding-end-at-a-vertex-where-two-cut-outs-touch.patch
        4448-brepoffset-arc-join-pair-met-along-edges-apart-gets-each-piece.patch
        4457-draft-bspline-side-linear-along-a-direction.patch
        4311-brepoffset-thick-solid-rounded-dome-through-a-slanted-side.patch
        4473-brepoffset-arc-join-face-vanishing-beside-a-tube-or-tangent-cap-crossed-fails-named.patch
        4480-chfi3d-rounding-chain-rolls-on-past-a-sliver-ending-at-it.patch
        4316-brepoffset-thick-solid-rounded-outside-dome-through-a-slanted-side.patch
        4483-brepoffset-thick-solid-tangent-cap-crossed-arc-join.patch
        4527-shapeupgrade-unifysamedomain-cone-faces-moved-along-their-slant.patch
        4489-chfi3d-end-cut-crossings-equally-past-the-edge-nearest-the-vertex.patch
        4479-intwalk-closed-line-ended-across-the-closure-of-a-closed-surface.patch
        4469-chfi3d-rounding-end-at-a-shallow-step-the-same-from-either-end.patch
        4384-brepoffset-extended-section-keeps-its-range-on-its-curve.patch
        4499-draft-free-form-neighbour-grown-past-its-edge.patch
        4449-chfi3d-rounding-end-on-the-face-across-the-floor-where-the-wall-runs-on.patch
        4470-brepoffset-pockets-piercing-a-bore-and-images-on-one-circle.patch
        4508-chfikpart-chamfer-between-a-plane-and-a-coaxial-torus-is-a-cone.patch
        4512-chfi3d-rounding-cut-past-its-last-section-where-both-contacts-reach-the-face-at-the-end.patch
        4518-intwalk-walk-from-seam-crossings-of-a-section-narrower-than-the-first-step.patch
        4526-chfi3d-slot-floor-rounding-through-round-posts.patch
        4482-brepoffset-arc-join-face-vanishing-beside-a-tube-dropped.patch
        4548-chfi3d-slot-full-round-meeting-at-a-point-inside-the-face-it-opens-onto.patch
        4665-chfi3d-rounding-pieces-at-walls-crossing-at-a-small-angle-meet-where-they-cross.patch
        4663-brepoffset-concave-crease-of-a-fraction-of-a-degree-closed-by-its-offsets.patch
        4585-chfi3d-two-roundings-meeting-on-one-resting-ball.patch
        4644-brepcheck-several-growths-checked-to-the-end-and-offset-inner-shells-against-the-outer-alone.patch
        4650-chfi3d-arm-full-rounds-of-two-chains-parting-at-the-centre.patch
        4657-brepoffset-arc-join-tubes-crossing-the-strips-of-a-curved-or-spline-cap.patch
        4679-chfi3d-walked-pieces-of-an-open-rounding-about-an-axis-are-tori.patch
        4764-brepoffset-thick-solid-huge-spline-extrusion-seam-curves-apart.patch
        4807-brepoffset-closed-offset-of-a-half-torus-notched-half-a-turn-from-its-seam.patch
        4570-chfi3d-onsame-end-met-where-the-opposite-contact-crosses-the-prolonged-edge.patch
        4726-brepmesh-long-thin-faces-delaunay-search.patch
        4821-chfi3d-three-roundings-crossing-once-past-a-consumed-tip.patch
        4024-chfi3d-walk-past-an-end-where-a-contact-lost-its-face-goes-on-twice-the-radius.patch
        4431-brepoffset-arc-join-faces-at-a-removed-face-past-its-plane.patch
        4865-chfi3d-corner-of-roundings-round-one-ball-is-its-sphere.patch
        4702-chfi3d-chain-past-a-wall-corner-of-any-angle-tighter-than-the-ball-vertex-blend.patch
        4260-brepoffset-thick-solid-by-arcs-of-a-notched-surface-of-extrusion.patch
        4863-chfi3d-three-roundings-crossing-in-the-piece-before-the-end-piece.patch
        4931-chfi3d-rounding-rolls-on-past-a-narrow-step-at-its-end.patch
        5029-chfi3d-chain-ending-in-an-arc-tighter-than-the-ball-runs-on-straight-through-it.patch
        4923-chfi3d-chamfer-join-guide-dense-along-a-whole-piece.patch
        5016-chfi3d-concave-rounding-goes-on-along-the-convex-rounding-where-the-face-between-them-runs-out.patch
        4980-brepoffset-arc-join-tubes-of-a-tangent-chain-cut-by-the-faces-at-its-ends.patch
        5109-chfi3d-rounding-whose-contact-runs-along-its-face-s-own-edge.patch
        4995-chfi3d-rounding-whose-contact-line-folds-at-a-tight-bend-of-a-closed-chain-trimmed-at-the-fold.patch
        5052-shapeupgrade-unifysamedomain-group-given-up-keeps-its-edge-curves.patch
        5092-shapeupgrade-unifysamedomain-side-faces-meeting-at-a-seam-vertex.patch
        4864-chfi3d-onsame-end-cut-where-its-contact-ends-past-the-prolonged-edge.patch
        5081-chfi3d-overflow-start-where-the-ball-rides-on-the-far-edge-at-the-ledges-length.patch
        4421-chfi3d-rounding-rolled-on-a-rim-over-a-strip-ending-in-points.patch
        4993-chfi3d-onsame-crossing-with-a-prolonged-edge-stored-trimmed.patch
        4932-intstart-keep-roots-when-tangent-scan-overflows.patch
        5172-tkopengl-stereo-pair-encoded-for-a-framebuffer-without-srgb.patch
        5056-brepoffset-arc-join-offset-of-a-smooth-apex-is-a-point.patch
        5018-bopalgo-removefeatures-foot-corner-gap-closed.patch
        5082-chfi3d-ride-end-face-edge-with-the-wall-grown-whole.patch
        4966-brepcheck-face-wire-pairs-tested-only-near-the-other-wire.patch
        4024b-chfi3d-corner-round-a-closed-edge-met-twice-and-folds-cut-at-their-swallowtail.patch
        4930-chfi3d-rounding-end-at-a-vertex-of-two-chamfers-cut-by-the-side-past-it.patch
        5010-chfi3d-rounding-rolled-on-past-its-end-to-the-corner-of-the-top-and-end-faces.patch
        5126-chfi3d-concave-rounding-runs-on-past-posts-standing-in-its-band-cut-by-them.patch
        4672-chfi3d-chamfer-of-a-walls-foot-run-on-over-blocks-lower-than-it.patch
        5253-chfi3d-crease-pivot-cut-check-projects-locally-from-the-last-foot.patch
        5107-chfi3d-onsame-end-face-edge-with-the-wall-grown-whole.patch
        5263-chfi3d-closed-guide-speeds-and-topopebrepbuild-spline-seam-direction.patch
        5271-chfi3d-contacts-crossing-near-an-end-are-no-ride.patch
        5210-chfi3d-fillet-build-stopped-by-a-user-break.patch
        5275-chfi3d-closed-chain-at-its-folds-whatever-the-directions-of-its-edges.patch
        5283-chfi3d-rim-chamfered-alone-across-a-notch-beside-a-seam.patch
        4141-chfi3d-guide-adjusted-at-one-end-keeps-the-other-and-corner-cut-ends-past-a-touch.patch
        5237-chfi3d-fillet-corners-and-reconstruction-stopped-by-a-user-break.patch
        5129-chfi3d-second-rounding-on-a-grown-whole-end-edge.patch
        5289-chfi3d-lens-first-convex-walk-stops-short-of-the-ends.patch
        5376-chfi3d-fillet-build-approximations-plates-projections-and-slot-mouth-retry-stopped-by-a-user-break.patch
        4776-chfi3d-groove-floor-narrower-than-the-ball-rolled-on-its-rim.patch
        5338-chfi3d-rim-chamfered-alone-as-wide-as-the-notch-beside-the-seam.patch
        5380-chfi3d-three-blends-search-only-among-stripes-whose-ends-are-near.patch
        4895-chfi3d-rolled-cut-pieces-past-the-lips-generated-by-the-rounded-edge.patch
        4991-chfi3d-rounding-over-a-convex-face-narrower-than-its-radius.patch
        5276-chfi3d-roundings-of-a-narrow-face-meet-on-its-middle-line.patch
        5449-chfi3d-run-on-piece-wholly-past-the-end-cut-before-its-singular-section.patch
        5452-chfi3d-contact-onto-a-tangent-face-looks-at-the-edges-near-it-first.patch
        5580-chfi3d-consumed-stripe-corner-curves-meet-within-their-tolerances.patch
        5400-chfi3d-fin-full-round-ends-at-its-root.patch
        4997-chfi3d-tight-corner-beside-a-cylinder-along-it.patch
        4956-bopalgo-removefeatures-rounding-between-kept-faces-not-grown-round.patch
        5583-projlib-cone-apex-u-and-bopalgo-section-curves-on-shared-edges.patch
        5461-chfi3d-fillet-build-speed.patch
        4974-brepoffset-thickening-wall-between-an-edge-and-its-offset-of-another-range.patch
        5549-chfi3d-piece-past-a-seam-takes-the-quasi-angular-sections-of-the-piece-before.patch
        5541-chfi3d-run-across-a-tangent-edge-not-walked-past-the-end-of-the-narrow-face-s-surface.patch
        5635-extrema-inttools-intpatch-thread-faces-in-a-parallel-boolean.patch
        5266-breplib-extendface-periodic-face-grown-below-its-start-where-it-borders-the-gap.patch
        5650-chfi3d-ride-search-skips-contacts-whose-lines-lie-apart.patch
        chfi3d-arc-point-index-kind.patch
        5517-brepoffset-crease-corner-searched-near-its-vertex-first.patch
        5169-chfi3d-corner-plate-curves-past-twice-the-stripes-at-the-vertex.patch
        5660-brepfilletapi-slot-mouth-pieces-on-the-blend-s-own-surface.patch
        5700-hlr-hidden-part-not-kept-seen-for-its-middle-point-alone.patch
        5627-chfi3d-chamfer-chain-ending-on-a-hairline-wall.patch
        5788-inttools-section-along-a-shared-boundary-circle.patch
        5647-chfi3d-chamfer-end-on-a-hairline-wall-and-a-slit-crossing.patch
        5793-inttools-b-spline-faces-on-each-other-within-tolerance-are-tangent.patch
        5877-selectmgr-one-frustum-per-scale-for-an-objects-own-transformation.patch
        5540-chfi3d-two-roundings-whose-ends-cross-on-a-narrowing-face-and-an-end-on-its-face-s-seam.patch
        5622-chfi3d-roundings-of-a-narrow-face-meet-on-its-middle-line-also-where-a-ride-has-width.patch
        5798-chfi3d-chamfer-chain-ending-on-a-hairline-wall-cut-on-the-piece-before.patch
        3375-chfi3d-blend-end-cut-by-the-face-beyond-its-contact-edge.patch
        3740-brepoffset-smooth-face-met-at-a-cusp-tip-gets-its-edge.patch
        5510-brepoffset-arc-join-smooth-face-met-at-a-cusp-tip-gets-its-edge.patch
        5890-chfi3d-where-a-failed-walk-stopped.patch
        4255-chfi3d-fold-at-a-tip-filled-by-a-ball-of-the-tips-radius-between-its-neighbours.patch
        6072-shapeanalysis-next-point-searched-near-the-one-before-first.patch
        5946-brepoffset-faces-that-stay-beside-faces-that-stay-kept-as-they-are.patch
        6087-shapeupgrade-unifysamedomain-next-edge-within-its-vertex-s-tolerance.patch
        6107-extrema-arcs-at-one-distance-not-on-one-axis.patch
        6113-intpatch-walked-line-into-a-collapsed-side.patch
        6082-chfi3d-guide-of-a-rim-starting-with-an-edge-shorter-than-the-tolerance.patch
        5467-brepoffset-sharp-wall-of-a-notched-cup.patch
        6214-chfi3d-rounding-end-at-a-square-face-under-the-foot-of-a-boss.patch
        6133-brepoffset-round-notch-in-a-rounded-rim-keeps-its-offset.patch
        6156-chfi3d-closed-chain-s-last-walk-ends-at-its-first-piece.patch
        6228-geom-osculating-surface-of-a-rational-surface-built-with-its-weights.patch
        6132-bopalgo-wiresplitter-hairline-edge-within-its-vertex-kept-in-the-outline.patch
        5595-chfi3d-rounding-end-at-a-vertex-where-its-surface-misses-the-end-face.patch
        6070-bopalgo-removefeatures-stopped-at-the-first-feature-that-stays.patch
        6232-geom-offset-surface-derivatives-with-the-sign-of-the-normal-at-a-last-side-that-is-one-point.patch
        6205-chfi3d-rounding-end-closed-onto-its-corner.patch
        6071-geom-offset-surface-derivatives-only-as-far-as-they-are-read.patch
        6127-brepcheck-face-edges-near-the-other-wire-listed-once.patch
        6103-bopalgo-vertex-of-a-shallow-edge-face-crossing-on-the-section-curve.patch
        6188-geom-offset-surface-dn-with-more-derivatives-along-u-than-along-v.patch
        6237-blendfunc-geomfill-normal-derivatives-with-the-sign-of-the-normal-at-a-last-side-that-is-one-point.patch
        6275-projlib-arc-beside-a-torus-that-is-not-its-tube-s-circle.patch
        6284-chfi3d-rolled-end-pieces-go-on-from-the-rounding-as-one-surface.patch
        5873-chfi3d-concave-and-convex-rounding-on-one-line-end-on-one-flat.patch
        6282-chfi3d-no-rounding-carried-round-a-rib-that-stands-out-past-the-rim.patch
        2930-chfi3d-roundings-in-line-along-a-face-are-no-ride.patch
        6287-brepoffset-sharp-wall-of-a-notched-cup-built.patch
        6493-shapeupgrade-unifysamedomain-degenerated-edge-before-the-edge-past-it.patch
        6217-chfi3d-rounding-beside-an-earlier-one-takes-it-away-to-the-plane-beyond.patch
        6269-chfi3d-rounding-whose-contact-crosses-a-seam-beside-a-tip.patch
        6340-chfi3d-groove-floor-narrower-than-the-ball-against-a-cone-wall.patch
        6343-brepoffset-strip-along-the-seam-of-the-face-beside-a-removed-one.patch
        6382-chfi3d-walk-ends-where-its-contour-stops-on-tangent-faces.patch
        6419-chfi3d-start-of-a-rounding-near-a-seam-or-a-tip.patch
        6436-bopalgo-removefeatures-each-feature-takes-its-own-part-of-a-shared-extension.patch
        6437-brepoffset-same-offset-in-every-run.patch
        6514-brepoffset-no-offset-with-faces-left-untrimmed.patch
        6833-extrema-math-solutions-of-earlier-interval-pairs-gone-through-once.patch
        6070-intcurve-curves-of-a-zone-projected-and-boxed-once.patch
        6246-chfi3d-rounding-whose-contact-runs-over-a-dome-s-tip.patch
        6216-chfi3d-rounding-ridden-on-a-ledges-far-edge-rolls-on-over-the-step-at-its-end.patch
        6219-chfi3d-bevels-of-two-stripes-joined-over-a-flat-in-one-side-face.patch
        6270-chfi3d-contact-along-a-seam-at-the-place-that-bounds-the-kept-side.patch
        6282-brepsweep-end-meridian-of-an-arc-that-starts-on-the-axis.patch
        6450-chfi3d-second-rounding-past-a-first-ones-end-at-a-crossing.patch
        6515-brepoffset-maps-of-shapes-visited-in-the-bodys-order.patch
        6582-chfi3d-rounding-ended-past-a-tip-shorter-than-its-width.patch
        6590-brepoffset-thick-solid-tangent-cap-crossed-by-several-notches-in-line.patch
        6337-bopalgo-face-pair-stopped-by-a-user-break.patch
        6808-geom-osculating-surface-looked-up-by-several-threads.patch
        6423-projlib-circle-beside-a-torus-that-is-not-its-parallel.patch
        6423-geom2dconvert-concatc1-each-curve-after-those-before-it.patch
        6132-bopalgo-preserve-the-tangent-spherical-rim-during-defeaturing.patch
        7030-chfi3d-rim-rounded-past-a-first-ones-end.patch
        6516-chfi3d-contact-ending-at-the-corner-of-a-seam-and-a-rim.patch
        6441-chfi3d-tangent-chain-over-an-earlier-rounding.patch
        6647-chfi3d-rounding-end-where-the-ball-comes-to-rest-in-the-tube-of-the-face-at-the-end.patch
        6797-chfi3d-convex-chain-after-the-concave-one-on-one-floor.patch
        6309-chfi3d-contact-a-hair-beside-a-seam-ends-where-it-lies.patch
        6578-projlib-curve-beside-a-cylinder-cone-or-sphere-exact-derivatives.patch
        6608-projlib-circle-about-another-axis-than-a-cylinder-s-cone-s-or-sphere-s.patch
        5367-brepoffset-face-rebuilt-after-its-edge-and-degenerated-edge-without-a-root.patch
        7105-chfi3d-groove-floor-edges-within-their-tolerance.patch
        6146-brepoffset-crease-join-on-unevenly-parametrised-sections.patch
        6855-brepfilletapi-convex-and-concave-chain-ending-at-one-tip-built-in-turn.patch
        6396-bopalgo-cut-of-two-nearly-coincident-bodies.patch
        6599-chfi3d-guide-along-the-balls-where-a-whole-rim-folds.patch
        6748-chfi3d-guide-along-the-balls-over-faces-that-meet-tangentially-and-on-an-open-rim.patch
        6845-chfi3d-start-on-the-guide-s-own-ball-where-its-plane-holds-two.patch
        6282-projlib-projection-from-where-the-surface-has-no-width.patch
        7055-chfi3d-where-a-blend-stops-whose-next-piece-finds-no-walk.patch
        7070-chfi3d-rolled-end-curves-stay-on-their-faces.patch
        6761-brepoffset-rounded-join-of-a-crease-turning-from-concave-to-convex.patch
        7152-brepoffset-arc-join-offset-of-a-nearly-smooth-pole-cut-at-its-axis.patch
        6310-chfi3d-contact-over-both-poles-of-a-ball.patch
        6344-chfi3d-contact-over-both-tips-of-a-closed-revolved-surface.patch
        6497-chfi3d-contact-over-or-beside-one-tip-of-a-closed-revolved-surface.patch
        6944-chfi3d-rounding-rolled-on-a-walls-lowering-top-edge-to-its-end.patch
        6799-inttools-section-fit-and-2d-curve-held-between-their-points.patch
        7270-chfi3d-many-contours-on-one-face-without-repeated-work.patch
        6531-brepoffset-vanishing-edge-shares-its-neighbours-piece.patch
        6614-brepoffset-sharp-offset-of-a-loft-joined-in-one-surface.patch
        6643-brepoffset-seam-leaving-its-crease-ends-on-the-next-section.patch
        6727-brepoffset-section-in-pieces-met-on-the-seam.patch
        6733-brepoffset-sharp-offsets-of-a-loft-in-one-surface-at-other-depths-and-outward.patch
        6798-brepoffset-section-pieces-found-one-by-one-at-a-seam.patch
        6953-chfi3d-concave-rounding-round-a-boss-across-a-crease-of-its-floor.patch
        7049-chfi3d-rounding-end-between-nearly-tangent-faces.patch
        6899-bopalgo-fit-of-lines-that-double-back-and-vertices-of-flat-crossings.patch
        6339-brepoffset-arc-join-outside-wall-of-a-loft-whose-edges-turn.patch
        6517-brepoffset-arc-join-no-loose-tubes-beside-dropped-slivers.patch
        7273-chfi3d-rounding-end-beside-a-face-a-hair-off-tangent.patch
        7195-brepoffset-arc-join-pole-that-opens-or-closes.patch
        6530-chfi3d-contact-that-crosses-a-seam-beside-a-tip-is-not-along-it.patch
        7349-brepcheck-wire-crossings-between-the-curves-own-ends.patch
        7116-bopalgo-piece-of-an-edge-keeps-its-own-parameters.patch
        7245-intpatch-a-crossing-s-tangent-along-a-long-line-in-linear-time.patch
        7350-bopalgo-surfaces-a-hair-apart-where-they-almost-touch.patch
        7446-bopalgo-sections-on-the-two-sides-of-an-edge.patch
        5411-chfi3d-end-cut-of-a-rounding-on-a-narrow-face-at-the-right-end.patch
        5411-bopalgo-removefeatures-space-closed-off-behind-a-grown-face-not-joined.patch
        6846-brepoffset-seam-ending-close-to-an-edge.patch
        7354-chfi3d-rounding-ending-at-a-corner-beside-a-seam.patch
        7031-intpatch-tube-circle-along-which-two-tori-touch.patch
        7031-brepblend-no-cut-at-a-guide-s-joint-beside-the-end.patch
        7284-brepoffset-arc-join-tubes-round-a-short-stadium.patch
        7353-chfi3d-rounding-end-past-a-face-off-tangent.patch
        7407-geomfill-nsections-circles-that-start-at-different-places-are-not-one-section.patch
        7431-brepoffset-sharp-offset-folded-over-itself-and-derived-limits.patch
        6423-shapeupgrade-unifysamedomain-pieces-of-one-surface-joined.patch
        7327-brepclass-edge-end-met-within-its-vertex-s-tolerance.patch
        7485-approx-end-tangents-of-a-spline-through-all-its-points.patch
        6986-chfi3d-contact-from-a-seam-on-over-a-tip-walked-as-a-whole.patch
        7296-intcurvesurface-curve-sampled-once-for-a-surface-of-many-pieces.patch
        7426-hlr-polygonal-edge-points-kept-on-their-edges.patch
        7352-brepoffset-arc-join-tubes-round-a-stadium-as-near-as-the-tube.patch
        7471-chfi3d-rounding-ending-where-the-arc-between-two-faces-starts.patch
        6927-brepoffset-seam-ending-on-a-corner.patch
        7330-brepoffset-smooth-seam-run-on-past-an-open-end-on-both-faces.patch
        7515-brepoffset-sharp-offset-bosses-bores-and-ends-under-a-loft.patch
        7359-brepoffset-offset-of-a-modelled-thread-in-less-time.patch
        7037-chfi3d-one-arc-of-a-foot-ended-at-a-slight-ridge.patch
        7102-chfi3d-one-arc-of-a-foot-ended-at-a-curved-ridge.patch
        7131-chfi3d-both-bevels-of-a-foot-across-a-curved-ridge.patch
        7149-chfi3d-a-bevel-walked-on-to-the-pivot-of-its-corner.patch
        6826-chfi3d-tip-charts-with-derived-limits.patch
        7115-chfi3d-groove-floor-rounded-near-the-side-s-touch-point.patch
        7140-chfi3d-rolled-end-cuts-curve-leaves-the-surface-nowhere.patch
        7428-chfi3d-two-tip-charts-with-derived-limits.patch
        7470-chfi3d-two-roundings-meeting-where-a-smooth-edge-ends.patch
        7339-brepgprop-gauss-edge-in-parts-between-the-surface-s-knots.patch
        7339-appcont-no-more-border-points-than-the-fit-needs.patch
        7339-chfi3d-one-projector-a-surface-for-the-points-of-a-cut.patch
        7430-brepoffset-an-offset-object-used-again-starts-anew.patch
        7537-chfi3d-two-chamfers-meeting-at-a-round-boss.patch
        7243-intwalk-brepoffset-section-ending-on-a-border-and-the-corner-between-two-seams.patch
        7413-chfi3d-guide-s-edges-keep-their-own-directions-when-approximated.patch
        7190-brepoffset-corner-patch-of-three-vanishing-roundings-vanishes-with-them.patch
        7254-bopalgo-union-that-loses-its-tool.patch
        7596-brepoffset-thread-flanks-that-vanish-wherever-the-hole-s-seam-lies.patch
        7668-bopalgo-removefeatures-outside-not-hung-into-an-empty-solid.patch
        7576-brepoffset-no-cylinder-turned-over-in-a-sharp-offset.patch
        7700-brepoffset-sharp-offset-of-a-bore-across-an-edge-and-a-boss-in-a-wall.patch
        7656-bopalgo-tubes-touching-along-their-sides.patch
        7666-chfi3d-wide-chamfer-beside-a-narrow-one-through-a-round-boss.patch
        7422-brepgprop-gauss-offset-and-swept-surfaces-integrated-along-u-until-settled.patch
        7490-brepoffset-walls-of-lofts-in-nearly-smooth-faces.patch
        7502-chfi3d-contact-over-both-tips-in-halves.patch
        7734-brepoffset-sharp-offset-further-bosses-in-walls-and-bores-across-edges.patch
        7346-bop-turned-tube-end-and-tight-bend-tangent-along-their-circle.patch
        7501-chfi3d-contact-from-a-pole-along-a-balls-seam.patch
        7646-chfi3d-rounding-ends-at-a-corner-on-a-seam-of-its-wall.patch
        7710-chfi3d-two-edge-corner-over-the-end-of-a-seam-of-its-wall.patch
        7784-brepoffset-single-walls-of-ruled-lofts-in-smooth-faces.patch
        7150-chfi3d-one-edge-of-a-foot-or-hole-ends-at-any-ridge-or-valley.patch
        7528-bopalgo-closed-rim-beside-a-face.patch
        7780-chfi3d-two-arcs-meeting-over-an-uneven-ridge-at-a-seam-or-border.patch
        7309-chfi3d-seam-stepping-to-the-corner-a-rounding-cuts-off.patch
        7807-brepoffset-section-along-a-turning-crease-before-the-walk.patch
        7191-chfi3d-both-edges-of-a-hole-s-mouth-end-in-a-slight-valley.patch
        7267-chfi3d-both-edges-of-a-mouth-in-a-straight-valley-chamfered-a-slot-s-end-rounded.patch
        7535-chfi3d-rounding-end-the-same-where-a-seam-cuts-its-last-stretch.patch
        7758-chfi3d-rim-ending-on-a-long-foot-rounded-alone.patch
        7799-intana-line-and-cylinder-far-from-the-origin-in-the-cylinders-frame.patch
        7801-brepoffset-sharp-offset-a-thin-bore-across-a-corner-goes.patch
        7800-brepoffset-sharp-offset-beside-a-spindle-torus-with-one-end-moved.patch
        7717-chfi3d-rounding-ending-where-a-face-meets-itself-along-the-arc.patch
        7846-chfi3d-rounding-ending-where-a-seam-ends-at-an-angle.patch
        7857-bopalgo-strip-between-a-notch-and-a-seam.patch
        7878-intpatch-cylinder-and-torus-that-touch-along-a-tube-circle.patch
        7883-brepoffset-sharp-offset-reaches-the-plane-where-the-edge-ends.patch
        7905-tkopengl-position-computed-alike-in-every-program.patch
        7333-brepoffset-crease-fading-out-between-smooth-edges.patch
        7605-brepoffset-rounded-join-fading-crease-and-turns-by-a-corner.patch
        7704-brepoffset-rounded-join-of-a-crease-with-a-wide-tolerance.patch
        7738-brepoffset-crease-beside-wide-tolerances-is-no-tangency.patch
        7813-chfi3d-rim-rounded-up-to-the-first-ones-section.patch
        7924-brepoffset-sharp-offset-narrow-slots-and-ribs-at-round-bores-and-bosses.patch
        7122-intpatch-lines-end-where-two-surfaces-touch-and-cross.patch
        7122-bopalgo-crossing-clear-of-its-vertex.patch
        7122-intwalk-other-half-of-a-line-at-a-border.patch
        7122-intwalk-step-of-a-walk-along-one-parameter.patch
        7122-projlib-2d-curve-starts-on-the-fold-its-edge-lies-on.patch
        7122-brepclass-ends-in-a-narrow-face-met-within-their-gap.patch
        7946-chfi3d-corner-of-two-chamfers-beside-a-seam.patch
        7268-chfi3d-a-mouth-s-seam-anywhere-round-a-valley.patch
        7816-chfi3d-groove-floor-rounded-far-from-the-origin.patch
        7859-chfi3d-closed-guide-that-turns-at-the-vertex-it-closes-at.patch
        7741-bsplclib-knots-inserted-as-they-are-counted.patch
        7814-chfi3d-blends-joined-over-a-wall-whose-seam-lies-between-them.patch
        7815-chfi3d-rim-ending-beside-a-boss-chamfered-alone.patch
        7901-chfi3d-rim-rounded-up-to-a-first-one-of-another-size.patch
        7893-chfi3d-blends-joined-past-a-wall-that-bulges-over-their-ends.patch
        7892-chfi3d-one-rim-joined-round-to-a-boss-s-other-side.patch
        7925-chfi3d-foot-arc-of-a-boss-beside-a-channel.patch
        7980-chfi3d-rounding-along-a-thread-ends-at-the-planes-of-its-end.patch
        6218-chfi3d-short-edge-whose-ball-touches-its-faces-only-past-its-ends.patch
        7213-inttools-crossing-at-a-small-angle.patch
        7213-intwalk-line-ends-on-the-first-border.patch
        7898-chfi3d-rounding-true-to-its-end-where-the-ball-touches-far-from-the-origin.patch
        7894-intpatch-border-section-over-many-turns-of-a-cylinder.patch
        7907-brepcheck-shape-and-crossing-faces-checks-stopped-by-a-user-break.patch
        7902-brepoffset-sharp-offset-of-a-part-turn-that-ends-in-a-tip.patch
        6388-chfi3d-chamfer-closed-by-its-end-section-where-its-contour-stops-on-tangent-faces.patch
        7904-chfi3d-rounding-ending-at-a-hole-it-runs-past.patch
        8004-brepoffset-section-across-a-turn-found-in-part-completed.patch
        7344-intwalk-line-ends-inside-both-surfaces.patch
        7979-chfi3d-arc-s-guide-bent-only-where-its-chain-turns.patch
        7711-intwalk-border-step-stays-on-its-own-line.patch
        7122-intwalk-border-step-not-round-a-surface-over-its-own-start.patch
        5696-chfi3d-rounding-vanishes-along-edges-where-it-falls-off-a-face.patch
        8045-chfi3d-contact-prolonged-round-from-a-seam-beside-its-corner.patch
        8074-chfi3d-foot-across-ridges-with-the-wall-s-seam-beside-them.patch
        7160-chfi3d-both-bevels-of-a-foot-wherever-the-wall-s-seam-lies.patch
        7212-bopalgo-intpatch-crossings-of-edges-and-of-quadrics.patch
        7448-bopalgo-surfaces-within-the-tolerances-where-they-almost-touch.patch
        7527-intpatch-crossing-on-the-border-of-a-domain.patch
        7632-intpatch-lines-that-pass-a-crossing-or-end-beside-it.patch
        7654-bopalgo-surfaces-a-hair-apart-on-a-seam.patch
        7733-bopalgo-section-branches-through-a-seam-a-hair-apart.patch
        7843-intpatch-section-branches-a-hair-apart-inside-the-faces.patch
        8039-math-trigonometric-roots-with-a-small-coefficient.patch
        8112-boptools-edge-of-many-spans-projected-whole-onto-a-round-face.patch
        8050-chfi3d-contact-line-measured-to-the-other-ones-end.patch
        7956-chfi3d-two-roundings-that-end-apart-on-a-ridge-meet-up-to-the-wall.patch
        7122-bopalgo-memory-of-a-union-of-many.patch
        7991-brepoffset-arc-extended-only-as-far-as-its-curves-agree.patch
        8028-brepoffset-section-of-two-tubes-past-their-faces.patch
        8073-bopalgo-piece-cut-by-a-section-s-end-in-other-faces.patch
        7976-chfi3d-closed-rim-over-a-hole-in-two-faces.patch
        7982-chfi3d-closed-chain-rounded-from-a-vertex-it-goes-on-tangentially-at.patch
        7968-chfi3d-rim-alone-where-a-seam-ends-a-hair-past-the-corner.patch
        7958-brepoffset-sharp-offset-tapered-slots-and-slots-between-two-bores.patch
        7965-chfi3d-rim-that-passes-a-boss-s-foot-by-a-hair-and-the-limits-of-its-end.patch
        8034-chfi3d-contact-that-touches-a-hole-s-rim-at-its-vertex.patch
        8088-intpatch-line-that-ends-on-a-seam-goes-on-beyond-it.patch
        7963-chfi3d-post-foot-blended-on-over-a-low-rib.patch
        7959-chfi3d-rim-past-a-boss-notch-or-groove-with-flat-sides.patch
        8294-chfi3d-rims-in-two-contours-and-a-boss-with-its-sides-along-the-radii.patch
        8280-intpatch-section-of-two-tori-walked-from-their-edges-crossings.patch
        8281-bndlib-box-of-a-part-of-a-torus-holds-all-of-it.patch
        8333-chfi3d-spline-rim-over-a-hole-in-two-faces.patch
        8295-chfi3d-end-cut-across-a-boss-s-seam-that-starts-on-its-foot.patch
        8302-chfi3d-rounding-that-reaches-an-earlier-one-far-past-its-end.patch
        8256-chfi3d-chamfer-and-rounding-across-a-hardly-sloping-valley-at-the-wall-s-seam.patch
        7168-bopalgo-vertex-measured-on-the-piece-s-own-parameters.patch
        8251-shapeupgrade-unifysamedomain-holes-stay-in-their-border-when-edges-merge.patch
        8303-chfi3d-ball-touches-two-arcs-of-a-foot-short-of-their-vertex.patch
        8288-blendfunc-chamfer-singular-where-one-contact-is.patch
        8250-intpatch-line-s-own-end-at-a-border.patch
        8287-intcurvesface-both-crossings-of-a-line-that-grazes-a-surface.patch
        8286-chfi3d-foot-of-a-boss-less-deep-than-the-ball-reaches.patch
        8116-intpatch-line-ends-beside-another-line-at-a-seam.patch
        8316-intpatch-branches-between-two-near-crossings.patch
        8319-intpatch-walk-starts-on-the-section-not-beside-it.patch
        8319-bopalgo-vertex-merged-again-covers-its-crossing.patch
        8255-chfi3d-ball-turns-about-a-crease-of-less-than-the-angular-tolerance.patch
        8320-chfi3d-one-edge-of-a-foot-or-mouth-ends-at-the-ridge-not-joined-round.patch
        8253-chfi3d-body-given-keeps-its-tolerances-where-the-rounding-succeeds.patch
        8293-chfi3d-guide-s-turn-beside-a-short-end-made-on-the-other-side.patch
        8285-intwalk-line-ends-on-the-seam-it-comes-to.patch
        8307-approxint-point-put-in-lies-on-both-surfaces.patch
        8307-chfi3d-seam-crossing-within-the-corner-point-s-tolerance.patch
        9281-chfi3d-contact-that-touches-a-rim-between-its-vertices.patch
        7971-chfi3d-contact-past-the-seam-at-an-arc-s-end.patch
        8332-brepoffset-walls-where-tubes-touch-and-a-border-s-own-deviation.patch
        8289-chfi3d-post-foot-blended-on-over-two-or-more-low-ribs.patch
        8373-chfi3d-no-join-across-a-notch-over-another-blend-of-the-rim.patch
        8365-chfi3d-line-of-two-roundings-goes-straight-to-the-wall-where-they-touch.patch
        8318-chfi3d-foot-of-a-shallow-boss-up-to-an-arm-that-ends-square.patch
        8329-chfi3d-contact-that-ends-in-a-vertex-of-the-end-wall-s-foot.patch
        7971-chfi3d-seam-inside-a-foot-arc-beside-a-channel.patch
        8343-chfi3d-rim-closed-by-an-edge-far-shorter-than-the-radius.patch
        9358-chfi3d-blend-ends-on-a-hole-s-wall-in-two-faces.patch
        8317-chfi3d-foot-of-a-boss-whose-end-lies-in-two-edges.patch
        8382-geomlprop-first-curvature-asked-for-is-this-point-s.patch
        8386-brepoffset-search-for-a-point-of-two-offsets-that-runs-off-a-surface.patch
        8169-hlr-projection-stopped-by-a-user-break.patch
        7169-bopalgo-section-meets-an-edge-it-runs-along.patch
        8392-bopalgo-face-s-direction-at-an-edge-on-a-surface-of-a-large-radius.patch
        8305-chfi3d-last-step-past-a-face-fails-in-its-approximation-too.patch
        8391-brepoffset-wall-that-has-no-face-is-an-error.patch
        8494-brep-surface-whose-ends-are-one-is-not-extended-over-itself.patch
        8384-chfi3d-contact-that-starts-on-the-end-face-s-surface-is-on-neither-side.patch
        8314-chfi3d-walk-to-an-earlier-rounding-over-the-wall-between.patch
        8367-shapeupgrade-unifysamedomain-seam-of-a-side-past-the-full-turn-kept.patch
        8500-chfi3d-contact-over-a-seam-before-its-end-and-walls-that-hardly-lean.patch
        8369-chfi3d-two-roundings-end-on-the-pivot-and-meet-in-their-common-normal.patch
        8496-bopalgo-rounding-tangent-to-a-curved-wall-not-grown-over-it.patch
        8496-draft-past-the-line-where-a-rounding-closes.patch
        8506-chfi3d-blend-short-on-both-sides-of-a-seam-in-one-piece.patch
        8519-chfi3d-contact-beside-a-vertex-on-a-long-face.patch
        8483-chfi3d-blend-joined-over-what-stands-wholly-under-it.patch
        8370-chfi3d-two-rims-beside-a-boss-one-of-them-just-touching-its-foot.patch
        8520-chfi3d-foot-s-roundings-end-at-a-ridge-of-less-than-the-angular-tolerance.patch
        8548-chfi3d-guide-of-a-varying-radius-runs-by-the-length-of-its-edges.patch
        8548-chfi3d-end-along-an-arc-only-where-it-runs-along-the-face-at-the-end.patch
        8549-chfi3d-foot-blended-on-past-a-pin-just-short-of-its-contact.patch
        8548-chfi3d-contact-beside-a-vertex-inside-a-contour.patch
        8637-bopalgo-sections-beside-an-edge-that-lies-in-a-face.patch
        8637-brepcheck-face-wires-that-cross-within-their-common-vertex.patch
        8661-chfi3d-circle-clear-of-a-blend-not-crossed-with-its-torus.patch
        8636-bopalgo-sections-of-one-face-touch-an-edge-in-one-place.patch
        8638-bopalgo-edge-between-two-sections-not-joined-by-its-vertices.patch
        8631-intpatch-crossing-on-a-border-that-is-no-seam.patch
        8577-chfi3d-blend-without-width-given-up-at-once.patch
        8780-bsplclib-span-found-is-not-past-the-last.patch
        8770-bopalgo-touch-hands-an-edge-over-only-between-two-sections.patch
        8122-brepmesh-cone-seam-s-sides-told-at-the-edge-s-start.patch
        9115-bopalgo-faces-a-turn-apart-on-one-surface.patch
        9113-chfi3d-foot-of-a-boss-cut-by-sections-wherever-its-seam-lies.patch
        9114-intpatch-line-across-a-seam-the-surfaces-keep-is-not-missing.patch
        9310-intpatch-walked-line-of-one-point-left-out.patch
)

# The compiler cache (docs/development.md, "The compiler cache of the vcpkg
# ports"): vcpkg names the extracted sources after the hash of the patch
# set, so a changed patch would put every file under a new path and no
# compile would hit the cache. Build from a folder of a fixed name instead;
# the sources are extracted and patched afresh on every build all the same.
set(MITCAD_FIXED_SOURCE_PATH "${CURRENT_BUILDTREES_DIR}/src/occt")
file(REMOVE_RECURSE "${MITCAD_FIXED_SOURCE_PATH}")
file(RENAME "${SOURCE_PATH}" "${MITCAD_FIXED_SOURCE_PATH}")
set(SOURCE_PATH "${MITCAD_FIXED_SOURCE_PATH}")

if (VCPKG_LIBRARY_LINKAGE STREQUAL "dynamic")
    set(BUILD_TYPE "Shared")
else()
    set(BUILD_TYPE "Static")
endif()

vcpkg_check_features(OUT_FEATURE_OPTIONS FEATURE_OPTIONS
    FEATURES
        freeimage   USE_FREEIMAGE
        freetype    USE_FREETYPE
        rapidjson   USE_RAPIDJSON
        tbb         USE_TBB
        vtk         USE_VTK
)

# MitCad (mitcad#2031): OCCT's OpenGL driver through EGL on Linux, without
# Xlib, so that the application runs natively on Wayland as well as on X11
# (Qt's EGL integration there); with Xlib OCCT reads the current context
# through GLX only. The config tells MitCad's build (OpenCASCADE_WITH_EGL).
set(MITCAD_OPTIONS "")
if(VCPKG_TARGET_IS_LINUX)
    list(APPEND MITCAD_OPTIONS -DUSE_XLIB=OFF)
    # MitCad (mitcad#2881): each library calls its own copies of the
    # functions it defines (../README.md).
    string(APPEND VCPKG_LINKER_FLAGS " -Wl,-Bsymbolic-functions")
endif()
# MitCad (0.91.0 macOS gate): on arm64 the whole of OCCT is built without
# floating-point contraction, as MitCad's own C and C++ code is (the top-level
# CMakeLists.txt), so that a * b + c is rounded twice there as on x86-64,
# never fused into one multiply-add (../README.md). Clang fuses such
# expressions by default where the CPU has the instruction (GCC too); the
# x86-64 builds have none and MSVC's /fp:precise does not fuse. Turning it
# off in some toolkits only mixed the two roundings in one computation.
if(VCPKG_TARGET_ARCHITECTURE STREQUAL "arm64" AND NOT VCPKG_TARGET_IS_WINDOWS)
    string(APPEND VCPKG_C_FLAGS " -ffp-contract=off")
    string(APPEND VCPKG_CXX_FLAGS " -ffp-contract=off")
endif()

# We turn off BUILD_MODULE_Draw as it requires TCL 8.6 and TK 8.6 specifically which conflicts with vcpkg only having TCL 9.0 
# And pre-built ActiveTCL binaries are behind a marketing wall :(
# MitCad: the feature draw turns it on in the release build (MITCAD_DRAW_OPTIONS, above).
# We use the Unix install layout for Windows as it matches vcpkg
vcpkg_cmake_configure(
    SOURCE_PATH "${SOURCE_PATH}"
    OPTIONS
        ${FEATURE_OPTIONS}
        ${MITCAD_OPTIONS}
        -DBUILD_LIBRARY_TYPE=${BUILD_TYPE}
        -DBUILD_MODULE_Draw=OFF
        -DBUILD_DOC_Overview=OFF
        -DINSTALL_DIR_LAYOUT=Unix
        -DINSTALL_DIR_DOC=share/trash
        -DINSTALL_DIR_SCRIPT=share/trash # not relocatable
        -DINSTALL_TEST_CASES=OFF
        -DUSE_TK=OFF
    OPTIONS_RELEASE
        ${MITCAD_DRAW_OPTIONS}
)

vcpkg_cmake_install()
vcpkg_copy_pdbs()
if("draw" IN_LIST FEATURES)
    # DRAWEXE goes to tools/opencascade with the script that sets its
    # environment. OCCT's CMake package stays as it is without the feature:
    # its Draw toolkits serve DRAWEXE alone, have no debug build (which
    # vcpkg's fixup below asks for) and would hand HAVE_TK to MitCad.
    set(VCPKG_POLICY_MISMATCHED_NUMBER_OF_BINARIES enabled)
    # OCCT installs the program as DRAWEXE-<version> and bin/DRAWEXE as a link
    # to it. vcpkg_copy_tools would copy the link alone, so the program itself
    # is moved, under its short name; vcpkg gives it its RUNPATH from there
    # ($ORIGIN/../../lib) after this file.
    if(NOT EXISTS "${CURRENT_PACKAGES_DIR}/bin/DRAWEXE")
        message(FATAL_ERROR "opencascade[draw]: OCCT installed no bin/DRAWEXE")
    endif()
    file(REAL_PATH "${CURRENT_PACKAGES_DIR}/bin/DRAWEXE" DRAW_PROGRAM)
    file(MAKE_DIRECTORY "${CURRENT_PACKAGES_DIR}/tools/opencascade")
    file(RENAME "${DRAW_PROGRAM}" "${CURRENT_PACKAGES_DIR}/tools/opencascade/DRAWEXE")
    vcpkg_clean_executables_in_bin(FILE_NAMES DRAWEXE)
    if(EXISTS "${CURRENT_PACKAGES_DIR}/bin")
        message(FATAL_ERROR "opencascade[draw]: more than DRAWEXE is in bin")
    endif()
    set(DRAW_LIBRARY_PATH "")
    if(NOT TCLTK_ROOT STREQUAL "/usr")
        set(DRAW_LIBRARY_PATH "${TCLTK_LIBRARY_DIR}")
    endif()
    configure_file("${CMAKE_CURRENT_LIST_DIR}/draw.sh.in"
        "${CURRENT_PACKAGES_DIR}/tools/opencascade/draw.sh" @ONLY)
    set(DRAW_CONFIG_DIR "${CURRENT_PACKAGES_DIR}/lib/cmake/opencascade")
    file(GLOB DRAW_TARGET_FILES "${DRAW_CONFIG_DIR}/OpenCASCADEDrawTargets*.cmake")
    if(DRAW_TARGET_FILES)
        file(REMOVE ${DRAW_TARGET_FILES})
    endif()
    file(READ "${DRAW_CONFIG_DIR}/OpenCASCADEConfig.cmake" DRAW_CONFIG)
    if(NOT DRAW_CONFIG MATCHES "set \\(OpenCASCADE_Draw_LIBRARIES ([^)\n]*)\\)\n")
        message(FATAL_ERROR "opencascade[draw]: OCCT's CMake config names no Draw toolkits")
    endif()
    set(DRAW_TOOLKITS_LINE "${CMAKE_MATCH_0}")
    set(DRAW_TOOLKITS "${CMAKE_MATCH_1}")
    string(REPLACE "${DRAW_TOOLKITS_LINE}" "" DRAW_CONFIG "${DRAW_CONFIG}")
    foreach(toolkit IN LISTS DRAW_TOOLKITS)
        string(REGEX REPLACE "(set \\(OpenCASCADE_LIBRARIES [^)\n]*);${toolkit}([;)])" "\\1\\2"
            DRAW_CONFIG "${DRAW_CONFIG}")
        if(DRAW_CONFIG MATCHES "[; ]${toolkit}[;)]")
            message(FATAL_ERROR "opencascade[draw]: ${toolkit} is still in OCCT's CMake config")
        endif()
    endforeach()
    string(REGEX REPLACE "(set \\(OpenCASCADE_MODULES [^)\n]*);Draw\\)" "\\1)" DRAW_CONFIG "${DRAW_CONFIG}")
    if(DRAW_CONFIG MATCHES "[; ]Draw[;)]")
        message(FATAL_ERROR "opencascade[draw]: the module Draw is still in OCCT's CMake config")
    endif()
    file(WRITE "${DRAW_CONFIG_DIR}/OpenCASCADEConfig.cmake" "${DRAW_CONFIG}")
    file(READ "${DRAW_CONFIG_DIR}/OpenCASCADECompileDefinitionsAndFlags-release.cmake" DRAW_DEFINITIONS)
    string(REGEX REPLACE "set_property[^\n]*:HAVE_TK>\\)\n" "" DRAW_DEFINITIONS "${DRAW_DEFINITIONS}")
    file(WRITE "${DRAW_CONFIG_DIR}/OpenCASCADECompileDefinitionsAndFlags-release.cmake" "${DRAW_DEFINITIONS}")
    # The sample files OCCT installs beside DRAWEXE (22 MB).
    file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/share/opencascade/data")
endif()
vcpkg_cmake_config_fixup(CONFIG_PATH lib/cmake/opencascade)
if(VCPKG_TARGET_IS_LINUX)
    file(APPEND "${CURRENT_PACKAGES_DIR}/share/opencascade/OpenCASCADEConfig.cmake"
        "\n# MitCad's port (mitcad#2031): OpenGL through EGL, without Xlib.\nset(OpenCASCADE_WITH_EGL ON)\n")
endif()

#make occt includes relative to source_file
file(GLOB extra_headers
    LIST_DIRECTORIES false
    RELATIVE "${CURRENT_PACKAGES_DIR}/include/opencascade"
    "${CURRENT_PACKAGES_DIR}/include/opencascade/*.h"
)
list(JOIN extra_headers "|" extra_headers)
file(GLOB files "${CURRENT_PACKAGES_DIR}/include/opencascade/*.[hgl]xx")
foreach(file_name IN LISTS files)
    vcpkg_replace_string("${file_name}" "(# *include) <([a-zA-Z0-9_]*[.][hgl]xx|${extra_headers})>" [[\1 "\2"]] REGEX IGNORE_UNCHANGED)
endforeach()

if(VCPKG_LIBRARY_LINKAGE STREQUAL "static")
    vcpkg_replace_string("${CURRENT_PACKAGES_DIR}/include/opencascade/Standard_Macro.hxx" "defined(OCCT_STATIC_BUILD)" "(1)")
endif()

file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/debug/include")
file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/debug/share")
file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/share/opencascade/samples/qt")
file(REMOVE_RECURSE "${CURRENT_PACKAGES_DIR}/share/trash")

vcpkg_install_copyright(
    FILE_LIST
        "${SOURCE_PATH}/LICENSE_LGPL_21.txt"
        "${SOURCE_PATH}/OCCT_LGPL_EXCEPTION.txt"
)

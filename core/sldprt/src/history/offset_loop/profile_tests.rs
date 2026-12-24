// SPDX-License-Identifier: MIT
//! The offsets' profile data ([`super::profile`], mitcad#6101) on bytes of
//! corpus parts, with their sketches' curves as read (their numbers rounded
//! to 1e-9 mm).

use super::super::sketch::{Curve, Point, Sketch};
use super::profile::{Edge, profile_at};
use super::{Chains, View, named};

/// Bytes from their hex digits.
fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex digits"))
        .collect()
}

/// A curve of [`sketch`] by its points' places: a line's start and end; an
/// arc's start, end and centre; a circle's centre and seam; a spline's
/// start and end, its knots and its control points (mm).
enum Shape {
    Line(usize, usize),
    Arc(usize, usize, usize),
    Circle(usize, usize),
    Spline(usize, usize, &'static str, &'static str),
}
use Shape::*;

/// Points (mm) from `x y` pairs between commas.
fn points(text: &str) -> Vec<Point> {
    text.split(',')
        .map(|p| {
            let mut v = numbers(p).into_iter().map(|x| x / 1e3);
            let (x, y) = (v.next().expect("x"), v.next().expect("y"));
            Point { x, y }
        })
        .collect()
}

fn numbers(text: &str) -> Vec<f64> {
    text.split_whitespace()
        .map(|x| x.parse().expect("a number"))
        .collect()
}

/// A sketch of `at`'s points and the curves, each with whether it is
/// construction and the lowest number of its records.
fn sketch(at: &str, curves: &[(Shape, bool, u32)]) -> Sketch {
    let mut s = Sketch {
        points: points(at),
        ..Sketch::default()
    };
    for (shape, construction, number) in curves {
        s.curves.push(match *shape {
            Line(start, end) => Curve::Line { start, end },
            Arc(start, end, center) => Curve::Arc { start, end, center },
            Circle(center, seam) => Curve::Circle { center, seam },
            Spline(start, end, knots, poles) => {
                let (knots, poles) = (numbers(knots), points(poles));
                s.splines.push(super::Spline {
                    degree: knots.len() - poles.len() - 1,
                    knots,
                    poles,
                });
                Curve::Spline {
                    start,
                    end,
                    index: s.splines.len() - 1,
                }
            }
        });
        s.construction.push(*construction);
        s.numbers.push(Some(*number));
    }
    s
}

/// The offset of the data `d` in `s` (`given` are given already): each
/// chain's sources and results, sorted, the chains in order.
fn offset(d: &[u8], s: &Sketch, value: f64, given: &[Vec<usize>]) -> Option<Chains> {
    let pairs = super::super::dims::offset_pairs;
    let mut chains = named(d, 0, d.len(), s, value, given, pairs)?;
    for (a, b) in &mut chains {
        a.sort_unstable();
        b.sort_unstable();
    }
    chains.sort();
    Some(chains)
}

/// The loop and profile data of the first offset of a bar's outline (14 mm,
/// count 4, ids 5 to 8), from its count to the end of its profile data.
const OUT_AND_IN: &str = concat!(
    "0400000005000000060000000700000008000000000000000000000079e9263108ac8c3fa8600dbe3645d3bf80f4e479",
    "10bdb33f00000000000000007b100527a048d3bf0c7a996fa927b03f00000000000000000200f6970200f89705000000",
    "060000000200fa97c4060000fc97e00600000100fe974f810500ffffffff0000000000000000f8970700000008000000",
    "0200fa97440b0000fc97e00600000100fe974f810700ffffffff0000000000000000450279e9263108ac8c3f",
);

/// The same sketch's second offset (-14 mm, ids 9 to 12).
const IN_AND_OUT: &str = concat!(
    "04000000090000000a0000000b0000000c000000010000000000000079e9263108ac8cbf50a842f5164dd3bf00e244d8",
    "a424a93f00000000000000005c1605e4ad49d3bf25fba57bb927b03f00000000000000000200f6970200f89709000000",
    "0a0000000200fa97c4060000fc97e00600000100fe974f810900ffffffff0000000000000000f8970b0000000c000000",
    "0200fa97440b0000fc97e00600000100fe974f810b00ffffffff0000000000000000450279e9263108ac8cbf",
);

/// A corpus part's sketch of a bar's outline (mm): the two sides, each an arc
/// and a spline that runs on from it (0 with 6, 1 with 7), and the chains 14 mm
/// outside them (2 with 8, 5 with 11) and inside (4 with 10, 3 with 9).
fn bar() -> Sketch {
    sketch(
        "-2.8 54.617954326, -600.0 63.5, -465.218470454 -10955.564696956, -600.0 -63.5, -2.8 \
         -54.617954326, -465.218470454 10955.564696956, -2.212529599 68.605623129, \
         -600.106947207 77.499738927, -465.218470454 -10955.564696956, -599.893111705 \
         -49.500259977, -3.387470401 -40.630285524, -465.218470454 10955.564696956, \
         -3.387470401 40.630285524, -599.893111705 49.500259977, -465.218470454 \
         -10955.564696956, -600.106947207 -77.499738927, -2.212529599 -68.605623129, \
         -465.218470454 10955.564696956, -818.031988917 50.24376877, -818.031988917 \
         -50.24376877, -822.09596675 63.640935791, -813.968011083 -36.84660175, \
         -813.968011083 36.84660175, -822.09596675 -63.640935791",
        &[
            (Arc(0, 1, 2), false, 2),
            (Arc(3, 4, 5), false, 3),
            (Arc(6, 7, 8), false, 7),
            (Arc(9, 10, 11), false, 8),
            (Arc(12, 13, 14), false, 9),
            (Arc(15, 16, 17), false, 10),
            (
                Spline(
                    1,
                    18,
                    "0.66013452498 0.66013452498 0.66013452498 0.66013452498 0.693136581802 \
                 0.726144092301 0.759169240879 0.792180463029 0.825231250193 0.858370520787 \
                 0.891678197804 0.900770634875 0.900770634875 0.900770634875 0.900770634875",
                    "-600.0 63.5, -610.000134336 63.46964186, -630.001428784 63.275529599, \
                 -660.010883923 62.830970642, -689.989864847 61.299547122, -720.017460718 \
                 60.971352154, -750.046740039 59.310833128, -780.04545051 56.365317893, \
                 -802.8450184 54.036265559, -815.393224801 51.044227468, -818.031988917 \
                 50.24376877",
                ),
                false,
                3,
            ),
            (
                Spline(
                    3,
                    19,
                    "0.66013452498 0.66013452498 0.66013452498 0.66013452498 0.693136581802 \
                 0.726144092301 0.759169240879 0.792180463029 0.825231250193 0.858370520787 \
                 0.891678197804 0.900770634875 0.900770634875 0.900770634875 0.900770634875",
                    "-600.0 -63.5, -610.000134336 -63.46964186, -630.001428784 -63.275529599, \
                 -660.010883923 -62.830970642, -689.989864847 -61.299547122, -720.017460718 \
                 -60.971352154, -750.046740039 -59.310833128, -780.04545051 -56.365317893, \
                 -802.8450184 -54.036265559, -815.393224801 -51.044227468, -818.031988917 \
                 -50.24376877",
                ),
                false,
                4,
            ),
            (
                Spline(
                    7,
                    20,
                    "0.660204981438 0.660204981438 0.660204981438 0.660204981438 0.675240334778 \
                 0.690275688117 0.705311041457 0.720346394797 0.735381748137 0.750417101477 \
                 0.765452454817 0.780487808156 0.795523161496 0.810558514836 0.825593868176 \
                 0.840629221516 0.855664574855 0.863182251525 0.870699928195 0.878217604865 \
                 0.885735281535 0.88949411987 0.893252958205 0.89701179654 0.898891215707 \
                 0.900770634875 0.900770634875 0.900770634875 0.900770634875",
                    "-600.106947207 77.499738927, -604.687233589 77.485703876, -613.854633227 \
                 77.43005926, -627.563765507 77.285410228, -641.276277865 77.110144443, \
                 -655.097906758 76.839472355, -668.995098344 76.346647086, -682.637986336 \
                 75.742947124, -696.016011679 75.307577653, -709.643860643 75.052521443, \
                 -723.558496903 74.68228185, -737.498255321 74.015336836, -751.419282282 \
                 73.076992901, -765.256895732 71.876242536, -776.672344573 70.752962886, \
                 -785.759436456 69.846509614, -792.742072996 69.103245159, -799.845910634 \
                 68.21640703, -805.861540242 67.292842236, -810.729530025 66.398149382, \
                 -814.388511441 65.645076369, -817.550941403 64.904383412, -820.128446419 \
                 64.219788065, -821.444750654 63.838479628, -822.09596675 63.640935791",
                ),
                false,
                5,
            ),
            (
                Spline(
                    9,
                    21,
                    "0.660063695085 0.660063695085 0.660063695085 0.660063695085 0.675107878822 \
                 0.690152062559 0.705196246296 0.720240430033 0.73528461377 0.750328797506 \
                 0.765372981243 0.78041716498 0.795461348717 0.810505532454 0.825549716191 \
                 0.840593899928 0.855638083664 0.863160175533 0.870682267401 0.87820435927 \
                 0.885726451138 0.889487497072 0.893248543006 0.897009588941 0.898890111908 \
                 0.900770634875 0.900770634875 0.900770634875 0.900770634875",
                    "-599.893111705 -49.500259977, -604.427451809 -49.486494749, -613.48918131 \
                 -49.43214051, -627.122498663 -49.288637121, -640.754520243 -49.114739685, \
                 -654.273612547 -48.850152735, -667.702435333 -48.376117072, -681.377100237 \
                 -47.770311592, -695.327600034 -47.314884029, -709.041491605 -47.058823914, \
                 -722.463685109 -46.701649365, -735.842746795 -46.062382438, -749.207010334 \
                 -45.162865535, -762.605257598 -44.001463986, -773.868071753 -42.893828198, \
                 -782.931195011 -41.989561201, -789.552316791 -41.284046545, -796.018702985 \
                 -40.475683677, -801.266369185 -39.667972562, -805.369739291 -38.91394371, \
                 -808.419606228 -38.285210675, -810.818392421 -37.721621027, -812.653351947 \
                 -37.233502378, -813.527791405 -36.980140655, -813.968011083 -36.84660175",
                ),
                false,
                7,
            ),
            (
                Spline(
                    13,
                    22,
                    "0.660063695085 0.660063695085 0.660063695085 0.660063695085 0.675107878822 \
                 0.690152062559 0.705196246296 0.720240430033 0.73528461377 0.750328797506 \
                 0.765372981243 0.78041716498 0.795461348717 0.810505532454 0.825549716191 \
                 0.840593899928 0.855638083664 0.863160175533 0.870682267401 0.87820435927 \
                 0.885726451138 0.889487497072 0.893248543006 0.897009588941 0.898890111908 \
                 0.900770634875 0.900770634875 0.900770634875 0.900770634875",
                    "-599.893111705 49.500259977, -604.427451809 49.486494749, -613.48918131 \
                 49.43214051, -627.122498663 49.288637121, -640.754520242 49.114739685, \
                 -654.273612547 48.850152735, -667.702435333 48.376117072, -681.377100237 \
                 47.770311592, -695.327600034 47.314884029, -709.041491605 47.058823914, \
                 -722.463685109 46.701649365, -735.842746795 46.062382438, -749.207010334 \
                 45.162865535, -762.605257598 44.001463986, -773.868071753 42.893828198, \
                 -782.931195011 41.989561201, -789.552316791 41.284046545, -796.018702985 \
                 40.475683677, -801.266369185 39.667972562, -805.369739291 38.91394371, \
                 -808.419606228 38.285210675, -810.818392421 37.721621027, -812.653351947 \
                 37.233502378, -813.527791405 36.980140655, -813.968011083 36.84660175",
                ),
                false,
                9,
            ),
            (
                Spline(
                    15,
                    23,
                    "0.660204981438 0.660204981438 0.660204981438 0.660204981438 0.675240334778 \
                 0.690275688118 0.705311041457 0.720346394797 0.735381748137 0.750417101477 \
                 0.765452454817 0.780487808156 0.795523161496 0.810558514836 0.825593868176 \
                 0.840629221516 0.855664574855 0.863182251525 0.870699928195 0.878217604865 \
                 0.885735281535 0.88949411987 0.893252958205 0.89701179654 0.898891215707 \
                 0.900770634875 0.900770634875 0.900770634875 0.900770634875",
                    "-600.106947207 -77.499738927, -604.687233589 -77.485703876, -613.854633227 \
                 -77.43005926, -627.563765507 -77.285410228, -641.276277865 -77.110144443, \
                 -655.097906758 -76.839472355, -668.995098344 -76.346647086, -682.637986336 \
                 -75.742947124, -696.016011679 -75.307577653, -709.643860643 -75.052521443, \
                 -723.558496903 -74.68228185, -737.498255321 -74.015336836, -751.419282282 \
                 -73.076992901, -765.256895732 -71.876242536, -776.672344573 -70.752962886, \
                 -785.759436456 -69.846509614, -792.742072996 -69.103245159, -799.845910634 \
                 -68.21640703, -805.861540242 -67.292842236, -810.729530025 -66.398149382, \
                 -814.388511441 -65.645076369, -817.550941403 -64.904383412, -820.128446419 \
                 -64.219788065, -821.444750654 -63.838479628, -822.09596675 -63.640935791",
                ),
                false,
                11,
            ),
        ],
    )
}

/// The profile data's layout on the bar's two offsets: two loops of an arc
/// and a spline, the first run the way its curves are kept, the second
/// against its arc; the last edge of each marked; the distance again.
#[test]
fn an_offset_s_profile_data() {
    let edge = |forward, spline, last| Edge {
        forward,
        spline,
        last,
    };
    let loops = [
        vec![edge(true, false, false), edge(true, true, true)],
        vec![edge(false, false, false), edge(true, true, true)],
    ];
    for (bytes, distance) in [(OUT_AND_IN, 0.014), (IN_AND_OUT, -0.014)] {
        let d = hex(bytes);
        let p = profile_at(&d, 28).expect("profile data");
        assert_eq!(p.loops, loops);
        assert!((p.distance - distance).abs() < 1e-15);
        // Not a byte off, nor cut before its end.
        assert!(profile_at(&d, 27).is_none());
        assert!(profile_at(&d[..d.len() - 1], 28).is_none());
    }
}

/// Both offsets of a bar's outline by 14 mm (mitcad#6101): each side is
/// 14 mm from the chain outside it and from the one inside it, and each of
/// those from the side, so by the distances alone four ways make up the
/// count. Both sides run away from the bar's root, and the first offset's
/// results lie to their right: outside the one, inside the other. The outer
/// chain of the second side, offset back to that side, runs and turns the
/// same way; its records are younger than the side's, so it is no source. The second offset, of the same two sides, goes the other way.
#[test]
fn a_bar_s_sides_offset_both_ways() {
    let s = bar();
    let mut d = hex(OUT_AND_IN);
    d.extend(hex(IN_AND_OUT));
    let value = 0.014;
    let first = offset(&d, &s, value, &[]).expect("the first offset");
    assert_eq!(first, [(vec![0, 6], vec![2, 8]), (vec![1, 7], vec![3, 9])]);
    // Given, the second is next: the same sources, other results.
    let key = super::super::dims::offset_key(&first);
    let second = offset(&d, &s, value, std::slice::from_ref(&key)).expect("the second offset");
    assert_eq!(
        second,
        [(vec![0, 6], vec![4, 10]), (vec![1, 7], vec![5, 11])]
    );
    let other = super::super::dims::offset_key(&second);
    assert!(offset(&d, &s, value, &[key, other]).is_none());
    // Without the records' numbers two ways are left: none is taken.
    let mut unnumbered = bar();
    unnumbered.numbers.clear();
    assert!(offset(&d, &unnumbered, value, &[]).is_none());
}

/// The loop and profile data of an offset of a spline by 11 mm (count 1).
const TRIMMED_RESULT: &str = concat!(
    "01000000020000000000000000000000ba490c022b87863f79a78a2ac87fb33f35f961d28660a33f0000000000000000",
    "6fb3749d1497b33f5cf52dc5f97e9b3f00000000000000000200648301006683020000000200000001006883e0060000",
    "01006a83ef820500ffffffff00000000000000004502ba490c022b87863f",
);

/// A corpus part's sketch: a drawn spline (0), the copy of its offset 11 mm
/// inside as it was made (1, construction), and that offset drawn and trimmed
/// 0.1 mm before its end (2).
fn trimmed_result() -> Sketch {
    sketch(
        "-100.0 32.5, 253.266683494 41.149281817, -99.872268217 21.500741634, 253.368519292 \
         30.149753215, 253.266683494 30.14880886",
        &[
            (
                Spline(
                    0,
                    1,
                    "0 0 0 0 0 0 0.015384615385 0.030769230769 0.046153846154 0.061538461538 \
                 0.076923076923 0.092307692308 0.107692307692 0.123076923077 0.138461538462 \
                 0.153846153846 0.169230769231 0.184615384615 0.2 0.215384615385 \
                 0.230769230769 0.246153846154 0.261538461538 0.276923076923 0.280246085105 \
                 0.280246085105 0.280246085105 0.280246085105 0.280246085105 0.280246085105",
                    "-100.0 32.5, -96.174855464 32.544420498, -88.515008013 32.661281202, \
                 -76.996561871 32.920635187, -61.583672477 33.415864535, -42.241048141 \
                 34.180859839, -22.843265137 34.968553147, -3.41516789 35.673450614, \
                 16.017832608 36.241709861, 35.43239756 36.715625558, 54.806699898 \
                 37.191253893, 74.113376067 37.752503079, 93.325358836 38.424743418, \
                 112.3926775 39.095087543, 131.282398495 39.496426312, 150.239462841 \
                 39.689919795, 169.540666401 39.826999952, 189.348804385 40.072193046, \
                 209.583200779 40.491132355, 226.486313803 40.8140461, 239.14600876 \
                 40.999491082, 247.749129998 41.096761034, 252.435356509 41.141585229, \
                 253.266683499 41.149281817",
                ),
                false,
                3,
            ),
            (
                Spline(
                    2,
                    3,
                    "0 0 0 0 0.017515380319 0.035030760638 0.070061521276 0.087576901595 \
                 0.105092281914 0.122607662233 0.140123042552 0.157638422871 0.17515380319 \
                 0.19266918351 0.210184563829 0.227699944148 0.245215324467 0.253973014626 \
                 0.262730704786 0.271488394945 0.275867240025 0.280246085105 0.280246085105 \
                 0.280246085105 0.280246085105",
                    "-99.872268217 21.500741634, -92.536090263 21.585934932, -77.882913142 \
                 21.881201777, -48.445144645 22.882430363, -19.031743637 24.14505473, \
                 10.350393034 25.080126273, 32.414533752 25.640976801, 54.502567771 \
                 26.182691168, 76.550954478 26.829690273, 98.43794973 27.607915073, \
                 119.9281017 28.27528971, 141.295149421 28.610647205, 163.061799213 \
                 28.778197881, 185.544843504 29.018114336, 204.730926109 29.388219937, \
                 219.951699641 29.682159241, 231.250731785 29.877113447, 240.540198116 \
                 30.009734353, 247.899565928 30.096161262, 251.542453995 30.132847144, \
                 253.368519292 30.149753215",
                ),
                true,
                5,
            ),
            (
                Spline(
                    2,
                    4,
                    "0 0 0 0 0.017515380319 0.035030760638 0.070061521276 0.087576901595 \
                 0.105092281914 0.122607662233 0.140123042552 0.157638422871 0.17515380319 \
                 0.19266918351 0.210184563829 0.227699944148 0.245215324467 0.253973014626 \
                 0.262730704786 0.271488394945 0.275867240025 0.280164681704 0.280164681704 \
                 0.280164681704 0.280164681704",
                    "-99.872268217 21.500741634, -92.536090263 21.585934932, -77.882913142 \
                 21.881201777, -48.445144645 22.882430363, -19.031743637 24.14505473, \
                 10.350393034 25.080126273, 32.414533752 25.640976801, 54.502567771 \
                 26.182691168, 76.550954478 26.829690273, 98.43794973 27.607915073, \
                 119.9281017 28.27528971, 141.295149421 28.610647205, 163.061799213 \
                 28.778197881, 185.544843504 29.018114336, 204.730926109 29.388219937, \
                 219.951699641 29.682159241, 231.250731785 29.877113447, 240.540198116 \
                 30.009734353, 247.865362984 30.09575959, 251.474728969 30.132164584, \
                 253.266683494 30.14880886",
                ),
                false,
                6,
            ),
        ],
    )
}

/// A result the sketch trimmed after its offset (mitcad#6101): the drawn
/// one and its copy as it was made both lie at the distance; the copy's
/// ends are square to the source's, so it is the result. The stored points
/// lie on splines: the first is the source's.
#[test]
fn a_result_trimmed_after_the_offset() {
    let s = trimmed_result();
    let d = hex(TRIMMED_RESULT);
    let v = View::new(&s);
    let data = super::loop_data_at(&d, 16).expect("loop data");
    assert_eq!(v.holders(data.result), [0]);
    assert_eq!(v.holders(data.source), [1, 2]);
    let chains = offset(&d, &s, data.distance.abs(), &[]).expect("the offset");
    assert_eq!(chains, [(vec![0], vec![1])]);
}

/// The loop and profile data of an offset of a line by 25 mm (count 1, id 1).
const ONE_SIDE: &str = concat!(
    "010000000100000000000000000000009a9999999999993ff270fb34c6fbc53f47987b204075c13f0000000000000000",
    "8f84bb2a83b8c33fa784bb2a83b8c33f00000000000000000200b7810100b98101000000010000000100bb81e0060000",
    "45029a9999999999993f",
);

/// The same line's offset to its other side (id 2).
const OTHER_SIDE: &str = concat!(
    "010000000200000001000000000000009a9999999999993f2e987b204075c13f0771fb34c6fbc53f0000000000000000",
    "9184bb2a83b8c33fa784bb2a83b8c33f00000000000000000200b7810100b98102000000020000000100bb81e0060000",
    "45029a999999999999bf",
);

/// A corpus part's sketch: a line through the origin (0) and the lines 25 mm to
/// its right (1) and left (2).
fn line_and_both_sides() -> Sketch {
    sketch(
        "0.0 0.0, 308.136741382 308.136741382, 17.67766953 -17.67766953, 325.814410911 \
         290.459071852, -17.67766953 17.67766953, 290.459071852 325.814410911",
        &[
            (Line(0, 1), true, 1),
            (Line(2, 3), false, 3),
            (Line(4, 5), false, 4),
        ],
    )
}

/// The distance after the profile data tells the side (mitcad#6101): the
/// two offsets of one line keep the same distance before it, 25 mm, and
/// opposite ones after it, positive for the line to the right.
#[test]
fn the_second_distance_tells_the_side() {
    let s = line_and_both_sides();
    for (bytes, distance, result) in [(ONE_SIDE, 0.025, 1), (OTHER_SIDE, -0.025, 2)] {
        let d = hex(bytes);
        let data = super::loop_data_at(&d, 16).expect("loop data");
        assert!((data.distance - 0.025).abs() < 1e-15);
        let p = profile_at(&d, 16).expect("profile data");
        assert!((p.distance - distance).abs() < 1e-15);
        let value = data.distance;
        let chains = offset(&d, &s, value, &[]).expect("the offset");
        assert_eq!(chains, [(vec![0], vec![result])]);
        // Its result gone, the other side's line is not taken for it.
        let mut gone = line_and_both_sides();
        gone.curves[result] = Curve::Line { start: 0, end: 0 };
        assert!(offset(&d, &gone, value, &[]).is_none());
    }
}

/// The loop and profile data of an offset of a hexagon and a circle by
/// 1.6 mm (count 7, ids 4 to 10).
const HEXAGON_AND_CIRCLE: &str = concat!(
    "070000000400000005000000060000000700000008000000090000000a00000000000000000000002d431cebe2365abf",
    "b671cbe0615edf3f20021e43d8449b3f000000000000000049e17a14ae47df3f0620c52b21739a3f0000000000000000",
    "02001e8702002087040000000900000006002287c40600002287c40600002287c40600002287c40600002287c4060000",
    "2287c406000020870a0000000a00000001002287e006000045022d431cebe2365abf",
);

/// A corpus part's sketch: a hexagon drawn with round corners (0 to 5 with the
/// arcs 26 to 31), the sides of another 1.6 mm inside it (6 to 11), a
/// construction hexagon (12, 19 to 23) and the one 1.6 mm inside it (13 to
/// 18), and two circles about one centre (24, 25).
fn hexagon_and_circle() -> Sketch {
    sketch(
        "486.732050808 29.325, 490.767949192 22.334618943, 495.964101615 19.334618943, \
         504.035898385 19.334618943, 509.232050808 22.334618943, 513.267949192 29.325, \
         513.267949192 35.325, 509.232050808 42.315381057, 504.035898385 45.315381057, \
         495.964101615 45.315381057, 490.767949192 42.315381057, 486.732050808 35.325, \
         488.031088913 30.275, 492.240192379 22.984618943, 495.790896534 20.934618943, \
         504.209103466 20.934618943, 507.759807621 22.984618943, 511.968911087 30.275, \
         511.968911087 34.375, 507.759807621 41.665381057, 504.209103466 43.715381057, \
         495.790896534 43.715381057, 492.240192379 41.665381057, 488.031088913 34.375, 485.0 \
         32.325, 492.5 19.334618943, 493.423760431 43.715381057, 486.847520861 32.325, \
         493.423760431 20.934618943, 506.576239569 20.934618943, 513.152479139 32.325, \
         506.576239569 43.715381057, 492.5 45.315381057, 507.5 19.334618943, 515.0 32.325, \
         507.5 45.315381057, 512.422763186 36.123019855, 500.0 32.325, 510.892675577 \
         35.655225127, 500.0 32.325, 491.92820323 32.325, 495.964101615 25.334618943, \
         504.035898385 25.334618943, 508.07179677 32.325, 504.035898385 39.315381057, \
         495.964101615 39.315381057",
        &[
            (Line(0, 1), false, 1),
            (Line(2, 3), false, 2),
            (Line(4, 5), false, 3),
            (Line(6, 7), false, 4),
            (Line(8, 9), false, 5),
            (Line(10, 11), false, 6),
            (Line(12, 13), false, 8),
            (Line(14, 15), false, 9),
            (Line(16, 17), false, 10),
            (Line(18, 19), false, 11),
            (Line(20, 21), false, 12),
            (Line(22, 23), false, 13),
            (Line(24, 25), true, 41),
            (Line(26, 27), true, 29),
            (Line(27, 28), true, 31),
            (Line(28, 29), true, 33),
            (Line(29, 30), true, 36),
            (Line(30, 31), true, 38),
            (Line(31, 26), true, 40),
            (Line(32, 24), true, 42),
            (Line(25, 33), true, 43),
            (Line(33, 34), true, 44),
            (Line(34, 35), true, 45),
            (Line(35, 32), true, 46),
            (Circle(37, 36), true, 1),
            (Circle(39, 38), true, 3),
            (Arc(11, 0, 40), false, 6),
            (Arc(1, 2, 41), false, 7),
            (Arc(3, 4, 42), false, 8),
            (Arc(5, 6, 43), false, 9),
            (Arc(7, 8, 44), false, 10),
            (Arc(9, 10, 45), false, 11),
        ],
    )
}

/// An offset of a hexagon and a circle inwards by 1.6 mm (mitcad#6101): the
/// second loop, of one curve, fits the circle and each side of the drawn
/// hexagon with the parallel side inside it. Only the circles are whole
/// chains; the hexagon's sides are parts of its outline.
#[test]
fn a_loop_of_whole_chains() {
    let s = hexagon_and_circle();
    let d = hex(HEXAGON_AND_CIRCLE);
    let data = super::loop_data_at(&d, 40).expect("loop data");
    let chains = offset(&d, &s, data.distance.abs(), &[]).expect("the offset");
    assert_eq!(
        chains,
        [
            (vec![12, 19, 20, 21, 22, 23], vec![13, 14, 15, 16, 17, 18]),
            (vec![24], vec![25]),
        ]
    );
}

/// The loop and profile data of an offset of a closed outline of four lines
/// and four splines by 2 mm, in a stream of more than 32,767 classes and
/// objects (class tags of six bytes).
const LONG_TAGS: &str = concat!(
    "0800000011000000120000001300000014000000150000001600000017000000180000000000000000000000fca9f1d2",
    "4d62603f5e294dfc2ed091bff4acdd76a1b9ae3f00000000000000003de8dd83ca878fbff3acdd76a1b9ae3f00000000",
    "000000000200538601005586110000001800000008005786c4060000ffff01001e00736750474d53656374696f6e6564",
    "4f666673657445646765446174615f63c40600000100ffff01001500736750474d53656374696f6e48616e646c65735f",
    "63b38d1800ffffffff00000000000000005786c4060000ff7f39b20080c40600000100ff7f3bb20080b38d1900ffffff",
    "ff00000000000000005786c4060000ff7f39b20080c40600000100ff7f3bb20080b38d1a00ffffffff00000000000000",
    "005786440b0000ff7f39b20080c40600000100ff7f3bb20080b38d1b00ffffffff00000000000000004502fca9f1d24d",
    "62603f",
);

/// Class tags past 32,767 (`ff 7f` and a u32), on an offset of a closed
/// outline of splines and lines in turn: no edge ends it, and each spline's
/// section handle is read over.
#[test]
fn profile_data_with_long_class_tags() {
    let d = hex(LONG_TAGS);
    let p = profile_at(&d, 44).expect("profile data");
    assert_eq!(p.loops.len(), 1);
    let splines: Vec<bool> = p.loops[0].iter().map(|e| e.spline).collect();
    assert_eq!(
        splines,
        [false, true, false, true, false, true, false, true]
    );
    assert!(p.loops[0].iter().all(|e| !e.last));
    assert!((p.distance - 0.002).abs() < 1e-15);
}

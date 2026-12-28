// SPDX-License-Identifier: MIT
#pragma once

// The 3D annotations of a STEP AP242 file (mitcad#7236): dimensions with
// tolerances and fits, datums, feature control frames and notes as data
// tied to the faces and edges they are about, and as a picture (lines in
// the annotation's plane) for viewers that show no data.
//
// The entities are made and read here with OCCT's STEP classes, not by the
// GD&T mode of OCCT's STEP translators, which
//   - writes values, tolerances and text places without converting them to
//     the file's unit,
//   - makes one datum of the datums of one letter in different parts,
//   - writes a runout zone for every tolerance that has a zone's form,
//   - writes the middle of two limits in place of the nominal value,
//   - reads a lower deviation without its sign and an angle's deviations
//     in another unit than its value.

#include <array>
#include <cstddef>
#include <optional>
#include <string>
#include <vector>

namespace mitcad::io {

// What an annotation is. Every length between two picks is a Distance; the
// model tells its own kinds (an offset, a distance of axes) from the picks.
enum class StepAnnotationKind {
  Distance,
  Angle,
  Radius,
  Diameter,
  Note,
  Datum,
  Frame,
};

// What an annotation is tied to: a body of its part (its index there), or
// one of the body's faces, edges or vertices by its index as
// TopExp::MapShapes numbers them, from 0 (Body::face_colors numbers the
// faces so too).
struct StepPick {
  enum class Of { Body, Face, Edge, Vertex };
  std::size_t body = 0;
  Of of = Of::Body;
  std::size_t index = 0;
};

// How a dimension's value may vary, in millimetres, or radians for an
// angle; `lower` has its sign (-0.1 below the value, +0.1 above it).
struct StepTolerance {
  enum class Form {
    None,
    Deviations, // the value with an upper and a lower deviation
    Limits,     // the same deviations given as the two sizes
    Fit,        // an ISO 286 class, with its deviations where they are known
  };
  Form form = Form::None;
  double upper = 0.0;
  double lower = 0.0;
  // A fit's: the deviations are known, whether it is a hole's, its letters
  // ("H", "js") and its grade ("7").
  bool has_deviations = false;
  bool hole = false;
  std::string variance;
  std::string grade;
};

// A feature control frame's datum: its letter and its material condition
// ('M', 'L' or 0 for none). Read, the letters of a common datum are
// joined ("A-B").
struct StepDatumReference {
  std::string letter;
  char condition = 0;
};

// A geometric tolerance (ISO 1101); the characteristic by the model's key
// ("flatness", "circular_runout").
struct StepFrame {
  std::string characteristic;
  double value = 0.0;
  bool diameter = false;
  char condition = 0;
  // In their order of precedence.
  std::vector<StepDatumReference> datums;
};

// The picture of an annotation in its part's coordinates (millimetres):
// its plane and its lines, texts among them.
struct StepPicture {
  std::array<double, 3> origin{{0.0, 0.0, 0.0}};
  std::array<double, 3> normal{{0.0, 0.0, 1.0}};
  std::array<double, 3> x{{1.0, 0.0, 0.0}};
  std::vector<std::vector<std::array<double, 3>>> lines;
};

struct StepAnnotation {
  StepAnnotationKind kind = StepAnnotationKind::Note;
  std::string name;
  // The first pick's faces or edges, and the second's (of a Distance or an
  // Angle between two). A Distance or an Angle without a second is a size
  // of the first (a hole's depth, a cone's angle), named by `measure`.
  std::vector<StepPick> a;
  std::vector<StepPick> b;
  // A dimension's value: millimetres, or radians for an angle.
  double value = 0.0;
  // False where a file gives a dimension its two sizes and no value of its
  // own: `value` is then only what the tolerance's deviations count from.
  bool nominal = true;
  // Which measure of its picks a Distance is, in the model's word
  // ("offset", "axis_distance"); empty where a file does not say.
  std::string measure;
  // The decimals its value is shown with; none: as many as it needs.
  std::optional<int> decimals;
  StepTolerance tolerance;
  // A note's text (UTF-8, lines split at '\n'); a dimension's own words
  // after its value, with those before it and those in its place, which
  // are written as descriptions of it. Of a frame read, what a file says
  // of it that StepFrame has no place for ("projected zone 10 mm"): it is
  // not the same tolerance without. Not written.
  std::string text;
  std::string before;
  std::string replace;
  // A datum's letter.
  std::string letter;
  StepFrame frame;
  // The dimension a frame stands under: its index among the annotations of
  // the same part.
  std::optional<std::size_t> on;
  StepPicture picture;
};

// A named view and the annotations it shows (their indices among the
// annotations of the file's top part or assembly).
struct StepView {
  std::string name;
  std::array<double, 3> eye{{0.0, 0.0, 1.0}};
  std::array<double, 3> target{{0.0, 0.0, 0.0}};
  std::array<double, 3> up{{0.0, 1.0, 0.0}};
  // The height the view shows, millimetres.
  double height = 0.0;
  std::vector<std::size_t> annotations;
};

// An annotation that was not written as data, and why.
struct StepUnwritten {
  enum class Why {
    PickNotWritten, // a face or an edge it is about has no entity in the file
    SeveralParts,   // its picks are in different parts of the file
    DatumMissing,   // a frame refers to a datum its part has no label for
    KindUnknown,    // the characteristic has no entity in AP242
  };
  std::size_t definition = 0;
  std::size_t annotation = 0;
  Why why = Why::PickNotWritten;
  // Its picture is in the file all the same.
  bool picture = false;
};

// What a file's annotations gave beside those read.
struct StepAnnotationReport {
  // Pictures without data: not read, only counted.
  std::size_t pictures_only = 0;
  // Data that could not be read or tied to a face or an edge, in words.
  std::vector<std::string> left_out;
};

} // namespace mitcad::io

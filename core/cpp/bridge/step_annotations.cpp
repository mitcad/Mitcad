// SPDX-License-Identifier: MIT
#include "bridge/step_annotations.hpp"

#include <array>
#include <cstdint>
#include <stdexcept>
#include <string>
#include <utility>

#include "mitcad_bridge/kernel/step_annotations.h"

namespace mitcad::bridge {
namespace {

using Kind = io::StepAnnotationKind;
using Form = io::StepTolerance::Form;

Kind kind_of(AnnotationKind kind) {
  switch (kind) {
  case AnnotationKind::Distance:
    return Kind::Distance;
  case AnnotationKind::Angle:
    return Kind::Angle;
  case AnnotationKind::Radius:
    return Kind::Radius;
  case AnnotationKind::Diameter:
    return Kind::Diameter;
  case AnnotationKind::Datum:
    return Kind::Datum;
  case AnnotationKind::Frame:
    return Kind::Frame;
  default:
    return Kind::Note;
  }
}

AnnotationKind bridged(Kind kind) {
  switch (kind) {
  case Kind::Distance:
    return AnnotationKind::Distance;
  case Kind::Angle:
    return AnnotationKind::Angle;
  case Kind::Radius:
    return AnnotationKind::Radius;
  case Kind::Diameter:
    return AnnotationKind::Diameter;
  case Kind::Datum:
    return AnnotationKind::Datum;
  case Kind::Frame:
    return AnnotationKind::Frame;
  case Kind::Note:
    break;
  }
  return AnnotationKind::Note;
}

char condition_of(AnnotationCondition condition) {
  switch (condition) {
  case AnnotationCondition::Maximum:
    return 'M';
  case AnnotationCondition::Least:
    return 'L';
  default:
    return 0;
  }
}

AnnotationCondition bridged(char condition) {
  switch (condition) {
  case 'M':
    return AnnotationCondition::Maximum;
  case 'L':
    return AnnotationCondition::Least;
  default:
    return AnnotationCondition::Regardless;
  }
}

std::vector<io::StepPick> picks_of(const rust::Vec<AnnotationPick>& from) {
  std::vector<io::StepPick> picks;
  picks.reserve(from.size());
  for (const AnnotationPick& pick : from) {
    io::StepPick one;
    one.body = pick.body;
    one.index = pick.index;
    if (pick.of == AnnotationPickOf::Face) {
      one.of = io::StepPick::Of::Face;
    } else if (pick.of == AnnotationPickOf::Edge) {
      one.of = io::StepPick::Of::Edge;
    } else if (pick.of == AnnotationPickOf::Vertex) {
      one.of = io::StepPick::Of::Vertex;
    }
    picks.push_back(one);
  }
  return picks;
}

rust::Vec<AnnotationPick> bridged(const std::vector<io::StepPick>& from) {
  rust::Vec<AnnotationPick> picks;
  for (const io::StepPick& pick : from) {
    AnnotationPick one;
    one.body = pick.body;
    one.index = pick.index;
    one.of = AnnotationPickOf::Body;
    if (pick.of == io::StepPick::Of::Face) {
      one.of = AnnotationPickOf::Face;
    } else if (pick.of == io::StepPick::Of::Edge) {
      one.of = AnnotationPickOf::Edge;
    } else if (pick.of == io::StepPick::Of::Vertex) {
      one.of = AnnotationPickOf::Vertex;
    }
    picks.push_back(one);
  }
  return picks;
}

} // namespace

std::unique_ptr<AnnotationList> new_annotation_list() {
  return std::make_unique<AnnotationList>();
}

void push_annotation(AnnotationList& list, const Annotation& from) {
  io::StepAnnotation to;
  to.kind = kind_of(from.kind);
  to.name = std::string(from.name);
  to.a = picks_of(from.a);
  to.b = picks_of(from.b);
  to.value = from.value;
  to.nominal = from.nominal;
  to.measure = std::string(from.measure);
  if (from.has_decimals) {
    to.decimals = static_cast<int>(from.decimals);
  }
  switch (from.tolerance) {
  case AnnotationTolerance::Deviations:
    to.tolerance.form = Form::Deviations;
    break;
  case AnnotationTolerance::Limits:
    to.tolerance.form = Form::Limits;
    break;
  case AnnotationTolerance::Fit:
    to.tolerance.form = Form::Fit;
    break;
  default:
    break;
  }
  to.tolerance.upper = from.upper;
  to.tolerance.lower = from.lower;
  to.tolerance.has_deviations = from.has_deviations;
  to.tolerance.hole = from.hole;
  to.tolerance.variance = std::string(from.variance);
  to.tolerance.grade = std::string(from.grade);
  to.text = std::string(from.text);
  to.before = std::string(from.before);
  to.replace = std::string(from.replace);
  to.letter = std::string(from.letter);
  to.frame.characteristic = std::string(from.characteristic);
  to.frame.value = from.zone;
  to.frame.diameter = from.zone_diameter;
  to.frame.condition = condition_of(from.zone_condition);
  for (const AnnotationDatum& datum : from.datums) {
    to.frame.datums.push_back(io::StepDatumReference{std::string(datum.letter), condition_of(datum.condition)});
  }
  if (from.has_on) {
    to.on = from.on;
  }
  to.picture.origin = from.origin;
  to.picture.normal = from.normal;
  to.picture.x = from.x;
  std::size_t at = 0;
  for (const std::size_t count : from.line_points) {
    if (count > (from.points.size() - at) / 3) {
      throw std::invalid_argument("push_annotation: a line has more points than the list");
    }
    std::vector<std::array<double, 3>> line;
    line.reserve(count);
    for (std::size_t i = 0; i < count; ++i, at += 3) {
      line.push_back({from.points[at], from.points[at + 1], from.points[at + 2]});
    }
    to.picture.lines.push_back(std::move(line));
  }
  list.items.push_back(std::move(to));
}

std::size_t annotation_count(const AnnotationList& list) {
  return list.items.size();
}

Annotation annotation_at(const AnnotationList& list, std::size_t index) {
  const io::StepAnnotation& from = list.items.at(index);
  Annotation to;
  to.kind = bridged(from.kind);
  to.name = rust::String::lossy(from.name);
  to.a = bridged(from.a);
  to.b = bridged(from.b);
  to.value = from.value;
  to.nominal = from.nominal;
  to.measure = rust::String::lossy(from.measure);
  to.has_decimals = from.decimals.has_value();
  to.decimals = static_cast<std::uint8_t>(from.decimals.value_or(0));
  to.tolerance = AnnotationTolerance::Plain;
  switch (from.tolerance.form) {
  case Form::None:
    break;
  case Form::Deviations:
    to.tolerance = AnnotationTolerance::Deviations;
    break;
  case Form::Limits:
    to.tolerance = AnnotationTolerance::Limits;
    break;
  case Form::Fit:
    to.tolerance = AnnotationTolerance::Fit;
    break;
  }
  to.upper = from.tolerance.upper;
  to.lower = from.tolerance.lower;
  to.has_deviations = from.tolerance.has_deviations;
  to.hole = from.tolerance.hole;
  to.variance = rust::String::lossy(from.tolerance.variance);
  to.grade = rust::String::lossy(from.tolerance.grade);
  to.text = rust::String::lossy(from.text);
  to.before = rust::String::lossy(from.before);
  to.replace = rust::String::lossy(from.replace);
  to.letter = rust::String::lossy(from.letter);
  to.characteristic = rust::String::lossy(from.frame.characteristic);
  to.zone = from.frame.value;
  to.zone_diameter = from.frame.diameter;
  to.zone_condition = bridged(from.frame.condition);
  for (const io::StepDatumReference& datum : from.frame.datums) {
    AnnotationDatum one;
    one.letter = rust::String::lossy(datum.letter);
    one.condition = bridged(datum.condition);
    to.datums.push_back(std::move(one));
  }
  to.has_on = from.on.has_value();
  to.on = from.on.value_or(0);
  to.origin = from.picture.origin;
  to.normal = from.picture.normal;
  to.x = from.picture.x;
  for (const auto& line : from.picture.lines) {
    to.line_points.push_back(line.size());
    for (const std::array<double, 3>& point : line) {
      for (const double coordinate : point) {
        to.points.push_back(coordinate);
      }
    }
  }
  return to;
}

} // namespace mitcad::bridge

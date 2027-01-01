// SPDX-License-Identifier: MIT
#include "bridge/dressup.hpp"

#include <cstdio>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include "mitcad/geometry/dressup.hpp"
#include "mitcad_bridge/kernel/dressup.h"

namespace mitcad::bridge {
namespace {

std::vector<std::string> names(const rust::Vec<rust::String>& list) {
  std::vector<std::string> result;
  for (const rust::String& name : list) {
    result.emplace_back(name);
  }
  return result;
}

// A JSON string of text (quotes, backslashes and control characters
// escaped).
std::string json_text(const std::string& text) {
  std::string out = "\"";
  for (const char c : text) {
    if (c == '"' || c == '\\') {
      out += '\\';
      out += c;
    } else if (static_cast<unsigned char>(c) < 0x20) {
      char escaped[8];
      std::snprintf(escaped, sizeof escaped, "\\u%04x", static_cast<unsigned>(static_cast<unsigned char>(c)));
      out += escaped;
    } else {
      out += c;
    }
  }
  return out + "\"";
}

// A note's places as the model's notices give them (mitcad#1327).
std::string places_json(const std::vector<geometry::Shape::NotePlace>& places) {
  using Kind = geometry::Shape::NotePlace::Kind;
  std::string out = "[";
  for (const geometry::Shape::NotePlace& place : places) {
    if (out.size() > 1) {
      out += ",";
    }
    switch (place.kind) {
    case Kind::Face:
      out += "{\"kind\":\"face\",\"name\":" + json_text(place.name) + "}";
      break;
    case Kind::Edge:
      out += "{\"kind\":\"edge\",\"name\":" + json_text(place.name) + "}";
      break;
    case Kind::Vertex:
      out += "{\"kind\":\"vertex\",\"name\":" + json_text(place.name) + "}";
      break;
    case Kind::Point: {
      char at[128];
      std::snprintf(at, sizeof at, "{\"kind\":\"point\",\"at\":[%.17g,%.17g,%.17g]}", place.point[0],
                    place.point[1], place.point[2]);
      out += at;
      break;
    }
    }
  }
  return out + "]";
}

// The setbacks asked for at listed corners (mitcad#3952).
std::vector<geometry::CornerSetback> setbacks_of(rust::Slice<const CornerSetback> setbacks) {
  std::vector<geometry::CornerSetback> converted;
  for (const CornerSetback& setback : setbacks) {
    converted.push_back({std::string(setback.vertex), setback.distance});
  }
  return converted;
}

rust::Vec<CornerSetback> setbacks_to_rust(const std::vector<geometry::CornerSetback>& setbacks) {
  rust::Vec<CornerSetback> converted;
  for (const geometry::CornerSetback& setback : setbacks) {
    converted.push_back(CornerSetback{rust::String(setback.vertex), setback.distance});
  }
  return converted;
}

geometry::FaceEdges face_edges(FilletTopology topology) {
  switch (topology) {
  case FilletTopology::Both:
    return geometry::FaceEdges::All;
  case FilletTopology::Rounded:
    return geometry::FaceEdges::Outside;
  case FilletTopology::Fillet:
    return geometry::FaceEdges::Inside;
  default:
    throw std::invalid_argument("unknown fillet topology");
  }
}

std::vector<geometry::FilletSet> fillet_sets(rust::Slice<const FilletSet> sets) {
  std::vector<geometry::FilletSet> converted;
  for (const FilletSet& set : sets) {
    geometry::FilletSet out;
    out.edges = names(set.edges);
    out.faces = names(set.faces);
    out.face_edges = face_edges(set.topology);
    out.tangent_chain = set.tangent_chain;
    out.curvature = set.curvature;
    out.weight = set.weight;
    out.two_span = set.two_span;
    switch (set.kind) {
    case FilletKind::Constant:
      out.size = geometry::FilletSize::Constant;
      out.radius = set.value;
      break;
    case FilletKind::ChordLength:
      out.size = geometry::FilletSize::ChordLength;
      out.chord = set.value;
      break;
    case FilletKind::Variable:
      out.size = geometry::FilletSize::Variable;
      out.radius = set.value;
      out.radius2 = set.value2;
      out.start_vertex = std::string(set.start_vertex);
      for (std::size_t i = 0; i + 1 < set.mid.size(); i += 2) {
        out.mid.emplace_back(set.mid[i], set.mid[i + 1]);
      }
      out.natural = set.natural;
      break;
    case FilletKind::Asymmetric:
      out.size = geometry::FilletSize::Asymmetric;
      out.radius = set.value;
      out.radius2 = set.value2;
      out.reference_face = std::string(set.reference_face);
      out.flip = set.flip;
      break;
    case FilletKind::Spline:
      out.size = geometry::FilletSize::Spline;
      out.start_vertex = std::string(set.start_vertex);
      out.knots.assign(set.knots.begin(), set.knots.end());
      out.radii.assign(set.radii.begin(), set.radii.end());
      break;
    case FilletKind::FullRound:
      out.size = geometry::FilletSize::FullRound;
      break;
    default:
      throw std::invalid_argument("unknown fillet size");
    }
    converted.push_back(std::move(out));
  }
  return converted;
}

std::vector<geometry::ChamferSet> chamfer_sets(rust::Slice<const ChamferSet> sets) {
  std::vector<geometry::ChamferSet> converted;
  for (const ChamferSet& set : sets) {
    geometry::ChamferSet out;
    out.edges = names(set.edges);
    out.faces = names(set.faces);
    out.tangent_chain = set.tangent_chain;
    out.spec.distance = set.distance;
    out.spec.flip = set.flip;
    out.spec.reference_face = std::string(set.reference_face);
    switch (set.kind) {
    case ChamferKind::EqualDistance:
      out.spec.type = geometry::ChamferType::EqualDistance;
      break;
    case ChamferKind::TwoDistances:
      out.spec.type = geometry::ChamferType::TwoDistances;
      out.spec.distance2 = set.value2;
      break;
    case ChamferKind::DistanceAngle:
      out.spec.type = geometry::ChamferType::DistanceAngle;
      out.spec.angle = set.value2;
      break;
    default:
      throw std::invalid_argument("unknown chamfer type");
    }
    converted.push_back(std::move(out));
  }
  return converted;
}

geometry::ChamferCorner corner_type(ChamferCornerKind corner) {
  switch (corner) {
  case ChamferCornerKind::Chamfer:
    return geometry::ChamferCorner::Chamfer;
  case ChamferCornerKind::Miter:
    return geometry::ChamferCorner::Miter;
  case ChamferCornerKind::Blend:
    return geometry::ChamferCorner::Blend;
  default:
    throw std::invalid_argument("unknown chamfer corner type");
  }
}

} // namespace

std::shared_ptr<geometry::Shape> fillet(rust::Str feature, const geometry::Shape& body,
                                        rust::Slice<const FilletSet> sets, bool rolling_ball_corners,
                                        rust::Slice<const CornerSetback> setbacks, bool contact_line_rides,
                                        bool imported) {
  // (On the thread that builds it: the older section of two roundings
  // wider than a strip where asked, mitcad#5622; an importer's fillet,
  // whose edges ending off their vertices are kept with an info,
  // mitcad#5974.)
  std::optional<geometry::ContactLineRidesScope> rides;
  if (contact_line_rides) {
    rides.emplace();
  }
  std::optional<geometry::ImporterFilletScope> importer;
  if (imported) {
    importer.emplace();
  }
  return geometry::with_former_names(geometry::fillet(std::string(feature), body, fillet_sets(sets),
                                                      rolling_ball_corners, setbacks_of(setbacks)),
                                     body);
}

std::shared_ptr<geometry::Shape> chamfer(rust::Str feature, const geometry::Shape& body,
                                         rust::Slice<const ChamferSet> sets, ChamferCornerKind corner,
                                         rust::Slice<const CornerSetback> setbacks) {
  return geometry::with_former_names(geometry::chamfer(std::string(feature), body, chamfer_sets(sets),
                                                       corner_type(corner), setbacks_of(setbacks)),
                                     body);
}

rust::Vec<CornerSetback> fillet_setback_corners(const geometry::Shape& body, rust::Slice<const FilletSet> sets,
                                                bool rolling_ball_corners) {
  return setbacks_to_rust(geometry::fillet_setback_corners(body, fillet_sets(sets), rolling_ball_corners));
}

rust::Vec<CornerSetback> chamfer_setback_corners(const geometry::Shape& body, rust::Slice<const ChamferSet> sets,
                                                 ChamferCornerKind corner) {
  return setbacks_to_rust(geometry::chamfer_setback_corners(body, chamfer_sets(sets), corner_type(corner)));
}

rust::Vec<rust::String> shape_notes(const geometry::Shape& shape) {
  rust::Vec<rust::String> notes;
  for (const std::string& note : shape.notes()) {
    notes.push_back(rust::String(note));
  }
  return notes;
}

rust::Vec<rust::String> shape_note_places(const geometry::Shape& shape) {
  rust::Vec<rust::String> places;
  for (const std::vector<geometry::Shape::NotePlace>& note : shape.note_places()) {
    places.push_back(rust::String(places_json(note)));
  }
  return places;
}

rust::Vec<rust::String> shape_infos(const geometry::Shape& shape) {
  rust::Vec<rust::String> infos;
  for (const std::string& info : shape.infos()) {
    infos.push_back(rust::String(info));
  }
  return infos;
}

rust::Vec<rust::String> shape_remarks(const geometry::Shape& shape) {
  rust::Vec<rust::String> remarks;
  for (const std::string& remark : shape.remarks()) {
    remarks.push_back(rust::String(remark));
  }
  return remarks;
}

rust::Vec<rust::String> shape_remark_places(const geometry::Shape& shape) {
  rust::Vec<rust::String> places;
  for (const std::vector<geometry::Shape::NotePlace>& remark : shape.remark_places()) {
    places.push_back(rust::String(places_json(remark)));
  }
  return places;
}

std::shared_ptr<geometry::Shape> chamfer_keeping_strips(rust::Str feature, const geometry::Shape& body,
                                                        rust::Slice<const ChamferSet> sets, ChamferCornerKind corner,
                                                        rust::Slice<const CornerSetback> setbacks, double kept_strip) {
  return geometry::with_former_names(
      geometry::chamfer_keeping_strips(std::string(feature), body, chamfer_sets(sets), corner_type(corner),
                                       setbacks_of(setbacks), kept_strip),
      body);
}

} // namespace mitcad::bridge

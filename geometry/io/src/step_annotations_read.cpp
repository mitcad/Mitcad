// SPDX-License-Identifier: MIT
#include "step_annotations.hpp"

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <locale>
#include <map>
#include <optional>
#include <set>
#include <sstream>
#include <string>
#include <unordered_map>
#include <utility>

#include <Interface_EntityIterator.hxx>
#include <Interface_Graph.hxx>
#include <Interface_InterfaceModel.hxx>
#include <Interface_ParamType.hxx>
#include <Interface_ReportEntity.hxx>
#include <Interface_UndefinedContent.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <STEPCAFControl_GDTProperty.hxx>
#include <STEPConstruct.hxx>
#include <STEPConstruct_UnitContext.hxx>
#include <StepAP242_DraughtingModelItemAssociation.hxx>
#include <StepAP242_ItemIdentifiedRepresentationUsage.hxx>
#include <StepBasic_MeasureWithUnit.hxx>
#include <StepBasic_NamedUnit.hxx>
#include <StepBasic_Unit.hxx>
#include <StepData_UndefinedEntity.hxx>
#include <StepDimTol_AngularityTolerance.hxx>
#include <StepDimTol_CircularRunoutTolerance.hxx>
#include <StepDimTol_CoaxialityTolerance.hxx>
#include <StepDimTol_ConcentricityTolerance.hxx>
#include <StepDimTol_CylindricityTolerance.hxx>
#include <StepDimTol_Datum.hxx>
#include <StepDimTol_DatumFeature.hxx>
#include <StepDimTol_DatumOrCommonDatum.hxx>
#include <StepDimTol_DatumReference.hxx>
#include <StepDimTol_DatumReferenceCompartment.hxx>
#include <StepDimTol_DatumReferenceElement.hxx>
#include <StepDimTol_DatumReferenceModifier.hxx>
#include <StepDimTol_DatumReferenceModifierWithValue.hxx>
#include <StepDimTol_DatumSystem.hxx>
#include <StepDimTol_DatumSystemOrReference.hxx>
#include <StepDimTol_FlatnessTolerance.hxx>
#include <StepDimTol_GeneralDatumReference.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRef.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMaxTol.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMod.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRefAndModGeoTolAndPosTol.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRefAndUneqDisGeoTol.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthMaxTol.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthMod.hxx>
#include <StepDimTol_GeometricTolerance.hxx>
#include <StepDimTol_GeometricToleranceModifier.hxx>
#include <StepDimTol_GeometricToleranceRelationship.hxx>
#include <StepDimTol_GeometricToleranceTarget.hxx>
#include <StepDimTol_GeometricToleranceType.hxx>
#include <StepDimTol_GeometricToleranceWithDatumReference.hxx>
#include <StepDimTol_GeometricToleranceWithDefinedAreaUnit.hxx>
#include <StepDimTol_GeometricToleranceWithDefinedUnit.hxx>
#include <StepDimTol_GeometricToleranceWithMaximumTolerance.hxx>
#include <StepDimTol_GeometricToleranceWithModifiers.hxx>
#include <StepDimTol_LineProfileTolerance.hxx>
#include <StepDimTol_ModifiedGeometricTolerance.hxx>
#include <StepDimTol_ParallelismTolerance.hxx>
#include <StepDimTol_PerpendicularityTolerance.hxx>
#include <StepDimTol_PositionTolerance.hxx>
#include <StepDimTol_ProjectedZoneDefinition.hxx>
#include <StepDimTol_RoundnessTolerance.hxx>
#include <StepDimTol_SimpleDatumReferenceModifierMember.hxx>
#include <StepDimTol_StraightnessTolerance.hxx>
#include <StepDimTol_SurfaceProfileTolerance.hxx>
#include <StepDimTol_SymmetryTolerance.hxx>
#include <StepDimTol_ToleranceZone.hxx>
#include <StepDimTol_ToleranceZoneForm.hxx>
#include <StepDimTol_TotalRunoutTolerance.hxx>
#include <StepDimTol_UnequallyDisposedGeometricTolerance.hxx>
#include <StepRepr_DescriptiveRepresentationItem.hxx>
#include <StepRepr_PropertyDefinition.hxx>
#include <StepRepr_PropertyDefinitionRepresentation.hxx>
#include <StepRepr_ReprItemAndMeasureWithUnit.hxx>
#include <StepRepr_ReprItemAndMeasureWithUnitAndQRI.hxx>
#include <StepRepr_Representation.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <StepRepr_ShapeAspect.hxx>
#include <StepRepr_ShapeAspectRelationship.hxx>
#include <StepShape_AngularLocation.hxx>
#include <StepShape_AngularSize.hxx>
#include <StepShape_DimensionalCharacteristicRepresentation.hxx>
#include <StepShape_DimensionalLocation.hxx>
#include <StepShape_DimensionalSize.hxx>
#include <StepShape_LimitsAndFits.hxx>
#include <StepShape_PlusMinusTolerance.hxx>
#include <StepShape_QualifiedRepresentationItem.hxx>
#include <StepShape_ShapeDimensionRepresentation.hxx>
#include <StepShape_ToleranceMethodDefinition.hxx>
#include <StepShape_ToleranceValue.hxx>
#include <StepShape_TopologicalRepresentationItem.hxx>
#include <StepShape_TypeQualifier.hxx>
#include <StepShape_ValueFormatTypeQualifier.hxx>
#include <StepShape_ValueQualifier.hxx>
#include <StepVisual_DraughtingCallout.hxx>
#include <TCollection_ExtendedString.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_TShape.hxx>
#include <Transfer_TransientProcess.hxx>
#include <XSControl_TransferReader.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "xcaf.hpp"

namespace mitcad::io::detail {

namespace {

std::string words(const occ::handle<TCollection_HAsciiString>& text) {
  return text.IsNull() ? std::string() : utf8(TCollection_ExtendedString(text->ToCString(), true));
}

std::string lower(std::string text) {
  std::transform(text.begin(), text.end(), text.begin(),
                 [](char c) { return c >= 'A' && c <= 'Z' ? static_cast<char>(c - 'A' + 'a') : c; });
  return text;
}

// An entity in the file's own words: one that OCCT has no class for, or
// that it could not read whole.
using Literal = occ::handle<StepData_UndefinedEntity>;

// The part of a type of an entity, which has several as a complex one.
Literal part_of(Literal entity, const char* type) {
  while (!entity.IsNull() && std::strcmp(entity->StepType(), type) != 0) {
    entity = entity->Next();
  }
  return entity;
}

// The type of a parameter (from 1); none past the last.
std::optional<Interface_ParamType> parameter_type(const Literal& entity, int parameter) {
  if (entity.IsNull() || entity->UndefinedContent().IsNull() || parameter < 1 ||
      parameter > entity->UndefinedContent()->NbParams()) {
    return std::nullopt;
  }
  return entity->UndefinedContent()->ParamType(parameter);
}

// The entity a parameter is; null for another one.
occ::handle<Standard_Transient> entity_at(const Literal& entity, int parameter) {
  if (parameter_type(entity, parameter) != Interface_ParamIdent) {
    return occ::handle<Standard_Transient>();
  }
  return entity->UndefinedContent()->ParamEntity(parameter);
}

// The text or the enumeration's value a parameter is, without the quotes
// or the dots about it.
std::string text_at(const Literal& entity, int parameter) {
  const std::optional<Interface_ParamType> type = parameter_type(entity, parameter);
  if (type != Interface_ParamText && type != Interface_ParamEnum) {
    return std::string();
  }
  std::string text = words(entity->UndefinedContent()->ParamValue(parameter));
  if (text.size() >= 2 && text.front() == text.back() && (text.front() == '\'' || text.front() == '.')) {
    text = text.substr(1, text.size() - 2);
  }
  return text;
}

// Every entity and every text of a parameter, through its lists.
void parameter_values(const Literal& entity, int parameter, std::vector<occ::handle<Standard_Transient>>& entities,
                      std::vector<std::string>& texts) {
  const std::optional<Interface_ParamType> type = parameter_type(entity, parameter);
  if (type == Interface_ParamIdent) {
    entities.push_back(entity_at(entity, parameter));
  } else if (type == Interface_ParamSub) {
    const Literal list = occ::down_cast<StepData_UndefinedEntity>(entity->UndefinedContent()->ParamEntity(parameter));
    if (!list.IsNull() && !list->UndefinedContent().IsNull()) {
      for (int i = 1; i <= list->UndefinedContent()->NbParams(); ++i) {
        parameter_values(list, i, entities, texts);
      }
    }
  } else if (std::string text = text_at(entity, parameter); !text.empty()) {
    texts.push_back(std::move(text));
  }
}

// An enumeration's value in words: "free state" of FREE_STATE.
std::string spoken(const std::string& value) {
  std::string out = lower(value);
  std::replace(out.begin(), out.end(), '_', ' ');
  return out;
}

// A measure in millimetres, or radians for an angle; none without a unit
// that says which.
struct Measure {
  double value = 0.0;
  bool angle = false;
  // The file's own unit is the millimetre: only then are its decimals
  // those of the value here.
  bool millimetres = false;
};

std::optional<Measure> measure_of(const occ::handle<Standard_Transient>& entity) {
  occ::handle<StepBasic_MeasureWithUnit> measure = occ::down_cast<StepBasic_MeasureWithUnit>(entity);
  if (measure.IsNull()) {
    if (const auto item = occ::down_cast<StepRepr_ReprItemAndMeasureWithUnit>(entity); !item.IsNull()) {
      measure = item->GetMeasureWithUnit();
    }
  }
  if (measure.IsNull()) {
    return std::nullopt;
  }
  const StepBasic_Unit unit = measure->UnitComponent();
  if (unit.IsNull() || unit.CaseNum(unit.Value()) != 1) {
    return std::nullopt;
  }
  STEPConstruct_UnitContext factors;
  factors.ComputeFactors(unit.NamedUnit());
  if (factors.PlaneAngleDone()) {
    return Measure{measure->ValueComponent() * factors.PlaneAngleFactor(), true, false};
  }
  if (factors.LengthDone()) {
    return Measure{measure->ValueComponent() * factors.LengthFactor(), false,
                   std::abs(factors.LengthFactor() - 1.0) < 1e-9};
  }
  return std::nullopt;
}

// A length in words, with the decimals it needs up to four; empty for
// none.
std::string length_words(const occ::handle<Standard_Transient>& entity) {
  const std::optional<Measure> measure = measure_of(entity);
  if (!measure || measure->angle) {
    return std::string();
  }
  std::ostringstream out;
  out.imbue(std::locale::classic());
  out.setf(std::ios::fixed);
  out.precision(4);
  out << measure->value;
  std::string text = out.str();
  text.erase(text.find_last_not_of('0') + 1);
  if (!text.empty() && text.back() == '.') {
    text.pop_back();
  }
  return text + " mm";
}

// `more` after `text`, a comma between.
void append(std::string& text, const std::string& more) {
  if (more.empty()) {
    return;
  }
  if (!text.empty()) {
    text += ", ";
  }
  text += more;
}

// What a tolerance's modifier says beside the material conditions.
const char* modifier_words(StepDimTol_GeometricToleranceModifier modifier) {
  switch (modifier) {
  case StepDimTol_GTMAnyCrossSection:
    return "any cross section";
  case StepDimTol_GTMCommonZone:
    return "common zone";
  case StepDimTol_GTMEachRadialElement:
    return "each radial element";
  case StepDimTol_GTMFreeState:
    return "free state";
  case StepDimTol_GTMLineElement:
    return "line element";
  case StepDimTol_GTMMajorDiameter:
    return "major diameter";
  case StepDimTol_GTMMinorDiameter:
    return "minor diameter";
  case StepDimTol_GTMNotConvex:
    return "not convex";
  case StepDimTol_GTMPitchDiameter:
    return "pitch diameter";
  case StepDimTol_GTMReciprocityRequirement:
    return "reciprocity requirement";
  case StepDimTol_GTMSeparateRequirement:
    return "separate requirement";
  case StepDimTol_GTMStatisticalTolerance:
    return "statistical tolerance";
  case StepDimTol_GTMTangentPlane:
    return "tangent plane";
  case StepDimTol_GTMMaximumMaterialRequirement:
  case StepDimTol_GTMLeastMaterialRequirement:
    break;
  }
  return "";
}

// What a datum reference's modifier says beside the material conditions.
const char* modifier_words(StepDimTol_SimpleDatumReferenceModifier modifier) {
  switch (modifier) {
  case StepDimTol_SDRMAnyCrossSection:
    return "any cross section";
  case StepDimTol_SDRMAnyLongitudinalSection:
    return "any longitudinal section";
  case StepDimTol_SDRMBasic:
    return "theoretically exact";
  case StepDimTol_SDRMContactingFeature:
    return "contacting feature";
  case StepDimTol_SDRMDegreeOfFreedomConstraintU:
    return "turning about X constrained";
  case StepDimTol_SDRMDegreeOfFreedomConstraintV:
    return "turning about Y constrained";
  case StepDimTol_SDRMDegreeOfFreedomConstraintW:
    return "turning about Z constrained";
  case StepDimTol_SDRMDegreeOfFreedomConstraintX:
    return "moving along X constrained";
  case StepDimTol_SDRMDegreeOfFreedomConstraintY:
    return "moving along Y constrained";
  case StepDimTol_SDRMDegreeOfFreedomConstraintZ:
    return "moving along Z constrained";
  case StepDimTol_SDRMDistanceVariable:
    return "distance variable";
  case StepDimTol_SDRMFreeState:
    return "free state";
  case StepDimTol_SDRMLine:
    return "line";
  case StepDimTol_SDRMMajorDiameter:
    return "major diameter";
  case StepDimTol_SDRMMinorDiameter:
    return "minor diameter";
  case StepDimTol_SDRMOrientation:
    return "orientation only";
  case StepDimTol_SDRMPitchDiameter:
    return "pitch diameter";
  case StepDimTol_SDRMPlane:
    return "plane";
  case StepDimTol_SDRMPoint:
    return "point";
  case StepDimTol_SDRMTranslation:
    return "translation";
  case StepDimTol_SDRMMaximumMaterialRequirement:
  case StepDimTol_SDRMLeastMaterialRequirement:
    break;
  }
  return "";
}

const char* characteristic_key(StepDimTol_GeometricToleranceType type) {
  switch (type) {
  case StepDimTol_GTTAngularityTolerance:
    return "angularity";
  case StepDimTol_GTTCircularRunoutTolerance:
    return "circular_runout";
  case StepDimTol_GTTCoaxialityTolerance:
  case StepDimTol_GTTConcentricityTolerance:
    return "concentricity";
  case StepDimTol_GTTCylindricityTolerance:
    return "cylindricity";
  case StepDimTol_GTTFlatnessTolerance:
    return "flatness";
  case StepDimTol_GTTLineProfileTolerance:
    return "line_profile";
  case StepDimTol_GTTParallelismTolerance:
    return "parallelism";
  case StepDimTol_GTTPerpendicularityTolerance:
    return "perpendicularity";
  case StepDimTol_GTTPositionTolerance:
    return "position";
  case StepDimTol_GTTRoundnessTolerance:
    return "circularity";
  case StepDimTol_GTTStraightnessTolerance:
    return "straightness";
  case StepDimTol_GTTSurfaceProfileTolerance:
    return "surface_profile";
  case StepDimTol_GTTSymmetryTolerance:
    return "symmetry";
  case StepDimTol_GTTTotalRunoutTolerance:
    return "total_runout";
  }
  return "";
}

// What a geometric tolerance's entity is: its characteristic, its datum
// references and its modifiers, from the entity's own class.
struct ToleranceParts {
  std::string characteristic;
  occ::handle<StepDimTol_GeometricToleranceWithDatumReference> datums;
  occ::handle<StepDimTol_GeometricToleranceWithModifiers> modifiers;
  // A material condition of the first edition's entity: 'M', 'L' or 0.
  char condition = 0;
  // What the entity says besides, in words.
  std::string also;
};

std::string at_most(const occ::handle<Standard_Transient>& size) {
  const std::string text = length_words(size);
  return text.empty() ? text : "at most " + text;
}

std::string disposed(const occ::handle<StepDimTol_UnequallyDisposedGeometricTolerance>& tolerance) {
  if (tolerance.IsNull()) {
    return std::string();
  }
  const std::string text = length_words(tolerance->Displacement());
  return text.empty() ? std::string("unequally disposed zone") : "unequally disposed zone " + text;
}

// The length or the area a tolerance is of: "per 25 mm x 25 mm".
enum class UnitArea { None, Circle, Rectangle };

std::string unit_words(const std::string& size, UnitArea area, const std::string& across) {
  if (size.empty()) {
    return "per unit";
  }
  switch (area) {
  case UnitArea::None:
    break;
  case UnitArea::Circle:
    return "per circle of " + size;
  case UnitArea::Rectangle:
    return "per " + size + " x " + (across.empty() ? size : across);
  }
  return "per " + size;
}

std::string per_unit(const occ::handle<StepDimTol_GeometricToleranceWithDefinedUnit>& tolerance) {
  if (tolerance.IsNull()) {
    return std::string();
  }
  const std::string size = length_words(tolerance->UnitSize());
  const auto area = occ::down_cast<StepDimTol_GeometricToleranceWithDefinedAreaUnit>(tolerance);
  if (area.IsNull()) {
    return unit_words(size, UnitArea::None, std::string());
  }
  return unit_words(size, area->AreaType() == StepDimTol_Circular ? UnitArea::Circle : UnitArea::Rectangle,
                    length_words(area->SecondUnitSize()));
}

// The characteristic of a tolerance's type as the file names it.
const char* characteristic_key(const std::string& type) {
  static constexpr const char* kTypes[][2] = {
      {"ANGULARITY_TOLERANCE", "angularity"},
      {"CIRCULAR_RUNOUT_TOLERANCE", "circular_runout"},
      {"COAXIALITY_TOLERANCE", "concentricity"},
      {"CONCENTRICITY_TOLERANCE", "concentricity"},
      {"CYLINDRICITY_TOLERANCE", "cylindricity"},
      {"FLATNESS_TOLERANCE", "flatness"},
      {"LINE_PROFILE_TOLERANCE", "line_profile"},
      {"PARALLELISM_TOLERANCE", "parallelism"},
      {"PERPENDICULARITY_TOLERANCE", "perpendicularity"},
      {"POSITION_TOLERANCE", "position"},
      {"ROUNDNESS_TOLERANCE", "circularity"},
      {"STRAIGHTNESS_TOLERANCE", "straightness"},
      {"SURFACE_PROFILE_TOLERANCE", "surface_profile"},
      {"SYMMETRY_TOLERANCE", "symmetry"},
      {"TOTAL_RUNOUT_TOLERANCE", "total_runout"},
  };
  for (const auto& one : kTypes) {
    if (type == one[0]) {
      return one[1];
    }
  }
  return "";
}

template <class Entity>
bool complex_parts(const occ::handle<StepDimTol_GeometricTolerance>& tolerance, ToleranceParts& parts) {
  const occ::handle<Entity> entity = occ::down_cast<Entity>(tolerance);
  if (entity.IsNull()) {
    return false;
  }
  parts.characteristic = characteristic_key(entity->GetToleranceType());
  return true;
}

ToleranceParts parts_of(const occ::handle<StepDimTol_GeometricTolerance>& tolerance) {
  ToleranceParts parts;
  if (complex_parts<StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMaxTol>(tolerance, parts)) {
    const auto entity = occ::down_cast<StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMaxTol>(tolerance);
    parts.datums = entity->GetGeometricToleranceWithDatumReference();
    parts.modifiers = entity->GetGeometricToleranceWithModifiers();
    parts.also = at_most(entity->GetMaxTolerance());
  } else if (complex_parts<StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMod>(tolerance, parts)) {
    const auto entity = occ::down_cast<StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMod>(tolerance);
    parts.datums = entity->GetGeometricToleranceWithDatumReference();
    parts.modifiers = entity->GetGeometricToleranceWithModifiers();
  } else if (complex_parts<StepDimTol_GeoTolAndGeoTolWthDatRefAndUneqDisGeoTol>(tolerance, parts)) {
    const auto entity = occ::down_cast<StepDimTol_GeoTolAndGeoTolWthDatRefAndUneqDisGeoTol>(tolerance);
    parts.datums = entity->GetGeometricToleranceWithDatumReference();
    parts.also = disposed(entity->GetUnequallyDisposedGeometricTolerance());
  } else if (complex_parts<StepDimTol_GeoTolAndGeoTolWthDatRef>(tolerance, parts)) {
    parts.datums =
        occ::down_cast<StepDimTol_GeoTolAndGeoTolWthDatRef>(tolerance)->GetGeometricToleranceWithDatumReference();
  } else if (complex_parts<StepDimTol_GeoTolAndGeoTolWthMaxTol>(tolerance, parts)) {
    const auto entity = occ::down_cast<StepDimTol_GeoTolAndGeoTolWthMaxTol>(tolerance);
    parts.modifiers = entity->GetGeometricToleranceWithModifiers();
    parts.also = at_most(entity->GetMaxTolerance());
  } else if (complex_parts<StepDimTol_GeoTolAndGeoTolWthMod>(tolerance, parts)) {
    parts.modifiers =
        occ::down_cast<StepDimTol_GeoTolAndGeoTolWthMod>(tolerance)->GetGeometricToleranceWithModifiers();
  } else if (const auto position = occ::down_cast<StepDimTol_GeoTolAndGeoTolWthDatRefAndModGeoTolAndPosTol>(tolerance);
             !position.IsNull()) {
    // A position with a material condition, as the first edition has it.
    parts.characteristic = "position";
    parts.datums = position->GetGeometricToleranceWithDatumReference();
    if (const auto modified = position->GetModifiedGeometricTolerance(); !modified.IsNull()) {
      parts.condition = modified->Modifier() == StepDimTol_MaximumMaterialCondition ? 'M'
                        : modified->Modifier() == StepDimTol_LeastMaterialCondition ? 'L'
                                                                                    : '\0';
    }
  } else {
    // Simple entities, those with datums among them.
    append(parts.also, disposed(occ::down_cast<StepDimTol_UnequallyDisposedGeometricTolerance>(tolerance)));
    append(parts.also, per_unit(occ::down_cast<StepDimTol_GeometricToleranceWithDefinedUnit>(tolerance)));
    if (const auto most = occ::down_cast<StepDimTol_GeometricToleranceWithMaximumTolerance>(tolerance);
        !most.IsNull()) {
      append(parts.also, at_most(most->MaximumUpperTolerance()));
    }
    parts.datums = occ::down_cast<StepDimTol_GeometricToleranceWithDatumReference>(tolerance);
    parts.modifiers = occ::down_cast<StepDimTol_GeometricToleranceWithModifiers>(tolerance);
    const auto is = [&](const occ::handle<Standard_Type>& type) { return tolerance->IsKind(type); };
    parts.characteristic = is(STANDARD_TYPE(StepDimTol_AngularityTolerance))         ? "angularity"
                           : is(STANDARD_TYPE(StepDimTol_CircularRunoutTolerance))   ? "circular_runout"
                           : is(STANDARD_TYPE(StepDimTol_CoaxialityTolerance))       ? "concentricity"
                           : is(STANDARD_TYPE(StepDimTol_ConcentricityTolerance))    ? "concentricity"
                           : is(STANDARD_TYPE(StepDimTol_CylindricityTolerance))     ? "cylindricity"
                           : is(STANDARD_TYPE(StepDimTol_FlatnessTolerance))         ? "flatness"
                           : is(STANDARD_TYPE(StepDimTol_LineProfileTolerance))      ? "line_profile"
                           : is(STANDARD_TYPE(StepDimTol_ParallelismTolerance))      ? "parallelism"
                           : is(STANDARD_TYPE(StepDimTol_PerpendicularityTolerance)) ? "perpendicularity"
                           : is(STANDARD_TYPE(StepDimTol_PositionTolerance))         ? "position"
                           : is(STANDARD_TYPE(StepDimTol_RoundnessTolerance))        ? "circularity"
                           : is(STANDARD_TYPE(StepDimTol_StraightnessTolerance))     ? "straightness"
                           : is(STANDARD_TYPE(StepDimTol_SurfaceProfileTolerance))   ? "surface_profile"
                           : is(STANDARD_TYPE(StepDimTol_SymmetryTolerance))         ? "symmetry"
                           : is(STANDARD_TYPE(StepDimTol_TotalRunoutTolerance))      ? "total_runout"
                                                                                     : "";
  }
  return parts;
}

class Reader {
public:
  explicit Reader(const occ::handle<XSControl_WorkSession>& session)
      : model_(session->Model()), process_(session->TransferReader()->TransientProcess()),
        graph_(process_->Graph()) {}

  FileAnnotations read(const Message_ProgressRange& range) {
    const int count = model_->NbEntities();
    // The range is asked every so many entities: a file has millions.
    constexpr int kStep = 4096;
    Message_ProgressScope scope(range, nullptr, count / kStep + 1);
    for (int i = 1; i <= count; ++i) {
      if (i % kStep == 0) {
        scope.Next();
        if (scope.UserBreak()) {
          throw Cancelled();
        }
      }
      const occ::handle<Standard_Transient> entity = model_->Value(i);
      if (entity.IsNull()) {
        continue;
      }
      if (const auto size = occ::down_cast<StepShape_DimensionalSize>(entity); !size.IsNull()) {
        dimension(size, size->AppliesTo(), nullptr, words(size->Name()));
      } else if (const auto location = occ::down_cast<StepShape_DimensionalLocation>(entity); !location.IsNull()) {
        const Ends ends = ends_of(location);
        dimension(location, ends.first, ends.second, words(location->Name()));
      } else if (const auto tolerance = occ::down_cast<StepDimTol_GeometricTolerance>(entity); !tolerance.IsNull()) {
        frame(tolerance);
      } else if (const auto datum = occ::down_cast<StepDimTol_Datum>(entity); !datum.IsNull()) {
        datum_label(datum);
      } else if (const auto property = occ::down_cast<StepRepr_PropertyDefinitionRepresentation>(entity);
                 !property.IsNull()) {
        note(property);
      } else if (const Literal literal = occ::down_cast<StepData_UndefinedEntity>(entity); !literal.IsNull()) {
        // A size that is a datum's feature too, and the tolerances of a
        // combination that OCCT has no class for.
        if (const Literal both = part_of(literal, "DIMENSIONAL_SIZE_WITH_DATUM_FEATURE"); !both.IsNull()) {
          dimension(literal, literal, nullptr, text_at(both, 6));
        } else if (const Literal tolerated = part_of(literal, "GEOMETRIC_TOLERANCE"); !tolerated.IsNull()) {
          literal_frame(literal, tolerated);
        }
      }
    }
    // The frames that share a dimension's feature stand under it.
    for (FileAnnotation& one : out_.annotations) {
      if (one.annotation.kind != StepAnnotationKind::Frame) {
        continue;
      }
      const auto under = dimensions_.find(one.aspect);
      if (under != dimensions_.end()) {
        one.on = under->second;
      }
    }
    count_pictures();
    return std::move(out_);
  }

private:
  using Entity = occ::handle<Standard_Transient>;
  using Ends = std::pair<Entity, Entity>;

  // An entity in the file's own words, where OCCT did not read it whole.
  Literal literal_of(const Entity& entity) const {
    if (const Literal own = occ::down_cast<StepData_UndefinedEntity>(entity); !own.IsNull()) {
      return own;
    }
    const int number = model_->Number(entity);
    if (number == 0 || !model_->IsRedefinedContent(number)) {
      return Literal();
    }
    return occ::down_cast<StepData_UndefinedEntity>(model_->ReportEntity(number)->Content());
  }

  // The items of a usage. A set of them, SET_REPRESENTATION_ITEM((#1,#2)),
  // is one that OCCT does not read.
  std::vector<Entity> items_of(const Entity& usage) const {
    std::vector<Entity> out;
    if (const Literal literal = literal_of(usage); !literal.IsNull()) {
      std::vector<std::string> texts;
      parameter_values(literal, 5, out, texts);
      return out;
    }
    if (const auto known = occ::down_cast<StepAP242_ItemIdentifiedRepresentationUsage>(usage); !known.IsNull()) {
      for (int i = 1; i <= known->NbIdentifiedItem(); ++i) {
        out.push_back(known->IdentifiedItemValue(i));
      }
    }
    return out;
  }

  // The two ends of a relation of features, relating and related.
  Ends ends_of(const occ::handle<StepRepr_ShapeAspectRelationship>& relation) const {
    Ends ends(relation->RelatingShapeAspect(), relation->RelatedShapeAspect());
    if (ends.first.IsNull() || ends.second.IsNull()) {
      if (const Literal literal = literal_of(relation); !literal.IsNull()) {
        ends = Ends(entity_at(literal, 3), entity_at(literal, 4));
      }
    }
    return ends;
  }

  static std::string name_of(const Entity& feature) {
    if (const auto aspect = occ::down_cast<StepRepr_ShapeAspect>(feature); !aspect.IsNull()) {
      return words(aspect->Name());
    }
    return text_at(occ::down_cast<StepData_UndefinedEntity>(feature), 1);
  }

  // The shape an item became; of a surface or a curve the face or the edge
  // that lies on it.
  TopoDS_Shape shape_of(const occ::handle<StepRepr_RepresentationItem>& item) const {
    TopoDS_Shape shape = STEPConstruct::FindShape(process_, item);
    if (!shape.IsNull()) {
      return shape;
    }
    for (Interface_EntityIterator it = graph_.Sharings(item); it.More() && shape.IsNull(); it.Next()) {
      if (const auto on = occ::down_cast<StepShape_TopologicalRepresentationItem>(it.Value()); !on.IsNull()) {
        shape = STEPConstruct::FindShape(process_, on);
      }
    }
    return shape;
  }

  // The solids, faces, edges and vertices of a feature: those a usage ties
  // to it or to the features it is made of (a composite's parts, a
  // centre's feature).
  void shapes_of(const Entity& aspect, std::vector<TopoDS_Shape>& out,
                 std::set<const Standard_Transient*>& seen, int depth = 0) {
    if (aspect.IsNull() || depth > 8 || !seen.insert(aspect.get()).second) {
      return;
    }
    const std::size_t before = out.size();
    for (Interface_EntityIterator it = graph_.Sharings(aspect); it.More(); it.Next()) {
      const auto usage = occ::down_cast<StepAP242_ItemIdentifiedRepresentationUsage>(it.Value());
      if (usage.IsNull() || usage->IsKind(STANDARD_TYPE(StepAP242_DraughtingModelItemAssociation))) {
        continue;
      }
      for (const Entity& one : items_of(usage)) {
        const auto item = occ::down_cast<StepRepr_RepresentationItem>(one);
        if (item.IsNull()) {
          continue;
        }
        const TopoDS_Shape shape = shape_of(item);
        if (!shape.IsNull() && (shape.ShapeType() == TopAbs_FACE || shape.ShapeType() == TopAbs_EDGE ||
                                shape.ShapeType() == TopAbs_VERTEX || shape.ShapeType() == TopAbs_SOLID)) {
          out.push_back(shape);
        }
      }
    }
    if (out.size() > before) {
      return;
    }
    for (Interface_EntityIterator it = graph_.Sharings(aspect); it.More(); it.Next()) {
      const auto relation = occ::down_cast<StepRepr_ShapeAspectRelationship>(it.Value());
      if (relation.IsNull() || relation->IsKind(STANDARD_TYPE(StepShape_DimensionalLocation))) {
        continue;
      }
      const Ends ends = ends_of(relation);
      if (ends.first.get() == aspect.get()) {
        shapes_of(ends.second, out, seen, depth + 1);
      }
    }
  }

  std::vector<TopoDS_Shape> shapes(const Entity& aspect) {
    std::vector<TopoDS_Shape> out;
    std::set<const Standard_Transient*> seen;
    shapes_of(aspect, out, seen);
    return out;
  }

  // The pictures tied to an entity. (OCCT has no class for the link that
  // also names a place for the picture, ..._WITH_PLACEHOLDER.)
  std::vector<occ::handle<StepVisual_DraughtingCallout>> callouts_of(const Entity& entity) const {
    std::vector<occ::handle<StepVisual_DraughtingCallout>> out;
    if (entity.IsNull()) {
      return out;
    }
    for (Interface_EntityIterator it = graph_.Sharings(entity); it.More(); it.Next()) {
      const auto link = occ::down_cast<StepAP242_DraughtingModelItemAssociation>(it.Value());
      const Literal literal = occ::down_cast<StepData_UndefinedEntity>(it.Value());
      if (link.IsNull() && part_of(literal, "DRAUGHTING_MODEL_ITEM_ASSOCIATION_WITH_PLACEHOLDER").IsNull()) {
        continue;
      }
      for (const Entity& item : items_of(it.Value())) {
        if (const auto callout = occ::down_cast<StepVisual_DraughtingCallout>(item); !callout.IsNull()) {
          out.push_back(callout);
        }
      }
    }
    return out;
  }

  // The pictures of an entity whose data is read, or said to be left out:
  // files tie them to the data or to the feature it is about.
  void has_data(const Entity& entity) {
    for (const occ::handle<StepVisual_DraughtingCallout>& callout : callouts_of(entity)) {
      with_data_.insert(callout.get());
    }
  }

  // The name of the picture tied to an entity, which is the annotation's.
  std::string callout_name(const Entity& entity) const {
    for (const occ::handle<StepVisual_DraughtingCallout>& callout : callouts_of(entity)) {
      if (std::string name = words(callout->Name()); !name.empty()) {
        return name;
      }
    }
    return std::string();
  }

  void left_out(const std::string& name, const char* what, const char* why) {
    out_.report.left_out.push_back((name.empty() ? std::string(what) : name) + ": " + why);
  }

  void dimension(const Entity& entity, const Entity& first, const Entity& second, const std::string& called) {
    has_data(entity);
    has_data(first);
    has_data(second);
    FileAnnotation one;
    StepAnnotation& annotation = one.annotation;
    annotation.name = callout_name(entity);
    if (annotation.name.empty()) {
      annotation.name = name_of(first);
    }
    const std::string type = lower(called);
    const bool angle =
        entity->IsKind(STANDARD_TYPE(StepShape_AngularLocation)) || entity->IsKind(STANDARD_TYPE(StepShape_AngularSize));
    std::optional<double> nominal;
    std::optional<double> least;
    std::optional<double> most;
    for (Interface_EntityIterator it = graph_.Sharings(entity); it.More(); it.Next()) {
      if (const auto link = occ::down_cast<StepShape_DimensionalCharacteristicRepresentation>(it.Value());
          !link.IsNull() && !link->Representation().IsNull()) {
        values(link->Representation(), angle, annotation, nominal, least, most);
      } else if (const auto range = occ::down_cast<StepShape_PlusMinusTolerance>(it.Value()); !range.IsNull()) {
        tolerance(range->Range(), angle, annotation.tolerance);
      }
    }
    // A size given by its limits alone has no value of its own: its two
    // deviations then count from the least size.
    if (!nominal && least && most) {
      nominal = least;
      annotation.nominal = false;
    }
    if (!nominal) {
      left_out(annotation.name, "Dimension", "it has no value");
      return;
    }
    annotation.value = *nominal;
    if (least && most) {
      StepTolerance& tolerance = annotation.tolerance;
      tolerance.lower = *least - *nominal;
      tolerance.upper = *most - *nominal;
      if (tolerance.form == StepTolerance::Form::Fit) {
        tolerance.has_deviations = true;
      } else if (tolerance.form == StepTolerance::Form::None) {
        tolerance.form = StepTolerance::Form::Limits;
      }
    }
    one.a = shapes(first);
    one.b = shapes(second);
    if (angle) {
      annotation.kind = StepAnnotationKind::Angle;
      if (second.IsNull()) {
        annotation.measure = type;
      }
    } else if (!second.IsNull()) {
      annotation.kind = StepAnnotationKind::Distance;
      if (const auto relation = occ::down_cast<StepRepr_ShapeAspectRelationship>(entity); relation->HasDescription()) {
        annotation.measure = words(relation->Description());
      }
    } else if (type.find("radius") != std::string::npos) {
      spherical(type, annotation);
      annotation.kind = StepAnnotationKind::Radius;
    } else if (type.find("diameter") != std::string::npos) {
      spherical(type, annotation);
      annotation.kind = StepAnnotationKind::Diameter;
    } else {
      // A size of another kind (a thickness, a width) over the faces of one
      // feature: a distance when they are two.
      annotation.kind = StepAnnotationKind::Distance;
      annotation.measure = type;
      if (one.a.size() == 2) {
        one.b.push_back(one.a.back());
        one.a.pop_back();
      }
    }
    if (one.a.empty() || (!second.IsNull() && one.b.empty())) {
      left_out(annotation.name, "Dimension", "the face or edge it is about was not found");
      return;
    }
    one.aspect = first.get();
    dimensions_.emplace(first.get(), out_.annotations.size());
    out_.annotations.push_back(std::move(one));
  }

  // A sphere's size has an S before its value (ISO 129-1).
  static void spherical(const std::string& type, StepAnnotation& annotation) {
    if (type.find("spherical") != std::string::npos && annotation.before.empty()) {
      annotation.before = "S";
    }
  }

  static void values(const occ::handle<StepShape_ShapeDimensionRepresentation>& representation, bool angle,
                     StepAnnotation& annotation, std::optional<double>& nominal, std::optional<double>& least,
                     std::optional<double>& most) {
    // A theoretically exact value and one for information only say so in
    // the representation's name.
    const std::string stands = lower(words(representation->Name()));
    if (stands == "theoretical") {
      append(annotation.text, "theoretically exact");
    } else if (stands == "auxiliary") {
      append(annotation.text, "auxiliary");
    }
    for (int i = 1; i <= representation->NbItems(); ++i) {
      const occ::handle<StepRepr_RepresentationItem> item = representation->ItemsValue(i);
      if (item.IsNull()) {
        continue;
      }
      if (const auto text = occ::down_cast<StepRepr_DescriptiveRepresentationItem>(item); !text.IsNull()) {
        const std::string name = lower(words(text->Name()));
        std::string& own = name.find("before the value") != std::string::npos        ? annotation.before
                           : name.find("in place of the value") != std::string::npos ? annotation.replace
                                                                                       : annotation.text;
        if (!own.empty()) {
          own += '\n';
        }
        own += words(text->Description());
        continue;
      }
      const std::optional<Measure> measure = measure_of(item);
      if (!measure || measure->angle != angle) {
        continue;
      }
      const std::string name = lower(words(item->Name()));
      if (name.find("upper") != std::string::npos) {
        most = measure->value;
      } else if (name.find("lower") != std::string::npos) {
        least = measure->value;
      } else {
        nominal = measure->value;
      }
      qualifiers(item, measure->millimetres, annotation);
    }
  }

  // The decimals of 'NR2 1.3', and what a type qualifier says of the
  // value ('maximum').
  static void qualifiers(const occ::handle<StepRepr_RepresentationItem>& item, bool millimetres,
                         StepAnnotation& annotation) {
    const auto qualified = occ::down_cast<StepRepr_ReprItemAndMeasureWithUnitAndQRI>(item);
    if (qualified.IsNull() || qualified->GetQualifiedRepresentationItem().IsNull() ||
        qualified->GetQualifiedRepresentationItem()->Qualifiers().IsNull()) {
      return;
    }
    const auto all = qualified->GetQualifiedRepresentationItem()->Qualifiers();
    for (int i = all->Lower(); i <= all->Upper(); ++i) {
      if (const occ::handle<StepShape_TypeQualifier> type = all->Value(i).TypeQualifier(); !type.IsNull()) {
        append(annotation.text, words(type->Name()));
        continue;
      }
      const occ::handle<StepShape_ValueFormatTypeQualifier> format = all->Value(i).ValueFormatTypeQualifier();
      if (format.IsNull() || !millimetres) {
        continue;
      }
      const std::string text = words(format->FormatType());
      const std::size_t dot = text.rfind('.');
      if (text.compare(0, 3, "NR2") == 0 && dot != std::string::npos && dot + 1 < text.size()) {
        const int digits = std::atoi(text.c_str() + dot + 1);
        if (digits >= 0 && digits <= 6) {
          annotation.decimals = digits;
        }
      }
    }
  }

  static void tolerance(const StepShape_ToleranceMethodDefinition& range, bool angle, StepTolerance& out) {
    if (const occ::handle<StepShape_ToleranceValue> bounds = range.ToleranceValue(); !bounds.IsNull()) {
      const std::optional<Measure> below = measure_of(bounds->LowerBound());
      const std::optional<Measure> above = measure_of(bounds->UpperBound());
      if (below && above && below->angle == angle && above->angle == angle) {
        out.form = StepTolerance::Form::Deviations;
        out.lower = below->value;
        out.upper = above->value;
      }
    } else if (const occ::handle<StepShape_LimitsAndFits> fit = range.LimitsAndFits(); !fit.IsNull()) {
      out.form = StepTolerance::Form::Fit;
      out.variance = words(fit->FormVariance());
      out.grade = words(fit->Grade());
      // The letter's case is the hole's or the shaft's; the zone's words
      // where the letter does not say.
      const std::string zone = lower(words(fit->ZoneVariance()));
      out.hole = zone == "hole" || (zone != "shaft" && !out.variance.empty() && out.variance.front() >= 'A' &&
                                    out.variance.front() <= 'Z');
    }
  }

  void frame(const occ::handle<StepDimTol_GeometricTolerance>& tolerance) {
    FileAnnotation one;
    StepAnnotation& annotation = one.annotation;
    const ToleranceParts parts = parts_of(tolerance);
    annotation.frame.characteristic = parts.characteristic;
    annotation.frame.condition = parts.condition;
    annotation.text = parts.also;
    if (!parts.modifiers.IsNull() && !parts.modifiers->Modifiers().IsNull()) {
      const auto modifiers = parts.modifiers->Modifiers();
      for (int i = modifiers->Lower(); i <= modifiers->Upper(); ++i) {
        if (modifiers->Value(i) == StepDimTol_GTMMaximumMaterialRequirement) {
          annotation.frame.condition = 'M';
        } else if (modifiers->Value(i) == StepDimTol_GTMLeastMaterialRequirement) {
          annotation.frame.condition = 'L';
        } else {
          append(annotation.text, modifier_words(modifiers->Value(i)));
        }
      }
    }
    if (!parts.datums.IsNull()) {
      references(parts.datums, one);
    }
    placed_frame(std::move(one), tolerance, words(tolerance->Name()), tolerance->Magnitude(),
                 tolerance->TolerancedShapeAspect().Value());
  }

  // A tolerance whose combination of types OCCT has no class for, from
  // each type's own parameters (`own`: GEOMETRIC_TOLERANCE's).
  void literal_frame(const Literal& tolerance, const Literal& own) {
    FileAnnotation one;
    StepAnnotation& annotation = one.annotation;
    bool per_unit_size = false;
    std::string unit;
    std::string across;
    UnitArea area = UnitArea::None;
    for (Literal part = tolerance; !part.IsNull(); part = part->Next()) {
      const std::string type = part->StepType();
      std::vector<Entity> entities;
      std::vector<std::string> texts;
      if (type == "GEOMETRIC_TOLERANCE") {
        continue;
      }
      if (const std::string key = characteristic_key(type); !key.empty()) {
        annotation.frame.characteristic = key;
      } else if (type == "GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE") {
        parameter_values(part, 1, entities, texts);
        for (const Entity& entity : entities) {
          system_references(occ::down_cast<StepDimTol_DatumSystem>(entity), one);
        }
      } else if (type == "GEOMETRIC_TOLERANCE_WITH_MODIFIERS") {
        parameter_values(part, 1, entities, texts);
        for (const std::string& modifier : texts) {
          if (modifier == "MAXIMUM_MATERIAL_REQUIREMENT") {
            annotation.frame.condition = 'M';
          } else if (modifier == "LEAST_MATERIAL_REQUIREMENT") {
            annotation.frame.condition = 'L';
          } else {
            append(annotation.text, spoken(modifier));
          }
        }
      } else if (type == "GEOMETRIC_TOLERANCE_WITH_DEFINED_UNIT") {
        per_unit_size = true;
        unit = length_words(entity_at(part, 1));
      } else if (type == "GEOMETRIC_TOLERANCE_WITH_DEFINED_AREA_UNIT") {
        area = text_at(part, 1) == "CIRCULAR" ? UnitArea::Circle : UnitArea::Rectangle;
        across = length_words(entity_at(part, 2));
      } else if (type == "GEOMETRIC_TOLERANCE_WITH_MAXIMUM_TOLERANCE") {
        append(annotation.text, at_most(entity_at(part, 1)));
      } else if (type == "UNEQUALLY_DISPOSED_GEOMETRIC_TOLERANCE") {
        append(annotation.text, "unequally disposed zone " + length_words(entity_at(part, 1)));
      } else {
        append(annotation.text, spoken(type));
      }
    }
    if (per_unit_size) {
      append(annotation.text, unit_words(unit, area, across));
    }
    placed_frame(std::move(one), tolerance, text_at(own, 1), entity_at(own, 3), entity_at(own, 4));
  }

  // The rest of a frame: its name and size, its zone's shape, and the
  // feature it is about, its own or its dimension's.
  void placed_frame(FileAnnotation one, const Entity& tolerance, const std::string& name, const Entity& magnitude,
                    const Entity& target) {
    StepAnnotation& annotation = one.annotation;
    annotation.kind = StepAnnotationKind::Frame;
    annotation.name = callout_name(tolerance);
    if (annotation.name.empty()) {
      annotation.name = name;
    }
    Entity aspect = target;
    if (const auto size_of = occ::down_cast<StepShape_DimensionalSize>(target); !size_of.IsNull()) {
      aspect = size_of->AppliesTo();
    } else if (const auto location = occ::down_cast<StepShape_DimensionalLocation>(target); !location.IsNull()) {
      aspect = ends_of(location).first;
    }
    has_data(tolerance);
    has_data(target);
    has_data(aspect);
    const std::optional<Measure> size = measure_of(magnitude);
    if (annotation.frame.characteristic.empty() || !size || size->angle) {
      left_out(annotation.name, "Feature control frame", "its tolerance could not be read");
      return;
    }
    annotation.frame.value = size->value;
    for (Interface_EntityIterator it = graph_.Sharings(tolerance); it.More(); it.Next()) {
      if (const auto relation = occ::down_cast<StepDimTol_GeometricToleranceRelationship>(it.Value());
          !relation.IsNull()) {
        // The lower line of a composite tolerance holds its datums for
        // turning alone: it is not the same tolerance on its own.
        const Literal literal = literal_of(relation);
        const Entity related = literal.IsNull() ? Entity(relation->RelatedGeometricTolerance()) : entity_at(literal, 4);
        if (related.get() == tolerance.get() && lower(words(relation->Name())).find("composite") != std::string::npos) {
          append(annotation.text, "lower line of a composite tolerance");
        }
        continue;
      }
      const auto zone = occ::down_cast<StepDimTol_ToleranceZone>(it.Value());
      if (zone.IsNull()) {
        continue;
      }
      const std::string form = zone->Form().IsNull() ? std::string() : lower(words(zone->Form()->Name()));
      if (form == "cylindrical or circular" || form == "within a cylinder" || form == "within a circle") {
        annotation.frame.diameter = true;
      } else if (form == "spherical" || form == "within a sphere") {
        append(annotation.text, "spherical zone");
      }
      for (Interface_EntityIterator of = graph_.Sharings(zone); of.More(); of.Next()) {
        const auto projected = occ::down_cast<StepDimTol_ProjectedZoneDefinition>(of.Value());
        if (!projected.IsNull()) {
          const std::string length = length_words(projected->ProjectionLength());
          append(annotation.text, length.empty() ? std::string("projected zone") : "projected zone " + length);
        }
      }
    }
    one.a = shapes(aspect);
    if (one.a.empty()) {
      left_out(annotation.name, "Feature control frame", "the face or edge it is about was not found");
      return;
    }
    one.aspect = aspect.get();
    out_.annotations.push_back(std::move(one));
  }

  // The datums of a frame in their order: AP242's datum systems, or the
  // datum references of its first edition by their precedence.
  static void references(const occ::handle<StepDimTol_GeometricToleranceWithDatumReference>& with,
                         FileAnnotation& one) {
    std::vector<StepDatumReference>& out = one.annotation.frame.datums;
    if (const auto systems = with->DatumSystemAP242(); !systems.IsNull()) {
      std::vector<std::pair<int, std::string>> ordered;
      for (int i = systems->Lower(); i <= systems->Upper(); ++i) {
        if (const auto reference = systems->Value(i).DatumReference(); !reference.IsNull()) {
          if (!reference->ReferencedDatum().IsNull()) {
            ordered.emplace_back(reference->Precedence(), words(reference->ReferencedDatum()->Identification()));
          }
          continue;
        }
        system_references(systems->Value(i).DatumSystem(), one);
      }
      std::stable_sort(ordered.begin(), ordered.end(),
                       [](const auto& x, const auto& y) { return x.first < y.first; });
      for (auto& [precedence, letter] : ordered) {
        out.push_back(StepDatumReference{std::move(letter), 0});
      }
    }
  }

  static void system_references(const occ::handle<StepDimTol_DatumSystem>& system, FileAnnotation& one) {
    if (system.IsNull() || system->Constituents().IsNull()) {
      return;
    }
    const auto constituents = system->Constituents();
    for (int c = constituents->Lower(); c <= constituents->Upper(); ++c) {
      const auto compartment = constituents->Value(c);
      if (compartment.IsNull()) {
        continue;
      }
      StepDatumReference reference;
      reference.letter = letters_of(compartment->Base());
      if (reference.letter.empty()) {
        continue;
      }
      reference.condition = reference_modifiers(compartment, reference.letter, one.annotation.text);
      common_modifiers(compartment->Base(), reference, one.annotation.text);
      one.annotation.frame.datums.push_back(std::move(reference));
    }
  }

  // The material condition of a datum in a frame ('M', 'L' or 0), and its
  // other modifiers in words.
  static char reference_modifiers(const occ::handle<StepDimTol_GeneralDatumReference>& of, const std::string& letter,
                                  std::string& text) {
    char condition = 0;
    if (!of->HasModifiers() || of->Modifiers().IsNull()) {
      return condition;
    }
    const auto modifiers = of->Modifiers();
    for (int m = modifiers->Lower(); m <= modifiers->Upper(); ++m) {
      const auto simple = modifiers->Value(m).SimpleDatumReferenceModifierMember();
      if (!simple.IsNull() && simple->Value() == StepDimTol_SDRMMaximumMaterialRequirement) {
        condition = 'M';
      } else if (!simple.IsNull() && simple->Value() == StepDimTol_SDRMLeastMaterialRequirement) {
        condition = 'L';
      } else if (!simple.IsNull()) {
        append(text, "datum " + letter + " " + modifier_words(simple->Value()));
      } else if (const auto valued = modifiers->Value(m).DatumReferenceModifierWithValue(); !valued.IsNull()) {
        append(text, "datum " + letter + " of size " + length_words(valued->ModifierValue()));
      }
    }
    return condition;
  }

  // The conditions of a common datum's own datums: the whole's where they
  // are the same, else in words.
  static void common_modifiers(StepDimTol_DatumOrCommonDatum base, StepDatumReference& reference, std::string& text) {
    const auto list = base.CommonDatumList();
    if (list.IsNull()) {
      return;
    }
    std::vector<std::pair<std::string, char>> each;
    for (int i = list->Lower(); i <= list->Upper(); ++i) {
      if (const occ::handle<StepDimTol_DatumReferenceElement>& element = list->Value(i); !element.IsNull()) {
        const std::string letter = letters_of(element->Base());
        each.emplace_back(letter, reference_modifiers(element, letter, text));
      }
    }
    if (each.empty() || reference.condition != 0) {
      return;
    }
    const char first = each.front().second;
    if (std::all_of(each.begin(), each.end(), [&](const auto& one) { return one.second == first; })) {
      reference.condition = first;
      return;
    }
    for (const auto& [letter, condition] : each) {
      if (condition != 0) {
        append(text, "datum " + letter + (condition == 'M' ? " at maximum material" : " at least material"));
      }
    }
  }

  // A datum's letter; a common datum's letters with a hyphen between.
  static std::string letters_of(StepDimTol_DatumOrCommonDatum base) {
    if (const occ::handle<StepDimTol_Datum> datum = base.Datum(); !datum.IsNull()) {
      return words(datum->Identification());
    }
    std::string out;
    if (const auto list = base.CommonDatumList(); !list.IsNull()) {
      for (int i = list->Lower(); i <= list->Upper(); ++i) {
        const occ::handle<StepDimTol_DatumReferenceElement>& element = list->Value(i);
        const occ::handle<StepDimTol_Datum> datum =
            element.IsNull() ? occ::handle<StepDimTol_Datum>() : element->Base().Datum();
        if (!datum.IsNull()) {
          out += (out.empty() ? "" : "-") + words(datum->Identification());
        }
      }
    }
    return out;
  }

  // A datum's label on the features that are its own.
  void datum_label(const occ::handle<StepDimTol_Datum>& datum) {
    const std::string letter = words(datum->Identification());
    FileAnnotation one;
    one.annotation.kind = StepAnnotationKind::Datum;
    one.annotation.letter = letter;
    has_data(datum);
    for (Interface_EntityIterator it = graph_.Sharings(datum); it.More(); it.Next()) {
      const auto relation = occ::down_cast<StepRepr_ShapeAspectRelationship>(it.Value());
      if (relation.IsNull()) {
        continue;
      }
      const auto [feature, label] = ends_of(relation);
      if (label.get() != datum.get()) {
        continue;
      }
      has_data(feature);
      const std::string name = callout_name(feature);
      const std::vector<TopoDS_Shape> on = shapes(feature);
      if (on.empty()) {
        continue;
      }
      if (one.a.empty()) {
        one.annotation.name = name.empty() ? name_of(feature) : name;
        one.aspect = feature.get();
      }
      one.a.insert(one.a.end(), on.begin(), on.end());
    }
    if (one.a.empty()) {
      // Some files tie the faces to the datum itself.
      one.a = shapes(datum);
      one.annotation.name = words(datum->Name());
      one.aspect = datum.get();
    }
    if (one.a.empty()) {
      left_out("Datum " + letter, "Datum", "the face or edge it is on was not found");
      return;
    }
    out_.annotations.push_back(std::move(one));
  }

  // A note's lines: an item each, or in files that have the line breaks as
  // items of their own ('/n') the items between two of them. Empty for
  // blanks alone.
  static std::string lines_of(const std::vector<std::string>& pieces) {
    const bool breaks = std::find(pieces.begin(), pieces.end(), "/n") != pieces.end();
    std::string out;
    for (std::size_t i = 0; i < pieces.size(); ++i) {
      if (breaks && pieces[i] == "/n") {
        out += '\n';
        continue;
      }
      if (i > 0 && !breaks) {
        out += '\n';
      }
      out += pieces[i];
    }
    const std::size_t first = out.find_first_not_of(" \t\r\n");
    if (first == std::string::npos) {
      return std::string();
    }
    return out.substr(first, out.find_last_not_of(" \t\r\n") - first + 1);
  }

  // 'semantic text': a note's words, tied to what it points at.
  void note(const occ::handle<StepRepr_PropertyDefinitionRepresentation>& link) {
    const occ::handle<StepRepr_PropertyDefinition> property = link->Definition().PropertyDefinition();
    if (property.IsNull() || lower(words(property->Name())) != "semantic text" ||
        link->UsedRepresentation().IsNull()) {
      return;
    }
    FileAnnotation one;
    one.annotation.kind = StepAnnotationKind::Note;
    const occ::handle<StepRepr_Representation> representation = link->UsedRepresentation();
    std::vector<std::string> pieces;
    for (int i = 1; i <= representation->NbItems(); ++i) {
      const auto text = occ::down_cast<StepRepr_DescriptiveRepresentationItem>(representation->ItemsValue(i));
      if (!text.IsNull()) {
        pieces.push_back(words(text->Description()));
      }
    }
    has_data(property);
    has_data(property->Definition().Value());
    one.annotation.text = lines_of(pieces);
    if (one.annotation.text.empty()) {
      return;
    }
    const occ::handle<StepRepr_ShapeAspect> aspect = property->Definition().ShapeAspect();
    if (!aspect.IsNull()) {
      one.annotation.name = callout_name(aspect);
      if (one.annotation.name.empty()) {
        one.annotation.name = words(aspect->Name());
      }
      one.a = shapes(aspect);
      one.aspect = aspect.get();
    }
    if (one.a.empty()) {
      // Its words are kept in the report: it has no place in the model.
      out_.report.left_out.push_back(one.annotation.text + ": it points at no face or edge");
      return;
    }
    out_.annotations.push_back(std::move(one));
  }

  void count_pictures() {
    for (int i = 1; i <= model_->NbEntities(); ++i) {
      const auto callout = occ::down_cast<StepVisual_DraughtingCallout>(model_->Value(i));
      if (!callout.IsNull() && with_data_.count(callout.get()) == 0) {
        ++out_.report.pictures_only;
      }
    }
  }

  occ::handle<Interface_InterfaceModel> model_;
  occ::handle<Transfer_TransientProcess> process_;
  const Interface_Graph& graph_;
  FileAnnotations out_;
  // The dimension of each shape aspect, and the pictures that have data.
  std::unordered_map<const Standard_Transient*, std::size_t> dimensions_;
  std::set<const Standard_Transient*> with_data_;
};

// Where each solid, face, edge and vertex of the bodies is, by its identity
// (a body's faces keep it wherever the body is moved): once on each body
// that has it, in the bodies' order.
using Places = std::unordered_map<const TopoDS_TShape*, std::vector<StepPick>>;

Places places_of(const std::vector<Body>& bodies) {
  Places places;
  for (std::size_t b = 0; b < bodies.size(); ++b) {
    for (const TopAbs_ShapeEnum type : {TopAbs_SOLID, TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
      const StepPick::Of of = type == TopAbs_SOLID  ? StepPick::Of::Body
                              : type == TopAbs_FACE ? StepPick::Of::Face
                              : type == TopAbs_EDGE ? StepPick::Of::Edge
                                                    : StepPick::Of::Vertex;
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> found;
      TopExp::MapShapes(bodies[b].shape, type, found);
      for (int i = 1; i <= found.Extent(); ++i) {
        std::vector<StepPick>& on = places[found(i).TShape().get()];
        if (on.empty() || on.back().body != b) {
          on.push_back(StepPick{b, of, of == StepPick::Of::Body ? 0 : static_cast<std::size_t>(i - 1)});
        }
      }
    }
  }
  return places;
}

// How many copies of `shapes` the bodies have: as many as each of those
// that are on a body has; 0 when none is on any.
std::size_t copies_of(const Places& places, const std::vector<TopoDS_Shape>& shapes) {
  std::size_t copies = 0;
  for (const TopoDS_Shape& shape : shapes) {
    if (const auto on = places.find(shape.TShape().get()); on != places.end()) {
      copies = copies == 0 ? on->second.size() : std::min(copies, on->second.size());
    }
  }
  return copies;
}

// The picks of `shapes` in one of their copies, whichever of its bodies
// each is on. Faces and bodies come before edges and vertices: files tie a
// size to a hole's face and to a loose curve about it, and the design's
// annotation stands on the first.
std::vector<StepPick> picks_of(const Places& places, const std::vector<TopoDS_Shape>& shapes, std::size_t copy) {
  std::vector<StepPick> out;
  for (const TopoDS_Shape& shape : shapes) {
    if (const auto on = places.find(shape.TShape().get()); on != places.end()) {
      out.push_back(on->second[std::min(copy, on->second.size() - 1)]);
    }
  }
  std::stable_partition(out.begin(), out.end(), [](const StepPick& pick) {
    return pick.of == StepPick::Of::Face || pick.of == StepPick::Of::Body;
  });
  return out;
}

} // namespace

FileAnnotations read_annotations(const occ::handle<XSControl_WorkSession>& session,
                                 const Message_ProgressRange& range) {
  return Reader(session).read(range);
}

std::vector<StepAnnotation> annotations_on(const FileAnnotations& file, const std::vector<Body>& bodies,
                                           std::vector<bool>& found) {
  found.resize(file.annotations.size(), false);
  std::vector<StepAnnotation> out;
  if (file.annotations.empty() || bodies.empty()) {
    return out;
  }
  const Places places = places_of(bodies);
  // The place of each of the file's dimensions in each copy, for the
  // frames under them.
  std::map<std::pair<std::size_t, std::size_t>, std::size_t> made;
  std::vector<std::pair<std::size_t, std::pair<std::size_t, std::size_t>>> under;
  for (std::size_t i = 0; i < file.annotations.size(); ++i) {
    const FileAnnotation& from = file.annotations[i];
    // A part the file places several times without its structure has its
    // bodies each time, and its annotations are on each copy. An annotation
    // about faces of several bodies of one part is still one.
    const std::size_t copies = copies_of(places, from.a);
    for (std::size_t copy = 0; copy < copies; ++copy) {
      StepAnnotation one = from.annotation;
      one.a = picks_of(places, from.a, copy);
      one.b = picks_of(places, from.b, copy);
      if (one.b.empty() && !from.b.empty()) {
        continue;
      }
      if (from.on) {
        under.push_back({out.size(), {*from.on, copy}});
      }
      made.emplace(std::make_pair(i, copy), out.size());
      out.push_back(std::move(one));
      found[i] = true;
    }
  }
  // A file may have a frame before its dimension.
  for (const auto& [frame, dimension] : under) {
    const auto known = made.find(dimension);
    if (known != made.end()) {
      out[frame].on = known->second;
    }
  }
  return out;
}

} // namespace mitcad::io::detail

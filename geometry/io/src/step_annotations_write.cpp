// SPDX-License-Identifier: MIT
#include "step_annotations.hpp"

#include <algorithm>
#include <cmath>
#include <map>
#include <optional>
#include <string>
#include <utility>

#include <GeomToStep_MakeAxis2Placement3d.hxx>
#include <Interface_EntityIterator.hxx>
#include <Interface_Graph.hxx>
#include <Interface_HGraph.hxx>
#include <Interface_InterfaceModel.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DynamicArray.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_HSequence.hxx>
#include <NCollection_Handle.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Quantity_Color.hxx>
#include <STEPConstruct.hxx>
#include <STEPConstruct_RenderingProperties.hxx>
#include <STEPConstruct_Styles.hxx>
#include <STEPConstruct_UnitContext.hxx>
#include <StepAP242_DraughtingModelItemAssociation.hxx>
#include <StepAP242_GeometricItemSpecificUsage.hxx>
#include <StepAP242_ItemIdentifiedRepresentationUsageDefinition.hxx>
#include <StepBasic_ConversionBasedUnitAndLengthUnit.hxx>
#include <StepBasic_ConversionBasedUnitAndPlaneAngleUnit.hxx>
#include <StepBasic_LengthMeasureWithUnit.hxx>
#include <StepBasic_MeasureValueMember.hxx>
#include <StepBasic_MeasureWithUnit.hxx>
#include <StepBasic_NamedUnit.hxx>
#include <StepBasic_SiUnitAndLengthUnit.hxx>
#include <StepBasic_SiUnitAndPlaneAngleUnit.hxx>
#include <StepBasic_Unit.hxx>
#include <StepData_Factors.hxx>
#include <StepData_Logical.hxx>
#include <StepDimTol_Datum.hxx>
#include <StepDimTol_DatumFeature.hxx>
#include <StepDimTol_DatumOrCommonDatum.hxx>
#include <StepDimTol_DatumReferenceCompartment.hxx>
#include <StepDimTol_DatumReferenceModifier.hxx>
#include <StepDimTol_DatumSystem.hxx>
#include <StepDimTol_DatumSystemOrReference.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRef.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMod.hxx>
#include <StepDimTol_GeoTolAndGeoTolWthMod.hxx>
#include <StepDimTol_GeometricTolerance.hxx>
#include <StepDimTol_GeometricToleranceModifier.hxx>
#include <StepDimTol_GeometricToleranceTarget.hxx>
#include <StepDimTol_GeometricToleranceType.hxx>
#include <StepDimTol_GeometricToleranceWithDatumReference.hxx>
#include <StepDimTol_GeometricToleranceWithModifiers.hxx>
#include <StepDimTol_SimpleDatumReferenceModifier.hxx>
#include <StepDimTol_SimpleDatumReferenceModifierMember.hxx>
#include <StepDimTol_ToleranceZone.hxx>
#include <StepDimTol_ToleranceZoneForm.hxx>
#include <StepDimTol_ToleranceZoneTarget.hxx>
#include <STEPCAFControl_GDTProperty.hxx>
#include <StepGeom_Axis2Placement.hxx>
#include <StepGeom_Axis2Placement2d.hxx>
#include <StepGeom_Axis2Placement3d.hxx>
#include <StepGeom_CartesianPoint.hxx>
#include <StepGeom_Direction.hxx>
#include <StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx.hxx>
#include <StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext.hxx>
#include <StepGeom_Plane.hxx>
#include <StepRepr_CharacterizedDefinition.hxx>
#include <StepRepr_CompositeShapeAspect.hxx>
#include <StepRepr_DescriptiveRepresentationItem.hxx>
#include <StepRepr_ProductDefinitionShape.hxx>
#include <StepRepr_PropertyDefinition.hxx>
#include <StepRepr_PropertyDefinitionRepresentation.hxx>
#include <StepRepr_ReprItemAndLengthMeasureWithUnit.hxx>
#include <StepRepr_ReprItemAndLengthMeasureWithUnitAndQRI.hxx>
#include <StepRepr_ReprItemAndPlaneAngleMeasureWithUnit.hxx>
#include <StepRepr_ReprItemAndPlaneAngleMeasureWithUnitAndQRI.hxx>
#include <StepRepr_Representation.hxx>
#include <StepRepr_RepresentationContext.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <StepRepr_RepresentedDefinition.hxx>
#include <StepRepr_ShapeAspect.hxx>
#include <StepRepr_ShapeAspectRelationship.hxx>
#include <StepShape_AngularLocation.hxx>
#include <StepShape_AngularSize.hxx>
#include <StepShape_DimensionalCharacteristic.hxx>
#include <StepShape_DimensionalCharacteristicRepresentation.hxx>
#include <StepShape_DimensionalLocation.hxx>
#include <StepShape_DimensionalSize.hxx>
#include <StepShape_LimitsAndFits.hxx>
#include <StepShape_PlusMinusTolerance.hxx>
#include <StepShape_QualifiedRepresentationItem.hxx>
#include <StepShape_ShapeDefinitionRepresentation.hxx>
#include <StepShape_ShapeDimensionRepresentation.hxx>
#include <StepShape_ShapeRepresentation.hxx>
#include <StepShape_ToleranceMethodDefinition.hxx>
#include <StepShape_ToleranceValue.hxx>
#include <StepShape_ValueFormatTypeQualifier.hxx>
#include <StepShape_ValueQualifier.hxx>
#include <StepVisual_AnnotationPlane.hxx>
#include <StepVisual_AnnotationPlaneElement.hxx>
#include <StepVisual_CameraModelD3.hxx>
#include <StepVisual_Colour.hxx>
#include <StepVisual_CoordinatesList.hxx>
#include <StepVisual_DraughtingCallout.hxx>
#include <StepVisual_DraughtingCalloutElement.hxx>
#include <StepVisual_DraughtingModel.hxx>
#include <StepVisual_PlanarBox.hxx>
#include <StepVisual_PresentationStyleAssignment.hxx>
#include <StepVisual_TessellatedAnnotationOccurrence.hxx>
#include <StepVisual_TessellatedCurveSet.hxx>
#include <StepVisual_TessellatedGeometricSet.hxx>
#include <StepVisual_TessellatedItem.hxx>
#include <StepVisual_ViewVolume.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <Transfer_FinderProcess.hxx>
#include <XCAFDimTolObjects_GeomToleranceType.hxx>
#include <XSControl_TransferWriter.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "xcaf.hpp"

namespace mitcad::io::detail {

namespace {

using Text = occ::handle<TCollection_HAsciiString>;
using Items = NCollection_HArray1<occ::handle<StepRepr_RepresentationItem>>;

// A text as a STEP file's string: UTF-8 through OCCT's extended strings,
// as the names are written (ItemName).
Text text(const std::string& utf8_text) {
  return new TCollection_HAsciiString(TCollection_AsciiString(extended(utf8_text)));
}

Text no_text() { return new TCollection_HAsciiString(); }

// A characteristic's entity, by the model's key.
struct Characteristic {
  const char* key;
  StepDimTol_GeometricToleranceType complex;
  XCAFDimTolObjects_GeomToleranceType simple;
};

constexpr Characteristic kCharacteristics[] = {
    {"straightness", StepDimTol_GTTStraightnessTolerance, XCAFDimTolObjects_GeomToleranceType_Straightness},
    {"flatness", StepDimTol_GTTFlatnessTolerance, XCAFDimTolObjects_GeomToleranceType_Flatness},
    {"circularity", StepDimTol_GTTRoundnessTolerance, XCAFDimTolObjects_GeomToleranceType_CircularityOrRoundness},
    {"cylindricity", StepDimTol_GTTCylindricityTolerance, XCAFDimTolObjects_GeomToleranceType_Cylindricity},
    {"line_profile", StepDimTol_GTTLineProfileTolerance, XCAFDimTolObjects_GeomToleranceType_ProfileOfLine},
    {"surface_profile", StepDimTol_GTTSurfaceProfileTolerance, XCAFDimTolObjects_GeomToleranceType_ProfileOfSurface},
    {"parallelism", StepDimTol_GTTParallelismTolerance, XCAFDimTolObjects_GeomToleranceType_Parallelism},
    {"perpendicularity", StepDimTol_GTTPerpendicularityTolerance,
     XCAFDimTolObjects_GeomToleranceType_Perpendicularity},
    {"angularity", StepDimTol_GTTAngularityTolerance, XCAFDimTolObjects_GeomToleranceType_Angularity},
    {"position", StepDimTol_GTTPositionTolerance, XCAFDimTolObjects_GeomToleranceType_Position},
    {"concentricity", StepDimTol_GTTConcentricityTolerance, XCAFDimTolObjects_GeomToleranceType_Concentricity},
    {"symmetry", StepDimTol_GTTSymmetryTolerance, XCAFDimTolObjects_GeomToleranceType_Symmetry},
    {"circular_runout", StepDimTol_GTTCircularRunoutTolerance, XCAFDimTolObjects_GeomToleranceType_CircularRunout},
    {"total_runout", StepDimTol_GTTTotalRunoutTolerance, XCAFDimTolObjects_GeomToleranceType_TotalRunout},
};

const Characteristic* characteristic_of(const std::string& key) {
  for (const Characteristic& one : kCharacteristics) {
    if (key == one.key) {
      return &one;
    }
  }
  return nullptr;
}

// The product a shape's entity belongs to: its shape's definition, the
// representation that holds it, and that one's context (its units).
struct Product {
  occ::handle<StepRepr_ProductDefinitionShape> shape;
  occ::handle<StepRepr_Representation> representation;
  occ::handle<StepRepr_RepresentationContext> context;
};

std::optional<Product> product_of_representation(const Interface_Graph& graph,
                                                 const occ::handle<StepShape_ShapeRepresentation>& representation) {
  for (Interface_EntityIterator it = graph.Sharings(representation); it.More(); it.Next()) {
    const occ::handle<StepShape_ShapeDefinitionRepresentation> definition =
        occ::down_cast<StepShape_ShapeDefinitionRepresentation>(it.Value());
    if (definition.IsNull()) {
      continue;
    }
    const occ::handle<StepRepr_ProductDefinitionShape> shape =
        occ::down_cast<StepRepr_ProductDefinitionShape>(definition->Definition().PropertyDefinition());
    if (!shape.IsNull()) {
      // (GCC 13 converts no handle to its base's by itself in a braced list
      // or a return, so each such conversion is written out.)
      return Product{shape, occ::handle<StepRepr_Representation>(representation), representation->ContextOfItems()};
    }
  }
  return std::nullopt;
}

// The product of a representation item: up through the items that hold it
// (a face's shell, its solid) to the shape representation of a product.
std::optional<Product> product_of(const Interface_Graph& graph, const occ::handle<Standard_Transient>& item,
                                  int depth = 0) {
  if (depth > 16) {
    return std::nullopt;
  }
  for (Interface_EntityIterator it = graph.Sharings(item); it.More(); it.Next()) {
    if (const occ::handle<StepShape_ShapeRepresentation> representation =
            occ::down_cast<StepShape_ShapeRepresentation>(it.Value());
        !representation.IsNull()) {
      if (std::optional<Product> found = product_of_representation(graph, representation)) {
        return found;
      }
    }
  }
  for (Interface_EntityIterator it = graph.Sharings(item); it.More(); it.Next()) {
    if (!occ::down_cast<StepRepr_RepresentationItem>(it.Value()).IsNull()) {
      if (std::optional<Product> found = product_of(graph, it.Value(), depth + 1)) {
        return found;
      }
    }
  }
  return std::nullopt;
}

// The units of a product's context: the length unit and the plane angle
// unit with its size in radians.
struct ContextUnits {
  StepBasic_Unit length;
  StepBasic_Unit angle;
  double radians = 1.0;
};

ContextUnits units_of(const occ::handle<StepRepr_RepresentationContext>& context) {
  occ::handle<NCollection_HArray1<occ::handle<StepBasic_NamedUnit>>> units;
  if (const auto with_tolerance =
          occ::down_cast<StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx>(context);
      !with_tolerance.IsNull()) {
    units = with_tolerance->Units();
  } else if (const auto plain =
                 occ::down_cast<StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext>(context);
             !plain.IsNull()) {
    units = plain->Units();
  }
  occ::handle<StepBasic_NamedUnit> length;
  occ::handle<StepBasic_NamedUnit> angle;
  if (!units.IsNull()) {
    for (int i = units->Lower(); i <= units->Upper(); ++i) {
      const occ::handle<StepBasic_NamedUnit>& unit = units->Value(i);
      if (unit.IsNull()) {
        continue;
      }
      if (unit->IsKind(STANDARD_TYPE(StepBasic_SiUnitAndLengthUnit)) ||
          unit->IsKind(STANDARD_TYPE(StepBasic_ConversionBasedUnitAndLengthUnit))) {
        length = unit;
      } else if (unit->IsKind(STANDARD_TYPE(StepBasic_SiUnitAndPlaneAngleUnit)) ||
                 unit->IsKind(STANDARD_TYPE(StepBasic_ConversionBasedUnitAndPlaneAngleUnit))) {
        angle = unit;
      }
    }
  }
  ContextUnits out;
  if (!length.IsNull()) {
    out.length.SetValue(length);
  }
  if (!angle.IsNull()) {
    out.angle.SetValue(angle);
    STEPConstruct_UnitContext factors;
    factors.ComputeFactors(angle);
    if (factors.PlaneAngleDone() && factors.PlaneAngleFactor() > 0.0) {
      out.radians = factors.PlaneAngleFactor();
    }
  }
  return out;
}

// A picked face, edge or body as the file has it.
struct Aspect {
  Product product;
  occ::handle<StepRepr_ShapeAspect> aspect;
};

class Writer {
public:
  Writer(const occ::handle<XSControl_WorkSession>& session, double unit_mm)
      : model_(session->Model()), process_(session->TransferWriter()->FinderProcess()),
        graph_(session->HGraph()->Graph()), unit_mm_(unit_mm) {
    // The pictures' lines in black, as a technical drawing's.
    const STEPConstruct_Styles styles(session);
    const occ::handle<StepVisual_Colour> black = STEPConstruct_Styles::EncodeColor(Quantity_Color(Quantity_NOC_BLACK));
    line_style_ = new NCollection_HArray1<occ::handle<StepVisual_PresentationStyleAssignment>>(1, 1);
    line_style_->SetValue(1, styles.MakeColorPSA(nullptr, black, black, STEPConstruct_RenderingProperties()));
  }

  void part(const AnnotatedPart& part) {
    if (part.annotations == nullptr) {
      return;
    }
    const std::vector<StepAnnotation>& annotations = *part.annotations;
    faces_.clear();
    datums_.clear();
    written_.assign(annotations.size(), Written{});
    // The datums before the frames that refer to them, the dimensions
    // before the frames that stand under them.
    for (const StepAnnotationKind now : {StepAnnotationKind::Datum, StepAnnotationKind::Distance,
                                         StepAnnotationKind::Angle, StepAnnotationKind::Radius,
                                         StepAnnotationKind::Diameter, StepAnnotationKind::Note,
                                         StepAnnotationKind::Frame}) {
      for (std::size_t i = 0; i < annotations.size(); ++i) {
        if (annotations[i].kind == now) {
          one(part, annotations[i], i);
        }
      }
    }
    if (part.definition == 0) {
      top_ = written_;
    }
  }

  // The named views, each a draughting model with its camera and the
  // callouts it shows, and the draughting model of each product.
  void finish(const std::vector<StepView>& views) {
    for (const StepView& view : views) {
      add_view(view);
    }
    for (const Shown& shown : shown_) {
      draughting_model(shown.model, std::string(), shown.items, shown.product);
    }
  }

  std::vector<StepUnwritten> take_unwritten() { return std::move(unwritten_); }

private:
  // What was written of an annotation.
  struct Written {
    occ::handle<StepRepr_ShapeAspect> aspect;
    occ::handle<StepVisual_DraughtingCallout> callout;
    std::optional<Product> product;
  };
  // The pictures of a product.
  struct Shown {
    Product product;
    occ::handle<StepVisual_DraughtingModel> model;
    std::vector<occ::handle<StepRepr_RepresentationItem>> items;
  };

  void one(const AnnotatedPart& part, const StepAnnotation& annotation, std::size_t index) {
    using Why = StepUnwritten::Why;
    std::optional<Why> why;
    const std::optional<Aspect> first = aspect(part, annotation.a, annotation, why);
    std::optional<Aspect> second;
    if (!why && !annotation.b.empty()) {
      second = aspect(part, annotation.b, annotation, why);
      if (first && second && first->product.shape != second->product.shape) {
        why = Why::SeveralParts;
      }
    }
    occ::handle<Standard_Transient> entity;
    if (!why && first) {
      written_[index].aspect = first->aspect;
      entity = data(annotation, *first, second, why);
    }
    const std::optional<Product> product = first ? std::optional<Product>(first->product) : any_product(part);
    if (product) {
      // Without data its picture is tied to the shape it points at, or to
      // the product.
      occ::handle<Standard_Transient> about = entity;
      if (about.IsNull() && first) {
        about = first->aspect;
      }
      written_[index].product = product;
      written_[index].callout = picture(annotation, *product, part.moved, about, !entity.IsNull());
    }
    if (why) {
      unwritten_.push_back(StepUnwritten{part.definition, index, *why, !written_[index].callout.IsNull()});
    }
  }

  // The product of the part's first body that has one.
  std::optional<Product> any_product(const AnnotatedPart& part) const {
    for (const TopoDS_Shape& body : part.bodies) {
      NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
      TopExp::MapShapes(body, TopAbs_FACE, faces);
      if (faces.IsEmpty()) {
        continue;
      }
      TopLoc_Location location;
      const occ::handle<StepRepr_RepresentationItem> item = STEPConstruct::FindEntity(process_, faces(1), location);
      if (!item.IsNull()) {
        if (std::optional<Product> product = product_of(graph_, item)) {
          return product;
        }
      }
    }
    return std::nullopt;
  }

  // The solids, faces, edges and vertices of a part's body, mapped once.
  struct Subshapes {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> solids;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  };
  const Subshapes& subshapes(const AnnotatedPart& part, std::size_t body) {
    const auto known = faces_.find(body);
    if (known != faces_.end()) {
      return known->second;
    }
    Subshapes& made = faces_[body];
    TopExp::MapShapes(part.bodies[body], TopAbs_SOLID, made.solids);
    TopExp::MapShapes(part.bodies[body], TopAbs_FACE, made.faces);
    TopExp::MapShapes(part.bodies[body], TopAbs_EDGE, made.edges);
    TopExp::MapShapes(part.bodies[body], TopAbs_VERTEX, made.vertices);
    return made;
  }

  // Whether every shape of the map has an entity of its own.
  bool all_written(const NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>& shapes) const {
    for (int i = 1; i <= shapes.Extent(); ++i) {
      TopLoc_Location location;
      if (STEPConstruct::FindEntity(process_, shapes(i), location).IsNull()) {
        return false;
      }
    }
    return !shapes.IsEmpty();
  }

  // What a pick is about: a face, an edge, a vertex, or a body's solids
  // (its faces, where it has no solid with an entity).
  std::vector<TopoDS_Shape> picked(const AnnotatedPart& part, const StepPick& pick) {
    std::vector<TopoDS_Shape> out;
    if (pick.body >= part.bodies.size()) {
      return out;
    }
    const Subshapes& known = subshapes(part, pick.body);
    if (pick.of == StepPick::Of::Body) {
      const auto& whole = all_written(known.solids) ? known.solids : known.faces;
      for (int i = 1; i <= whole.Extent(); ++i) {
        out.push_back(whole(i));
      }
      return out;
    }
    const auto& map = pick.of == StepPick::Of::Face   ? known.faces
                      : pick.of == StepPick::Of::Edge ? known.edges
                                                      : known.vertices;
    if (pick.index < static_cast<std::size_t>(map.Extent())) {
      out.push_back(map(static_cast<int>(pick.index) + 1));
    }
    return out;
  }

  // The shape aspect of picks: one tied to the items picked by a
  // GEOMETRIC_ITEM_SPECIFIC_USAGE each; several are the parts of a
  // COMPOSITE_SHAPE_ASPECT. A datum's is a DATUM_FEATURE.
  std::optional<Aspect> aspect(const AnnotatedPart& part, const std::vector<StepPick>& picks,
                               const StepAnnotation& annotation, std::optional<StepUnwritten::Why>& why) {
    using Why = StepUnwritten::Why;
    std::vector<occ::handle<StepRepr_RepresentationItem>> items;
    std::optional<Product> product;
    for (const StepPick& pick : picks) {
      const std::vector<TopoDS_Shape> shapes = picked(part, pick);
      if (shapes.empty()) {
        why = Why::PickNotWritten;
      }
      for (const TopoDS_Shape& shape : shapes) {
        TopLoc_Location location;
        const occ::handle<StepRepr_RepresentationItem> item = STEPConstruct::FindEntity(process_, shape, location);
        const std::optional<Product> of = item.IsNull() ? std::nullopt : product_of(graph_, item);
        if (!of) {
          why = Why::PickNotWritten;
          continue;
        }
        if (product && product->shape != of->shape) {
          why = Why::SeveralParts;
          continue;
        }
        product = of;
        items.push_back(item);
      }
    }
    if (!product || items.empty()) {
      why = why ? why : std::optional<Why>(Why::PickNotWritten);
      return std::nullopt;
    }
    const auto made = [&]() -> occ::handle<StepRepr_ShapeAspect> {
      if (annotation.kind == StepAnnotationKind::Datum) {
        return new StepDimTol_DatumFeature();
      }
      return new StepRepr_ShapeAspect();
    };
    if (items.size() == 1) {
      const occ::handle<StepRepr_ShapeAspect> single = made();
      single->Init(text(annotation.name), no_text(), product->shape, StepData_LTrue);
      tie(single, *product, items.front());
      return Aspect{*product, single};
    }
    if (annotation.kind == StepAnnotationKind::Datum) {
      // One datum feature that names all of its faces.
      const occ::handle<StepRepr_ShapeAspect> whole = made();
      whole->Init(text(annotation.name), no_text(), product->shape, StepData_LTrue);
      for (const occ::handle<StepRepr_RepresentationItem>& item : items) {
        tie(whole, *product, item);
      }
      return Aspect{*product, whole};
    }
    const occ::handle<StepRepr_CompositeShapeAspect> composite = new StepRepr_CompositeShapeAspect();
    composite->Init(text(annotation.name), no_text(), product->shape, StepData_LTrue);
    model_->AddWithRefs(composite);
    for (const occ::handle<StepRepr_RepresentationItem>& item : items) {
      const occ::handle<StepRepr_ShapeAspect> component = made();
      component->Init(no_text(), no_text(), product->shape, StepData_LTrue);
      tie(component, *product, item);
      const occ::handle<StepRepr_ShapeAspectRelationship> relation = new StepRepr_ShapeAspectRelationship();
      relation->Init(no_text(), false, nullptr, composite, component);
      model_->AddWithRefs(relation);
    }
    return Aspect{*product, occ::handle<StepRepr_ShapeAspect>(composite)};
  }

  void tie(const occ::handle<StepRepr_ShapeAspect>& aspect, const Product& product,
           const occ::handle<StepRepr_RepresentationItem>& item) {
    StepAP242_ItemIdentifiedRepresentationUsageDefinition definition;
    definition.SetValue(aspect);
    const occ::handle<Items> identified = new Items(1, 1);
    identified->SetValue(1, item);
    const occ::handle<StepAP242_GeometricItemSpecificUsage> usage = new StepAP242_GeometricItemSpecificUsage();
    usage->Init(no_text(), no_text(), definition, product.representation, identified);
    model_->AddWithRefs(aspect);
    model_->AddWithRefs(usage);
  }

  // An annotation's data, and the entity its picture stands for.
  occ::handle<Standard_Transient> data(const StepAnnotation& annotation, const Aspect& first,
                                       const std::optional<Aspect>& second, std::optional<StepUnwritten::Why>& why) {
    switch (annotation.kind) {
    case StepAnnotationKind::Datum:
      return datum(annotation, first);
    case StepAnnotationKind::Frame:
      return frame(annotation, first, why);
    case StepAnnotationKind::Note:
      return note(annotation, first);
    case StepAnnotationKind::Distance:
    case StepAnnotationKind::Angle:
      if (!second && annotation.measure.empty()) {
        why = StepUnwritten::Why::PickNotWritten;
        return nullptr;
      }
      return dimension(annotation, first, second);
    case StepAnnotationKind::Radius:
    case StepAnnotationKind::Diameter:
      return dimension(annotation, first, second);
    }
    return nullptr;
  }

  occ::handle<Standard_Transient> datum(const StepAnnotation& annotation, const Aspect& of) {
    const std::pair<const Standard_Transient*, std::string> key(of.product.shape.get(), annotation.letter);
    occ::handle<StepDimTol_Datum>& known = datums_[key];
    if (known.IsNull()) {
      known = new StepDimTol_Datum();
      known->Init(no_text(), no_text(), of.product.shape, StepData_LFalse, text(annotation.letter));
      model_->AddWithRefs(known);
    }
    const occ::handle<StepRepr_ShapeAspectRelationship> relation = new StepRepr_ShapeAspectRelationship();
    relation->Init(no_text(), false, nullptr, of.aspect, known);
    model_->AddWithRefs(relation);
    return occ::handle<Standard_Transient>(of.aspect);
  }

  // A note's words as the property 'semantic text' of what it points at.
  occ::handle<Standard_Transient> note(const StepAnnotation& annotation, const Aspect& of) {
    StepRepr_CharacterizedDefinition about;
    about.SetValue(of.aspect);
    const occ::handle<StepRepr_PropertyDefinition> property = new StepRepr_PropertyDefinition();
    property->Init(text("semantic text"), true, no_text(), about);
    const occ::handle<StepRepr_DescriptiveRepresentationItem> words = new StepRepr_DescriptiveRepresentationItem();
    words->Init(text(annotation.name), text(annotation.text));
    const occ::handle<Items> items = new Items(1, 1);
    items->SetValue(1, words);
    const occ::handle<StepRepr_Representation> representation = new StepRepr_Representation();
    representation->Init(text("semantic text"), items, of.product.context);
    StepRepr_RepresentedDefinition represented;
    represented.SetValue(property);
    const occ::handle<StepRepr_PropertyDefinitionRepresentation> link =
        new StepRepr_PropertyDefinitionRepresentation();
    link->Init(represented, representation);
    model_->AddWithRefs(link);
    return occ::handle<Standard_Transient>(of.aspect);
  }

  static occ::handle<StepBasic_MeasureValueMember> member(const char* name, double value) {
    const occ::handle<StepBasic_MeasureValueMember> out = new StepBasic_MeasureValueMember();
    out->SetName(name);
    out->SetReal(value);
    return out;
  }

  // A length (mm) or an angle (radians) in the file's units.
  double in_file(double value, bool angle, const ContextUnits& units) const {
    return angle ? value / units.radians : value / unit_mm_;
  }

  // A value of a dimension: 'nominal value', 'upper limit', 'lower limit'.
  occ::handle<StepRepr_RepresentationItem> value_item(const char* name, double value, bool angle,
                                                      const ContextUnits& units, std::optional<int> decimals) const {
    const occ::handle<StepRepr_RepresentationItem> item = new StepRepr_RepresentationItem();
    item->Init(new TCollection_HAsciiString(name));
    const occ::handle<StepBasic_MeasureWithUnit> measure = new StepBasic_MeasureWithUnit();
    measure->Init(member(angle ? "PLANE_ANGLE_MEASURE" : "LENGTH_MEASURE", in_file(value, angle, units)),
                  angle ? units.angle : units.length);
    // The decimals are of the value shown in millimetres: another unit has
    // others, and an angle is shown in degrees but written in radians.
    if (!decimals || angle || std::abs(unit_mm_ - 1.0) > 1e-12) {
      if (angle) {
        const occ::handle<StepRepr_ReprItemAndPlaneAngleMeasureWithUnit> out =
            new StepRepr_ReprItemAndPlaneAngleMeasureWithUnit();
        out->Init(measure, item);
        return occ::handle<StepRepr_RepresentationItem>(out);
      }
      const occ::handle<StepRepr_ReprItemAndLengthMeasureWithUnit> out =
          new StepRepr_ReprItemAndLengthMeasureWithUnit();
      out->Init(measure, item);
      return occ::handle<StepRepr_RepresentationItem>(out);
    }
    const int whole = std::max(1, static_cast<int>(std::to_string(static_cast<long long>(std::abs(value))).size()));
    const occ::handle<StepShape_ValueFormatTypeQualifier> format = new StepShape_ValueFormatTypeQualifier();
    format->Init(text("NR2 " + std::to_string(whole) + "." + std::to_string(*decimals)));
    // OCCT's list of what the qualified item refers to leaves its
    // qualifiers out, so AddWithRefs would not add it with the dimension.
    model_->AddWithRefs(format);
    StepShape_ValueQualifier qualifier;
    qualifier.SetValue(format);
    const occ::handle<NCollection_HArray1<StepShape_ValueQualifier>> qualifiers =
        new NCollection_HArray1<StepShape_ValueQualifier>(1, 1);
    qualifiers->SetValue(1, qualifier);
    const occ::handle<StepShape_QualifiedRepresentationItem> qualified = new StepShape_QualifiedRepresentationItem();
    qualified->SetQualifiers(qualifiers);
    const occ::handle<StepRepr_ReprItemAndLengthMeasureWithUnitAndQRI> out =
        new StepRepr_ReprItemAndLengthMeasureWithUnitAndQRI();
    out->Init(measure, item, qualified);
    return occ::handle<StepRepr_RepresentationItem>(out);
  }

  occ::handle<Standard_Transient> dimension(const StepAnnotation& annotation, const Aspect& first,
                                            const std::optional<Aspect>& second) {
    const bool angle = annotation.kind == StepAnnotationKind::Angle;
    const ContextUnits units = units_of(first.product.context);
    occ::handle<Standard_Transient> entity;
    if (angle && !second) {
      const occ::handle<StepShape_AngularSize> made = new StepShape_AngularSize();
      made->Init(first.aspect, text(annotation.measure), StepShape_Small);
      entity = made;
    } else if (angle) {
      const occ::handle<StepShape_AngularLocation> made = new StepShape_AngularLocation();
      // The angle between the two as the model measures it, at most half a
      // turn.
      made->Init(no_text(), false, nullptr, first.aspect, second->aspect, StepShape_Small);
      entity = made;
    } else if (second) {
      const occ::handle<StepShape_DimensionalLocation> made = new StepShape_DimensionalLocation();
      made->Init(text("linear distance"), !annotation.measure.empty(),
                 annotation.measure.empty() ? Text() : text(annotation.measure), first.aspect, second->aspect);
      entity = made;
    } else {
      const occ::handle<StepShape_DimensionalSize> made = new StepShape_DimensionalSize();
      made->Init(first.aspect, text(annotation.kind == StepAnnotationKind::Radius     ? "radius"
                                    : annotation.kind == StepAnnotationKind::Diameter ? "diameter"
                                                                                      : annotation.measure));
      entity = made;
    }
    StepShape_DimensionalCharacteristic characteristic;
    characteristic.SetValue(entity);

    const StepTolerance& tolerance = annotation.tolerance;
    std::vector<occ::handle<StepRepr_RepresentationItem>> values;
    if (annotation.nominal) {
      values.push_back(value_item("nominal value", annotation.value, angle, units, annotation.decimals));
    }
    // The two sizes of limits, and of a fit whose deviations are known.
    if (tolerance.form == StepTolerance::Form::Limits ||
        (tolerance.form == StepTolerance::Form::Fit && tolerance.has_deviations)) {
      values.push_back(value_item("lower limit", annotation.value + tolerance.lower, angle, units, std::nullopt));
      values.push_back(value_item("upper limit", annotation.value + tolerance.upper, angle, units, std::nullopt));
    }
    // Its own words: those before the value and in its place under names
    // that say so.
    const std::pair<const char*, const std::string&> notes[] = {
        {"dimensional note before the value", annotation.before},
        {"dimensional note in place of the value", annotation.replace},
        {"dimensional note", annotation.text}};
    for (const auto& [name, own] : notes) {
      if (!own.empty()) {
        const occ::handle<StepRepr_DescriptiveRepresentationItem> words =
            new StepRepr_DescriptiveRepresentationItem();
        words->Init(text(name), text(own));
        values.push_back(words);
      }
    }
    const occ::handle<Items> items = new Items(1, static_cast<int>(values.size()));
    for (std::size_t i = 0; i < values.size(); ++i) {
      items->SetValue(static_cast<int>(i) + 1, values[i]);
    }
    const occ::handle<StepShape_ShapeDimensionRepresentation> representation =
        new StepShape_ShapeDimensionRepresentation();
    representation->Init(no_text(), items, first.product.context);
    const occ::handle<StepShape_DimensionalCharacteristicRepresentation> link =
        new StepShape_DimensionalCharacteristicRepresentation();
    link->Init(characteristic, representation);
    model_->AddWithRefs(link);

    StepShape_ToleranceMethodDefinition method;
    if (tolerance.form == StepTolerance::Form::Deviations) {
      const auto bound = [&](double deviation) {
        const occ::handle<StepBasic_MeasureWithUnit> out = new StepBasic_MeasureWithUnit();
        out->Init(member(angle ? "PLANE_ANGLE_MEASURE" : "LENGTH_MEASURE", in_file(deviation, angle, units)),
                  angle ? units.angle : units.length);
        return out;
      };
      const occ::handle<StepShape_ToleranceValue> range = new StepShape_ToleranceValue();
      range->Init(bound(tolerance.lower), bound(tolerance.upper));
      method.SetValue(range);
    } else if (tolerance.form == StepTolerance::Form::Fit) {
      const occ::handle<StepShape_LimitsAndFits> fit = new StepShape_LimitsAndFits();
      fit->Init(text(tolerance.variance), text(tolerance.hole ? "hole" : "shaft"), text(tolerance.grade),
                text("ISO 286"));
      method.SetValue(fit);
    } else {
      return entity;
    }
    const occ::handle<StepShape_PlusMinusTolerance> plus_minus = new StepShape_PlusMinusTolerance();
    plus_minus->Init(method, characteristic);
    model_->AddWithRefs(plus_minus);
    return entity;
  }

  occ::handle<Standard_Transient> frame(const StepAnnotation& annotation, const Aspect& own,
                                        std::optional<StepUnwritten::Why>& why) {
    using Why = StepUnwritten::Why;
    const StepFrame& frame = annotation.frame;
    const Characteristic* characteristic = characteristic_of(frame.characteristic);
    if (characteristic == nullptr) {
      why = Why::KindUnknown;
      return nullptr;
    }
    // Under a dimension: of the dimension's own feature, which is what
    // says that they belong together.
    occ::handle<StepRepr_ShapeAspect> about = own.aspect;
    if (annotation.on && *annotation.on < written_.size()) {
      const Written& dimension = written_[*annotation.on];
      if (!dimension.aspect.IsNull() && dimension.product && dimension.product->shape == own.product.shape) {
        about = dimension.aspect;
      }
    }
    std::vector<occ::handle<StepDimTol_DatumReferenceCompartment>> compartments;
    for (const StepDatumReference& reference : frame.datums) {
      const auto found = datums_.find({own.product.shape.get(), reference.letter});
      if (found == datums_.end()) {
        why = Why::DatumMissing;
        return nullptr;
      }
      StepDimTol_DatumOrCommonDatum base;
      base.SetValue(found->second);
      occ::handle<NCollection_HArray1<StepDimTol_DatumReferenceModifier>> modifiers;
      if (reference.condition != 0) {
        StepDimTol_DatumReferenceModifier modifier;
        const occ::handle<StepDimTol_SimpleDatumReferenceModifierMember> simple =
            new StepDimTol_SimpleDatumReferenceModifierMember();
        simple->SetValue(reference.condition == 'L' ? StepDimTol_SDRMLeastMaterialRequirement
                                                    : StepDimTol_SDRMMaximumMaterialRequirement);
        modifier.SetValue(simple);
        modifiers = new NCollection_HArray1<StepDimTol_DatumReferenceModifier>(1, 1);
        modifiers->SetValue(1, modifier);
      }
      const occ::handle<StepDimTol_DatumReferenceCompartment> compartment =
          new StepDimTol_DatumReferenceCompartment();
      compartment->Init(no_text(), no_text(), own.product.shape, StepData_LFalse, base, !modifiers.IsNull(), modifiers);
      compartments.push_back(compartment);
    }

    const ContextUnits units = units_of(own.product.context);
    const occ::handle<StepBasic_LengthMeasureWithUnit> magnitude = new StepBasic_LengthMeasureWithUnit();
    magnitude->Init(member("LENGTH_MEASURE", in_file(frame.value, false, units)), units.length);
    StepDimTol_GeometricToleranceTarget target;
    target.SetValue(about);

    occ::handle<StepDimTol_GeometricToleranceWithDatumReference> with_datums;
    if (!compartments.empty()) {
      const occ::handle<NCollection_HArray1<occ::handle<StepDimTol_DatumReferenceCompartment>>> constituents =
          new NCollection_HArray1<occ::handle<StepDimTol_DatumReferenceCompartment>>(
              1, static_cast<int>(compartments.size()));
      for (std::size_t i = 0; i < compartments.size(); ++i) {
        constituents->SetValue(static_cast<int>(i) + 1, compartments[i]);
      }
      const occ::handle<StepDimTol_DatumSystem> system = new StepDimTol_DatumSystem();
      system->Init(no_text(), no_text(), own.product.shape, StepData_LFalse, constituents);
      StepDimTol_DatumSystemOrReference one;
      one.SetValue(system);
      const occ::handle<NCollection_HArray1<StepDimTol_DatumSystemOrReference>> systems =
          new NCollection_HArray1<StepDimTol_DatumSystemOrReference>(1, 1);
      systems->SetValue(1, one);
      with_datums = new StepDimTol_GeometricToleranceWithDatumReference();
      with_datums->SetDatumSystem(systems);
    }
    occ::handle<StepDimTol_GeometricToleranceWithModifiers> with_modifiers;
    if (frame.condition != 0) {
      const occ::handle<NCollection_HArray1<StepDimTol_GeometricToleranceModifier>> modifiers =
          new NCollection_HArray1<StepDimTol_GeometricToleranceModifier>(1, 1);
      modifiers->SetValue(1, frame.condition == 'L' ? StepDimTol_GTMLeastMaterialRequirement
                                                    : StepDimTol_GTMMaximumMaterialRequirement);
      with_modifiers = new StepDimTol_GeometricToleranceWithModifiers();
      with_modifiers->SetModifiers(modifiers);
    }

    const Text name = text(annotation.name);
    occ::handle<StepDimTol_GeometricTolerance> tolerance;
    if (!with_datums.IsNull() && !with_modifiers.IsNull()) {
      const occ::handle<StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMod> made =
          new StepDimTol_GeoTolAndGeoTolWthDatRefAndGeoTolWthMod();
      made->Init(name, no_text(), magnitude, target, with_datums, with_modifiers, characteristic->complex);
      tolerance = made;
    } else if (!with_datums.IsNull()) {
      const occ::handle<StepDimTol_GeoTolAndGeoTolWthDatRef> made = new StepDimTol_GeoTolAndGeoTolWthDatRef();
      made->Init(name, no_text(), magnitude, target, with_datums, characteristic->complex);
      tolerance = made;
    } else if (!with_modifiers.IsNull()) {
      const occ::handle<StepDimTol_GeoTolAndGeoTolWthMod> made = new StepDimTol_GeoTolAndGeoTolWthMod();
      made->Init(name, no_text(), magnitude, target, with_modifiers, characteristic->complex);
      tolerance = made;
    } else {
      tolerance = STEPCAFControl_GDTProperty::GetGeomTolerance(characteristic->simple);
      if (tolerance.IsNull()) {
        why = Why::KindUnknown;
        return nullptr;
      }
      tolerance->Init(name, no_text(), magnitude, target);
    }
    model_->AddWithRefs(tolerance);

    // A cylindrical zone (Ø); a zone without a form is the width between
    // two parallel lines or surfaces, as the standard reads it.
    if (frame.diameter) {
      const occ::handle<StepDimTol_ToleranceZoneForm> form = new StepDimTol_ToleranceZoneForm();
      form->Init(text("cylindrical or circular"));
      StepDimTol_ToleranceZoneTarget defining;
      defining.SetValue(tolerance);
      const occ::handle<NCollection_HArray1<StepDimTol_ToleranceZoneTarget>> targets =
          new NCollection_HArray1<StepDimTol_ToleranceZoneTarget>(1, 1);
      targets->SetValue(1, defining);
      const occ::handle<StepDimTol_ToleranceZone> zone = new StepDimTol_ToleranceZone();
      zone->Init(no_text(), no_text(), own.product.shape, StepData_LFalse, targets, form);
      // OCCT's list of what a zone refers to leaves its form out.
      model_->AddWithRefs(form);
      model_->AddWithRefs(zone);
    }
    return occ::handle<Standard_Transient>(tolerance);
  }

  static gp_Pnt point(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }

  // A frame in the file's unit, its axes unit vectors.
  occ::handle<StepGeom_Axis2Placement3d> placement(const gp_Pnt& origin, const gp_Dir& z, const gp_Dir& x) const {
    const gp_Pnt scaled(origin.X() / unit_mm_, origin.Y() / unit_mm_, origin.Z() / unit_mm_);
    const GeomToStep_MakeAxis2Placement3d maker(gp_Ax2(scaled, z, x), StepData_Factors());
    return maker.Value();
  }

  Shown& shown_of(const Product& product) {
    for (Shown& shown : shown_) {
      if (shown.product.shape == product.shape) {
        return shown;
      }
    }
    shown_.push_back(Shown{product, new StepVisual_DraughtingModel(), {}});
    return shown_.back();
  }

  // The picture as a callout of lines in the annotation's plane, tied to
  // `about` (the data's entity with `data`, else what it points at).
  occ::handle<StepVisual_DraughtingCallout> picture(const StepAnnotation& annotation, const Product& product,
                                                    const TopLoc_Location& moved,
                                                    const occ::handle<Standard_Transient>& about, bool data) {
    int count = 0;
    for (const auto& line : annotation.picture.lines) {
      count += line.size() >= 2 ? static_cast<int>(line.size()) : 0;
    }
    if (count == 0) {
      return nullptr;
    }
    const gp_Trsf place = moved.Transformation();
    const occ::handle<NCollection_HArray1<gp_XYZ>> points = new NCollection_HArray1<gp_XYZ>(1, count);
    NCollection_Handle<NCollection_DynamicArray<occ::handle<NCollection_HSequence<int>>>> curves =
        new NCollection_DynamicArray<occ::handle<NCollection_HSequence<int>>>();
    int next = 1;
    for (const auto& line : annotation.picture.lines) {
      if (line.size() < 2) {
        continue;
      }
      const occ::handle<NCollection_HSequence<int>> curve = new NCollection_HSequence<int>();
      for (const std::array<double, 3>& p : line) {
        const gp_XYZ at = point(p).Transformed(place).XYZ() / unit_mm_;
        points->SetValue(next, at);
        curve->Append(next);
        ++next;
      }
      curves->Append(curve);
    }
    const occ::handle<StepVisual_CoordinatesList> coordinates = new StepVisual_CoordinatesList();
    coordinates->Init(no_text(), points);
    const occ::handle<StepVisual_TessellatedCurveSet> set = new StepVisual_TessellatedCurveSet();
    set->Init(no_text(), coordinates, curves);
    NCollection_Handle<NCollection_Array1<occ::handle<StepVisual_TessellatedItem>>> tessellated =
        new NCollection_Array1<occ::handle<StepVisual_TessellatedItem>>(1, 1);
    tessellated->SetValue(1, set);
    const occ::handle<StepVisual_TessellatedGeometricSet> geometry = new StepVisual_TessellatedGeometricSet();
    geometry->Init(no_text(), tessellated);
    const occ::handle<StepVisual_TessellatedAnnotationOccurrence> occurrence =
        new StepVisual_TessellatedAnnotationOccurrence();
    occurrence->Init(no_text(), line_style_, geometry);
    StepVisual_DraughtingCalloutElement element;
    element.SetValue(occurrence);
    const occ::handle<NCollection_HArray1<StepVisual_DraughtingCalloutElement>> contents =
        new NCollection_HArray1<StepVisual_DraughtingCalloutElement>(1, 1);
    contents->SetValue(1, element);
    const occ::handle<StepVisual_DraughtingCallout> callout = new StepVisual_DraughtingCallout();
    callout->Init(text(annotation.name), contents);
    model_->AddWithRefs(callout);

    Shown& shown = shown_of(product);
    shown.items.push_back(callout);
    // Its plane.
    const std::array<double, 3>& n = annotation.picture.normal;
    const std::array<double, 3>& x = annotation.picture.x;
    const gp_Vec normal = gp_Vec(n[0], n[1], n[2]).Transformed(place);
    const gp_Vec along = gp_Vec(x[0], x[1], x[2]).Transformed(place);
    if (normal.Magnitude() > 1e-9 && normal.Crossed(along).Magnitude() > 1e-9) {
      const occ::handle<StepGeom_Plane> plane = new StepGeom_Plane();
      plane->Init(no_text(), placement(point(annotation.picture.origin).Transformed(place), gp_Dir(normal),
                                       gp_Dir(along)));
      StepVisual_AnnotationPlaneElement in_plane;
      in_plane.SetValue(callout);
      const occ::handle<NCollection_HArray1<StepVisual_AnnotationPlaneElement>> elements =
          new NCollection_HArray1<StepVisual_AnnotationPlaneElement>(1, 1);
      elements->SetValue(1, in_plane);
      const occ::handle<StepVisual_AnnotationPlane> annotation_plane = new StepVisual_AnnotationPlane();
      annotation_plane->Init(no_text(), line_style_, plane, elements);
      model_->AddWithRefs(annotation_plane);
      shown.items.push_back(annotation_plane);
    }
    if (!about.IsNull()) {
      StepAP242_ItemIdentifiedRepresentationUsageDefinition definition;
      definition.SetValue(about);
      const occ::handle<Items> identified = new Items(1, 1);
      identified->SetValue(1, callout);
      const occ::handle<StepAP242_DraughtingModelItemAssociation> link =
          new StepAP242_DraughtingModelItemAssociation();
      link->Init(data ? text("PMI representation to presentation link") : no_text(), no_text(), definition,
                 shown.model, identified);
      links_.push_back(link);
    }
    return callout;
  }

  // A draughting model of `items`, tied to its product's shape. The links
  // from the data to its callouts name it, so they are added after it.
  void draughting_model(const occ::handle<StepVisual_DraughtingModel>& made, const std::string& name,
                        const std::vector<occ::handle<StepRepr_RepresentationItem>>& shown, const Product& product) {
    const occ::handle<Items> items = new Items(1, static_cast<int>(shown.size()));
    for (std::size_t i = 0; i < shown.size(); ++i) {
      items->SetValue(static_cast<int>(i) + 1, shown[i]);
    }
    made->Init(text(name), items, product.context);
    StepRepr_RepresentedDefinition represented;
    represented.SetValue(product.shape);
    const occ::handle<StepRepr_PropertyDefinitionRepresentation> of =
        new StepRepr_PropertyDefinitionRepresentation();
    of->Init(represented, made);
    model_->AddWithRefs(of);
    for (const occ::handle<StepAP242_DraughtingModelItemAssociation>& link : links_) {
      if (link->UsedRepresentation() == made) {
        model_->AddWithRefs(link);
      }
    }
  }

  void add_view(const StepView& view) {
    const gp_Vec back(point(view.target), point(view.eye));
    const gp_Vec up(view.up[0], view.up[1], view.up[2]);
    if (back.Magnitude() < 1e-9 || up.Crossed(back).Magnitude() < 1e-9 || !(view.height > 0.0)) {
      return;
    }
    std::vector<occ::handle<StepRepr_RepresentationItem>> items;
    std::optional<Product> product;
    for (const std::size_t index : view.annotations) {
      if (index >= top_.size() || top_[index].callout.IsNull() || !top_[index].product) {
        continue;
      }
      if (product && product->shape != top_[index].product->shape) {
        continue;
      }
      product = top_[index].product;
      items.push_back(top_[index].callout);
    }
    if (!product) {
      return;
    }
    // The view's frame: looking against its z axis, x to the right.
    const gp_Dir z(back);
    const gp_Dir x(up.Crossed(back));
    const double distance = back.Magnitude() / unit_mm_;
    const double height = view.height / unit_mm_;
    const occ::handle<StepGeom_CartesianPoint> corner = new StepGeom_CartesianPoint();
    corner->Init2D(no_text(), -0.5 * height, -0.5 * height);
    const occ::handle<StepGeom_Axis2Placement2d> window_place = new StepGeom_Axis2Placement2d();
    window_place->Init(no_text(), corner, false, nullptr);
    StepGeom_Axis2Placement window_at;
    window_at.SetValue(window_place);
    const occ::handle<StepVisual_PlanarBox> window = new StepVisual_PlanarBox();
    window->Init(no_text(), height, height, window_at);
    const occ::handle<StepGeom_CartesianPoint> projection = new StepGeom_CartesianPoint();
    projection->Init3D(no_text(), 0.0, 0.0, 0.0);
    const occ::handle<StepVisual_ViewVolume> volume = new StepVisual_ViewVolume();
    volume->Init(StepVisual_copParallel, projection, distance, 0.0, false, 0.0, false, false, window);
    const occ::handle<StepVisual_CameraModelD3> camera = new StepVisual_CameraModelD3();
    camera->Init(text(view.name), placement(point(view.eye), z, x), volume);
    items.insert(items.begin(), camera);
    draughting_model(new StepVisual_DraughtingModel(), view.name, items, *product);
  }

  occ::handle<Interface_InterfaceModel> model_;
  occ::handle<Transfer_FinderProcess> process_;
  Interface_Graph graph_;
  double unit_mm_;
  occ::handle<NCollection_HArray1<occ::handle<StepVisual_PresentationStyleAssignment>>> line_style_;
  // Of the part being written: its bodies' faces and edges, its datums by
  // product and letter, and what was written of each annotation.
  std::map<std::size_t, Subshapes> faces_;
  std::map<std::pair<const Standard_Transient*, std::string>, occ::handle<StepDimTol_Datum>> datums_;
  std::vector<Written> written_;
  // The design's own, for the views.
  std::vector<Written> top_;
  std::vector<Shown> shown_;
  std::vector<occ::handle<StepAP242_DraughtingModelItemAssociation>> links_;
  std::vector<StepUnwritten> unwritten_;
};

} // namespace

std::vector<StepUnwritten> add_annotations(const occ::handle<XSControl_WorkSession>& session,
                                           const std::vector<AnnotatedPart>& parts,
                                           const std::vector<StepView>& views, double unit_mm) {
  const bool any = std::any_of(parts.begin(), parts.end(), [](const AnnotatedPart& part) {
    return part.annotations != nullptr && !part.annotations->empty();
  });
  if (!any || session->HGraph().IsNull()) {
    return {};
  }
  Writer writer(session, unit_mm);
  for (const AnnotatedPart& part : parts) {
    writer.part(part);
  }
  writer.finish(views);
  return writer.take_unwritten();
}

} // namespace mitcad::io::detail

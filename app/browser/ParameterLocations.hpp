// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>
#include <Qt>

namespace mitcad {

// Edit Parameters grouped by model location or by parameter name
// (mitcad#3255, GitHub mitcad/Mitcad#957): what the table shows in its
// grouped views, worked out from the model's `parameter_locations` answer
// (core/model-api/src/reference/parameters.md, "Parameters by model location"), apart
// from the window so that a unit test reads it.

// How the table is grouped: Standard view (the default, the table as it
// was, with the user's own groups), by model location (each place that
// uses parameters a heading over them, a parameter under each place that
// uses it) or by parameter name (each parameter a heading over the places
// that use it); grouped views take the user parameters (the model
// parameters stay under their features as without grouping) or all of
// them.
enum class ParameterGrouping { None, Location, Name };
enum class ParameterGroupScope { User, All };

struct ParameterGroupingChoice {
  ParameterGrouping grouping = ParameterGrouping::None;
  ParameterGroupScope scope = ParameterGroupScope::User;

  bool operator==(const ParameterGroupingChoice& other) const {
    return grouping == other.grouping && scope == other.scope;
  }
  bool operator!=(const ParameterGroupingChoice& other) const { return !(*this == other); }
  // As the settings and the log write it: "none", "location user",
  // "name all" (the scope is kept while not grouped too: "none all").
  QString text() const;
  static ParameterGroupingChoice fromText(const QString& text);
  // Kept per design (mitcad#3255): in the settings by the design's file
  // ("parameters/grouping/<the SHA-1 of its path>"), so that it holds
  // after a restart; a design without a file keeps it for the session by
  // its id (DocumentHost::designId). Without either, the default.
  static ParameterGroupingChoice load(const QString& file, const QString& design);
  void save(const QString& file, const QString& design) const;
};

// One name of a model path: a sketch, a feature, a body or a component's
// occurrence (the `parameter_locations` query's place).
struct ModelPlace {
  enum class Kind { Sketch, Feature, Body, Component };
  Kind kind = Kind::Feature;
  QString uid;        // F3, F4.b0, C2
  QString name;       // as shown: Sketch1, Body1, Peg:1
  QString occurrence; // the placement it is seen in ("O1/O3"), empty in the root
  QString feature;    // the timeline's feature (a body's creating one), empty for a component
};
using ModelPath = QVector<ModelPlace>;

// A path's key: its places' kinds, uids and occurrences, so that two
// placements of one component are two paths even when their names match.
QString modelPathKey(const ModelPath& path);
// Its label from child to parent: "Sketch1 – Extrude1 – Body1 – Peg:1 –
// Asm:1".
QString modelPathLabel(const ModelPath& path);
// Where each place's name is in the label: its first character and its
// length, in the places' order.
QVector<QPair<int, int>> modelPathSpans(const ModelPath& path);

// One reference of a parameter, as the model gives it: `kind` (dimension,
// field, formula, other), the use in words (Where Used's words of it), and
// a dimension's or field's model paths.
struct ParameterReference {
  QString kind;
  bool own = false;      // the place of a field's own parameter
  QString parameter;     // the field's parameter, or the formula's
  QString words;         // "Distance (d5)", "Formula of depth", "The configurations"
  QString value;         // the field's value or the formula
  QVector<ModelPath> paths;
};
// The `parameter_locations` answer by parameter name.
QHash<QString, QVector<ParameterReference>> readParameterLocations(const QJsonObject& answer);
// Whether the feature `uid` has a value that Edit Parameters can change: a
// field with a parameter, its own or a user parameter, whose place leads to
// the feature. Those are its own fields and, of a sketch it uses, the values
// that are no dimensions: its patterns', offsets' and conics'. The sketch's
// dimensions do not count.
bool featureHasValues(const QHash<QString, QVector<ParameterReference>>& references, const QString& uid);

// A heading of a grouped view and what is under it.
struct ParameterHeading {
  enum class Kind {
    Path,      // a model path
    Formula,   // another parameter's formula
    Other,     // another stored use (the configurations, a rule, CAM)
    NotUsed,   // the parameters nothing refers to
    Parameter, // a parameter (grouped by name)
  };
  Kind kind = Kind::Path;
  QString key;   // unique in the view
  QString label; // as shown
  ModelPath path;
  // By model location: the parameters under it, each once, in the order
  // given; by name: the parameter itself.
  QStringList parameters;
  // By name: the parameter's uses (Path, Formula or Other), none for an
  // unused one; the uses' words of the place in `detail`.
  struct Use {
    Kind kind = Kind::Path;
    QString key;
    QString label;
    QString detail;
    ModelPath path;
  };
  QVector<Use> uses;
};

// The headings by model location of the parameters `names` (in the table's
// order): one per model path, then one per formula, then one per other
// use, then Not Used for those without a reference (none when every
// parameter is used); the paths, the formulas and the other uses each
// sorted by their labels in `order`, the parameters under a heading in the
// order of `names`.
QVector<ParameterHeading> locationHeadings(const QStringList& names,
                                           const QHash<QString, QVector<ParameterReference>>& references,
                                           Qt::SortOrder order);
// The headings by parameter name: one per parameter of `names`, in their
// order, each with its uses (each path once, then the formulas, then the
// other uses, each part sorted by its labels in `order`; none for an
// unused parameter).
QVector<ParameterHeading> nameHeadings(const QStringList& names,
                                       const QHash<QString, QVector<ParameterReference>>& references,
                                       Qt::SortOrder order);

// The label of Not Used, and of an unused parameter's only row, in the
// interface language.
QString notUsedLabel();
QString noUsesLabel();

} // namespace mitcad

// SPDX-License-Identifier: MIT
// Wing Structure (mitcad#7196; docs/wings.md, "The Wing Structure
// definition"; app/command-notes/wing-structure.md): Solid › Create after
// Wing. The ribs and spars of a wing, made to its shape: pick the wing, give
// a spacing and a thickness, OK. The rows, the definition and the view
// choice are WingStructureInputs.hpp's, those of edge stock, skins,
// openings, joints and control surfaces WingStructureParts.hpp's
// (mitcad#7785); here are the wing's pick, what the panel asks the model,
// and the command.
#include <exception>
#include <optional>
#include <utility>

#include <QDebug>
#include <QJsonArray>
#include <QStringList>

#include "../framework/Appearances.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "FeatureComponent.hpp"
#include "SketchNormal.hpp"
#include "WingStructureInputs.hpp"

namespace mitcad::cmd {
namespace {

using namespace wingstructure;

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

bool isWing(const QString& uid, const CommandContext& context) {
  if (uid.isEmpty()) {
    return false;
  }
  try {
    const QJsonObject feature =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
    return text(feature, "type") == QStringLiteral("wing");
  } catch (const std::exception&) {
    return false; // no feature of the model
  }
}

// The wing a pick stands for: the feature, one of its bodies, or a face of
// one, also a face a later feature made on it. Empty for anything else.
QString wingOf(const SelectionItem& item, const CommandContext& context) {
  const QString made = item.creatingFeature();
  if (isWing(made, context)) {
    return made;
  }
  const QString body = item.kind == SelectKind::Face ? item.owner.section(QLatin1Char('.'), 0, 0) : QString();
  return body != made && isWing(body, context) ? body : QString();
}

// The design's wing when it has one only, in the active component: a
// structure is in its wing's.
QString onlyWing(const CommandContext& context) {
  QStringList wings;
  try {
    const QJsonObject timeline = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    for (const QJsonValue& entry : timeline.value(QStringLiteral("features")).toArray()) {
      if (text(entry.toObject(), "type") == QStringLiteral("wing")) {
        wings << text(entry.toObject(), "uid");
      }
    }
  } catch (const std::exception&) {
    // None to take then.
  }
  if (wings.size() != 1) {
    return QString();
  }
  try {
    const QJsonObject wing = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), wings.first()}});
    const QString home = wing.value(QStringLiteral("component")).toString(QStringLiteral("C0"));
    return home == activeComponentUid(context) ? wings.first() : QString();
  } catch (const std::exception&) {
    return QString();
  }
}

QJsonArray bodiesOf(const CommandContext& context) {
  try {
    return context.queryArray(QStringLiteral("bodies"));
  } catch (const std::exception&) {
    return {};
  }
}

// The wing's own bodies, none when it was joined to another body; whether
// one of them is shown.
bool readWingBodies(WingStructureShared& shared, const CommandContext& context) {
  shared.wingBodies.clear();
  bool shown = false;
  if (shared.source.isEmpty()) {
    return shown;
  }
  for (const QJsonValue& entry : bodiesOf(context)) {
    const QJsonObject body = entry.toObject();
    const QString uid = text(body, "uid");
    if (!uid.startsWith(shared.source.uid + QLatin1Char('.'))) {
      continue;
    }
    shown = shown || body.value(QStringLiteral("visible")).toBool(true);
    try {
      shared.wingBodies.emplace_back(uid, context.bodyShape(uid));
    } catch (const std::exception&) {
      // Not to be drawn now.
    }
  }
  return shown;
}

// Show Wing as the edited structure's wing is now.
void readShownWing(const WingStructurePanel& panel, CommandState& state, const CommandContext& context) {
  const bool shown = readWingBodies(panel.shared(), context);
  if (!state.text(kFeature).isEmpty()) {
    state.setChecked(kShowWing, shown);
    state.setText(kWingShown, shown ? QStringLiteral("1") : QString());
  }
}

// Reads the wing `uid` into the panel's shared part, and where it is seen.
void readSource(WingStructureShared& shared, const QString& uid, const CommandContext& context) {
  if (uid == shared.source.uid) {
    return;
  }
  shared.source = WingSource();
  shared.wingBodies.clear();
  shared.info = WingStructureInfo();
  shared.infoOf = QJsonObject();
  shared.infoFailure.clear();
  shared.infoError.clear();
  shared.infoAbout.clear();
  shared.occurrence.clear();
  shared.world = gp_Trsf();
  if (uid.isEmpty()) {
    return;
  }
  try {
    shared.source = readWingSource(
        context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}}),
        context);
    shared.source.uid = uid;
    if (!shared.source.component.isEmpty()) {
      shared.occurrence = seenOccurrence(shared.source.component, context);
      shared.world = occurrenceWorldIn(componentsOf(context).value(QStringLiteral("occurrences")).toArray(),
                                       shared.occurrence)
                         .value_or(gp_Trsf());
    }
  } catch (const std::exception& e) {
    qWarning().noquote()
        << QStringLiteral("Wing Structure: the wing was not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
}

// The materials of the design and the built-in ones, by their shown names.
void readMaterials(WingStructureShared& shared, const CommandContext& context) {
  shared.materials = {{kNoMaterial, QCoreApplication::translate("Choice", "None")}};
  shared.materialRows.clear();
  try {
    const QJsonArray materials = context.queryArray(QStringLiteral("materials"));
    for (const bool builtIn : {false, true}) {
      for (const QJsonValue& entry : materials) {
        const QJsonObject material = entry.toObject();
        if (material.value(QStringLiteral("built_in")).toBool() != builtIn) {
          continue;
        }
        const QString id = text(material, "id");
        const QString stored = text(material, "name");
        const QString shown = shownMaterialName(id, stored);
        shared.materials.append({id, shown});
        shared.materialRows.append(ChoicePickerRow{
            id, builtIn ? QObject::tr("Built-in") : QObject::tr("This design"), shown, QString(), stored});
      }
    }
  } catch (const std::exception&) {
    // None but the default then.
  }
}

// A quarter of the root chord between ribs, to a round tenth of the unit.
QString spacingOf(const WingSource& source, const CommandContext& context) {
  if (source.rootChord <= 0.0) {
    return QString();
  }
  const double unit = context.unitMillimetres();
  const double quarter = source.rootChord / 4.0 / unit;
  return lengthText((quarter >= 1.0 ? qRound64(quarter * 10.0) / 10.0 : quarter) * unit, context);
}

// What View's Selected Panel starts with.
void showFirstPanel(const WingStructurePanel& panel, CommandState& state) {
  const auto& panels = panel.shared().source.panels;
  state.setChoice(kViewPanel, panels.isEmpty() ? QString() : panels.first().first);
}

// The panel follows the wing picked: its panels, its halves, the spacing.
void followSource(const WingStructurePanel& panel, CommandState& state, const CommandContext& context) {
  const Selection& picked = state.items(kSource);
  const QString uid = picked.isEmpty() ? QString() : picked.first().owner;
  if (uid == panel.shared().source.uid) {
    return;
  }
  readSource(panel.shared(), uid, context);
  if (uid.isEmpty()) {
    return;
  }
  readShownWing(panel, state, context);
  panel.setSpacing(state, spacingOf(panel.shared().source, context));
  state.setText(kGiven, QString()); // it was said of the other one
  // Panels of another wing mean nothing in this one.
  const auto of = [&panel](const QString& id) {
    for (const auto& each : panel.shared().source.panels) {
      if (each.first == id) {
        return true;
      }
    }
    return false;
  };
  for (int i = state.rows(kPanels) - 1; i >= 0; --i) {
    if (!of(state.row(kPanels, i).choice(kPanel))) {
      state.removeRow(kPanels, i);
    }
  }
  if (state.rows(kPanels) == 0) {
    state.setChoice(kPanelsUse, kAll);
  }
  showFirstPanel(panel, state);
}

// `component`: the wing's, empty for the root's.
WingStructurePaths pathsOf(const CommandContext& context, const QString& component) {
  WingStructurePaths paths;
  // Sections and openings are drawn beside the wing they are for: no link
  // carries a profile of another component into it.
  paths.refusesProfile = [&context, component](const SelectionItem& profile) {
    const QString home = componentOfFeature(profile.owner, context);
    return home.isEmpty() || home == (component.isEmpty() ? QStringLiteral("C0") : component)
               ? QString()
               : QObject::tr("Pick a profile of a sketch in the wing's own component.");
  };
  paths.store = [&context](const Selection& items, bool chain, Built& error, const QString& input) {
    return pathOf(items, chain, error, input, context);
  };
  // One that runs against its first curve has no field here.
  paths.load = [&context](const QJsonValue& path, bool* chain) {
    bool reversed = false;
    std::optional<Selection> items = pathItems(path, context, chain, &reversed);
    return reversed ? std::nullopt : items;
  };
  return paths;
}

// How many entries of each kind beside the ribs and the spars, for the log;
// empty without one.
QString partCounts(const CommandState& state) {
  QStringList counts;
  for (const auto& [list, what] : {std::pair{kEdges, QStringLiteral("edge stock")},
                                   std::pair{kSkins, QStringLiteral("skins")},
                                   std::pair{kLightening, QStringLiteral("lightening openings")},
                                   std::pair{kJoints, QStringLiteral("joints")},
                                   std::pair{kControls, QStringLiteral("control surfaces")}}) {
    if (state.rows(list) > 0) {
      counts << QStringLiteral("%1 %2").arg(state.rows(list)).arg(what);
    }
  }
  return counts.join(QStringLiteral(", "));
}

} // namespace

CommandDef wingStructureCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.wing_structure");
  def.name = QObject::tr("Wing Structure");
  def.icon = QStringLiteral("wing-structure");
  def.featureType = QStringLiteral("wing_structure");
  def.tooltip = QObject::tr("Ribs, spars, skins, joints and control surfaces that fit a wing");
  def.keywords = {QStringLiteral("rib"),          QStringLiteral("spar"),          QStringLiteral("airfoil"),
                  QStringLiteral("wing"),         QStringLiteral("balsa"),         QStringLiteral("aircraft"),
                  QStringLiteral("skin"),         QStringLiteral("sheeting"),      QStringLiteral("aileron"),
                  QStringLiteral("flap"),         QStringLiteral("joiner"),        QStringLiteral("hinge"),
                  QStringLiteral("leading edge"), QStringLiteral("trailing edge"), QStringLiteral("lightening")};

  const WingStructurePanel panel;
  def.editedRows = panel.rows();
  def.inputs = {
      selectionInput(kSource, QObject::tr("Source Wing"), SelectKind::Feature | SelectKind::Body | SelectKind::Face)
          .withAccepts([&context](const SelectionItem& item) { return !wingOf(item, context).isEmpty(); })
          .withConvert([&context](const SelectionItem& item) {
            return SelectionItem{SelectKind::Feature, wingOf(item, context), QString(), QString()};
          })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Pick a wing made with the Wing command.");
          })
          .withItemsText([](const Selection& items, const CommandState&, const CommandContext& model) {
            return items.isEmpty() ? QString() : model.featureName(items.first().owner);
          })
          // The ribs lie inside it: its highlight would cover them.
          .withDrawnPicks([](const SelectionItem&, const CommandState&) { return false; })
          .withOnChange(
              [panel](CommandState& state, const CommandContext& model) { followSource(panel, state, model); })
          .withTooltip(QObject::tr("A wing by its body, a face of it, or its item in the timeline")),
      checkInput(kShowWing, QObject::tr("Show Wing"))
          .withoutRepeat()
          .withoutMakeDefault()
          .withTooltip(QObject::tr("Whether OK leaves the wing's own body shown; hidden, it does not cover the ribs"))
          .withVisible([panel](const CommandState&) { return !panel.shared().wingBodies.empty(); }),
  };
  def.inputs += panel.inputs();

  def.offeredFor = [&context](const Selection& selection) {
    return selection.size() == 1 && !wingOf(selection.first(), context).isEmpty();
  };
  def.init = [panel](CommandState& state, const CommandContext& model) {
    readMaterials(panel.shared(), model);
    if (const QString only = state.items(kSource).isEmpty() ? onlyWing(model) : QString(); !only.isEmpty()) {
      state.setItems(kSource, {SelectionItem{SelectKind::Feature, only, QString(), QString()}});
    }
    panel.start(state);
    followSource(panel, state, model);
  };

  def.build = [panel](const CommandState& state, const CommandContext& model) {
    const Selection& picked = state.items(kSource);
    if (picked.isEmpty()) {
      return Built::asking(QObject::tr("Pick the wing."), kSource);
    }
    Built built = panel.build(state, pathsOf(model, panel.shared().source.component));
    if (built.error.isEmpty()) {
      built.def.insert(QStringLiteral("type"), QStringLiteral("wing_structure"));
      built.def.insert(QStringLiteral("source"), picked.first().owner);
    }
    return built;
  };

  def.load = [panel](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    readMaterials(panel.shared(), model);
    const QString source = text(feature, "source");
    readSource(panel.shared(), source, model);
    panel.setSpacing(state, spacingOf(panel.shared().source, model));
    state.setItems(kSource, {SelectionItem{SelectKind::Feature, source, QString(), QString()}});
    panel.load(feature, state, model, pathsOf(model, panel.shared().source.component));
    readShownWing(panel, state, model);
    showFirstPanel(panel, state);
  };
  // What `load` reads for the panel is the open panel's alone.
  def.loadForHover = false;
  def.canEdit = [&context](const QJsonObject& feature) {
    return WingStructurePanel::showable(feature, pathsOf(context, QString()));
  };
  def.editRefusal = [](const QJsonObject&) {
    return QObject::tr("The path of one of its spars cannot be shown in the panel.");
  };

  // The wing covers the ribs: hidden with the structure's own undo step
  // unless Show Wing is on; an edit changes it only when the box was.
  def.alsoOnOk = [](const CommandState& state, const CommandContext& model) {
    const Selection& picked = state.items(kSource);
    const bool show = state.checked(kShowWing);
    if (picked.isEmpty() || (!state.text(kFeature).isEmpty() && show == !state.text(kWingShown).isEmpty())) {
      return QJsonArray();
    }
    return WingStructurePanel::showWing(bodiesOf(model), picked.first().owner, show);
  };

  // The check, the ribs to choose from and the highlighted lines: of the
  // definition the preview is of, asked once for each. Without a preview the
  // answer only says which spar is wrong, where the model knows it.
  def.previewSettled = [panel](CommandState& state, const CommandContext& model, const QString& failure) {
    WingStructureShared& shared = panel.shared();
    const Selection& picked = state.items(kSource);
    Built built = panel.build(state, pathsOf(model, shared.source.component));
    if (picked.isEmpty() || built.asks) {
      // Nothing to check yet, or not any more.
      const bool told = !shared.infoOf.isEmpty() || !shared.infoError.isEmpty();
      shared.info = WingStructureInfo();
      shared.infoOf = QJsonObject();
      shared.infoFailure.clear();
      shared.infoError.clear();
      shared.infoAbout.clear();
      return told;
    }
    built.def.insert(QStringLiteral("type"), QStringLiteral("wing_structure"));
    built.def.insert(QStringLiteral("source"), picked.first().owner);
    if (built.error.isEmpty() && built.def == shared.infoOf && failure == shared.infoFailure) {
      return false;
    }
    shared.infoOf = built.def;
    shared.infoFailure = failure;
    QJsonObject answer;
    QString why = failure.isEmpty() ? built.error : failure;
    if (built.error.isEmpty()) {
      QJsonObject query{{QStringLiteral("query"), QStringLiteral("wing_structure_info")},
                        {QStringLiteral("def"), built.def}};
      if (const QString feature = state.text(kFeature); !feature.isEmpty()) {
        query.insert(QStringLiteral("uid"), feature);
      }
      try {
        answer = model.queryObject(query);
      } catch (const std::exception& e) {
        why = why.isEmpty() ? modelMessage(userText(QString::fromUtf8(e.what()))) : why;
      }
    }
    panel.tellInfo(state, answer, why);
    if (!shared.infoError.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Wing Structure not checked: %1")
                                .arg(logname::text(QString(shared.infoError)
                                                       .replace(QLatin1Char('\n'), QLatin1Char(' '))));
      return true;
    }
    if (state.choice(kViewRib).isEmpty() && !shared.info.ribs.empty()) {
      const WingStructureInfo::Rib& first = shared.info.ribs.front();
      state.setChoice(kViewRib, WingRibRef{first.key, first.of, first.between, first.share}.choice());
    }
    qDebug().noquote() << QStringLiteral("Wing Structure check: %1 ribs, %2 spars, %3 findings, %4 unresolved")
                              .arg(shared.info.ribs.size())
                              .arg(shared.info.spars.size())
                              .arg(shared.info.findings.size())
                              .arg(shared.info.unresolved.size());
    if (const QString parts = partCounts(state); !parts.isEmpty()) {
      std::size_t bodies = 0;
      for (const WingStructureInfo::Part& part : shared.info.parts) {
        bodies += part.members.size();
      }
      std::size_t openings = 0;
      for (const WingStructureInfo::Rib& rib : shared.info.ribs) {
        openings += rib.openings.size();
      }
      qDebug().noquote() << QStringLiteral("Wing Structure parts: %1; %2 bodies, %3 openings")
                                .arg(parts)
                                .arg(bodies)
                                .arg(openings);
    }
    return true;
  };
  def.previewLooks = [panel](const CommandState& state) { return panel.looks(state); };
  def.previewTone = WingStructurePanel::tone;
  def.viewLines = [panel](const CommandState& state, const CommandContext&) {
    std::vector<std::vector<gp_Pnt>> lines = panel.marked(state);
    if (!state.text(kMarked).isEmpty()) {
      qDebug().noquote()
          << QStringLiteral("Wing Structure highlighted %1: %2 lines").arg(state.text(kMarked)).arg(lines.size());
    }
    return lines;
  };
  def.modelChanged = [panel](CommandState&, const CommandContext& model) {
    readMaterials(panel.shared(), model); // one made in the Materials window
    readWingBodies(panel.shared(), model);
    panel.shared().infoOf = QJsonObject(); // asked again with the next preview
  };
  def.ended = [panel](bool) { panel.shared() = WingStructureShared(); };

  def.describe = [panel](const CommandState& state, const CommandContext&) {
    const QString parts = partCounts(state);
    return QStringLiteral("Added wing structure, %1 rib groups, %2 single ribs, %3 spars")
               .arg(state.rows(kRibs))
               .arg(state.rows(kOverrides))
               .arg(state.rows(kSpars)) +
           (parts.isEmpty() ? QString() : QStringLiteral(", ") + parts);
  };
  return def;
}

} // namespace mitcad::cmd

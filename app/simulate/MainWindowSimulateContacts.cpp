// SPDX-License-Identifier: MIT
// Contacts that open and slide and bolt preload in the Simulate workspace
// (mitcad#3278; app/COMMANDS.md "The Simulate workspace: contacts that open and
// slide, bolt preload"; core/model-api/src/reference/simulation.md "Simulation: sliding
// contacts, bolt preload"): the Contact panel (a
// contact's two sides or the body that touches itself, its type, its coefficient of friction and tolerance,
// the study's load steps) and the Bolt Preload panel (a bolt body, or a
// bolt connector between the faces under a head and a nut, preloaded by a
// force or a shortening). Each OK is one edit_simulation_study.
#include "../MainWindow.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "KeptInUnit.hpp"
#include "SelfContact.hpp"
#include "SimulationUnits.hpp"

#include <cmath>
#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QtLogging>

namespace mitcad {
namespace {

QString number(double value) { return QString::number(value, 'g', 12); }

// A value input's text typed and a finite number.
bool typed(const CommandState& state, const QString& id) {
  return !state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id));
}

// The faces a pick names, by their topological names.
QJsonArray facesOf(const Selection& items) {
  QJsonArray faces;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Face) {
      faces.append(item.name);
    }
  }
  return faces;
}

// Kept faces as picks on `body` (the names are the model's; the body only
// places the pick's highlight).
Selection faceItems(const QJsonArray& faces, const QString& body) {
  Selection items;
  for (const QJsonValue& name : faces) {
    items.append(SelectionItem{SelectKind::Face, body, name.toString(), QString()});
  }
  return items;
}

// The study's first body, where kept picks are placed.
QString firstBody(const QJsonObject& study) {
  const QJsonArray bodies = study.value(QStringLiteral("bodies")).toArray();
  return bodies.isEmpty() ? QString() : str(bodies.first().toObject(), "body");
}

// The first free name `stem<n>` of a study's list.
QString nextName(const QJsonObject& study, const QString& list, const QString& stem) {
  QStringList taken;
  for (const QJsonValue& value : study.value(list).toArray()) {
    taken << str(value.toObject(), "name");
  }
  for (int n = 1;; ++n) {
    const QString name = stem + QString::number(n);
    if (!taken.contains(name)) {
      return name;
    }
  }
}

// The study's list with `item` in place of the one named `replaced`
// (appended when none is).
QJsonArray replacedIn(const QJsonArray& list, const QString& replaced, const QJsonObject& item) {
  QJsonArray out;
  bool placed = false;
  for (const QJsonValue& value : list) {
    if (!replaced.isEmpty() && str(value.toObject(), "name") == replaced) {
      out.append(item);
      placed = true;
    } else {
      out.append(value);
    }
  }
  if (!placed) {
    out.append(item);
  }
  return out;
}

// A connector's material not given: steel (core/model/src/simulation/bolts.rs).
// Not a material id (ids have no leading colon).
const QString kBoltSteel = QStringLiteral(":steel");

const QString kBonded = QStringLiteral("bonded");
const QString kFriction = QStringLiteral("friction");

const QString kSides = QStringLiteral("sides");
const QString kTwoBodies = QStringLiteral("two_bodies");
const QString kItself = QStringLiteral("itself");
const QString kItsBody = QStringLiteral("itself_body");

// The study the Contact panel works on is a nonlinear one, in which a body
// can touch itself (mitcad#8099).
bool nonlinearContact(const CommandState& state) {
  return str(state.object(QStringLiteral("study")), "kind") == QStringLiteral("nonlinear");
}

bool selfContact(const CommandState& state) { return nonlinearContact(state) && state.choice(kSides) == kItself; }

bool twoBodyContact(const CommandState& state) { return !selfContact(state); }

// A body cannot be bonded to itself: such a contact starts frictionless.
void unbondItself(CommandState& state) {
  if (selfContact(state) && state.choice(QStringLiteral("type")) == kBonded) {
    state.setChoice(QStringLiteral("type"), QStringLiteral("frictionless"));
  }
}

// The whole bodies among the picks, by their uids.
QStringList bodiesOf(const Selection& items) {
  QStringList bodies;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Body && !bodies.contains(item.owner)) {
      bodies << item.owner;
    }
  }
  return bodies;
}

bool frictionContact(const CommandState& state) { return state.choice(QStringLiteral("type")) == kFriction; }

bool opensAndSlides(const CommandState& state) { return state.choice(QStringLiteral("type")) != kBonded; }

bool boltBody(const CommandState& state) { return state.choice(QStringLiteral("bolt")) == QStringLiteral("body"); }

bool forcePreload(const CommandState& state) {
  return state.choice(QStringLiteral("preload")) == QStringLiteral("force");
}

// The study the Contact panel works on is a thermal one, whose contacts
// conduct heat.
bool thermalContact(const CommandState& state) {
  return str(state.object(QStringLiteral("study")), "kind") == QStringLiteral("thermal");
}

// The contact types' and the bolts' choices, given in English to the
// panels, which translate them in the "Choice" context.
[[maybe_unused]] const char* const kContactChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Two bodies"),   QT_TRANSLATE_NOOP("Choice", "Body touching itself"),
    QT_TRANSLATE_NOOP("Choice", "Bonded"),       QT_TRANSLATE_NOOP("Choice", "Separating"),
    QT_TRANSLATE_NOOP("Choice", "Frictionless"), QT_TRANSLATE_NOOP("Choice", "Friction"),
    QT_TRANSLATE_NOOP("Choice", "Bolt body"),    QT_TRANSLATE_NOOP("Choice", "Connector"),
    QT_TRANSLATE_NOOP("Choice", "Force"),        QT_TRANSLATE_NOOP("Choice", "Shortening")};

} // namespace

void MainWindow::registerSimulateContactCommands() {
  m_registry->add(simulationContactCommand());
  m_registry->add(simulationBoltCommand());
  // Find Bolts (mitcad#3355): the study's library fasteners and bodies with
  // modeled threads through two of its bodies proposed as bolts.
  CommandDef find;
  find.id = QStringLiteral("simulate.find_bolts");
  find.name = tr("Find Bolts");
  find.icon = QStringLiteral("build-fasteners");
  find.tooltip = tr("Proposes bolts: library fasteners and modeled threads through two study bodies");
  find.kind = CommandDef::Kind::Action;
  find.mode = CommandDef::Mode::Model;
  find.keywords = {QStringLiteral("simulation"), QStringLiteral("bolt"), QStringLiteral("preload"),
                   QStringLiteral("fastener"), QStringLiteral("screw"), QStringLiteral("thread")};
  find.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  find.run = [this] { runSimulationAction(QStringLiteral("find_bolts"), simulationStudy()); };
  m_registry->add(find);
}

CommandDef MainWindow::simulationContactCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.contact");
  def.name = tr("Contact");
  def.icon = QStringLiteral("contact-set");
  def.tooltip = tr("Joins faces of two bodies, bonded or opening and sliding, or one body to itself");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("contact"), QStringLiteral("friction"),
                  QStringLiteral("separation"), QStringLiteral("gap"), QStringLiteral("nonlinear"),
                  QStringLiteral("self-contact"), QStringLiteral("self contact")};
  def.editedKind = QStringLiteral("simulation contact");
  def.inputs = {
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: Contact and a number")),
      // A body of a nonlinear study can touch itself (mitcad#8099).
      choiceInput(kSides, tr("Sides"),
                  {{kTwoBodies, QStringLiteral("Two bodies")}, {kItself, QStringLiteral("Body touching itself")}},
                  kTwoBodies)
          .withOnChange([](CommandState& state, const CommandContext&) { unbondItself(state); })
          .withTooltip(tr("Faces of two bodies, or one body that bends until its own faces meet"))
          .withVisible(nonlinearContact),
      selectionInput(QStringLiteral("side1"), tr("First Side"), SelectKind::Face, 1, 0)
          .withTooltip(tr("Faces of one body"))
          .withVisible(twoBodyContact),
      selectionInput(QStringLiteral("side2"), tr("Second Side"), SelectKind::Face, 1, 0)
          .withTooltip(tr("The faces of another body they touch or face"))
          .withVisible(twoBodyContact),
      // After the sides: faces selected before the command go to the first
      // input that takes them, shown or not.
      selectionInput(kItsBody, tr("Body"), SelectKind::Body | SelectKind::Face, 1, 0)
          .withTooltip(tr("The body that touches itself with all its outer faces, or only those of them that can meet"))
          .withVisible(selfContact),
      choiceInput(QStringLiteral("type"), tr("Type"),
                  {{kBonded, QStringLiteral("Bonded")},
                   {QStringLiteral("separating"), QStringLiteral("Separating")},
                   {QStringLiteral("frictionless"), QStringLiteral("Frictionless")},
                   {kFriction, QStringLiteral("Friction")}},
                  kBonded)
          .withChoices([](const CommandState& state) {
            QVector<QPair<QString, QString>> types{{QStringLiteral("separating"), QStringLiteral("Separating")},
                                                   {QStringLiteral("frictionless"), QStringLiteral("Frictionless")},
                                                   {kFriction, QStringLiteral("Friction")}};
            if (!selfContact(state)) {
              types.prepend(qMakePair(kBonded, QStringLiteral("Bonded")));
            }
            return types;
          })
          .withTooltip(tr("How the faces join: glued, or opening and sliding freely or with friction")),
      valueInput(QStringLiteral("friction"), tr("Coefficient of Friction"), ValueKind::Unitless,
                 QStringLiteral("0.2"))
          .withTooltip(tr("The friction force over the contact pressure"))
          .withVisible(frictionContact),
      valueInput(QStringLiteral("tolerance"), tr("Tolerance"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("The study's"); })
          .withTooltip(tr("How far apart the faces may be and still touch; empty: the study's")),
      // How well the faces conduct heat to each other (mitcad#6149).
      valueInput(QStringLiteral("conductance"), tr("Conductance (W/(m²·K))"), ValueKind::Unitless, QString())
          .withLabel([this](const CommandState&) {
            return tr("%1 (%2)").arg(tr("Conductance"), simulate::unitsFor(lengthUnit()).convection.name);
          })
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); },
                                     &simulate::Units::convection))
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Perfect contact"); })
          .withTooltip(tr("How well heat crosses between the faces; empty: a perfect contact, one temperature "
                          "on both sides"))
          .withVisible(thermalContact),
      valueInput(QStringLiteral("load_steps"), tr("Load Steps"), ValueKind::Unitless, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Automatic"); })
          .withTooltip(tr("The study's load steps for contacts that open and for bolts; empty: 1, or 4 "
                          "with friction"))
          .withVisible(opensAndSlides),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  // The study's load steps (its solver's), shown for a new contact and an
  // edited one alike.
  const auto showSteps = [](CommandState& state, const QJsonObject& study) {
    state.setObject(QStringLiteral("study"), study);
    const QJsonObject solver = study.value(QStringLiteral("solver")).toObject();
    if (solver.contains(QStringLiteral("load_steps"))) {
      state.setText(QStringLiteral("load_steps"),
                    QString::number(solver.value(QStringLiteral("load_steps")).toInteger()));
    }
  };
  def.init = [this, showSteps](CommandState& state, const CommandContext&) {
    if (!state.object(QStringLiteral("edited")).isEmpty()) {
      return;
    }
    const QJsonObject study = m_snapshot.simulationStudy(simulationStudy());
    showSteps(state, study);
    if (!nonlinearContact(state)) {
      return;
    }
    // The one body of a study can only touch itself, and a body selected
    // before the command does: with faces selected, there.
    Selection own = state.items(kItsBody);
    if (study.value(QStringLiteral("bodies")).toArray().size() < 2) {
      if (own.isEmpty()) {
        own = state.items(QStringLiteral("side1"));
        state.setItems(QStringLiteral("side1"), Selection());
      }
      if (own.isEmpty()) {
        own.append(SelectionItem{SelectKind::Body, firstBody(study), QString(), QString()});
      }
      state.setItems(kItsBody, own);
    }
    if (!own.isEmpty()) {
      state.setChoice(kSides, kItself);
    }
    unbondItself(state);
  };
  def.load = [this, showSteps](const QJsonObject& item, CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("edited"), item);
    const QJsonObject study = m_snapshot.simulationStudy(str(item, "study"));
    showSteps(state, study);
    state.setText(QStringLiteral("name"), str(item, "name"));
    const QJsonArray sides = item.value(QStringLiteral("sides")).toArray();
    const QString body = firstBody(study);
    const QString own = str(item, "itself");
    if (nonlinearContact(state) && simulate::touchesItself(item)) {
      state.setChoice(kSides, kItself);
      Selection whole;
      whole.append(SelectionItem{SelectKind::Body, own, QString(), QString()});
      state.setItems(kItsBody, own.isEmpty() ? faceItems(sides.at(0).toArray(), body) : whole);
    } else {
      state.setItems(QStringLiteral("side1"), faceItems(sides.at(0).toArray(), body));
      state.setItems(QStringLiteral("side2"), faceItems(sides.at(1).toArray(), body));
    }
    const QString type = str(item, "type");
    state.setChoice(QStringLiteral("type"), type.isEmpty() ? kBonded : type);
    if (item.contains(QStringLiteral("friction"))) {
      state.setText(QStringLiteral("friction"), number(item.value(QStringLiteral("friction")).toDouble()));
    }
    if (item.contains(QStringLiteral("tolerance"))) {
      state.setText(QStringLiteral("tolerance"),
                    number(item.value(QStringLiteral("tolerance")).toDouble()) + QStringLiteral(" mm"));
    }
    if (item.contains(QStringLiteral("conductance"))) {
      state.setText(QStringLiteral("conductance"),
                    number(simulate::toShown(item.value(QStringLiteral("conductance")).toDouble(),
                                             simulate::unitsFor(lengthUnit()).convection)));
    }
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (selfContact(state)) {
      const Selection picked = state.items(kItsBody);
      const qsizetype bodies = bodiesOf(picked).size();
      if (bodies > 1) {
        return Built::failure(MainWindow::tr("Pick one body. Each body that touches itself takes a contact of its own."),
                              kItsBody);
      }
      if (bodies == 1 && !facesOf(picked).isEmpty()) {
        return Built::failure(MainWindow::tr("Pick the whole body or some of its faces, not both."), kItsBody);
      }
    }
    if (frictionContact(state) && !(typed(state, QStringLiteral("friction")) &&
                                    state.value(QStringLiteral("friction")) >= 0.0)) {
      return Built::failure(MainWindow::tr("Give the coefficient of friction, 0 or more."),
                            QStringLiteral("friction"));
    }
    if (typed(state, QStringLiteral("load_steps")) &&
        !(state.value(QStringLiteral("load_steps")) >= 1.0 && state.value(QStringLiteral("load_steps")) <= 1000.0)) {
      return Built::failure(MainWindow::tr("Give from 1 to 1000 load steps."), QStringLiteral("load_steps"));
    }
    if (thermalContact(state) && typed(state, QStringLiteral("conductance")) &&
        !(state.value(QStringLiteral("conductance")) > 0.0)) {
      return Built::failure(MainWindow::tr("Give a conductance above 0, or leave it empty for a perfect contact."),
                            QStringLiteral("conductance"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    QJsonObject contact = state.object(QStringLiteral("edited"));
    const QString study = contact.isEmpty() ? simulationStudy() : str(contact, "study");
    const QJsonObject current = m_snapshot.simulationStudy(study);
    if (current.isEmpty()) {
      showHint(tr("Add a study first: New Study in the Simulate workspace."));
      return false;
    }
    const QString replaced = str(contact, "name");
    contact.remove(QStringLiteral("study"));
    contact.remove(QStringLiteral("body"));
    QString name = state.text(QStringLiteral("name")).trimmed();
    if (name.isEmpty()) {
      name = replaced.isEmpty() ? nextName(current, QStringLiteral("contacts"), QStringLiteral("Contact")) : replaced;
    }
    // A body touching itself: the whole body by its name, so that the faces
    // it has when the study is solved count, or the same faces on both sides.
    const bool self = selfContact(state);
    const Selection own = self ? state.items(kItsBody) : Selection();
    const QString ownBody = bodiesOf(own).value(0);
    const QJsonArray sides = self ? QJsonArray{facesOf(own), facesOf(own)}
                                  : QJsonArray{facesOf(state.items(QStringLiteral("side1"))),
                                               facesOf(state.items(QStringLiteral("side2")))};
    contact.remove(QStringLiteral("itself"));
    if (!ownBody.isEmpty()) {
      contact.insert(QStringLiteral("itself"), ownBody);
    }
    // Faces changed by hand: no longer the detection's row.
    if (contact.value(QStringLiteral("sides")).toArray() != sides) {
      contact.remove(QStringLiteral("automatic"));
    }
    contact.insert(QStringLiteral("name"), name);
    contact.insert(QStringLiteral("type"), state.choice(QStringLiteral("type")));
    contact.insert(QStringLiteral("sides"), sides);
    if (frictionContact(state)) {
      contact.insert(QStringLiteral("friction"), state.value(QStringLiteral("friction")));
    }
    if (typed(state, QStringLiteral("tolerance"))) {
      contact.insert(QStringLiteral("tolerance"), state.value(QStringLiteral("tolerance")));
    } else {
      contact.remove(QStringLiteral("tolerance"));
    }
    if (thermalContact(state) && typed(state, QStringLiteral("conductance"))) {
      contact.insert(QStringLiteral("conductance"),
                     simulate::toModel(state.value(QStringLiteral("conductance")),
                                       simulate::unitsFor(lengthUnit()).convection));
    } else {
      contact.remove(QStringLiteral("conductance"));
    }
    QJsonObject solver = current.value(QStringLiteral("solver")).toObject();
    if (typed(state, QStringLiteral("load_steps"))) {
      solver.insert(QStringLiteral("load_steps"),
                    static_cast<qint64>(std::llround(state.value(QStringLiteral("load_steps")))));
    } else {
      solver.remove(QStringLiteral("load_steps"));
    }
    const QJsonObject command{
        {QStringLiteral("cmd"), QStringLiteral("edit_simulation_study")},
        {QStringLiteral("name"), study},
        {QStringLiteral("contacts"),
         replacedIn(current.value(QStringLiteral("contacts")).toArray(), replaced, contact)},
        {QStringLiteral("solver"), solver}};
    if (!runModelCommand(command)) {
      qInfo().noquote() << QStringLiteral("Simulation contact refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    setSimulationStudy(study);
    qInfo().noquote() << QStringLiteral("Simulation contact %1 in %2: %3 %4%5")
                             .arg(replaced.isEmpty() ? QStringLiteral("added") : QStringLiteral("edited"), study,
                                  name, state.choice(QStringLiteral("type")), self ? QStringLiteral(" self") : QString());
    if (contact.contains(QStringLiteral("conductance"))) {
      qInfo().noquote() << QStringLiteral("Simulation contact %1 conductance: %2")
                               .arg(name, number(contact.value(QStringLiteral("conductance")).toDouble()));
    }
    return true;
  };
  return def;
}

CommandDef MainWindow::simulationBoltCommand() {
  CommandDef def;
  def.id = QStringLiteral("simulate.bolt");
  def.name = tr("Bolt Preload");
  def.icon = QStringLiteral("build-fasteners");
  def.tooltip = tr("Preloads a bolt body, or a bolt between two holes' faces, before the loads");
  def.keywords = {QStringLiteral("simulation"), QStringLiteral("bolt"), QStringLiteral("preload"),
                  QStringLiteral("pretension"), QStringLiteral("screw"), QStringLiteral("fastener")};
  def.editedKind = QStringLiteral("simulation bolt");
  // A force's label with the design's unit (N or lbf, mitcad#3283).
  const auto forceLabel = [this](const CommandState&) {
    return tr("%1 (%2)").arg(tr("Force"), simulate::unitsFor(lengthUnit()).force.name);
  };
  def.inputs = {
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: Bolt and a number")),
      choiceInput(QStringLiteral("bolt"), tr("Bolt"),
                  {{QStringLiteral("body"), QStringLiteral("Bolt body")},
                   {QStringLiteral("connector"), QStringLiteral("Connector")}},
                  QStringLiteral("body"))
          .withTooltip(tr("A modeled bolt of the study, or a bolt between two holes without one")),
      selectionInput(QStringLiteral("body"), tr("Bolt Body"), SelectKind::Body, 0, 1)
          .withTooltip(tr("The bolt: its pretension section is placed across the middle of its shank"))
          .withVisible(boltBody),
      selectionInput(QStringLiteral("head"), tr("Head Faces"), SelectKind::Face, 0, 0)
          .withTooltip(tr("The hole's wall at the bolt's head, or a face no larger than the head"))
          .withVisible([](const CommandState& state) { return !boltBody(state); }),
      selectionInput(QStringLiteral("nut"), tr("Nut Faces"), SelectKind::Face, 0, 0)
          .withTooltip(tr("The hole's wall at the nut, or a face no larger than the nut"))
          .withVisible([](const CommandState& state) { return !boltBody(state); }),
      valueInput(QStringLiteral("diameter"), tr("Diameter"), ValueKind::Length, QStringLiteral("8 mm"))
          .withTooltip(tr("The bolt's stressed diameter"))
          .withVisible([](const CommandState& state) { return !boltBody(state); }),
      choiceInput(QStringLiteral("material"), tr("Material"), {}, kBoltSteel)
          .withChoices([](const CommandState& state) {
            QVector<QPair<QString, QString>> choices{
                {kBoltSteel, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Bolt steel"))}};
            const QJsonObject data = state.object(QStringLiteral("simulation"));
            for (const QJsonValue& value : data.value(QStringLiteral("materials")).toArray()) {
              const QJsonObject material = value.toObject();
              choices.append(qMakePair(str(material, "id"), str(material, "name")));
            }
            return choices;
          })
          .withTooltip(tr("What the bolt is made of, whatever the parts are; bolt steel: 210\u00a0000\u00a0MPa"))
          .withVisible([](const CommandState& state) { return !boltBody(state); }),
      choiceInput(QStringLiteral("preload"), tr("Preload"),
                  {{QStringLiteral("force"), QStringLiteral("Force")},
                   {QStringLiteral("shortening"), QStringLiteral("Shortening")}},
                  QStringLiteral("force"))
          .withTooltip(tr("The bolt's tension, or how much it is shortened")),
      valueInput(QStringLiteral("force"), tr("Force (N)"), ValueKind::Unitless, QStringLiteral("10000"))
          .withLabel(forceLabel)
          .withDefaultInUnit(simulate::startsIn(&simulate::Units::force))
          .withKept(simulate::keptIn([this] { return simulate::unitsFor(lengthUnit()); }, &simulate::Units::force))
          .withTooltip(tr("The bolt's tension after the preload"))
          .withVisible(forcePreload),
      valueInput(QStringLiteral("shortening"), tr("Shortening"), ValueKind::Length, QStringLiteral("0.05 mm"))
          .withTooltip(tr("How much the bolt is shortened"))
          .withVisible([](const CommandState& state) { return !forcePreload(state); }),
  };
  def.enabled = [this] { return !m_snapshot.simulationStudies.isEmpty(); };
  // The design's materials, for a connector's.
  const auto readMaterials = [this](CommandState& state) {
    QJsonArray materials;
    try {
      materials = query({{QStringLiteral("query"), QStringLiteral("materials")}}).toArray();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Simulation materials not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    state.setObject(QStringLiteral("simulation"), QJsonObject{{QStringLiteral("materials"), materials}});
  };
  def.init = [readMaterials](CommandState& state, const CommandContext&) {
    readMaterials(state);
    if (state.choice(QStringLiteral("material")).isEmpty()) {
      state.setChoice(QStringLiteral("material"), kBoltSteel);
    }
  };
  def.load = [this, readMaterials](const QJsonObject& item, CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("edited"), item);
    readMaterials(state);
    const QString material = str(item, "material");
    state.setChoice(QStringLiteral("material"), material.isEmpty() ? kBoltSteel : material);
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    state.setText(QStringLiteral("name"), str(item, "name"));
    const QString bolt = str(item, "bolt");
    state.setChoice(QStringLiteral("bolt"), bolt.isEmpty() ? QStringLiteral("body") : bolt);
    if (bolt == QStringLiteral("connector")) {
      const QJsonArray ends = item.value(QStringLiteral("ends")).toArray();
      const QString body = firstBody(m_snapshot.simulationStudy(str(item, "study")));
      state.setItems(QStringLiteral("head"), faceItems(ends.at(0).toArray(), body));
      state.setItems(QStringLiteral("nut"), faceItems(ends.at(1).toArray(), body));
      state.setText(QStringLiteral("diameter"),
                    number(item.value(QStringLiteral("diameter")).toDouble()) + QStringLiteral(" mm"));
    } else {
      // In the placement it is on (mitcad#3896).
      Selection body;
      body.append(SelectionItem{SelectKind::Body, str(item, "body"), QString(), QString(), str(item, "occurrence")});
      state.setItems(QStringLiteral("body"), body);
    }
    const QString preload = str(item, "preload");
    state.setChoice(QStringLiteral("preload"), preload.isEmpty() ? QStringLiteral("force") : preload);
    if (preload == QStringLiteral("shortening")) {
      state.setText(QStringLiteral("shortening"),
                    number(item.value(QStringLiteral("shortening")).toDouble()) + QStringLiteral(" mm"));
    } else {
      state.setText(QStringLiteral("force"),
                    number(simulate::toShown(item.value(QStringLiteral("force")).toDouble(), units.force)));
    }
  };
  def.build = [](const CommandState& state, const CommandContext&) -> Built {
    if (boltBody(state) && state.items(QStringLiteral("body")).isEmpty()) {
      return Built::failure(MainWindow::tr("Pick the bolt body."), QStringLiteral("body"));
    }
    if (!boltBody(state) &&
        (facesOf(state.items(QStringLiteral("head"))).isEmpty() || facesOf(state.items(QStringLiteral("nut"))).isEmpty())) {
      return Built::failure(MainWindow::tr("Pick the faces under the head and under the nut."),
                            QStringLiteral("head"));
    }
    if (!boltBody(state) && !(state.value(QStringLiteral("diameter")) > 0.0)) {
      return Built::failure(MainWindow::tr("Give the bolt's diameter."), QStringLiteral("diameter"));
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) {
    const simulate::Units units = simulate::unitsFor(lengthUnit());
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    const QString study = edited.isEmpty() ? simulationStudy() : str(edited, "study");
    const QJsonObject current = m_snapshot.simulationStudy(study);
    if (current.isEmpty()) {
      showHint(tr("Add a study first: New Study in the Simulate workspace."));
      return false;
    }
    const QString replaced = str(edited, "name");
    QString name = state.text(QStringLiteral("name")).trimmed();
    if (name.isEmpty()) {
      name = replaced.isEmpty() ? nextName(current, QStringLiteral("bolts"), QStringLiteral("Bolt")) : replaced;
    }
    QJsonObject bolt{{QStringLiteral("name"), name}, {QStringLiteral("bolt"), state.choice(QStringLiteral("bolt"))}};
    if (boltBody(state)) {
      const SelectionItem picked = state.items(QStringLiteral("body")).first();
      const QString body = picked.owner;
      bolt.insert(QStringLiteral("body"), body);
      // A bolt kept without a placement (a study of every visible body gives
      // none) is loaded in the one the view shows its body in, which the
      // session fills in: the same body still, kept as it was.
      const QString kept = str(edited, "occurrence");
      const bool same = !edited.isEmpty() && str(edited, "body") == body &&
                        (picked.occurrence == kept || (kept.isEmpty() && picked.occurrence == bodyOccurrence(body)));
      // The placement it was picked in, for a component placed more than
      // once (mitcad#3896).
      const QString occurrence = same ? kept : picked.occurrence;
      if (!occurrence.isEmpty()) {
        bolt.insert(QStringLiteral("occurrence"), occurrence);
      }
      // A section given by the commands stays while the body does.
      if (same && edited.contains(QStringLiteral("section"))) {
        bolt.insert(QStringLiteral("section"), edited.value(QStringLiteral("section")));
      }
      // A bolt Find Bolts found (mitcad#3355) stays one, with its size,
      // while its body does.
      if (same && edited.value(QStringLiteral("automatic")).toBool()) {
        bolt.insert(QStringLiteral("automatic"), true);
        if (edited.contains(QStringLiteral("nominal"))) {
          bolt.insert(QStringLiteral("nominal"), edited.value(QStringLiteral("nominal")));
        }
      }
    } else {
      bolt.insert(QStringLiteral("ends"), QJsonArray{facesOf(state.items(QStringLiteral("head"))),
                                                     facesOf(state.items(QStringLiteral("nut")))});
      // Lengths are evaluated in mm already.
      bolt.insert(QStringLiteral("diameter"), state.value(QStringLiteral("diameter")));
      const QString material = state.choice(QStringLiteral("material"));
      if (!material.isEmpty() && material != kBoltSteel) {
        bolt.insert(QStringLiteral("material"), material);
      }
    }
    if (forcePreload(state)) {
      bolt.insert(QStringLiteral("preload"), QStringLiteral("force"));
      bolt.insert(QStringLiteral("force"), simulate::toModel(state.value(QStringLiteral("force")), units.force));
    } else {
      bolt.insert(QStringLiteral("preload"), QStringLiteral("shortening"));
      bolt.insert(QStringLiteral("shortening"), state.value(QStringLiteral("shortening")));
    }
    if (edited.value(QStringLiteral("suppressed")).toBool()) {
      bolt.insert(QStringLiteral("suppressed"), true);
    }
    if (!putSimulationItem(study, QStringLiteral("bolts"), replaced.isEmpty() ? name : replaced, bolt)) {
      qInfo().noquote() << QStringLiteral("Simulation bolt refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    setSimulationStudy(study);
    qInfo().noquote() << QStringLiteral("Simulation bolt %1 in %2: %3 %4 %5")
                             .arg(replaced.isEmpty() ? QStringLiteral("added") : QStringLiteral("edited"), study, name,
                                  state.choice(QStringLiteral("bolt")), state.choice(QStringLiteral("preload")));
    if (bolt.contains(QStringLiteral("material"))) {
      qInfo().noquote() << QStringLiteral("Simulation bolt %1 material: %2").arg(name, str(bolt, "material"));
    }
    return true;
  };
  return def;
}

} // namespace mitcad

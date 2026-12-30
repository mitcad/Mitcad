// SPDX-License-Identifier: MIT
#pragma once

// What a Wing Structure has beside its ribs and spars, as its panel shows it
// (mitcad#7785; docs/wings.md, "The Wing Structure definition";
// app/command-notes/wing-structure-parts.md): edge stock, skins, lightening
// openings, joints and control surfaces. Each is a list of its own whose
// entries are edited one at a time, as the ribs and spars are
// (WingStructureInputs.hpp, which puts them all into one panel). The inputs
// are in WingStructureParts.cpp, the definition in
// WingStructurePartsDefinition.cpp.

#include <memory>
#include <vector>

#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/Command.hpp"
#include "../framework/EditedRows.hpp"
#include "WingStructureKeys.hpp"

namespace mitcad::cmd {

struct WingStructurePaths;
struct WingStructureShared;

class WingStructureParts {
public:
  using Rows = std::shared_ptr<const EditedRows>;

  WingStructureParts() = default;
  // `ribs`, `spars`: the panel's lists that these refer to.
  WingStructureParts(std::shared_ptr<WingStructureShared> shared, Rows ribs, Rows spars);

  // The lists' ids in the panel's order.
  static const QStringList& lists();
  // The key of an entry's id in a list ("edge_id"); empty for a list that is
  // none of these.
  static QString idKey(const QString& list);
  // The list an id is of ("e1": edges); empty for another's.
  static QString listOf(const QString& id);
  // An entry's name in words: its own, else what the model calls it; its
  // mark in the table and the view, "E1"; and both, "E1 (Leading Edge)".
  static QString name(const QString& list, const CommandState& row);
  static QString mark(const QString& list, const CommandState& row);
  static QString marked(const QString& list, const CommandState& row);

  std::vector<Rows> rows() const { return m_rows; }
  Rows rows(const QString& list) const; // null for another list

  // The table of a list, the line and the buttons under it with their
  // tooltip, and the inputs of the entry shown.
  InputDef table(const QString& list) const;
  InputNote note(const QString& list, const CommandState& state) const;
  static QString noteTooltip(const QString& list);
  QVector<InputDef> inputs(const QString& list) const;
  // A single rib's own limits of its openings: a list in its row.
  InputDef ownOpenings() const;

  void add(const QString& list, CommandState& state) const;
  void duplicate(const QString& list, CommandState& state) const;
  void remove(const QString& list, CommandState& state) const;
  // A rib group is gone: the openings are not for it any more.
  void groupRemoved(const QString& group, CommandState& state) const;

  // Whether an entry makes a body (lightening openings make none).
  bool makesBody(const CommandState& state) const;
  // The lists into `def`; false with the error in `result` when an entry
  // still needs something. `spars`: the ids of the structure's spars.
  bool build(const CommandState& state, const WingStructurePaths& paths, const QSet<QString>& spars, QJsonObject& def,
             Built& result) const;
  void load(const QJsonObject& feature, CommandState& state, const CommandContext& context) const;
  // The same for a single rib's own openings, `state` the rib's row.
  bool buildOwnOpenings(const CommandState& state, QJsonObject& own, Built& result) const;
  static void loadOwnOpenings(const QJsonObject& own, CommandState& state, const QString& owner,
                              const CommandContext& context);

private:
  QVector<InputDef> edgeInputs() const;
  QVector<InputDef> skinInputs() const;
  QVector<InputDef> lightInputs() const;
  QVector<InputDef> jointInputs() const;
  QVector<InputDef> controlInputs() const;

  std::shared_ptr<WingStructureShared> m_shared;
  Rows m_ribs;
  Rows m_spars;
  std::vector<Rows> m_rows; // as lists()
};

} // namespace mitcad::cmd

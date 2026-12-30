// SPDX-License-Identifier: MIT
#pragma once

// Wing Structure's panel without its command (mitcad#7196; docs/wings.md,
// "The Wing Structure definition"; app/command-notes/wing-structure.md): the
// inputs, the rows edited one at a time (rib groups, single ribs, spars),
// the definition made from them and loaded back, the answer of the query
// `wing_structure_info`, and what the choice View shows of a preview. The
// command (WingStructureCommand.cpp) adds the wing's pick and the queries.
// The lists of edge stock, skins, lightening openings, joints and control
// surfaces are WingStructureParts.hpp's (mitcad#7785).
// Everything here works on a CommandState, so that app/tests/
// wing_structure_inputs.cpp and wing_structure_parts.cpp check it without a
// model.

#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPair>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../framework/Command.hpp"
#include "../framework/EditedRows.hpp"
#include "WingStructureKeys.hpp"
#include "WingStructureParts.hpp"

namespace mitcad::cmd {

// What the panel knows of the wing it is made in.
struct WingSource {
  QString uid;
  QString component; // empty: the root's
  QVector<QPair<QString, QString>> panels; // id and name, from the root
  bool bothHalves = false;
  double rootChord = 0.0; // mm; 0 when it is not known
  bool isEmpty() const { return uid.isEmpty(); }
  QString panelName(const QString& id) const; // in words also for a panel that is gone
};
// From the wing's `feature` query with its uid.
WingSource readWingSource(const QJsonObject& feature, const CommandContext& context);

// A rib as a definition names it (docs/wings.md, "Overrides"): its key and,
// of one inside a stretch, where it was in it.
struct WingRibRef {
  QString key;           // r1:p1.3; without the group in `exclude`
  int of = 0;            // the intervals of its stretch; 0: not said
  QStringList between{}; // the stretch's two ends, "root" and "p1"; empty: not said
  double share = 0.0;    // the rib's place between them

  // From a key alone, or from an object with `rib` and the rest.
  static WingRibRef read(const QJsonValue& from);
  // Into an override, or as one that is left out: the key alone when there
  // is no more.
  void write(QJsonObject& into) const;
  QJsonValue excluded() const;
  // As the value of a choice: "r1:p1.3|6|root|p1|0.5", "r1:root".
  QString choice() const;
  static WingRibRef fromChoice(const QString& value);
};

// The answer of the query `wing_structure_info` (docs/wings.md, "What the
// panel asks"); points in the coordinates of the feature's component.
struct WingStructureInfo {
  struct Rib {
    QString key;   // r1:p1.3
    QString name;  // its body's, "Rib 4"
    QString panel; // the section it lies in; empty at the root and the tip
    qint64 body = -1;
    // Of one inside a stretch, as WingRibRef has them.
    int of = 0;
    QStringList between;
    double share = 0.0;
    std::vector<gp_Pnt> outline;
    // Its lightening openings: the id of the definition's (l1) and the line.
    std::vector<std::pair<QString, std::vector<gp_Pnt>>> openings;
  };
  struct Spar {
    QString id;
    QString name;
    QVector<qint64> bodies; // its members'
    QVector<bool> mirrored; // whether each is on the mirrored half
    std::vector<std::vector<gp_Pnt>> axes; // each member's, the first half's first
  };
  // Edge stock, a skin, a joint or a control surface (mitcad#7785).
  struct Part {
    QString id; // e1, k1, j1, c1
    struct Member {
      qint64 body = -1;
      bool mirrored = false;
      // What is highlighted of it: the lines round its ends, a joiner's or a
      // pin's axis, a control surface's outline and hinge line.
      std::vector<std::vector<gp_Pnt>> lines;
      std::optional<gp_Pnt> at; // where its mark is
    };
    std::vector<Member> members;
  };
  struct Finding {
    QString kind;
    QString message; // as the model says it
    QString rib;
    QStringList spars;
    QStringList parts; // the ids of joints and other parts it is about
    QJsonArray places;
  };
  struct Unresolved {
    QString rib;           // as the definition names it
    bool excluded = false; // one that is left out, no single rib's values
    QStringList choices;
  };
  std::vector<Rib> ribs;
  std::vector<Spar> spars;
  std::vector<Part> parts;
  std::vector<Finding> findings;
  std::vector<Unresolved> unresolved;
  // The members a finding other than an override's is about, by number.
  QSet<qint64> found;

  // The key of the rib that a definition means now, as the model finds it:
  // its own while the stretch has the same ends and as many intervals, else
  // the one at the same share between the same ends (3 of 6 is 4 of 8). None
  // when there is no such rib, or no rib of the stretch is known.
  std::optional<QString> keyNow(const WingRibRef& meant) const;
  // That rib; null when there is none, also when it is left out.
  const Rib* rib(const WingRibRef& meant) const;
};
WingStructureInfo readWingStructureInfo(const QJsonObject& answer);

// What a structure's body is, by the number in its uid (docs/wings.md,
// "Body numbers"); none for a uid without one.
struct WingStructureBody {
  enum class Kind { Joined, Rib, Spar, Edge, Skin, Joint, Control };
  Kind kind = Kind::Joined;
  bool mirrored = false;
  int group = 0; // of a rib
  int spar = 0;
  int part = 0;  // of the others: the number of its id
  int panel = 0; // 0: a rib of no section by its number, a spar of one body, a joint's
  int place = 0; // of a rib in its section
  static std::optional<WingStructureBody> of(qint64 number);
};
std::optional<qint64> wingStructureBodyNumber(const QString& uid);

// What the panel's inputs read beside the state, shared by them all.
struct WingStructureShared {
  WingSource source;
  // Values and names for the choices of a material, None first.
  QVector<QPair<QString, QString>> materials;
  QVector<ChoicePickerRow> materialRows;
  WingStructureInfo info;
  QJsonObject infoOf;  // the definition `info` is of
  QString infoFailure; // what the preview of it said, empty for a good one
  QString infoError;   // why nothing was checked, in words
  QString infoAbout;   // the id of the spar or the part that is about, if one
  // The wing's own bodies, drawn as View says also while they are hidden.
  std::vector<std::pair<QString, std::shared_ptr<geometry::Shape>>> wingBodies;
  // Where the view shows the feature's component: the occurrence and its
  // placement in the design.
  QString occurrence;
  gp_Trsf world;
  QString spacing; // a new rib group's, a quarter of the root chord; empty: the input's
};

// A spar's own path to its definition and back, for the command's picks
// (CommandSupport's pathOf and pathItems).
struct WingStructurePaths {
  // The reference; null with the error filled in when they are no path.
  std::function<QJsonValue(const Selection& items, bool chain, Built& error, const QString& input)> store;
  // The picks; none when the panel cannot show them.
  std::function<std::optional<Selection>(const QJsonValue& path, bool* chain)> load;
  // Why a picked sketch profile cannot be a section or an opening, in words;
  // empty when it can. Unset: any can.
  std::function<QString(const SelectionItem& profile)> refusesProfile{};
};

// What a row is called: its name, else what the model calls it.
QString ribGroupName(const CommandState& row);
QString sparName(const CommandState& row);
// Its mark in the table and the view, by the number of its id, which stays
// when others come and go: "R2", "S3"; and both, "R2 (Main)", in a message.
QString ribGroupMark(const CommandState& row);
QString sparMark(const CommandState& row);
QString markedRibGroup(const CommandState& row);
QString markedSpar(const CommandState& row);
// The sizes of a spar's section as the definition names them, "diameter".
QStringList sparSizes(const QString& type);
// A cap or a web: it lies against the wing's surfaces, with no height, no
// rotation and no path of its own.
bool sparOnSurface(const QString& type);
// A spar's or a joiner's section in a table, short: the fields below have its
// full name.
QString sparSectionText(const QString& type);

class WingStructurePanel {
public:
  WingStructurePanel();

  WingStructureShared& shared() const { return *m_shared; }
  // Rib groups, single ribs, spars, then the lists of parts() in their order.
  std::vector<std::shared_ptr<const EditedRows>> rows() const;
  const WingStructureParts& parts() const { return m_parts; }

  // All of them, below the wing's pick, in the panel's order.
  QVector<InputDef> inputs() const;

  // The spacing of new groups; those that still have the one before get it.
  void setSpacing(CommandState& state, const QString& text) const;
  // A new structure's: one rib group.
  void start(CommandState& state) const;
  // The definition without its `type` and `source`; the error set when a
  // row still needs something.
  Built build(const CommandState& state, const WingStructurePaths& paths) const;
  void load(const QJsonObject& feature, CommandState& state, const CommandContext& context,
            const WingStructurePaths& paths) const;
  // Whether the panel can show the definition's spar paths.
  static bool showable(const QJsonObject& feature, const WingStructurePaths& paths);

  // The choice View's look at a preview (CommandDef::previewLooks).
  CommandDef::PreviewLooks looks(const CommandState& state) const;
  static CommandDef::PreviewTone tone(const QString& uid);
  // Whether a structure's body, by its number, is shown in that look.
  bool shows(const CommandState& state, qint64 body) const;
  // Where a rib group, a single rib or a spar has its dot in the view
  // (EditedRows::inView): one for a group and one for a spar, whatever the
  // number of ribs, and only on what the look shows. A spar's stands off its
  // outer end, those of spars that end close together each its own way or on a
  // line of its own length. A part's is on it, the openings' in the first of
  // them.
  std::vector<EditedRows::Place> places(const CommandState& state, const QString& list) const;
  // The highlighted ribs' outlines and spars' axes (kMarked) in the design,
  // of what the look shows.
  std::vector<std::vector<gp_Pnt>> marked(const CommandState& state) const;

  // Takes the answer of `wing_structure_info` for the definition shown.
  // `failure`: why it has no preview; then, or with an `error` in the
  // answer, no finding, mark or line is left, but the ribs last known stay
  // to be chosen from. An error about a spar (`spars`, as a finding's) or a
  // part (`parts`) names it as its row does, and a new one selects the row.
  // What a line of Findings highlighted goes with its finding.
  void tellInfo(CommandState& state, const QJsonObject& answer, const QString& failure) const;
  // The commands that show or hide the bodies of the wing `uid`: those of
  // the `bodies` query's list that are not so already.
  static QJsonArray showWing(const QJsonArray& bodies, const QString& uid, bool show);

  // Row actions, as the notes' buttons do them.
  void addRibs(CommandState& state) const;
  void addSpar(CommandState& state) const;
  void addOverride(CommandState& state) const;
  // The first single rib whose rib is not there any more: given to `rib`,
  // or taken out.
  void giveLost(CommandState& state, const QString& rib) const;
  void removeLost(CommandState& state) const;

private:
  QVector<InputDef> tableInputs(const QString& list) const; // a table and its actions
  QVector<InputDef> checkInputs() const;
  QVector<InputDef> viewInputs() const;
  void doAction(const QString& list, int action, CommandState& state) const;
  int lostRow(const CommandState& state) const; // -1: every single rib has its rib

  std::shared_ptr<WingStructureShared> m_shared;
  std::shared_ptr<const EditedRows> m_ribs;
  std::shared_ptr<const EditedRows> m_overrides;
  std::shared_ptr<const EditedRows> m_spars;
  WingStructureParts m_parts;
};

} // namespace mitcad::cmd

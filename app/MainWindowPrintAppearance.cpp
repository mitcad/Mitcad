// SPDX-License-Identifier: MIT
// Print Appearance (mitcad#6169; app/COMMANDS.md "Print Appearance"): 3D
// Print's Prepare group, after Support Regions. The height images of the
// appearances on the picked bodies' faces come into the 3D print as relief.
//
// The card's values are the body's attribute `print_appearance`
// (`set_print_appearance`, one undo step on OK, no step of the timeline);
// the relief itself is made when Send to Slicer or an export with
// `print_textures` asks for it. While the card is open the model's
// `print_appearance` query makes it for the view, coarser when it is large:
// on the model's worker as reads that give way to any use of the design
// (DocumentSession::queriesAsync), so that a pick, a value typed and the
// view never wait for it; a read that gave way is asked again. The view
// draws the answer over the bodies (PrintAppearanceView.hpp) and keeps the
// last one meanwhile. A second read then makes the relief as the print gets
// it and says why when it cannot be printed; OK is off until both are there
// for what the card asks now (mitcad#6519). A library appearance whose set
// the design has without its height image gets it from its source
// (LibraryTextures).
#include "MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <iterator>
#include <memory>
#include <optional>
#include <utility>

#include <QByteArray>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QSet>
#include <QStringList>
#include <QTimer>
#include <QVector>
#include <QtLogging>

#include "commands/AppearanceRow.hpp"
#include "commands/CommandSupport.hpp"
#include "commands/PrintAppearanceView.hpp"
#include "framework/CommandSession.hpp"
#include "framework/DocumentSession.hpp"
#include "framework/Json.hpp"
#include "materials/LibraryTextures.hpp"
#include "mcp/LogNames.hpp"
#include "print/MaterialMenuChoices.hpp"

namespace mitcad {

namespace {

const QString kPrintAppearanceId = QStringLiteral("make.print_appearance");
const QString kFaces = QStringLiteral("faces");
const QString kLook = QStringLiteral("appearance");
const QString kDepth = QStringLiteral("depth");
const QString kDetail = QStringLiteral("detail");
// How long the relief waits before it asks a busy model again, and for the
// panel's own reads (highlights, a value still typed) to be done first, ms.
constexpr int kAskAgain = 150;
constexpr int kSettle = 50;

QJsonObject rowOf(const QJsonArray& rows, const QString& field, const QString& id) {
  for (const QJsonValue& value : rows) {
    if (value.toObject().value(field).toString() == id) {
      return value.toObject();
    }
  }
  return {};
}

// The picks of whole bodies without a face left out and those of the other
// faces, as the appearance row asks what they have.
std::pair<Selection, Selection> targetsOf(const Selection& picks) {
  std::pair<Selection, Selection> targets;
  for (const SelectionItem& item : picks) {
    if (item.kind == SelectKind::Body) {
      targets.first.append(item);
    } else if (!leftOutOfBody(item, picks)) {
      targets.second.append(item);
    }
  }
  return targets;
}

} // namespace

// What the open card keeps beside its inputs.
struct PrintAppearanceCard {
  cmd::AppearanceRow look;
  QJsonArray bodies;                // the `bodies` query's rows
  QJsonArray appearances;           // the `appearances` query's
  QHash<QString, QString> names;    // of the bodies
  QSet<QString> seen;               // bodies whose stored setting was looked at
  bool lookChosen = false;          // in the card, for OK
  bool valuesTouched = false;       // by the user, or a stored setting's
  QString offeredDepth;             // the Depth text the card put there itself
  QByteArray offeredFor;            // the picks and appearance it was offered for
  int changes = 0;                  // of the design beside the card
  QSet<QString> triedSets;          // looks whose height image was asked for by itself
  // The relief: what is asked for now, what the running read asks, what
  // the last answer was for and what was then tried as the print gets it
  // (compact JSON, empty for none).
  QTimer ask;
  QByteArray wanted;
  QVector<QJsonObject> wantedQueries;
  QByteArray wantedOffer; // set while the depth to offer is asked for first
  Selection wantedPicks;
  QByteArray asking;
  QByteArray answered;
  QByteArray checked;
  QString error; // of `answered`: the relief or its check refused
  PrintAppearanceReport report;
  int reportOf = 0; // `changes` when it was read
  QJsonObject overlay;
  Selection drawn; // the picks the view's relief is of

  // The answer is of what is asked for now.
  bool current() const { return !wanted.isEmpty() && wanted == answered && wantedOffer.isEmpty(); }
  // That relief cannot be made; `error` says why.
  bool refused() const { return current() && !error.isEmpty(); }
  // Nothing more to wait for: it is there and can be printed, or refused.
  bool ready() const { return refused() || (current() && wanted == checked); }
};

bool MainWindow::printAppearanceOpen() const {
  return m_mode == Mode::Command && m_session && m_session->def().id == kPrintAppearanceId;
}

void MainWindow::printAppearanceTexturesChanged() {
  if (!printAppearanceOpen()) {
    return;
  }
  whenIdle(this, [this] {
    if (printAppearanceOpen()) {
      m_session->refreshInputs(); // reads the appearances again (modelChanged)
    }
  });
}

CommandDef MainWindow::printAppearanceCommand() {
  CommandDef def;
  def.id = kPrintAppearanceId;
  def.name = tr("Print Appearance");
  def.icon = QStringLiteral("print-appearance");
  def.tooltip = tr("Prints the height images of appearances as relief on bodies");
  def.keywords = {QStringLiteral("texture"),  QStringLiteral("relief"),       QStringLiteral("height"),
                  QStringLiteral("surface"),  QStringLiteral("displacement"), QStringLiteral("bump"),
                  QStringLiteral("wood"),     QStringLiteral("grain"),        QStringLiteral("print")};
  const auto card = std::make_shared<std::shared_ptr<PrintAppearanceCard>>();
  const cmd::AppearanceRow look = cmd::appearanceRow(
      kPrintAppearanceId, kLook, QStringLiteral("Print Appearance"), [card]() -> QString {
        const std::shared_ptr<PrintAppearanceCard>& now = *card;
        return now && now->report.looks.size() == 1 ? now->report.looks.first().name : QString();
      });

  const auto readRows = [](PrintAppearanceCard& now, const CommandContext& model) {
    now.look.read(model);
    now.names.clear();
    try {
      now.bodies = model.queryArray(QStringLiteral("bodies"));
      now.appearances = model.queryArray(QStringLiteral("appearances"));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Print Appearance: %1").arg(logname::text(errorText(e)));
    }
    for (const QJsonValue& value : std::as_const(now.bodies)) {
      const QJsonObject row = value.toObject();
      now.names.insert(row.value(QStringLiteral("uid")).toString(), row.value(QStringLiteral("name")).toString());
    }
  };
  const auto setLength = [](CommandState& state, const QString& key, double value, const CommandContext& model) {
    state.setText(key, cmd::lengthText(value, model));
    state.setValue(key, value);
  };
  // The picks after a change of theirs: the stored setting of a body that
  // comes in shows its faces and, for the first one, its values; the
  // appearance row follows what the faces have until one is chosen.
  const auto takePicks = [card, setLength](CommandState& state, const CommandContext& model, bool opening) {
    PrintAppearanceCard& now = **card;
    Selection picks = normalizedPrintPicks(std::as_const(state).items(kFaces));
    for (const PrintPick& pick : printPicksOf(picks)) {
      if (now.seen.contains(pick.body)) {
        continue;
      }
      now.seen.insert(pick.body);
      const QJsonObject stored = rowOf(now.bodies, QStringLiteral("uid"), pick.body)
                                     .value(QStringLiteral("print_appearance"))
                                     .toObject();
      if (stored.isEmpty()) {
        continue;
      }
      if (opening || !pick.whole) {
        QString occurrence;
        Selection others;
        Selection clicked;
        for (const SelectionItem& item : std::as_const(picks)) {
          if (item.owner != pick.body) {
            others.append(item);
            continue;
          }
          occurrence = item.occurrence;
          if (item.kind == SelectKind::Face) {
            clicked.append(item);
          }
        }
        const Selection own = printPicksOfSetting(pick.body, occurrence, stored);
        const Selection with = opening ? own : normalizedPrintPicks(own + clicked);
        picks = others + (with.isEmpty() ? own : with);
      }
      if (!now.valuesTouched) {
        now.valuesTouched = true;
        setLength(state, kDepth, stored.value(QStringLiteral("depth")).toDouble(kDefaultPrintDepth), model);
        setLength(state, kDetail, stored.value(QStringLiteral("detail")).toDouble(kDefaultPrintDetail), model);
        const QJsonArray exclude = stored.value(QStringLiteral("exclude")).toArray();
        for (const PrintSmoothKind& kind : printSmoothKinds()) {
          state.setChecked(kind.id, exclude.contains(QJsonValue(kind.id)));
        }
      }
    }
    state.setItems(kFaces, picks);
    if (!now.lookChosen) {
      const auto [bodies, faces] = targetsOf(picks);
      state.setChoice(kLook, now.look.shared(bodies, faces));
    }
    if (picks.isEmpty()) {
      now.wanted.clear();
      now.answered.clear(); // the same picks again get their relief again
      now.checked.clear();
      now.overlay = QJsonObject();
      now.drawn.clear();
    }
  };

  def.inputs = {
      selectionInput(kFaces, tr("Faces"), SelectKind::Face | SelectKind::Body, 1, 0)
          .withoutMeshes()
          .withTooltip(tr("The faces that get relief"))
          .withMissingText([](const CommandState&, const CommandContext&) {
            return tr("Select bodies or faces that show an appearance.");
          })
          .withOnChange([this, card, takePicks](CommandState& state, const CommandContext& model) {
            if (!*card) {
              return;
            }
            takePicks(state, model, false);
            if ((*card)->overlay.isEmpty()) {
              showPrintAnalysis(QJsonObject());
            }
          })
          .withDoubleClickPicks([](const SelectionItem& item, const CommandContext& model)
                                    -> std::optional<InputDef::DoubleClickPicks> {
            if (item.kind != SelectKind::Face) {
              return std::nullopt;
            }
            return InputDef::DoubleClickPicks{
                {SelectionItem{SelectKind::Body, item.owner, QString(), QString(), item.occurrence}},
                QStringLiteral("all faces of %1").arg(model.bodyName(item.owner))};
          })
          .withItemsText([card](const Selection& picks, const CommandState&, const CommandContext&) {
            return *card ? printPicksText(picks, (*card)->names) : QString();
          })
          .withHoverPicks([](const CommandState& state) {
            Selection shown;
            const Selection& picks = state.items(kFaces);
            std::copy_if(picks.begin(), picks.end(), std::back_inserter(shown),
                         [&picks](const SelectionItem& item) { return !leftOutOfBody(item, picks); });
            return shown;
          })
          .withDrawnPicks([card](const SelectionItem& item, const CommandState& state) {
            return !leftOutOfBody(item, state.items(kFaces)) && !(*card && (*card)->drawn.contains(item));
          }),
      InputDef(look.input)
          .withTooltip(tr("The appearance the faces have; another one is set on them with OK"))
          .withOnChange([card](CommandState& state, const CommandContext&) {
            if (*card) {
              (*card)->lookChosen = !state.choice(kLook).isEmpty();
            }
          }),
      // What the appearances lack, and how they get it.
      noteInput(
          QStringLiteral("image_note"),
          [this, card](const CommandState&) {
            InputNote note;
            if (!*card) {
              return note;
            }
            const PrintAppearanceCard& now = **card;
            const LibraryTextureSet set = heightImageToFetch(now);
            if (set.valid() && m_libraryTextures != nullptr && m_libraryTextures->fetching(set.look)) {
              note.text = tr("Getting the height image of %1…").arg(set.lookName);
              return note;
            }
            if (now.reportOf != now.changes) {
              return note; // an image may have come since
            }
            note.notice = printNoImageText(now.report);
            if (note.notice.isEmpty()) {
              return note;
            }
            note.noticeLevel = NoticeLevel::Warning;
            if (set.valid()) {
              note.notice = tr("The height image of %1 is not in the design yet, so its faces stay smooth.")
                                .arg(set.lookName);
              const QString failure =
                  m_libraryTextures != nullptr ? m_libraryTextures->failure(set.look) : QString();
              if (!failure.isEmpty()) {
                note.notice += QLatin1Char('\n') + tr("It could not be fetched: %1").arg(failure);
              }
              note.actions = QStringList{tr("Get Height Image")};
            } else {
              note.actions = QStringList{tr("Edit Appearances…")};
            }
            return note;
          },
          [this, card](int, const CommandState&, const CommandContext&) {
            if (!*card) {
              return;
            }
            const LibraryTextureSet set = heightImageToFetch(**card);
            if (set.valid() && m_libraryTextures != nullptr) {
              qInfo().noquote() << QStringLiteral("Print Appearance: get the height image of %1").arg(set.look);
              m_libraryTextures->fetchHeightImage(set, true);
              return;
            }
            const QVector<PrintAppearanceReport::Look> bare =
                (*card)->report.withoutImage + (*card)->report.flatImages;
            const auto named = std::find_if(bare.begin(), bare.end(),
                                            [](const PrintAppearanceReport::Look& l) { return !l.id.isEmpty(); });
            qInfo().noquote() << QStringLiteral("Print Appearance: Edit Appearances…");
            editAppearancesOn(named != bare.end() ? named->id : QString(), [this] { printAppearanceTexturesChanged(); });
          }),
      valueInput(kDepth, tr("Depth"), ValueKind::Length, QStringLiteral("0.3 mm"))
          .withExactDefault()
          .withStepMinimum(0.0)
          .withTooltip(tr("How high the relief stands on the faces"))
          .withOnChange([card](CommandState& state, const CommandContext&) {
            if (*card && state.text(kDepth) != (*card)->offeredDepth) {
              (*card)->valuesTouched = true;
            }
          }),
      valueInput(kDetail, tr("Detail"), ValueKind::Length, QStringLiteral("0.4 mm"))
          .withExactDefault()
          .withStepMinimum(0.05)
          .withTooltip(tr("The longest edge of the triangles on faces with relief: the printer's nozzle width is fine "
                          "enough")),
      noteInput(
          QStringLiteral("triangles"),
          [card](const CommandState&) {
            InputNote note;
            if (!*card || (*card)->wanted.isEmpty() || (*card)->refused()) {
              return note;
            }
            const bool ready = (*card)->ready();
            note.text = ready ? printTrianglesText((*card)->report) : tr("Making the relief…");
            if (ready) {
              note.notice = printTrianglesWarning((*card)->report);
              note.noticeLevel = NoticeLevel::Warning;
            }
            return note;
          },
          {})
          .withFieldColumn(),
      noteInput(
          QStringLiteral("curved_note"),
          [card](const CommandState&) {
            InputNote note;
            if (*card) {
              note.text = printCurvedText((*card)->report);
            }
            return note;
          },
          {}),
  };
  bool first = true;
  for (const PrintSmoothKind& kind : printSmoothKinds()) {
    InputDef box = checkInput(kind.id, kind.label, kind.checked)
                       .withTooltip(kind.tooltip)
                       .withLabel([card, kind](const CommandState&) {
                         return printSmoothLabel(kind.label, *card ? (*card)->report.kinds.value(kind.id) : 0);
                       });
    if (first) {
      first = false;
      box.withHeading(
             tr("Exclude"), [](const CommandState&) { return true; },
             [](const CommandState& state, const CommandContext&) {
               QStringList names;
               for (const PrintSmoothKind& each : printSmoothKinds()) {
                 if (state.checked(each.id)) {
                   names << each.label;
                 }
               }
               return names.isEmpty() ? tr("Nothing") : names.join(QStringLiteral(", "));
             })
          .withHeadingRemembered(QStringLiteral("print_appearance.exclude"));
    }
    def.inputs.push_back(box);
  }

  def.enabled = [this] { return !m_snapshot.bodies.isEmpty(); };
  def.init = [this, card, look, readRows, takePicks](CommandState& state, const CommandContext& model) {
    *card = std::make_shared<PrintAppearanceCard>();
    m_printAppearance = *card;
    PrintAppearanceCard& now = **card;
    now.look = look;
    now.offeredDepth = state.text(kDepth);
    now.ask.setSingleShot(true);
    connect(&now.ask, &QTimer::timeout, this, [this] { askPrintAppearance(); });
    readRows(now, model);
    takePicks(state, model, true);
  };
  def.modelChanged = [this, card, readRows, takePicks](CommandState& state, const CommandContext& model) {
    if (!*card) {
      return;
    }
    readRows(**card, model);
    ++(*card)->changes;
    (*card)->offeredFor.clear(); // an image that came has an amount
    takePicks(state, model, false);
    QTimer::singleShot(0, this, [this] {
      if (printAppearanceOpen()) {
        m_session->previewAgain();
      }
    });
  };
  def.okWaitsForInspection = true;
  def.inspect = [this, card](const CommandState& state, const CommandContext&) {
    Inspection result;
    if (!*card) {
      return result;
    }
    PrintAppearanceCard& now = **card;
    const Selection picks = state.items(kFaces);
    PrintAppearanceValues values;
    values.depth = state.value(kDepth);
    values.detail = state.value(kDetail);
    for (const PrintSmoothKind& kind : printSmoothKinds()) {
      if (state.checked(kind.id)) {
        values.exclude << kind.id;
      }
    }
    const QString chosen = now.lookChosen && state.choice(kLook) != cmd::defaultAppearanceKey() ? state.choice(kLook)
                                                                                                : QString();
    const QVector<PrintPick> bodies = printPicksOf(picks);
    // The depth the appearance's image has is asked for before the relief,
    // while the user has given none.
    QStringList of{chosen, QString::number(now.changes)};
    for (const PrintPick& body : bodies) {
      of << body.body;
    }
    const QByteArray offer = of.join(QLatin1Char('\n')).toUtf8();
    now.wantedOffer = !now.valuesTouched && offer != now.offeredFor ? offer : QByteArray();
    now.wantedQueries = printAppearanceQueries(
        bodies, values, chosen, m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).absolutePath(),
        now.wantedOffer.isEmpty() ? kShownPrintTriangles : 0);
    now.wantedPicks = picks;
    QByteArray wanted = QByteArray::number(now.changes);
    for (const QJsonObject& query : std::as_const(now.wantedQueries)) {
      wanted += '\n' + compactJson(query);
    }
    const bool asked = wanted != now.wanted;
    now.wanted = wanted;
    result.printOverlay = now.overlay;
    if (now.ready()) {
      result.error = now.error;
      result.log =
          QStringLiteral("%1; depth %2 mm").arg(printAppearanceLog(now.report)).arg(values.depth, 0, 'f', 2);
    } else {
      // Not from inside the preview, whose highlights read the model next.
      now.ask.start(kSettle);
      result.waits = tr("Making the relief…");
      result.log = QStringLiteral("making the relief");
    }
    if (asked) {
      // The rows under the values say that it is being made.
      QTimer::singleShot(0, this, [this] {
        if (printAppearanceOpen()) {
          m_session->showInputsAgain();
        }
      });
    }
    return result;
  };
  def.apply = [this, card](CommandState& state, const CommandContext& model) {
    if (!*card) {
      return false;
    }
    const PrintAppearanceCard& now = **card;
    const QString chosen = now.lookChosen && state.choice(kLook) != cmd::defaultAppearanceKey() ? state.choice(kLook)
                                                                                                : QString();
    PrintAppearanceValues values;
    values.depth = state.value(kDepth);
    values.detail = state.value(kDetail);
    for (const PrintSmoothKind& kind : printSmoothKinds()) {
      if (state.checked(kind.id)) {
        values.exclude << kind.id;
      }
    }
    QJsonArray commands;
    for (const PrintPick& pick : printPicksOf(std::as_const(state).items(kFaces))) {
      if (!chosen.isEmpty()) {
        try {
          for (const QJsonValue& command : printAppearanceLookCommands(
                   pick, chosen, rowOf(now.bodies, QStringLiteral("uid"), pick.body),
                   model.query({{QStringLiteral("query"), QStringLiteral("faces")}, {QStringLiteral("body"), pick.body}})
                       .toArray())) {
            commands.append(command);
          }
        } catch (const std::exception& e) {
          showError(errorText(e));
          return false;
        }
      }
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_print_appearance")},
                                  {QStringLiteral("uid"), pick.body},
                                  {QStringLiteral("setting"), printAppearanceSetting(pick, values)}});
    }
    if (!runModelCommands(commands, tr("Print Appearance"))) {
      return false;
    }
    if (!chosen.isEmpty()) {
      rememberRecentAppearance(chosen);
    }
    return true;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    QStringList exclude;
    for (const PrintSmoothKind& kind : printSmoothKinds()) {
      if (state.checked(kind.id)) {
        exclude << kind.id;
      }
    }
    QStringList picked;
    for (const PrintPick& pick : printPicksOf(state.items(kFaces))) {
      picked << QStringLiteral("%1 %2 %3 face(s)")
                    .arg(pick.body, pick.whole ? QStringLiteral("all but") : QStringLiteral("only"))
                    .arg(pick.faces.size());
    }
    return QStringLiteral("Print appearance: depth %1 mm, detail %2 mm, %3, exclude %4")
        .arg(state.value(kDepth))
        .arg(state.value(kDetail))
        .arg(picked.join(QStringLiteral("; ")), exclude.isEmpty() ? QStringLiteral("none") : exclude.join(QLatin1Char(' ')));
  };
  def.ended = [this, card](bool) {
    if (*card) {
      (*card)->ask.stop();
    }
    card->reset();
    m_printAppearance.reset();
  };
  return def;
}

LibraryTextureSet MainWindow::heightImageToFetch(const PrintAppearanceCard& card) const {
  for (const PrintAppearanceReport::Look& look : card.report.withoutImage) {
    if (look.id.isEmpty()) {
      continue;
    }
    const LibraryTextureSet set = libraryTextureSetOf(rowOf(card.appearances, QStringLiteral("id"), look.id));
    // A set whose image is flat has no relief to give.
    if (set.valid() && !set.heightImage && set.amount > 0.0) {
      return set;
    }
  }
  return {};
}

void MainWindow::askPrintAppearance() {
  const std::shared_ptr<PrintAppearanceCard> card = m_printAppearance;
  if (!card || !printAppearanceOpen() || card->wanted.isEmpty()) {
    return;
  }
  // The relief for the view first, then the same as the print gets it.
  const bool check = card->wanted == card->answered;
  if (check && (card->ready() || !card->current())) {
    return; // there, or the preview asks for the relief of the depth offered
  }
  if (!card->asking.isEmpty()) {
    if (card->asking != card->wanted) {
      m_documentSession->yieldBackgroundJob(); // its end asks for the new one
    }
    return;
  }
  const QByteArray key = card->wanted;
  const QVector<QJsonObject> queries = check ? printAppearanceChecks(card->wantedQueries) : card->wantedQueries;
  const auto answers = std::make_shared<QVector<QJsonObject>>(queries.size());
  const auto refused = std::make_shared<QString>();
  const bool started =
      !m_documentSession->busy() &&
      m_documentSession->queriesAsync(
          QStringLiteral("print appearance"), queries,
          [answers, refused](int index, const QJsonValue& answer, const QString& error) {
            (*answers)[index] = answer.toObject();
            if (refused->isEmpty()) {
              *refused = error;
            }
          },
          this, [this, card, key, check, answers, refused](const DocumentSession::AsyncResult& result) {
            card->asking.clear();
            if (card != m_printAppearance || !printAppearanceOpen()) {
              return;
            }
            if (result.cancelled || key != card->wanted) {
              card->ask.start(result.cancelled ? kAskAgain : kSettle);
              return;
            }
            const QString error = refused->isEmpty() ? result.error : *refused;
            if (!check) {
              printAppearanceAnswered(key, *answers, error);
            } else if (key == card->answered) {
              card->checked = key;
              card->error = error;
              m_session->showInputsAgain();
              m_session->previewAgain();
            } else {
              card->ask.start(kSettle); // the picks went and came again meanwhile
            }
          });
  if (started) {
    card->asking = key;
  } else {
    card->ask.start(kAskAgain);
  }
}

void MainWindow::printAppearanceAnswered(const QByteArray& key, const QVector<QJsonObject>& answers,
                                         const QString& error) {
  PrintAppearanceCard& card = *m_printAppearance;
  card.answered = key;
  card.checked.clear();
  card.error = error;
  if (error.isEmpty()) {
    card.report = printAppearanceReport(answers);
    card.reportOf = card.changes;
  }
  if (!card.wantedOffer.isEmpty()) {
    // The numbers alone: the appearance's own depth, then the relief.
    card.offeredFor = card.wantedOffer;
    if (error.isEmpty() && card.report.amount.value_or(0.0) > 0.0) {
      const QString depth = cmd::lengthText(*card.report.amount, *this);
      if (depth != m_session->state().text(kDepth)) {
        qDebug().noquote() << QStringLiteral("Print Appearance: depth %1 from the appearance").arg(depth);
        card.offeredDepth = depth;
        chooseInCommand(kPrintAppearanceId, kDepth, depth);
      }
    }
  } else {
    card.overlay = error.isEmpty() ? printAppearanceOverlayJson(answers) : QJsonObject();
    card.drawn = card.overlay.isEmpty() ? Selection() : card.wantedPicks;
    if (card.overlay.isEmpty()) {
      showPrintAnalysis(QJsonObject());
    }
  }
  m_session->showInputsAgain();
  m_session->previewAgain();
  // A set without its height image gets it, once by itself.
  const LibraryTextureSet set = heightImageToFetch(card);
  if (set.valid() && m_libraryTextures != nullptr && !card.triedSets.contains(set.look)) {
    card.triedSets.insert(set.look);
    QTimer::singleShot(0, this, [this, set] {
      if (printAppearanceOpen()) {
        m_libraryTextures->fetchHeightImage(set, false);
      }
    });
  }
}

} // namespace mitcad

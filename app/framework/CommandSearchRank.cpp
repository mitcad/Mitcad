// SPDX-License-Identifier: MIT
#include "CommandSearchRank.hpp"

#include <algorithm>
#include <climits>
#include <functional>
#include <initializer_list>
#include <tuple>

#include <QChar>
#include <QHash>
#include <QSettings>

#include "CommandLayout.hpp"
#include "Unfinished.hpp"

namespace mitcad::search {
namespace {

const char* kRecentCommandsKey = "commands/recent";

// A caption without its mnemonic's "&" ("&Tools" is Tools; "&&" is "&").
QString withoutMnemonic(const QString& text) {
  QString plain;
  for (qsizetype i = 0; i < text.size(); ++i) {
    if (text.at(i) == QLatin1Char('&') && i + 1 < text.size()) {
      ++i;
    }
    plain.append(text.at(i));
  }
  return plain;
}

QString withoutEllipsis(QString text) {
  if (text.endsWith(QStringLiteral("..."))) {
    text.chop(3);
  } else if (text.endsWith(QChar(0x2026))) {
    text.chop(1);
  }
  return text;
}

// The score of one name of the command (shown or English).
int nameScore(const QString& shown, const QStringList& keywords, const QString& text) {
  if (text.isEmpty()) {
    return 6;
  }
  const QString name = shown.toLower();
  // The whole name first, so "export" finds Export... before Export Drawing...
  if (withoutEllipsis(name) == text) {
    return 0;
  }
  if (name.startsWith(text)) {
    return 1;
  }
  const QStringList words = name.split(QLatin1Char(' '), Qt::SkipEmptyParts);
  if (std::any_of(words.begin(), words.end(), [&](const QString& w) { return w.startsWith(text); })) {
    return 2;
  }
  if (name.contains(text)) {
    return 3;
  }
  for (const QString& keyword : keywords) {
    if (keyword.toLower().startsWith(text)) {
      return 4;
    }
  }
  // The letters in order, as in "fll" for Fillet.
  int at = 0;
  for (const QChar c : text) {
    at = static_cast<int>(name.indexOf(c, at));
    if (at < 0) {
      return -1;
    }
    ++at;
  }
  return 5;
}

} // namespace

QString normalizedText(const QString& typed) {
  return withoutEllipsis(typed.trimmed().toLower()).trimmed();
}

// The name the interface shows, and in another language its English name
// as well (mitcad#1460, mitcad#1284): "extrude" finds Extrude whatever the
// language.
int score(const Candidate& candidate, const QString& text) {
  const int shown = nameScore(candidate.shown, candidate.keywords, text);
  const bool translated = !candidate.english.isEmpty() && candidate.english != candidate.shown;
  const int other = translated ? nameScore(candidate.english, candidate.keywords, text) : -1;
  if (shown >= 0 || other >= 0) {
    return shown < 0 ? other : (other < 0 ? shown : std::min(shown, other));
  }
  // Each word of the text on its own, in any order (mitcad#1682: Finnish
  // writes a compound as one word and users type it with a space,
  // "keskipiste suorakulmio" for Keskipistesuorakulmio, Center Rectangle;
  // "rectangle center" finds it in English): every word somewhere in the
  // shown or the English name, or in a keyword. After whole-text matches.
  const QStringList words = text.split(QLatin1Char(' '), Qt::SkipEmptyParts);
  if (words.size() < 2) {
    return -1;
  }
  const QString shownName = candidate.shown.toLower();
  const QString englishName = candidate.english.toLower();
  for (const QString& word : words) {
    const bool inKeyword = std::any_of(candidate.keywords.begin(), candidate.keywords.end(),
                                       [&word](const QString& keyword) { return keyword.toLower().contains(word); });
    if (!shownName.contains(word) && !englishName.contains(word) && !inKeyword) {
      return -1;
    }
  }
  return 6;
}

Listing list(const std::vector<Candidate>& candidates, const QString& text, const QStringList& recent) {
  struct Match {
    int index;
    int rank;
    int recency; // its place in the recent list, INT_MAX when not in it
  };
  std::vector<Match> matches;
  int bestEnabled = INT_MAX;
  for (int i = 0; i < static_cast<int>(candidates.size()); ++i) {
    const Candidate& candidate = candidates[static_cast<size_t>(i)];
    const int rank = score(candidate, text);
    if (rank < 0) {
      continue;
    }
    const int place = candidate.id.isEmpty() ? -1 : static_cast<int>(recent.indexOf(candidate.id));
    matches.push_back({i, rank, place < 0 ? INT_MAX : place});
    // The 3D Curves' Line does not stand in for the sketch's Line, whose
    // hint stays (mitcad#7918).
    if (candidate.enabled && !candidate.startsSketchTool) {
      bestEnabled = std::min(bestEnabled, rank);
    }
  }
  // The tier of a match: 0 waits for the mode and matches better than any
  // command that can run (mitcad#1681), 1 can run now, 2 cannot. Matches of
  // the same rank keep the commands that can run first; among them the
  // commands run last come first (mitcad#1690: "keskipiste" in a sketch
  // selects Center Rectangle after it was used), then the name; of two of
  // the same name the open mode's own first (mitcad#2951).
  const auto tier = [&](const Match& match) {
    const Candidate& candidate = candidates[static_cast<size_t>(match.index)];
    if (candidate.enabled) {
      return 1;
    }
    return !candidate.modeHint.isEmpty() && match.rank < bestEnabled ? 0 : 2;
  };
  std::sort(matches.begin(), matches.end(), [&](const Match& a, const Match& b) {
    const int tierA = tier(a);
    const int tierB = tier(b);
    const QString& nameA = candidates[static_cast<size_t>(a.index)].shown;
    const QString& nameB = candidates[static_cast<size_t>(b.index)].shown;
    const int otherA = candidates[static_cast<size_t>(a.index)].ofOpenMode ? 0 : 1;
    const int otherB = candidates[static_cast<size_t>(b.index)].ofOpenMode ? 0 : 1;
    const bool startsA = candidates[static_cast<size_t>(a.index)].startsSketchTool;
    const bool startsB = candidates[static_cast<size_t>(b.index)].startsSketchTool;
    return std::tie(tierA, a.rank, startsA, a.recency, nameA, otherA, a.index) <
           std::tie(tierB, b.rank, startsB, b.recency, nameB, otherB, b.index);
  });
  Listing listing;
  for (const Match& match : matches) {
    listing.rows.push_back(match.index);
  }
  if (!matches.empty()) {
    const Match& first = matches.front();
    const Candidate& best = candidates[static_cast<size_t>(first.index)];
    if (tier(first) == 0) {
      listing.hint = best.modeHint;
    } else if (best.enabled) {
      listing.current = 0;
    }
  }
  return listing;
}

QStringList withRecentCommand(const QStringList& recent, const QString& id, int limit) {
  if (id.isEmpty()) {
    return recent;
  }
  QStringList updated = recent;
  updated.removeAll(id);
  updated.prepend(id);
  while (updated.size() > limit) {
    updated.removeLast();
  }
  return updated;
}

QStringList recentCommands() {
  return QSettings().value(QLatin1String(kRecentCommandsKey)).toStringList();
}

void rememberRecentCommand(const QString& id, QSettings& settings) {
  const QStringList before = settings.value(QLatin1String(kRecentCommandsKey)).toStringList();
  const QStringList after = withRecentCommand(before, id);
  // Not written again for the command already first (Undo pressed again).
  if (after != before) {
    settings.setValue(QLatin1String(kRecentCommandsKey), after);
  }
}

const std::vector<std::pair<QString, QStringList>>& otherNames() {
  // Grouped as the toolbar is; plain function names, never a program's name.
  static const std::vector<std::pair<QString, QStringList>> names = [] {
    const auto row = [](const char* id, std::initializer_list<const char*> words) {
      QStringList list;
      for (const char* word : words) {
        list.append(QString::fromLatin1(word));
      }
      return std::pair<QString, QStringList>(QString::fromLatin1(id), list);
    };
    std::vector<std::pair<QString, QStringList>> rows{
        // Solid
        row("solid.parameters", {"change parameters", "parameter table", "variables"}),
        row("solid.configurations", {"design table", "family table", "variants"}),
        row("solid.materials", {"manage materials", "material browser", "physical material"}),
        row("solid.appearances", {"manage appearances", "appearance browser"}),
        row("solid.material", {"physical material", "assign material"}),
        row("solid.appearance", {"assign appearance", "colour", "color"}),
        row("solid.press_pull", {"push pull"}),
        row("solid.move", {"move/copy", "transform"}),
        row("solid.combine", {"join", "intersect", "cut body"}),
        row("solid.hole", {"drill", "counterbore", "countersink"}),
        row("solid.thread", {"cosmetic thread", "tap"}),
        row("solid.emboss", {"deboss", "engrave"}),
        row("solid.form", {"create form", "sculpt"}),
        row("surface.stitch", {"knit", "sew"}),
        row("sheet.flat_pattern", {"flat blank", "unfold"}),
        row("sheet.folding", {"bend sequence", "bend simulation"}),
        // Assemble
        row("assemble.joint", {"mate", "assembly constraint"}),
        row("assemble.as_built_joint", {"joint in place"}),
        row("assemble.derived_component", {"derive", "insert derive", "derived part", "derived body"}),
        row("assemble.drive_joint", {"drive joints", "joint drive"}),
        row("assemble.contact_set", {"contact sets", "enable contact", "enable contact sets"}),
        row("assemble.pose", {"assembly pose", "temporary move", "stage component"}), // mitcad#3494
        row("insert.component", {"insert part", "place component"}),
        // Construct, inspect, insert
        row("construct.offset_plane", {"work plane", "datum plane", "reference plane"}),
        // A plane through a point with an edge, a sketch line or an axis
        // as its normal (mitcad#3955, GitHub mitcad/Mitcad#1357).
        row("construct.coordinate_system", {"ucs", "datum coordinate system", "plane through point", "plane normal",
                                            "point and normal", "plane normal to edge", "plane normal to axis"}),
        row("inspect.section", {"section analysis", "section view"}),
        row("inspect.interference", {"interference check", "clash detection"}),
        row("inspect.tolerance_stack", {"tolerance stackup", "tolerance analysis", "tolerance chain"}),
        row("inspect.manufacturing_check", {"design for manufacturing", "dfm", "manufacturability"}),
        row("inspect.properties", {"mass properties", "physical properties"}),
        row("insert.image_reference", {"canvas", "attached canvas", "underlay", "background image"}),
        row("insert.mesh", {"stl", "obj"}),
        row("file.render_image", {"render", "rendering", "ray trace"}),
        // Sketch
        row("sketch.project", {"project geometry", "include", "use edges", "convert entities"}),
        // Drawings
        row("drawing.parts_list", {"bill of materials", "bom"}),
        row("drawing.balloon", {"item number"}),
        // Manage (mitcad#1982)
        row("manage.recompute_all", {"compute all", "rebuild all", "regenerate all"}),
        // Views and tools
        row("view.fit", {"zoom extents"}),
        row("view.named_view", {"saved view"}),
        row("tools.preferences", {"options", "settings"}),
        // Decals (mitcad#2244)
        row("insert.decal", {"sticker", "label", "logo", "image on face", "texture on face"}),
        // Vibration studies by the field's names of their two kinds (mitcad#6852);
        // New Study's row is with the study types below.
        row("simulate.vibration_shaking", {"harmonic response", "random vibration"}),
        row("simulate.vibration_damping", {"harmonic response", "random vibration"}),
        row("simulate.vibration_results", {"harmonic response", "random vibration"}),
        // The Simulate workspace's study types by their names, their former
        // names and the field's terms (mitcad#7166): New Study by every one,
        // a study's own commands by its own.
        row("simulate.new_study", {"aircraft", "aerodynamics", "drop test", "impact", "topology optimization",
                                   "harmonic response", "random vibration"}),
        // A loudspeaker study's by the words of its field (mitcad#7998).
        row("simulate.driver_data", {"thiele small", "woofer", "tweeter", "speaker unit"}),
        row("simulate.loudspeaker_box", {"bass reflex", "port", "enclosure", "cabinet", "speaker box"}),
        row("simulate.loudspeaker_crossover", {"filter", "dividing network"}),
        row("simulate.loudspeaker_results", {"frequency response", "directivity", "group delay", "standing waves"}),
        row("simulate.aircraft_surfaces", {"aircraft", "aerodynamics"}),
        row("simulate.aircraft_controls", {"aircraft", "aerodynamics"}),
        row("simulate.aircraft_balance", {"aircraft", "aerodynamics"}),
        row("simulate.aircraft_conditions", {"aircraft", "aerodynamics"}),
        row("simulate.aerodynamics_results", {"aircraft", "aerodynamics"}),
        row("simulate.flight_modes", {"aircraft", "aerodynamics"}),
        row("simulate.test_flight", {"aircraft", "aerodynamics"}),
        row("simulate.topology_settings", {"topology optimization"}),
        row("simulate.topology_history", {"topology optimization"}),
        row("simulate.topology_shape", {"topology optimization"}),
        row("simulate.topology_body", {"topology optimization"}),
    };
    // New Study also by a loudspeaker's words, where it makes such a study
    // (mitcad#7998).
    if (!unfinished::studyKindHidden(QStringLiteral("loudspeaker"))) {
      for (auto& [id, words] : rows) {
        if (id == QLatin1String("simulate.new_study")) {
          words << QStringLiteral("loudspeaker") << QStringLiteral("speaker box") << QStringLiteral("enclosure")
                << QStringLiteral("crossover");
        }
      }
    }
    return rows;
  }();
  return names;
}

QStringList withOtherNames(const QString& id, const QStringList& keywords) {
  QStringList all = keywords;
  for (const auto& [command, words] : otherNames()) {
    if (command != id) {
      continue;
    }
    for (const QString& word : words) {
      if (!all.contains(word, Qt::CaseInsensitive)) {
        all.append(word);
      }
    }
  }
  return all;
}

namespace {

// The texts of a command's places (CommandLayout::placesOf: its home first,
// whatever order the user's layer gave the others), each once: the toolbar
// groups, then the menus. `ribbon` and `menu`: a key's caption.
QStringList textsOfPlaces(const QStringList& places, const std::function<QString(const QString&)>& ribbon,
                          const std::function<QString(const QString&)>& menu, const QString& menuBar) {
  const QString arrow = QStringLiteral(" › ");
  QStringList groups;
  QStringList menus;
  for (const QString& place : places) {
    const QStringList keys = place.split(QLatin1Char('/'));
    if (keys.size() < 2) {
      continue;
    }
    if (keys.front() == QLatin1String("menu")) {
      const QString text = menuBar + arrow + menu(keys.at(1));
      if (!menus.contains(text)) {
        menus.append(text);
      }
      continue;
    }
    const QString text = ribbon(keys.at(0)) + arrow + ribbon(keys.at(1));
    if (!groups.contains(text)) {
      groups.append(text);
    }
  }
  return groups + menus;
}

QString ribbonCaption(const PlaceCaptions& captions, const QString& key) {
  return captions.ribbon ? captions.ribbon(key) : key;
}

QString menuCaption(const PlaceCaptions& captions, const QString& key) {
  return withoutMnemonic(captions.menu ? captions.menu(key) : key);
}

} // namespace

QStringList placeTexts(const CommandLayout& layout, const QString& id, const PlaceCaptions& captions) {
  return textsOfPlaces(
      layout.placesOf(id), [&captions](const QString& key) { return ribbonCaption(captions, key); },
      [&captions](const QString& key) { return menuCaption(captions, key); }, captions.menuBar);
}

QString placeLine(const CommandLayout& layout, const QString& id, const PlaceCaptions& captions) {
  const QStringList texts = placeTexts(layout, id, captions);
  return texts.isEmpty() ? captions.nowhere : texts.join(QStringLiteral(", "));
}

QHash<QString, QString> placeLines(const CommandLayout& layout, const PlaceCaptions& captions) {
  // Several hundred commands share some dozens of keys.
  QHash<QString, QString> ribbonNames;
  QHash<QString, QString> menuNames;
  const std::function<QString(const QString&)> ribbon = [&](const QString& key) {
    auto name = ribbonNames.find(key);
    if (name == ribbonNames.end()) {
      name = ribbonNames.insert(key, ribbonCaption(captions, key));
    }
    return name.value();
  };
  const std::function<QString(const QString&)> menu = [&](const QString& key) {
    auto name = menuNames.find(key);
    if (name == menuNames.end()) {
      name = menuNames.insert(key, menuCaption(captions, key));
    }
    return name.value();
  };
  QHash<QString, QString> lines;
  const QHash<QString, QStringList> places = layout.placesOfAll();
  lines.reserve(places.size());
  for (auto it = places.cbegin(); it != places.cend(); ++it) {
    const QStringList texts = textsOfPlaces(it.value(), ribbon, menu, captions.menuBar);
    if (!texts.isEmpty()) {
      lines.insert(it.key(), texts.join(QStringLiteral(", ")));
    }
  }
  return lines;
}

} // namespace mitcad::search

namespace mitcad::search {
namespace {

QLatin1String recentCommandListKey() {
  return QLatin1String("recentCommands");
}

// The sketch's own list (mitcad#4127).
QLatin1String recentSketchCommandListKey() {
  return QLatin1String("recentSketchCommands");
}

// Not the dialogs themselves, which would head their own lists.
bool recordedCommand(const QString& id) {
  return !id.isEmpty() && id != QLatin1String("tools.search") && id != QLatin1String("tools.recent");
}

QStringList storedList(const QString& key, const QSettings& settings) {
  // As written by rememberIn; a list edited by hand is read with each
  // command once and at most the limit.
  QStringList used = settings.value(key).toStringList();
  used.removeAll(QString());
  used.removeDuplicates();
  while (used.size() > kRecentCommandList) {
    used.removeLast();
  }
  return used;
}

void rememberIn(const QString& key, const QString& id, QSettings& settings) {
  const QStringList before = storedList(key, settings);
  const QStringList after = withRecentCommand(before, id, kRecentCommandList);
  if (after != before) {
    settings.setValue(key, after);
  }
}

} // namespace

bool recordsRecentStart(const QString& id, bool sketchEditing) {
  return !sketchEditing && recordedCommand(id);
}

QStringList recentCommandList() {
  return storedList(recentCommandListKey(), QSettings());
}

void rememberRecentListCommand(const QString& id, QSettings& settings) {
  rememberIn(recentCommandListKey(), id, settings);
}

bool recordsRecentSketchStart(const QString& id, bool sketchEditing) {
  // Not Finish Sketch, which ends every sketch and would head the list of
  // the next one.
  return sketchEditing && recordedCommand(id) && id != QLatin1String("sketch.finish");
}

QStringList recentSketchCommandList() {
  return storedList(recentSketchCommandListKey(), QSettings());
}

void rememberRecentSketchCommand(const QString& id, QSettings& settings) {
  rememberIn(recentSketchCommandListKey(), id, settings);
}

Listing listRecent(const std::vector<Candidate>& candidates, const QString& text, const QStringList& used,
                   const QStringList& recent) {
  // The recent commands that match, in their order of use.
  std::vector<int> head;
  std::vector<bool> inHead(candidates.size(), false);
  for (const QString& id : used) {
    if (id.isEmpty()) {
      continue;
    }
    for (size_t i = 0; i < candidates.size(); ++i) {
      if (candidates[i].id != id) {
        continue;
      }
      if (!inHead[i] && score(candidates[i], text) >= 0) {
        inHead[i] = true;
        head.push_back(static_cast<int>(i));
      }
      break;
    }
  }
  // None of them matches what was typed: the search's own list.
  if (head.empty() && !text.isEmpty()) {
    return list(candidates, text, recent);
  }
  Listing listing;
  listing.rows = head;
  // Under them the search's other matches, in its ranking.
  if (!text.isEmpty()) {
    std::vector<Candidate> others;
    std::vector<int> from;
    for (size_t i = 0; i < candidates.size(); ++i) {
      if (!inHead[i]) {
        others.push_back(candidates[i]);
        from.push_back(static_cast<int>(i));
      }
    }
    for (const int row : list(others, text, recent).rows) {
      listing.rows.push_back(from[static_cast<size_t>(row)]);
    }
  }
  if (listing.rows.empty()) {
    return listing;
  }
  const Candidate& top = candidates[static_cast<size_t>(listing.rows.front())];
  if (top.enabled) {
    listing.current = 0;
  } else if (!top.modeHint.isEmpty()) {
    // Waits for the mode: said above it, and Enter starts nothing else.
    listing.hint = top.modeHint;
  } else {
    for (size_t row = 0; row < listing.rows.size(); ++row) {
      if (candidates[static_cast<size_t>(listing.rows[row])].enabled) {
        listing.current = static_cast<int>(row);
        break;
      }
    }
  }
  return listing;
}

} // namespace mitcad::search

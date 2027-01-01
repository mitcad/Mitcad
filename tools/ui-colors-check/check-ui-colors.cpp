// SPDX-License-Identifier: MIT
//
// Keeps the colors the user sees in the role table (docs/ui-conventions.md,
// "Colors"; mitcad#1041): a color literal in app/ outside the table
// (app/framework/Theme.cpp) is either a role's use or a recorded exception
// of kAllowed below, with its reason.
//
//   mitcad-check-ui-colors DIR
//                                  scans the .cpp, .hpp, .h and .mm files
//                                  under DIR (folders named tests left
//                                  out); prints every color literal of a
//                                  file over its allowance as file:line and
//                                  fails if any
//   mitcad-check-ui-colors --self-test
//                                  checks the scan on planted sources
//
// A color literal is, outside comments: a hex color in a string ("#rrggbb"
// or "#rrggbbaa", as in a style sheet or rich text); a style sheet's rgb() or
// rgba() of literal channels ("background: rgba(40, 40, 40, 210)"); a style
// sheet's color name after color: or background: ("color: white"); a QColor
// made from literal channels (QColor(0x1f, 0x7a, 0xff), QColor k(255, ...),
// QColor{...}); QColor::fromRgb, fromRgbF, fromHsv, fromHsvF, fromHsl or
// fromHslF with a literal first channel; qRgb or qRgba with literal channels;
// an OCCT Quantity_Color with literal channels or an OCCT color name
// (Quantity_NOC_WHITE); an AppKit color made with a literal red channel or
// a literal white (colorWithSRGBRed:0.5 …, colorWithWhite:0 alpha:0.45); a
// braced triple of hex channels ({0x1f, 0x7a, 0xff}). Colors made from a
// role, a variable or the
// palette are not literals. Six-digit hex integers (0x1f7aff) count only in
// the files of kHexIntegerFiles (the icons' color table, framework/Icons.cpp).
//
// A file may hold as many literals as its kAllowed entry says: a new one
// over that count fails, a removed one leaves the count to lower.

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <future>
#include <iostream>
#include <iterator>
#include <map>
#include <regex>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

namespace {

// The role table itself.
const char* const kTable = "framework/Theme.cpp";

// The recorded exceptions: a file relative to the scanned folder, how many
// literals it may hold and why (docs/ui-conventions.md "Recorded
// exceptions"). The check tools/kudeflux-checks/colours reads this list,
// kTable and kHexIntegerFiles from this text, and has the rule of
// literalLines written again: change both together.
struct Allowed {
  const char* file;
  int count;
  const char* reason;
};
const Allowed kAllowed[] = {
    // Not UI colors.
    {"framework/ModelMessageTemplates.cpp", 1,
     "the generated list of the model's message templates (mitcad#1284): a message text, not a color"},
    {"render/RenderWorker.cpp", 21, "the rendered view's lights, sky, ground and studio: physical colors of a scene"},
    {"render/RenderLights.cpp", 6, "the rendered view's light markers, drawn as the lights they stand for"},
    {"render/RenderImagePanel.cpp", 1, "the dimming outside the image's frame"},
    {"web/ProjectWeb.cpp", 14, "the exported project web page's own style sheet, not the app's UI"},
    {"web/WebGlb.cpp", 1, "packs texture channels into an image, not a color"},
    {"view/Snapshot.cpp", 3, "a snapshot's transparent, black or white background, as the user chose it"},
    {"framework/Appearances.hpp", 1, "an appearance's default base color: a material of the design"},
    {"view/AnnotationDialogs.cpp", 4, "the annotation inks offered to the user and the default ink: the design's"},
    {"view/MeasurementDrawing.cpp", 3, "the measurement annotations' inks: printed with the design"},
    {"view/CommentMarkup.cpp", 6, "Capture and Annotate's inks: drawn into a comment's picture (mitcad#2011)"},
    {"view/CommentImages.cpp", 1, "the dimming around Capture and Annotate's rectangle, as a crop's"},
    {"print/MaterialsDialog.cpp", 1, "a filament without a color: its neutral swatch"},
    {"browser/BrowserMaterialMenu.cpp", 1, "a material without a color: its neutral swatch"},
    {"thumbnails/ThumbnailHandler.hpp", 2, "the shell handlers' class ids (a GUID's last eight bytes each), not colors"},
    {"commands/MaterialCommands.cpp", 1, "a material without a color: its neutral swatch"},
    {"files/MainWindowPrint.cpp", 1, "Send to Slicer's material without a color: its neutral swatch"},
    {"print/SettingField.cpp", 3, "a color swatch's checkerboard under its transparency and its frame"},
    {"browser/PropertySetsDialog.cpp", 1, "a color swatch's frame"},
    {"platform/macos/NativeTestInput.mm", 1, "a color typed by a UI test"},
    {"drawings/DrawingWorkspaceLayers.cpp", 8,
     "the 2D drafting index colors 1 to 8 a Color choice names, as their swatches (mitcad#4743): colors of the "
     "drawing, as the model draws them, not UI colors"},
    {"drawings/PlotStyleTableDialog.cpp", 9,
     "the Plot Style Table editor's Color choice, black and the index colors 1 to 8 (mitcad#5328): colors a plot "
     "prints in, as the model writes them, not UI colors"},
    // The view's own artwork and surroundings.
    {"view/ViewCube.cpp", 20,
     "the orientation cube's glass, light and sheen, its materials' black specular and emissive channels, the "
     "white its face textures are multiplied by and its centre sphere's grey: the view's own artwork"},
    {"view/ViewController.cpp", 10, "the view background presets (View › Background, a user preference)"},
    {"view/ViewController.hpp", 2, "the default view background preset"},
    {"OcctViewer.hpp", 3, "the view's background and the hidden-line paper before the preference is read"},
    {"OcctViewer.cpp", 10,
     "the ambient light's intensity, the key light's white, the background before the preference is read, and "
     "the white or black channels OCCT multiplies marker images, textures and the emissive highlights by"},
    {"LayoutGrid.hpp", 2, "the layout grid's lines on the view's dark background"},
    {"drawings/DrawingSheetView.cpp", 6, "the drawing sheet's surroundings, shadows around its paper, the title block editor's grid and the placing preview's label backing on the white paper, and the backing of the pills of words over the sheet (the hint, the job's note, the hover words; mitcad#1691, mitcad#1997)"},
    {"framework/Cursors.cpp", 2, "the cursors' artwork: a dark arm with a white halo"},
    {"framework/GlassCard.cpp", 4, "the glass cards' neutral grey rim and tint, their flat buttons' hover and press"},
    {"library/PartGridLook.cpp", 1, "a neutral grey placeholder of a tile's picture still loading (mitcad#5613)"},
    {"materials/TextureBrowser.cpp", 1, "a neutral grey placeholder of a texture still loading"},
    {"print/PurgeVolumesDialog.cpp", 1, "a neutral shadow line"},
    {"report/ReportDialogs.cpp", 1, "the dimming around a crop"},
    {"report/RegionPicker.cpp", 3,
     "Send Feedback on a Region's overlay over any screen content (mitcad#2616): the dimming, the region's "
     "almost clear fill (never wholly clear, so the window keeps the mouse) and the dark plate of its size"},
    {"view/AirflowOverlay.cpp", 1, "the white the moving dots' own image is multiplied by"},
    {"view/PrintOverlay.cpp", 1, "the white halo under the thinnest point's marker"},
    {"view/ViewCard.cpp", 1, "the white the cards' texture over the view is multiplied by (mitcad#1335: moved from PrintOverlay.cpp)"},
    {"framework/Ribbon.cpp", 1, "the selected tab's light text on the dark accent pill"},
    // Recorded exceptions of the color principles.
    {"sketch/PointMarkers.cpp", 10,
     "the sketch points' 1 px marker outlines: darker variants of the sketch roles for small marks (mitcad#946)"},
    {"framework/ManipulatorOverlay.cpp", 3, "a belt's pitch line (the command's own geometry), a value box and a marker"},
    {"framework/PointingMarker.cpp", 1, "a marker's label box, near white over the 3D view (from ManipulatorOverlay)"},
    {"library/PartStar.cpp", 1, "the favorite star: yellow, told apart from a warning by its shape"},
    {"framework/Icons.cpp", 64,
     "the icon artwork's source colors, each the key of an icon role (the error, success and warning ones "
     "drawn in their roles of the role table), the icon roles' own paints, and the masks that read them"},
    {"platform/macos/NativeCollection.mm", 2,
     "the favorite star in AppKit: as PartStar.cpp; the neutral grey placeholder of a thumbnail not read yet"},
    // Neutral greys and whites of style sheets, OCCT and AppKit (mitcad#1151).
    {"framework/CommandPanel.cpp", 13,
     "the command panel's neutral grey button, field and result tints: translucent greys over either palette"},
    {"framework/ResultRows.cpp", 1, "the result rows' neutral grey backing, as the command panel's"},
    {"framework/CommandSession.cpp", 1, "the near-white value box over the 3D view, as ManipulatorOverlay's"},
    {"sketch/SketchFieldStyle.cpp", 1, "the near-white value field over the 3D view"},
    {"sketch/SketchPalette.cpp", 2, "a flat button's neutral grey hover and press tints"},
    {"view/NavigationBar.cpp", 2, "a flat button's neutral grey hover and press tints"},
    {"mcp/ConnectAssistantDialog.cpp", 1, "a flat tile's neutral grey hover tint"},
    {"render/RenderMode.cpp", 2, "the view message's dark card and its white text over the rendered image"},
    {"print/MaterialVariantsPage.cpp", 1, "the quiet grey of the empty variant list's note"},
    {"view/AxisLetters.cpp", 1, "white as the letters' marker color (mitcad#7300): the picture has the axis' role color"},
    {"view/CenterOfMassView.cpp", 1, "white as the marker's object color, which OCCT multiplies the marker image by"},
    {"view/ImageReferenceView.cpp", 1, "white under a reference image, which OCCT multiplies its texture by"},
    {"platform/macos/NativeDialogs.mm", 1, "the dimming outside a crop, as ReportDialogs.cpp"},
    {"view/TexturedBody.hpp", 1,
     "white under a texture in the shaded view (mitcad#2186), which OCCT multiplies its texture by"},
    {"view/DecalView.cpp", 1, "white under a decal's image (mitcad#2244), which OCCT multiplies its texture by"},
    {"view/ViewPaintLayer.cpp", 1,
     "white under the picture of a drawing the view draws itself (mitcad#2296), which OCCT multiplies its texture by"},
    {"view/CamStockOverlay.cpp", 1,
     "white as Simulate's stock material (mitcad#2569), which OCCT multiplies its vertices' role colors by"},
    {"view/FlowSceneOverlay.cpp", 2,
     "white as the streamlines' and their arrowheads' own color (mitcad#8145), which OCCT multiplies their vertices' "
     "scale colors by"},
    {"view/ConstrainedCurveLook.cpp", 1,
     "the default of the color the user chooses for fully constrained sketch curves (mitcad#3201, a user preference)"},
    {"framework/SelectChipStyle.cpp", 3,
     "the command panel's selection chip's neutral grey border, fill and hover tints, moved from CommandPanel.cpp "
     "(mitcad#5965): translucent greys over either palette"},
};

// The source text without its comments: strings (raw strings too) and
// character literals kept as they are, comments as spaces, lines kept.
std::string withoutComments(const std::string& text) {
  std::string out = text;
  std::size_t i = 0;
  const std::size_t n = text.size();
  const auto blank = [&out](std::size_t from, std::size_t to) {
    for (std::size_t k = from; k < to; ++k) {
      if (out[k] != '\n') {
        out[k] = ' ';
      }
    }
  };
  while (i < n) {
    const char c = text[i];
    if (c == '/' && i + 1 < n && text[i + 1] == '/') {
      const std::size_t end = text.find('\n', i);
      const std::size_t stop = end == std::string::npos ? n : end;
      blank(i, stop);
      i = stop;
    } else if (c == '/' && i + 1 < n && text[i + 1] == '*') {
      const std::size_t end = text.find("*/", i + 2);
      const std::size_t stop = end == std::string::npos ? n : end + 2;
      blank(i, stop);
      i = stop;
    } else if (c == 'R' && i + 1 < n && text[i + 1] == '"' &&
               (i == 0 || !(std::isalnum(static_cast<unsigned char>(text[i - 1])) || text[i - 1] == '_'))) {
      // A raw string: R"delimiter( … )delimiter".
      const std::size_t open = text.find('(', i + 2);
      if (open == std::string::npos) {
        break;
      }
      const std::string close = ")" + text.substr(i + 2, open - i - 2) + "\"";
      const std::size_t end = text.find(close, open + 1);
      i = end == std::string::npos ? n : end + close.size();
    } else if (c == '"' || c == '\'') {
      ++i;
      while (i < n && text[i] != c && text[i] != '\n') {
        i += text[i] == '\\' ? std::size_t{2} : std::size_t{1};
      }
      ++i;
    } else {
      ++i;
    }
  }
  return out;
}

// Files whose colors are hex integers (0x1f7aff) in tables: these count too.
const char* const kHexIntegerFiles[] = {"framework/Icons.cpp"};

bool hexIntegerFile(const std::string& relative) {
  return std::any_of(std::begin(kHexIntegerFiles), std::end(kHexIntegerFiles),
                     [&relative](const char* file) { return relative == file; });
}

// The substrings one of which every color literal holds (mitcad#5994: the
// regex below, run on every line of app/, took two minutes in the Debug
// build; a line without any of these cannot match it). Each alternative of
// `literal` names the one it needs: QColor and QColor::from… "QColor", a hex
// color "#", Quantity_Color and Quantity_NOC_ "Quantity_", qRgb and qRgba
// "qRgb", colorWith… "colorWith", rgb() and rgba() "rgb", a color name after
// color: or background: (and background-color:) "color" or "background",
// braced hex channels and hex integers "0x". The self-test runs every
// planted source with and without this filter and expects the same lines.
const char* const kLiteralNeeds[] = {"QColor", "#", "Quantity_", "qRgb", "colorWith", "rgb", "color", "background",
                                     "0x"};

bool mayHoldLiteral(const std::string& line) {
  return std::any_of(std::begin(kLiteralNeeds), std::end(kLiteralNeeds),
                     [&line](const char* needed) { return line.find(needed) != std::string::npos; });
}

// The color literals of a source: the line of each; with `hexIntegers`
// every six-digit hex integer as well. `filtered` skips the lines that hold
// none of kLiteralNeeds (the self-test compares it with the whole scan).
std::vector<int> literalLines(const std::string& source, bool hexIntegers = false, bool filtered = true) {
  static const std::regex integer("\\b0x[0-9A-Fa-f]{6}\\b");
  static const std::regex literal(
      "QColor\\s*(\\s+[A-Za-z_][A-Za-z0-9_]*)?\\s*[({]\\s*(0x[0-9A-Fa-f]+|[0-9]+)\\s*,"
      "|#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?([^0-9A-Za-z_]|$)"
      "|Quantity_Color\\s*(\\s+[A-Za-z_][A-Za-z0-9_]*)?\\s*[({]\\s*[0-9.]+f?\\s*,"
      "|QColor::from(Rgb|Hsv|Hsl)F?\\s*\\(\\s*[0-9.]"
      "|qRgba?\\s*\\(\\s*[0-9]"
      "|colorWith(SRGB|Calibrated|Device)?Red:\\s*[0-9.]"
      "|colorWith(Calibrated|Device)?White:\\s*[0-9.]"
      "|\\brgba?\\s*\\(\\s*[0-9]"
      "|\\b(color|background(-color)?)\\s*:\\s*(white|black|gr[ae]y|red|green|blue|yellow|orange|lightgr[ae]y|"
      "darkgr[ae]y)\\b"
      "|Quantity_NOC_[A-Z0-9_]+"
      "|\\{\\s*0x[0-9A-Fa-f]{2}\\s*,\\s*0x[0-9A-Fa-f]{2}\\s*,\\s*0x[0-9A-Fa-f]{2}");
  std::vector<int> lines;
  std::istringstream in(withoutComments(source));
  std::string line;
  int number = 0;
  while (std::getline(in, line)) {
    ++number;
    if (filtered && !mayHoldLiteral(line)) {
      continue;
    }
    for (auto it = std::sregex_iterator(line.begin(), line.end(), literal); it != std::sregex_iterator(); ++it) {
      lines.push_back(number);
    }
    if (hexIntegers) {
      for (auto it = std::sregex_iterator(line.begin(), line.end(), integer); it != std::sregex_iterator(); ++it) {
        lines.push_back(number);
      }
    }
  }
  return lines;
}

const Allowed* allowance(const std::string& relative) {
  for (const Allowed& allowed : kAllowed) {
    if (relative == allowed.file) {
      return &allowed;
    }
  }
  return nullptr;
}

// Checks one source; prints its literals over the allowance. Returns how
// many it printed.
int checkSource(const std::string& relative, const std::string& source, const std::string& shown) {
  if (relative == kTable) {
    return 0;
  }
  const std::vector<int> lines = literalLines(source, hexIntegerFile(relative));
  const Allowed* allowed = allowance(relative);
  const int limit = allowed != nullptr ? allowed->count : 0;
  if (static_cast<int>(lines.size()) <= limit) {
    return 0;
  }
  for (const int line : lines) {
    std::cout << shown << ":" << line << ": a color literal outside the role table";
    if (allowed != nullptr) {
      std::cout << " (" << lines.size() << " in the file, " << limit << " allowed: " << allowed->reason << ")";
    }
    std::cout << "\n";
  }
  std::cout << "  Use a role (themeColor, viewColor in app/framework/Theme.hpp) or record the exception with its "
               "reason in kAllowed (tools/ui-colors-check/check-ui-colors.cpp).\n";
  return static_cast<int>(lines.size());
}

bool isSource(const std::filesystem::path& path) {
  const std::string extension = path.extension().string();
  return extension == ".cpp" || extension == ".hpp" || extension == ".h" || extension == ".mm";
}

// How many files or folders are read at a time. On the check nodes app/ is on
// a network file system: one after another, each file waited for the one
// before, up to 18 s at 1 s of processor time (mitcad#7692).
constexpr std::size_t kReaders = 12;

// `work` of each item, in the items' order, on kReaders threads.
template <typename Item, typename Work>
auto sideBySide(const std::vector<Item>& items, const Work& work) -> std::vector<decltype(work(items.front()))> {
  std::vector<decltype(work(items.front()))> results(items.size());
  std::atomic<std::size_t> next{0};
  const auto reader = [&items, &work, &results, &next] {
    for (std::size_t at = next++; at < items.size(); at = next++) {
      results[at] = work(items[at]);
    }
  };
  std::vector<std::future<void>> readers;
  for (std::size_t i = 0; i < std::min(kReaders, items.size()); ++i) {
    readers.push_back(std::async(std::launch::async, reader));
  }
  for (std::future<void>& running : readers) {
    running.get(); // throws what the reader threw
  }
  return results;
}

// The sources under a folder, sorted, without the folders named tests. An
// entry's kind comes with the listing, without a look at each.
std::vector<std::filesystem::path> filesUnder(const std::filesystem::path& root) {
  namespace fs = std::filesystem;
  struct Listed {
    std::vector<fs::path> folders;
    std::vector<fs::path> files;
  };
  const auto list = [](const fs::path& folder) {
    Listed listed;
    for (const fs::directory_entry& entry : fs::directory_iterator(folder)) {
      if (entry.is_directory()) {
        // A symbolic link to a folder is not followed.
        if (!entry.is_symlink() && entry.path().filename() != "tests") {
          listed.folders.push_back(entry.path());
        }
      } else if (isSource(entry.path()) && entry.is_regular_file()) {
        listed.files.push_back(entry.path());
      }
    }
    return listed;
  };
  std::vector<fs::path> files;
  std::vector<fs::path> level = {root};
  while (!level.empty()) {
    std::vector<fs::path> below;
    for (const Listed& listed : sideBySide(level, list)) {
      below.insert(below.end(), listed.folders.begin(), listed.folders.end());
      files.insert(files.end(), listed.files.begin(), listed.files.end());
    }
    level = std::move(below);
  }
  std::sort(files.begin(), files.end());
  return files;
}

struct Source {
  std::string relative; // the file's path relative to the scanned folder
  std::string text;
};

// Every source under a folder with its text, in the paths' order.
std::vector<Source> readSources(const std::filesystem::path& root) {
  return sideBySide(filesUnder(root), [&root](const std::filesystem::path& file) {
    std::ifstream in(file, std::ios::binary);
    std::stringstream text;
    text << in.rdbuf();
    return Source{file.lexically_relative(root).generic_string(), text.str()};
  });
}

int scan(const std::filesystem::path& root) {
  int found = 0;
  for (const Source& source : readSources(root)) {
    found += checkSource(source.relative, source.text, (root / source.relative).generic_string());
  }
  return found;
}

// A folder planted in the working folder with more files than are read at a
// time (mitcad#7692): each source is read once, in the paths' order, and no
// other file and none of a folder named tests. Returns whether it was.
bool readsPlantedFolder() {
  namespace fs = std::filesystem;
  const fs::path root = fs::current_path() / "mitcad-check-ui-colors-self-test";
  fs::create_directories(root / "nested" / "deeper");
  fs::create_directories(root / "nested" / "tests");
  // Each holds its own path.
  const auto plant = [&root](const std::string& path) { std::ofstream(root / path, std::ios::binary) << path; };
  std::vector<std::string> expected;
  for (std::size_t i = 0; i < 2 * kReaders; ++i) {
    expected.push_back("file-" + std::to_string(10 + i) + ".cpp");
  }
  expected.push_back("nested/deeper/last.mm");
  expected.push_back("nested/first.hpp");
  for (const std::string& path : expected) {
    plant(path);
  }
  plant("notes.txt");
  plant("nested/tests/planted.cpp");
  const std::vector<Source> sources = readSources(root);
  fs::remove_all(root);
  return std::equal(
      sources.begin(), sources.end(), expected.begin(), expected.end(),
      [](const Source& source, const std::string& path) { return source.relative == path && source.text == path; });
}

int selfTest() {
  int failures = 0;
  const auto expect = [&failures](const char* what, const std::string& source, std::size_t count) {
    const std::size_t got = literalLines(source).size();
    if (got != count) {
      std::cerr << "self-test: " << what << ": " << got << " literal(s), expected " << count << "\n";
      ++failures;
    }
    // The line filter keeps every line the whole scan finds (kLiteralNeeds).
    for (const bool hexIntegers : {false, true}) {
      if (literalLines(source, hexIntegers, true) != literalLines(source, hexIntegers, false)) {
        std::cerr << "self-test: " << what << ": the line filter drops a literal"
                  << (hexIntegers ? " (with hex integers)" : "") << "\n";
        ++failures;
      }
    }
  };
  expect("hex in a style sheet", "w->setStyleSheet(QStringLiteral(\"color: #1f7aff;\"));", 1);
  expect("hex with alpha", "s = \"#1f7affcc\";", 1);
  expect("hex at a string's end", "s = \"#c92a2a\";", 1);
  expect("an issue number", "s = \"mitcad#1041\"; t = \"#852\";", 0);
  expect("QColor of channels", "const QColor k(0x1f, 0x7a, 0xff);", 1);
  expect("QColor with digits in its name", "const QColor kReference1Color(0x2c, 0xa0, 0x2c);", 1);
  expect("QColor temporaries", "p.setBrush(QColor(255, 255, 255, 220)); q = QColor{1, 2, 3};", 2);
  expect("fromRgbF", "c = QColor::fromRgbF(0.8f, 0.8f, 0.8f);", 1);
  expect("fromHsv", "c = QColor::fromHsv(30, 155, 220);", 1);
  expect("qRgba", "row[x] = qRgba(0, 0, 0, 0);", 1);
  expect("OCCT", "const Quantity_Color kBody(0.70, 0.74, 0.80, Quantity_TOC_RGB);", 1);
  expect("AppKit", "f = [NSColor colorWithSRGBRed:0.88 green:0.48 blue:0.1 alpha:1];", 1);
  expect("braced channels", "return {0x2b, 0x86, 0x7e};", 1);
  expect("rgba in a style sheet", "w->setStyleSheet(\"QLabel { background: rgba(40, 40, 40, 210); }\");", 1);
  expect("rgb in a style sheet", "s = \"QFrame { border: 1px solid rgb(128,128,128); }\";", 1);
  expect("a color name in a style sheet", "s = \"QLabel { color: white; } QFrame { background-color: gray; }\";", 2);
  expect("AppKit white", "[NSColor colorWithWhite:0 alpha:0.45];", 1);
  expect("AppKit calibrated white", "c = [NSColor colorWithCalibratedWhite:0.5 alpha:1];", 1);
  expect("OCCT color name", "centre->SetColor(Quantity_Color(Quantity_NOC_GRAY80)); l = Quantity_NOC_WHITE;", 2);
  expect("a style sheet's role or transparent",
         "s = QStringLiteral(\"QLabel { color: %1; background: transparent; border: 1px solid rgba(%2); }\");", 0);
  expect("a QColor's rgba() and qRgba once", "u = c.rgba(); v = qRgba(1, 2, 3, 4);", 1);
  expect("a role", "c = themeColor(ColorRole::Select); d = QColor(Qt::white); e = viewColor(r, dark);", 0);
  expect("a palette's or a variable's", "QColor c(palette.color(QPalette::Window)); QColor d(rgb);", 0);
  expect("AppKit from a variable", "[NSColor colorWithSRGBRed:color.redF() green:0 blue:0 alpha:1];", 0);
  expect("comments", "// #1f7aff QColor(1, 2, 3)\n/* QColor(0x1f, 0x7a, 0xff) */ x = 1;", 0);
  expect("a URL in a string", "s = \"https://example.org/#abcdef\"; // QColor(1, 2, 3)", 1);
  expect("a raw string", "s = R\"(a // b #aabbcc)\"; // #ddeeff", 1);
  expect("a character", "c = '\"'; s = \"#aabbcc\";", 1);
  expect("hex integers in a table", "{0x2b3a4a, IconRole::Outline},", 0);
  // One planted case per alternative the line filter names (mitcad#5994).
  expect("qRgb", "row[x] = qRgb(10, 20, 30);", 1);
  expect("qRgb with a space", "row[x] = qRgb (10, 20, 30);", 1);
  expect("QColor::fromRgb", "c = QColor::fromRgb(10, 20, 30);", 1);
  expect("fromHslF", "c = QColor::fromHslF(0.1, 0.2, 0.3);", 1);
  expect("a background name", "s = \"QWidget { background: white; }\";", 1);
  expect("a background-color name", "s = \"QWidget { background-color: lightgrey; }\";", 1);
  expect("a color name alone", "s = \"color:black\";", 1);
  expect("rgb alone", "s = \"rgb(1,2,3)\";", 1);
  expect("AppKit calibrated red", "c = [NSColor colorWithCalibratedRed:0.2 green:0 blue:0 alpha:1];", 1);
  expect("AppKit device white", "c = [NSColor colorWithDeviceWhite:1 alpha:1];", 1);
  expect("an OCCT color of named type", "const Quantity_Color kEdge{0.1, 0.2, 0.3, Quantity_TOC_RGB};", 1);
  expect("an OCCT color name alone", "c = Quantity_NOC_RED;", 1);
  expect("braced channels with spaces", "return { 0x2b , 0x86 , 0x7e };", 1);
  expect("hex with alpha at a line's end", "s = \"#1f7affcc", 1);
  expect("a line without any", "int a = b + c; s = \"plain text\";", 0);
  if (literalLines("{0x2b3a4a, IconRole::Outline}, // 0xffffff\nx = 0x1f7aff & 0xffff;", true).size() != 2) {
    std::cerr << "self-test: the hex integers of an icon table are not seen\n";
    ++failures;
  }
  std::string overIcons;
  for (int i = 0; i <= allowance("framework/Icons.cpp")->count; ++i) {
    overIcons += "{0x2b3a4a, IconRole::Outline},\n";
  }
  if (checkSource("framework/Icons.cpp", "{0xe03020, IconRole::Status},", "icons") != 0 ||
      checkSource("framework/Icons.cpp", overIcons, "icons") == 0) {
    std::cerr << "self-test: the icons' hex integers are not held to their allowance\n";
    ++failures;
  }
  // The table is exempt; an allowance holds its count; one more fails.
  if (checkSource(kTable, "QColor a(1, 2, 3);", "table") != 0) {
    std::cerr << "self-test: the role table is not exempt\n";
    ++failures;
  }
  if (checkSource("library/PartStar.cpp", "QColor a(1, 2, 3);", "allowed") != 0) {
    std::cerr << "self-test: an allowed literal failed\n";
    ++failures;
  }
  if (checkSource("library/PartStar.cpp", "QColor a(1, 2, 3);\nQColor b(4, 5, 6);", "over") != 2) {
    std::cerr << "self-test: a literal over the allowance passed\n";
    ++failures;
  }
  if (checkSource("browser/New.cpp", "s = \"#aabbcc\";", "new") != 1) {
    std::cerr << "self-test: a literal in a new file passed\n";
    ++failures;
  }
  if (!readsPlantedFolder()) {
    std::cerr << "self-test: the sources of a planted folder were not each read once, in order\n";
    ++failures;
  }
  if (failures == 0) {
    std::cout << "self-test passed\n";
  }
  return failures == 0 ? 0 : 1;
}

} // namespace

int main(int argc, char* argv[]) {
  if (argc == 2 && std::string(argv[1]) == "--self-test") {
    return selfTest();
  }
  if (argc != 2) {
    std::cerr << "usage: mitcad-check-ui-colors DIR | --self-test\n";
    return 2;
  }
  const std::filesystem::path root(argv[1]);
  if (!std::filesystem::is_directory(root)) {
    std::cerr << "not a folder: " << root.string() << "\n";
    return 2;
  }
  const int found = scan(root);
  if (found != 0) {
    std::cout << found << " color literal(s) outside the role table\n";
    return 1;
  }
  std::cout << "every color literal is the role table's or a recorded exception\n";
  return 0;
}

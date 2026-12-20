// SPDX-License-Identifier: MIT
#pragma once

// The Chromium Embedded Framework in the web browser component's module
// (mitcad#1579): started once for the process from the component's folder
// (its runtime, resources, locales and subprocess helper) with MitCad's own
// browsing profile, its message loop pumped from Qt's (external message
// pump: CEF's browser thread is Qt's main thread), windowless (off-screen)
// browsers composited in software (no GPU texture; WebGL on the GPU where
// there is one, else in software, mitcad#1861; in software only after the
// GPU path failed in an earlier session, mitcad#1906),
// and shut down as MitCad ends, its browsers closed first.

#include <QString>

#include "include/cef_browser.h"
#include "include/cef_request_context.h"

namespace mitcad {

class CefView;

namespace cef {

// What CEF is started for (mitcad#2679): for Component from Web it may draw
// WebGL in software (SwiftShader, `enable-unsafe-swiftshader`) where the GPU
// cannot; for a tutorial it never does, for the rest of the run.
enum class EngineUse { ComponentBrowser, Tutorial };

// Starts CEF once (later calls answer as the first did), its helpers
// sandboxed where the system allows it (BrowserSandbox.hpp, mitcad#2679);
// false with the reason.
bool startEngine(const QString& componentFolder, const QString& profileFolder, EngineUse use, QString* error);
bool engineRunning();
// MitCad's request context: its own cache and cookies in the profile.
CefRefPtr<CefRequestContext> requestContext();
// A new request context for one tutorial's page (mitcad#2615): in memory
// (no cookies, storage or cache shared with Component from Web, another
// tutorial or a later run), no prefetching or preconnecting, WebRTC only
// through a proxy (no local addresses).
CefRefPtr<CefRequestContext> tutorialRequestContext();
// Asks the loop to run soon: CEF has work (after a browser's creation, the
// view's input or visibility).
void pumpSoon();
// The loop's pace (mitcad#5745): a call when CEF asks for one, and a
// regular call every 30 ms while CEF works, slowing to once a second while
// nothing happens (a page at rest, a closed window's hidden browser). A
// page's frame painted counts as work (an animation keeps the fast pace).
void noteFrame();
// What the loop did since the last report, as a log line (`Component
// browser loop (<period>): <n> work call(s) in <ms> ms (…)`), then counted
// afresh: for the tests (ComponentBrowser::logLoop, `asked`) and the
// shutdown (`at the shutdown`).
QString loopReport(const QString& period);
// Component from Web's window shown (true) or hidden: the loop's report of
// the time before, `window closed` or `window open` (debug), as the cost
// of a closed window's hidden browser is what users see.
void browserShown(bool shown);

// The views and browsers alive, for the shutdown: a view drops its browser
// before CEF ends, and CEF ends once every browser has closed, those still
// being made too (browserCreating(true) before CEF is asked, false when it
// refused, browserCreated in OnAfterCreated; mitcad#5139). A tutorial's browser leaves its private
// request context behind: its connections are closed, then it is let go in
// a task of its own (never from within the context's own reply), at the
// latest after 5 s.
void addView(CefView* view);
void removeView(CefView* view);
void browserCreating(bool asked);
void browserCreated(CefRefPtr<CefBrowser> browser);
void browserClosed(CefRefPtr<CefBrowser> browser, bool tutorial);

// What Help › Send Feedback's diagnostics carry of the browser (mitcad#1906,
// webbrowser/BrowserDiagnostics.hpp): a message of a page's console (kept
// when it is the page's own error or about WebGL), and a line of MitCad's
// own scripts that is the WebGL probe's or a lost context's (true; false
// for any other, which the view hands on). CEF's log is read every 2 s for
// the GPU process's failures.
void notePageMessage(const QString& pageUrl, bool error, const QString& message, const QString& source, int line);
bool noteScriptMessage(const QString& message);
// The GPU path failed this run: WebGL in software from the next start.
bool gpuFailed();
// A page found WebGL off in a run whose CEF was started for a tutorial (no
// software WebGL this run, mitcad#2679).
bool softwareWebglMissing();
// The module's answer to kTutorialPageIsolationSymbol (TutorialPageRules.hpp):
// the sandbox's state, and whether CEF runs with WebGL in software.
int isolation();

} // namespace cef
} // namespace mitcad

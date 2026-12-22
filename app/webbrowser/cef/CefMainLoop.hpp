// SPDX-License-Identifier: MIT
// The main loop Qt turns on Linux and the browser engine's source on it
// (mitcad#5745).
//
// On Linux Qt's main thread turns glib's default main context (Qt's glib
// event dispatcher). The browser engine's message pump on that thread
// (CEF's external pump, settings.external_message_pump, CefEngine.cpp) is
// built on Chromium's glib pump, which attaches a source of its own to the
// same context when CEF starts. That source asks glib not to wait (a time
// out of 0) whenever Chromium's own loop is not running, and with the
// external pump it never runs: MitCad calls CefDoMessageLoopWork instead.
// Qt's main loop then never waited from the first opening of Component from
// Web or a tutorial until MitCad ended: the main thread used a whole
// processor core while MitCad was at rest, the browser's window closed too,
// with only a few Qt events to do.
//
// quietEngineSource() finds that source among those attached while CEF
// started and takes it off the context: a source that may run its work
// inside a dispatch (can recurse), with no callback, and that asks for no
// wait while not ready, in two looks at least 200 ms apart, outside a call
// of CEF's loop. CEF's work does not go through it (MitCad's loop calls
// CefDoMessageLoopWork when CEF asks for it); the engine destroys its
// sources at its end, which glib allows for a source already taken off.
//
// The functions do nothing where glib is not in the process (Windows,
// macOS, a Qt without glib): the module does not link glib, it finds its
// functions in the library Qt and CEF loaded.
#pragma once

#include <QtGlobal>

namespace mitcad::cef::mainloop {

// Before CefInitialize: the sources attached from now on are the engine's
// (and the few that others attach meanwhile, which do not match).
void markEngineStart();

// After a call of CEF's loop: looks for the engine's source that keeps Qt's
// main loop from waiting, at most every 250 ms, for a minute after the
// start or until it took it off; logs what it took off, or once that it
// found none.
void quietEngineSource();

// Qt's main loop's turns on the main context (Linux, glib): a source of
// this module's counts each turn. Counted from startCounting() until
// stopCounting() (before the module may go).
void startCounting();
void stopCounting();
// The turns since the last call; -1 where they are not counted.
qint64 takeTurns();

} // namespace mitcad::cef::mainloop

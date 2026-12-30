// SPDX-License-Identifier: MIT
//! The tests of `backtrace`: how crashes are told apart, whose the full
//! backtrace is, and every way a gdb ends, with stand-ins for gdb and the
//! command that books memory.

use super::*;
use crate::objects::tests::elf;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mitcad-testrun-backtrace-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// gdb's first stage of the debug application, which called `abort` in an
/// event filter: from the copy without debug information. The full gdb
/// named the same frames.
const LIGHT: &str = "\
Thread 2 (LWP 3482816):
#0  0x00007ffff0134c0d in syscall () at /usr/lib/x86_64-linux-gnu/libc.so.6

Thread 1 (LWP 3481892):
#0  __pthread_kill_implementation (threadid=<optimized out>, signo=6, no_tid=0) at ./nptl/pthread_kill.c:44
#1  __pthread_kill_internal (threadid=<optimized out>, signo=6) at ./nptl/pthread_kill.c:89
#2  __GI___pthread_kill (threadid=<optimized out>, signo=signo@entry=6) at ./nptl/pthread_kill.c:100
#3  0x00007ffff0045b7e in __GI_raise (sig=sig@entry=6) at ../sysdeps/posix/raise.c:26
#4  0x00007ffff00288ec in __GI_abort () at ./stdlib/abort.c:77
#5  0x000055555d40ad72 in mitcad::sketch::SketchController::eventFilter(QObject*, QEvent*) ()
#6  0x00007ffff0979b8e in QCoreApplicationPrivate::sendThroughObjectEventFilters(QObject*, QEvent*) () at <build>/lib/libQt6Core.so.6
#7  0x00007ffff1ee793a in QApplicationPrivate::notify_helper(QObject*, QEvent*) () at <build>/lib/libQt6Widgets.so.6
#8  0x000055555f479ba2 in mitcad::Application::notify(QObject*, QEvent*) ()
";

/// The same dump with `-readnever`: the stack is lost at the C library.
const NEVER_READ: &str = "\
Thread 1 (LWP 3481892):
#0  0x00007ffff00a628c in pthread_kill () at /usr/lib/x86_64-linux-gnu/libc.so.6
#1  0x00007fffffffb720 in ??? ()
#2  0x00007fffffffb4c0 in ??? ()
#3  0x1d03ac926fd3f900 in ??? ()
#4  0x000055555beef1ee in ??? ()
";

#[test]
fn gdbs_frames_are_read_with_and_without_debug_information() {
    let of = |line| frame(line).unwrap();
    assert_eq!(
        of("#4  0x00007ffff00288ec in __GI_abort () at ./stdlib/abort.c:77"),
        ("abort".into(), Some("./stdlib/abort.c:77".into()))
    );
    assert_eq!(
        of("#12 0x1 in (anonymous namespace)::run(int, char**) ()"),
        ("(anonymous namespace)::run(int, char**)".into(), None)
    );
    assert_eq!(
        of("#0  a::b (this=0x1, f=...) at ../../app/a.cpp:5"),
        ("a::b".into(), Some("../../app/a.cpp:5".into()))
    );
    assert_eq!(
        of("#1  0x2 in ?? () from /lib/x86_64-linux-gnu/libc.so.6"),
        ("?".into(), Some("/lib/x86_64-linux-gnu/libc.so.6".into()))
    );
    assert_eq!(of("#1  0x2 in ??? ()"), ("?".into(), None));
    assert_eq!(
        of("#2  <signal handler called>").0,
        "<signal handler called>"
    );
    assert_eq!(frame("Thread 1 (LWP 7):"), None);
}

#[test]
fn a_crash_is_told_by_its_own_first_frames() {
    let kind = signature("mitcad", LIGHT).unwrap();
    assert!(kind.starts_with("mitcad-") && kind.len() == "mitcad-".len() + 16);
    // Another run and another host: other addresses and threads, a C
    // library without debug information, the handler's frames on top.
    let elsewhere = "\
Thread 1 (LWP 7):
#0  0x00007f11 in ?? () from /lib/x86_64-linux-gnu/libc.so.6
#1  0x00007f12 in raise () from /lib/x86_64-linux-gnu/libc.so.6
#2  0x00005612 in mitcad::report::(anonymous namespace)::onSignal(int) ()
#3  <signal handler called>
#4  0x00007f13 in abort () from /lib/x86_64-linux-gnu/libc.so.6
#5  0x00005613 in mitcad::sketch::SketchController::eventFilter(QObject*, QEvent*) ()
#6  0x00007f14 in somethingElse() () from /opt/libQt6Core.so.6
";
    assert_eq!(signature("mitcad", elsewhere).as_ref(), Some(&kind));
    // Another program, and another place of the same abort, are others.
    assert_ne!(signature("test_app", LIGHT).as_ref(), Some(&kind));
    let other = LIGHT.replace("SketchController::eventFilter", "SketchController::event");
    assert_ne!(signature("mitcad", &other).as_ref(), Some(&kind));
}

#[test]
fn a_common_abort_path_is_followed_to_mitcads_own_frame() {
    let through = |own: &str| {
        format!(
            "Thread 1 (LWP 7):\n\
             #0  0x1 in abort () from /lib/libc.so.6\n\
             #1  0x2 in std::terminate() () from /lib/libstdc++.so.6\n\
             #2  0x3 in __cxa_pure_virtual () from /lib/libstdc++.so.6\n\
             #3  0x4 in {own} ()\n"
        )
    };
    assert_ne!(
        signature("mitcad", &through("a::one()")),
        signature("mitcad", &through("a::two()"))
    );
}

#[test]
fn a_lost_stack_tells_no_kind() {
    assert_eq!(signature("mitcad", NEVER_READ), None);
    assert_eq!(signature("mitcad", ""), None);
    assert_eq!(
        signature(
            "mitcad",
            "Thread 1 (LWP 7):\n#0  0x1 in abort () from /l/libc.so.6\n#1  0x2 in ?? () from /l/libGL.so.1\n"
        ),
        None
    );
}

#[test]
fn the_handlers_frames_are_the_ui_failure_lines_too() {
    let script = include_str!("../../ui-failure-line.py");
    let start = script.find("HANDLER_FRAME = re.compile(").unwrap();
    let list = &script[start..start + script[start..].find("\n\n").unwrap()];
    // Its words, without the pattern's own signs.
    let mut rest = list
        .split_once('(')
        .unwrap()
        .1
        .replace("r\"", "")
        .replace(['"', '\n', ' '], "");
    for (word, _) in HANDLER_WORDS {
        assert!(rest.contains(word), "{word} is not in ui-failure-line.py");
        rest = rest.replacen(word, "", 1);
    }
    for library in ["libc\\.so\\.6", "libstdc\\+\\+\\.so\\.6"] {
        assert!(rest.contains(library), "{library}");
        rest = rest.replacen(library, "", 1);
    }
    let left: String = rest.chars().filter(char::is_ascii_alphabetic).collect();
    // What is left are the offsets' `0x`.
    assert_eq!(left.replace('x', ""), "", "not in HANDLER_WORDS: {rest}");
}

const HOST: &str = "node-1";

fn said(claim: Claim) -> String {
    match claim {
        Claim::Other(said) => said,
        Claim::Taken(mark) => panic!("taken: {mark:?}"),
    }
}

fn taken(claim: Claim) -> Mark {
    match claim {
        Claim::Taken(mark) => mark,
        Claim::Other(said) => panic!("not taken: {said}"),
    }
}

#[test]
fn one_crash_of_a_kind_reads_it_in_full() {
    let dir = dir("claims");
    let file = Path::new("/logs/ui-a.crash-full-1.txt");
    let first = taken(claim(&dir, "k", HOST, file, 1000));
    // Side by side with it: the others name its file, and use no try.
    for _ in 0..3 {
        let said = said(claim(&dir, "k", HOST, Path::new("/logs/b"), 1010));
        assert!(said.starts_with("/logs/ui-a.crash-full-1.txt"), "{said}");
    }
    // Another kind is its own.
    taken(claim(&dir, "other", HOST, file, 1010));
    first.done(file);
    let said = said(claim(&dir, "k", HOST, Path::new("/logs/b"), 99_999));
    assert_eq!(said, "/logs/ui-a.crash-full-1.txt (the same crash)");
    let _ = fs::remove_dir_all(&dir);
}

/// `host` says "this machine" where the system names none.
#[test]
fn a_mark_keeps_a_hosts_name_and_a_path_with_spaces_whole() {
    let dir = dir("spaces");
    let file = Path::new("/logs of a run/ui-a.crash-full-1.txt");
    taken(claim(&dir, "k", "this machine", file, 1000));
    assert_eq!(
        said(claim(&dir, "k", HOST, Path::new("/logs/b"), 1010)),
        "/logs of a run/ui-a.crash-full-1.txt (the same crash, being read on this machine)"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_or_lost_try_leaves_the_next_and_three_are_all() {
    let dir = dir("tries");
    let file = Path::new("/logs/a");
    taken(claim(&dir, "k", HOST, file, 1000)).failed("refused");
    let second = taken(claim(&dir, "k", HOST, file, 1001));
    assert!(second.path.ends_with("k.try-2"));
    // Its host was lost: it says nothing more.
    said(claim(&dir, "k", HOST, file, 1001 + CLAIM_AGE));
    taken(claim(&dir, "k", HOST, file, 1002 + CLAIM_AGE)).failed("killed");
    let last = said(claim(&dir, "k", HOST, file, 5000));
    assert!(last.contains("3 tries"), "{last}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_ended_checks_folder_is_never_made_again() {
    let dir = dir("ended").join("run-1");
    let said = said(claim(&dir, "k", HOST, Path::new("/logs/a"), 1));
    assert!(said.starts_with("not run: "), "{said}");
    assert!(!dir.exists());
    let _ = fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn two_first_stages_run_at_once_on_a_host() {
    let dir = dir("slots");
    let reader = Reader::new(Place::Runner, |_| None, None, &NEVER);
    let one = take_slot(&dir, Duration::ZERO, &reader).unwrap();
    let _two = take_slot(&dir, Duration::ZERO, &reader).unwrap();
    assert!(take_slot(&dir, Duration::ZERO, &reader).is_none());
    // Free at once, also while a program that another thread is starting
    // still has its copy of the file (as this one, of the same open file).
    let copy = one.0.try_clone().unwrap();
    drop(one);
    assert!(take_slot(&dir, Duration::ZERO, &reader).is_some());
    drop(copy);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn every_wait_ends_with_the_test() {
    let dir = dir("ends");
    let ended = AtomicBool::new(true);
    let reader = Reader::new(Place::Node, |_| None, None, &ended);
    let _one = take_slot(&dir, Duration::ZERO, &reader).unwrap();
    let _two = take_slot(&dir, Duration::ZERO, &reader).unwrap();
    let start = Instant::now();
    assert!(take_slot(&dir, SLOT_WAIT, &reader).is_none());
    let refused = retried(SLOT_WAIT, &reader, || Ok(Ran::Refused("no".into()))).unwrap();
    assert_eq!(refused, Ran::Refused("no".into()));
    // So does the test's time limit.
    let reader = Reader::new(Place::Node, |_| None, Some(Instant::now()), &NEVER);
    assert!(take_slot(&dir, SLOT_WAIT, &reader).is_none());
    assert!(start.elapsed() < Duration::from_secs(10));
    let _ = fs::remove_dir_all(&dir);
}

/// A crash of a large program, read with stand-ins: gdb prints `LIGHT` for
/// a copy, the program's or a library's in the tree it is given, and `FULL
/// FRAMES` for the program itself.
#[cfg(unix)]
struct Crash {
    dir: PathBuf,
    program: PathBuf,
    /// The libraries its dump names.
    files: Vec<String>,
    booking: PathBuf,
    tools: Tools,
}

#[cfg(unix)]
impl Crash {
    /// `booking`: the booking command's script (`$*` its arguments).
    fn new(name: &str, booking: &str) -> Crash {
        use crate::test_program::write_program;
        let dir = dir(name);
        for folder in ["marks", "logs", "slots"] {
            fs::create_dir(dir.join(folder)).unwrap();
        }
        let program = dir.join("mitcad");
        fs::write(&program, elf(&[(".debug_info", 755 * MIB)])).unwrap();
        fs::write(dir.join("light.txt"), LIGHT).unwrap();
        let gdb = dir.join("gdb");
        write_program(
            &gdb,
            &format!(
                "#!/bin/sh\ncd '{0}'\necho \"$*\" >> gdb.txt\n\
                 case \"$*\" in *.nodebug*|*'set sysroot '*) cat light.txt ;; *) printf 'Thread 1:\\n#0  FULL FRAMES\\n' ;; esac\n",
                dir.display()
            ),
        );
        let command = dir.join("book");
        write_program(
            &command,
            &format!(
                "#!/bin/sh\necho \"$*\" >> '{}/book.txt'\n{booking}\n",
                dir.display()
            ),
        );
        Crash {
            tools: Tools {
                gdb,
                slots: dir.join("slots"),
                scopes: || false,
                full_wait: Duration::ZERO,
            },
            dir,
            program,
            files: Vec::new(),
            booking: command,
        }
    }

    fn reader(&self, place: Place, booking: bool) -> Reader<'static> {
        Reader {
            place,
            booking: booking.then(|| self.booking.clone()),
            markers: Some(self.dir.join("marks")),
            deadline: None,
            ended: &NEVER,
            tools: self.tools.clone(),
        }
    }

    /// The `n`-th test's crash: what its file says.
    fn read(&self, n: u32, reader: &Reader) -> String {
        let core = self.dir.join("core");
        fs::write(&core, "x").unwrap();
        let prefix = self.dir.join("logs").join(format!("ui-{n}"));
        let path = prefix.with_extension("crash-1.txt");
        let mut out = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(&path)
            .unwrap();
        let program = Some(self.program.as_path());
        read(program, &self.files, &core, &mut out, &prefix, reader).unwrap();
        fs::read_to_string(&path).unwrap()
    }

    fn lines(&self, file: &str) -> Vec<String> {
        let text = fs::read_to_string(self.dir.join(file)).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// The copies in the run's folder.
    fn copies(&self) -> Vec<PathBuf> {
        let marks = fs::read_dir(self.dir.join("marks")).unwrap().flatten();
        marks
            .map(|e| e.path())
            .filter(|path| path.extension().is_some_and(|x| x == "nodebug"))
            .collect()
    }

    fn full_files(&self) -> Vec<String> {
        fs::read_dir(self.dir.join("logs"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".crash-full-"))
            .collect()
    }
}

#[cfg(unix)]
impl Drop for Crash {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Runs what stands after `--`.
#[cfg(unix)]
const RUNS: &str = "while [ \"$1\" != -- ]; do shift; done; shift; exec \"$@\"";
/// Refuses the full gdb, and runs the rest.
#[cfg(unix)]
const NO_FULL: &str =
    "case \"$*\" in *'--what gdb-'*) echo 'refused: no room for 7051 MiB'; exit 75 ;; esac
while [ \"$1\" != -- ]; do shift; done; shift; exec \"$@\"";

#[cfg(unix)]
#[test]
fn a_nodes_crashes_are_booked_and_one_is_read_in_full() {
    let crash = Crash::new("booked", RUNS);
    let reader = crash.reader(Place::Node, true);
    let first = crash.read(1, &reader);
    assert!(first.contains("SketchController::eventFilter"), "{first}");
    let full = crash.full_files();
    assert_eq!(full.len(), 1, "{full:?}");
    assert!(first.contains(&full[0]), "{first}");
    let text = fs::read_to_string(crash.dir.join("logs").join(&full[0])).unwrap();
    assert!(text.contains("FULL FRAMES"), "{text}");
    // The next one names it; the copy is made once.
    let copies = crash.copies();
    assert_eq!(copies.len(), 1, "{copies:?}");
    let made = |copy: &Path| fs::metadata(copy).unwrap().modified().unwrap();
    let first_made = made(&copies[0]);
    let second = crash.read(2, &reader);
    assert!(
        second.contains(&format!("{} (the same crash)", full[0])),
        "{second}"
    );
    assert_eq!(crash.full_files(), full);
    assert_eq!(crash.copies(), copies);
    assert_eq!(made(&copies[0]), first_made);
    let booked = crash.lines("book.txt");
    let what: Vec<&str> = booked
        .iter()
        .filter_map(|line| line.split("--what ").nth(1)?.split(' ').next())
        .collect();
    assert_eq!(what, ["gdb1-mitcad", "gdb-mitcad#768", "gdb1-mitcad"]);
    assert!(booked[1].contains("--mib 7051 "), "{}", booked[1]);
    // No gdb left the unwind tables unread.
    assert!(
        crash
            .lines("gdb.txt")
            .iter()
            .all(|l| !l.contains("-readnever"))
    );
}

#[cfg(unix)]
#[test]
fn a_refused_booking_keeps_the_names() {
    let crash = Crash::new("refused", NO_FULL);
    let reader = crash.reader(Place::Node, true);
    let text = crash.read(1, &reader);
    assert!(text.contains("SketchController::eventFilter"), "{text}");
    assert!(text.contains("not run: no room for 7051 MiB on "), "{text}");
    assert_eq!(crash.full_files(), Vec::<String>::new());
    // The try is used, the next crash has the next one.
    let marks = crash.dir.join("marks");
    let kind = signature("mitcad", LIGHT).unwrap();
    let tried = fs::read_to_string(marks.join(format!("{kind}.try-1"))).unwrap();
    assert!(tried.starts_with("failed not run: no room"), "{tried}");
}

#[cfg(unix)]
#[test]
fn a_gdb_killed_at_its_limit_says_so() {
    let crash = Crash::new(
        "killed",
        "case \"$*\" in *'--what gdb-'*) echo '#0  part'; exit 137 ;; esac
while [ \"$1\" != -- ]; do shift; done; shift; exec \"$@\"",
    );
    let text = crash.read(1, &crash.reader(Place::Node, true));
    assert!(
        text.contains("gdb was killed for the memory it took"),
        "{text}"
    );
    let full = crash.full_files();
    let part = fs::read_to_string(crash.dir.join("logs").join(&full[0])).unwrap();
    assert!(
        part.contains("#0  part") && part.contains("killed"),
        "{part}"
    );
    assert!(
        !crash
            .dir
            .join("marks")
            .read_dir()
            .unwrap()
            .flatten()
            .any(|e| { e.path().extension().is_some_and(|x| x == "done") })
    );
}

#[cfg(unix)]
#[test]
fn a_node_without_scopes_runs_nothing_unbooked() {
    let crash = Crash::new("no-scopes", RUNS);
    let text = crash.read(1, &crash.reader(Place::Node, false));
    assert!(
        text.contains("systemd-run --user starts no scope"),
        "{text}"
    );
    assert_eq!(crash.lines("gdb.txt"), Vec::<String>::new());
    assert_eq!(crash.full_files(), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn a_test_librarys_crash_is_read_by_names_only() {
    let crash = Crash::new("library", RUNS);
    let text = crash.read(1, &crash.reader(Place::Library, true));
    assert!(text.contains("SketchController::eventFilter"), "{text}");
    assert!(
        text.contains("not run inside a test's own time limit"),
        "{text}"
    );
    // Its machine leaves room for it: nothing is booked, no try is used.
    assert_eq!(crash.lines("book.txt"), Vec::<String>::new());
    assert!(
        !fs::read_dir(crash.dir.join("marks"))
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".try-"))
    );
}

#[cfg(unix)]
#[test]
fn near_the_time_limit_only_the_names_are_read() {
    let crash = Crash::new("late", RUNS);
    let mut reader = crash.reader(Place::Node, true);
    reader.deadline = Some(Instant::now() + Duration::from_secs(60));
    let text = crash.read(1, &reader);
    assert!(text.contains("SketchController::eventFilter"), "{text}");
    assert!(text.contains("too near the test's time limit"), "{text}");
}

#[cfg(unix)]
#[test]
fn without_a_copy_the_stack_is_not_trusted() {
    let crash = Crash::new("no-copy", RUNS);
    // A folder stands where the copy is written.
    let program = fs::canonicalize(&crash.program).unwrap();
    let part = copy_of(&program, &crash.dir.join("marks"))
        .unwrap()
        .with_extension("part");
    fs::create_dir(&part).unwrap();
    let text = crash.read(1, &crash.reader(Place::Node, true));
    assert!(text.contains("without unwind tables"), "{text}");
    assert!(crash.lines("gdb.txt")[0].contains("-readnever"));
    assert!(
        text.contains("The full backtrace, with lines and arguments: not run"),
        "{text}"
    );
    // The next crash does not try the copy again.
    fs::remove_dir(&part).unwrap();
    let next = crash.read(2, &crash.reader(Place::Node, true));
    assert!(next.contains("the copy was not made"), "{next}");
    assert_eq!(crash.copies(), Vec::<PathBuf>::new());
}

#[cfg(unix)]
#[test]
fn a_machine_of_its_own_reads_every_dump_in_full() {
    let crash = Crash::new("own", RUNS);
    let mut reader = crash.reader(Place::Runner, false);
    reader.markers = None;
    for n in 1..=2 {
        let text = crash.read(n, &reader);
        assert!(text.contains("FULL FRAMES"), "{text}");
    }
    assert_eq!(crash.lines("book.txt"), Vec::<String>::new());
    assert_eq!(crash.copies(), Vec::<PathBuf>::new());
}

/// The geometry tests of mitcad#6337: a program of 0.3 MiB of debug
/// information that loads the kernel's library with 164 MiB of it. gdb read
/// both as they are within 512 MiB and was killed.
#[cfg(unix)]
#[test]
fn a_small_programs_large_library_is_read_from_a_copy() {
    let mut crash = Crash::new("library-copy", RUNS);
    let library = crash.dir.join("libkernel.so");
    let small = crash.dir.join("libsmall.so");
    fs::write(&crash.program, elf(&[(".debug_info", MIB / 3)])).unwrap();
    let sections = [(".debug_info", 164 * MIB), (".strtab", 291 * MIB)];
    fs::write(&library, elf(&sections)).unwrap();
    fs::write(&small, elf(&[(".debug_info", 4 * MIB)])).unwrap();
    // gdb names the library by its place in the tree.
    let named = LIGHT.replace("<build>/lib/libQt6Core.so.6", "@TREE@/libkernel.so");
    fs::write(crash.dir.join("named.txt"), named).unwrap();
    let dir = crash.dir.display().to_string();
    crate::test_program::write_program(
        &crash.tools.gdb,
        &format!(
            "#!/bin/sh\ncd '{dir}'\nargs=\"$*\"\necho \"$args\" >> gdb.txt\n\
             tree=\"${{args#*set sysroot }}\"\n\
             if [ \"$tree\" = \"$args\" ]; then printf 'Thread 1:\\n#0  FULL FRAMES\\n'; exit 0; fi\n\
             place=\"${{tree%% -*}}$(pwd -P)\"\n\
             readlink \"$place/libkernel.so\" >> links.txt\n\
             readlink \"$place/libsmall.so\" >> links.txt\n\
             sed \"s|@TREE@|$place|\" named.txt\n"
        ),
    );
    crash.files = [&crash.program, &library, &small]
        .map(|file| file.display().to_string())
        .to_vec();
    let text = crash.read(1, &crash.reader(Place::Node, true));
    assert!(text.contains("SketchController::eventFilter"), "{text}");
    assert!(text.contains("debug information: libkernel.so."), "{text}");
    // The library by its own path, not the tree's, which is gone.
    let own = fs::canonicalize(&library).unwrap();
    assert!(text.contains(&format!(" at {}\n", own.display())), "{text}");
    assert!(!text.contains("/marks/tree-"), "{text}");
    let left = fs::read_dir(crash.dir.join("marks")).unwrap().flatten();
    let left: Vec<String> = left
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!left.iter().any(|n| n.starts_with("tree-")), "{left:?}");
    // gdb found the copy in the library's place, and the small one itself.
    let links = crash.lines("links.txt");
    assert!(links[0].contains("/marks/libkernel.so-"), "{links:?}");
    assert!(links[0].ends_with(".nodebug"), "{links:?}");
    assert!(links[1].ends_with("/libsmall.so"), "{links:?}");
    // Booked: 256 MiB, 9 for each MiB of debug information left (4.3) and 6
    // for each of symbols; the full one with all of it.
    let booked = crash.lines("book.txt");
    let what: Vec<&str> = booked
        .iter()
        .filter_map(|line| line.split("--mib ").nth(1)?.split(" --timeout").next())
        .collect();
    assert_eq!(
        what,
        ["2041 --what gdb1-mitcad", "3517 --what gdb-mitcad#192"]
    );
    assert_eq!(crash.full_files().len(), 1);
}

/// The browser helper: a library with 2 MiB of `.debug_info` whose symbols
/// alone are over a small gdb's memory.
#[cfg(unix)]
#[test]
fn a_librarys_symbols_count_too() {
    assert!(need(2 * MIB, 188 * MIB) > SMALL_CAP);
    // What was measured fits what is booked (`need`).
    assert!(need(2 * MIB, 188 * MIB) >= 1350);
    assert!(need(0, 188 * MIB) >= 1211);
    assert!(need(755 * MIB, 340 * MIB) >= 7747);
    assert!(need(0, 340 * MIB) >= 1521);
}

/// Nothing to leave out of a copy, and too much for a small gdb: as it is,
/// with its memory booked.
#[cfg(unix)]
#[test]
fn a_middling_program_is_read_as_it_is_within_its_own_need() {
    let crash = Crash::new("middling", RUNS);
    fs::write(&crash.program, elf(&[(".debug_info", 40 * MIB)])).unwrap();
    let text = crash.read(1, &crash.reader(Place::Node, true));
    assert!(text.contains("FULL FRAMES"), "{text}");
    let booked = crash.lines("book.txt");
    assert_eq!(booked.len(), 1, "{booked:?}");
    assert!(
        booked[0].contains("--mib 616 --what gdb1-mitcad "),
        "{booked:?}"
    );
    assert_eq!(crash.copies(), Vec::<PathBuf>::new());
}

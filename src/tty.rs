//! The terminal koalaty runs in: what is switched on for the TUI, how all
//! of it is switched off again, and the panic hook that does so before it
//! says what went wrong.

use anyhow::Result;
use crossterm::cursor::{SetCursorStyle, Show};
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, EnableBracketedPaste, EnableFocusChange, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::DefaultTerminal;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// The terminal is in raw mode on the alternate screen.
static ENTERED: AtomicBool = AtomicBool::new(false);
/// The keyboard enhancement flags were pushed.
static KITTY: AtomicBool = AtomicBool::new(false);
static PANICKED: AtomicBool = AtomicBool::new(false);

/// Takes the terminal over for the TUI. Returns it and whether it speaks the kitty keyboard protocol.
pub fn enter() -> Result<(DefaultTerminal, bool)> {
    enable_raw_mode()?;
    ENTERED.store(true, Ordering::SeqCst);
    let entered = switch_on();
    if entered.is_err() {
        leave();
    }
    entered
}

fn switch_on() -> Result<(DefaultTerminal, bool)> {
    let mut out = std::io::stdout();
    crossterm::execute!(out, EnterAlternateScreen)?;
    let terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout()))?;
    // Without the kitty keyboard protocol ctrl+; never arrives, so input mode ends on ctrl+\ instead.
    let kitty = crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false);
    crossterm::execute!(out, EnableBracketedPaste, EnableFocusChange)?;
    if kitty {
        crossterm::execute!(out, PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES))?;
        KITTY.store(true, Ordering::SeqCst);
    }
    Ok((terminal, kitty))
}

/// Gives the terminal back as it was: the keyboard flags, bracketed paste,
/// focus reports, the cursor, the alternate screen and raw mode. Does
/// nothing when koalaty does not hold the terminal, so it is safe to call twice.
pub fn leave() {
    if !ENTERED.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut out = std::io::stdout();
    // The flags belong to the alternate screen: they go before it does.
    if KITTY.swap(false, Ordering::SeqCst) {
        let _ = crossterm::execute!(out, PopKeyboardEnhancementFlags);
    }
    let _ = crossterm::execute!(out, DisableBracketedPaste, DisableFocusChange, SetCursorStyle::DefaultUserShape, Show);
    let _ = crossterm::execute!(out, LeaveAlternateScreen);
    let _ = disable_raw_mode();
    let _ = out.flush();
}

/// The signals that ask koalaty to end: SIGTERM from a kill, SIGHUP when the terminal's window closes, and
/// SIGINT and SIGQUIT, which only a `kill` sends: in raw mode `ctrl+c` and `ctrl+\` are keys.
pub struct Signals {
    term: tokio::signal::unix::Signal,
    hup: tokio::signal::unix::Signal,
    int: tokio::signal::unix::Signal,
    quit: tokio::signal::unix::Signal,
}

impl Signals {
    /// Starts to listen. From here on these signals no longer end the process by themselves.
    pub fn listen() -> std::io::Result<Signals> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Signals {
            term: signal(SignalKind::terminate())?,
            hup: signal(SignalKind::hangup())?,
            int: signal(SignalKind::interrupt())?,
            quit: signal(SignalKind::quit())?,
        })
    }

    /// Waits for one of them, and gives its name.
    pub async fn next(&mut self) -> &'static str {
        tokio::select! {
            _ = self.term.recv() => "SIGTERM",
            _ = self.hup.recv() => "SIGHUP",
            _ = self.int.recv() => "SIGINT",
            _ = self.quit.recv() => "SIGQUIT",
        }
    }
}

/// The signal that asked koalaty to end, as its number. 0 while there was none.
static SIGNAL: AtomicI32 = AtomicI32::new(0);

/// The number of a signal by its name.
fn number(signal: &str) -> i32 {
    match signal {
        "SIGHUP" => 1,
        "SIGINT" => 2,
        "SIGQUIT" => 3,
        _ => 15,
    }
}

/// The status a process ends with after a signal, as a shell counts it: 143 for SIGTERM, 129 for SIGHUP, 130
/// for SIGINT and 131 for SIGQUIT.
pub fn status_after(signal: &str) -> i32 {
    128 + number(signal)
}

/// The signal that asked koalaty to end, if one did.
pub fn signalled() -> Option<&'static str> {
    match SIGNAL.load(Ordering::SeqCst) {
        0 => None,
        1 => Some("SIGHUP"),
        2 => Some("SIGINT"),
        3 => Some("SIGQUIT"),
        _ => Some("SIGTERM"),
    }
}

/// Listens for SIGTERM, SIGHUP, SIGINT and SIGQUIT in a task of its own. A signal tells the event loop, through what this gives,
/// to end as on `Q`. The loop has `grace` for that: then, or at a second signal, the terminal is given back and
/// the process ends, whatever the loop waits for. So a kill works while a call to the core hangs.
pub fn watch_signals(grace: std::time::Duration) -> std::io::Result<std::sync::Arc<tokio::sync::Notify>> {
    let mut signals = Signals::listen()?;
    let stop = std::sync::Arc::new(tokio::sync::Notify::new());
    let told = stop.clone();
    tokio::spawn(async move {
        let signal = signals.next().await;
        SIGNAL.store(number(signal), Ordering::SeqCst);
        log_info!("{signal}: ending");
        // Kept for a loop that is not waiting right now.
        told.notify_one();
        tokio::select! {
            _ = tokio::time::sleep(grace) => {}
            _ = signals.next() => {}
        }
        end_after_signal(signal, false);
    });
    Ok(stop)
}

/// Gives the terminal back and ends the process with the status of the signal. `closed` says whether koalaty
/// closed its channels and plugins first. The core keeps every terminal running either way.
pub fn end_after_signal(signal: &str, closed: bool) -> ! {
    leave();
    log_info!("ended by {signal}{}", if closed { "" } else { ", before everything was closed" });
    std::process::exit(status_after(signal));
}

/// What a panic carried, as text.
fn payload(info: &std::panic::PanicHookInfo) -> String {
    let payload = info.payload();
    let text = payload
        .downcast_ref::<&str>()
        .map(|text| text.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned());
    text.unwrap_or_else(|| "no message".to_string())
}

/// What is printed after a crash, once the terminal is back.
fn farewell(message: &str, place: &str, written: Option<&std::path::Path>) -> String {
    let details = match written {
        Some(file) => format!("The details are in {}. Please add that file to a bug report.", file.display()),
        None => format!("The details could not be written to {}.", crate::log::path().display()),
    };
    format!("koalaty crashed: {message} ({place})\n{details}")
}

/// Makes a panic anywhere, also in a background task, give the terminal
/// back, write itself with a backtrace to the log and say where the log
/// is. Koalaty then ends: a TUI that goes on after a failed task draws on a
/// terminal it no longer holds.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        if PANICKED.swap(true, Ordering::SeqCst) {
            return;
        }
        // Held until the process ends: the event loop may be drawing in another thread, and a frame that comes
        // after the terminal is given back would hide the cursor again.
        let _screen = std::io::stdout().lock();
        leave();
        let message = payload(info);
        let place = info.location().map_or("unknown place".to_string(), |at| format!("{}:{}", at.file(), at.line()));
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let trace = std::backtrace::Backtrace::force_capture();
        let text =
            format!("koalaty {} panicked in thread {thread} at {place}: {message}\n{trace}", env!("CARGO_PKG_VERSION"));
        let written = crate::log::crash(&text);
        // Not eprintln: that panics again when the terminal is gone.
        let _ = writeln!(std::io::stderr(), "{}", farewell(&message, &place, written.as_deref()));
        std::process::exit(101);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_kill_and_a_hangup_are_heard_instead_of_ending_the_process() {
        let mut signals = Signals::listen().unwrap();
        for (flag, name) in [("-TERM", "SIGTERM"), ("-HUP", "SIGHUP"), ("-INT", "SIGINT"), ("-QUIT", "SIGQUIT")] {
            let sent =
                std::process::Command::new("kill").args([flag, &std::process::id().to_string()]).status().unwrap();
            assert!(sent.success());
            let heard = tokio::time::timeout(std::time::Duration::from_secs(5), signals.next()).await;
            assert_eq!(heard, Ok(name));
        }
    }

    #[test]
    fn a_signal_ends_with_the_status_a_shell_gives_it() {
        assert_eq!((status_after("SIGTERM"), status_after("SIGHUP")), (143, 129));
        assert_eq!((status_after("SIGINT"), status_after("SIGQUIT")), (130, 131));
    }

    #[test]
    fn leaving_a_terminal_that_was_not_taken_does_nothing() {
        // Nothing is written to the test's own terminal.
        assert!(!ENTERED.load(Ordering::SeqCst));
        leave();
        assert!(!ENTERED.load(Ordering::SeqCst) && !KITTY.load(Ordering::SeqCst));
    }

    #[test]
    fn a_crash_says_what_happened_and_where_the_log_is() {
        let own = std::path::Path::new("/state/koalaty/crash-2026-01-31T12-00-00.000Z.log");
        let said = farewell("index out of bounds", "src/ui.rs:12", Some(own));
        let details = "The details are in /state/koalaty/crash-2026-01-31T12-00-00.000Z.log. Please add that file to a bug report.";
        assert_eq!(said, format!("koalaty crashed: index out of bounds (src/ui.rs:12)\n{details}"));
        assert!(farewell("x", "y", None).ends_with("koalaty.log."));
        assert!(farewell("x", "y", None).contains("could not be written to "));
    }
}

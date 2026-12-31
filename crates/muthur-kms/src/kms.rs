//! The screen itself, through the kernel's mode setting (DRM/KMS), and the
//! console that lends it.
//!
//! The picture goes into a plain buffer of pixels in memory that the graphics
//! card shows ("dumb buffer"). Every card with a kernel driver has those, so
//! nothing here depends on a make of card or on 3D drivers. The processor
//! paints; the card only shows.
//!
//! A console in text mode keeps drawing its own text, so it is switched to
//! graphics mode for as long as the renderer runs, and back when it ends. On a
//! switch to another console (Ctrl+Alt+F2) the screen is handed over and taken
//! back, as the kernel asks.

use crate::backend::Target;
use crate::raster::{letter_size, Area};
use drm::buffer::{Buffer as _, DrmFourcc};
use drm::control::dumbbuffer::DumbBuffer;
use drm::control::{connector, crtc, framebuffer, ClipRect, Mode, ModeTypeFlags};
use drm::control::{Device as ControlDevice, ResourceHandles};
use drm::Device;
use signal_hook::consts::{SIGUSR1, SIGUSR2, SIGWINCH};
use signal_hook::iterator::Signals;
use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal, Write as _};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A graphics card, as the kernel offers it under `/dev/dri`.
struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Device for Card {}
impl ControlDevice for Card {}

/// What the renderer and the console switch share.
#[derive(Default)]
struct Shared {
    /// The screen is with another console: nothing is drawn.
    away: AtomicBool,
    /// The screen came back: it has to be set up and painted again.
    returned: AtomicBool,
}

/// A screen that shows a buffer of pixels.
pub struct Screen {
    card: Card,
    crtc: crtc::Handle,
    connector: connector::Handle,
    mode: Mode,
    /// What the console showed, to give it back.
    before: crtc::Info,
    framebuffer: framebuffer::Handle,
    buffer: Option<DumbBuffer>,
    shared: Arc<Shared>,
    /// For the user: which output, and its size.
    pub name: String,
    /// The height the screen says it has, in millimetres, if it says.
    pub millimetres: Option<u32>,
}

fn open(path: &str) -> io::Result<Card> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    Ok(Card(file))
}

/// The mode a screen prefers, or its first.
fn preferred(screen: &connector::Info) -> Option<Mode> {
    let modes = screen.modes();
    let preferred = modes
        .iter()
        .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED));
    preferred.or(modes.first()).copied()
}

/// The height a screen reports, in millimetres.
fn millimetres(screen: &connector::Info) -> Option<u32> {
    screen.size().map(|(_, height)| height)
}

/// What the kernel offers to draw on, in words: every graphics card, its
/// driver, its outputs and what is connected to them. Nothing on the screen
/// changes. This is for reports from machines the renderer was never tried
/// on.
pub fn screens() -> Vec<String> {
    let mut lines = Vec::new();
    for number in 0..8 {
        let path = format!("/dev/dri/card{number}");
        if !Path::new(&path).exists() {
            continue;
        }
        let card = match open(&path) {
            Ok(card) => card,
            Err(error) => {
                lines.push(format!("{path}: cannot be opened ({error})"));
                continue;
            }
        };
        let driver = card.get_driver().map_or_else(
            |error| format!("unknown ({error})"),
            |driver| driver.name().to_string_lossy().into_owned(),
        );
        lines.push(format!("{path}: driver {driver}"));
        let Ok(resources) = card.resource_handles() else {
            lines.push("  no mode setting".into());
            continue;
        };
        for handle in resources.connectors() {
            // No new look at the cable: on some screens that flickers.
            let Ok(screen) = card.get_connector(*handle, false) else {
                continue;
            };
            let line = match (screen.state(), preferred(&screen)) {
                (connector::State::Connected, Some(mode)) => {
                    let (width, height) = mode.size();
                    let size = screen.size().map_or_else(
                        || "size unknown".to_string(),
                        |(width, height)| format!("{width}x{height} mm"),
                    );
                    let letters = letter_size(usize::from(height), millimetres(&screen));
                    format!(
                        "connected, {width}x{height} at {} Hz, {size}, letters of {letters} pixels",
                        mode.vrefresh()
                    )
                }
                (connector::State::Connected, None) => "connected, but offers no mode".into(),
                (connector::State::Disconnected, _) => "not connected".into(),
                (connector::State::Unknown, _) => "cannot tell whether connected".into(),
            };
            lines.push(format!("  {screen}: {line}"));
        }
    }
    if lines.is_empty() {
        lines.push("no graphics card with kernel mode setting (/dev/dri/card*)".into());
    }
    lines
}

/// The first connected screen of the card and the mode it prefers.
fn connected(card: &Card, resources: &ResourceHandles) -> Option<(connector::Info, Mode)> {
    resources
        .connectors()
        .iter()
        .filter_map(|handle| card.get_connector(*handle, true).ok())
        .filter(|info| info.state() == connector::State::Connected)
        .find_map(|info| {
            let mode = preferred(&info)?;
            Some((info, mode))
        })
}

/// The part of the card that sends a picture to this screen: the one it uses
/// now, or the first that could.
fn output(
    card: &Card,
    resources: &ResourceHandles,
    screen: &connector::Info,
) -> Option<crtc::Handle> {
    let encoder = |handle| card.get_encoder(handle).ok();
    let current = screen.current_encoder().and_then(encoder);
    current.and_then(|encoder| encoder.crtc()).or_else(|| {
        screen
            .encoders()
            .iter()
            .filter_map(|handle| encoder(*handle))
            .find_map(|encoder| {
                resources
                    .filter_crtcs(encoder.possible_crtcs())
                    .first()
                    .copied()
            })
    })
}

impl Screen {
    /// Finds a graphics card with a screen connected and takes the screen
    /// over. The error says, for the user, why that was not possible.
    pub fn open() -> Result<Screen, String> {
        let mut reasons = Vec::new();
        for number in 0..8 {
            let path = format!("/dev/dri/card{number}");
            if Path::new(&path).exists() {
                match Screen::on(&path) {
                    Ok(screen) => return Ok(screen),
                    Err(reason) => reasons.push(format!("{path}: {reason}")),
                }
            }
        }
        if reasons.is_empty() {
            return Err("no graphics card with kernel mode setting (/dev/dri/card*)".into());
        }
        Err(reasons.join("; "))
    }

    fn on(path: &str) -> Result<Screen, String> {
        let said = |what: &str, error: io::Error| format!("{what} ({error})");
        let card = open(path).map_err(|error| said("cannot be opened", error))?;
        let resources = card
            .resource_handles()
            .map_err(|error| said("has no mode setting", error))?;
        let (screen, mode) = connected(&card, &resources).ok_or("no screen is connected to it")?;
        let crtc = output(&card, &resources, &screen).ok_or("no output for its screen")?;
        let before = card
            .get_crtc(crtc)
            .map_err(|error| said("its output cannot be read", error))?;

        let (width, height) = mode.size();
        let size = (u32::from(width), u32::from(height));
        let buffer = card
            .create_dumb_buffer(size, DrmFourcc::Xrgb8888, 32)
            .map_err(|error| said("no memory for the picture", error))?;
        let framebuffer = match card.add_framebuffer(&buffer, 24, 32) {
            Ok(framebuffer) => framebuffer,
            Err(error) => {
                let _ = card.destroy_dumb_buffer(buffer);
                return Err(said("the picture cannot be shown", error));
            }
        };
        let name = format!("{screen} {width}x{height} at {} Hz", mode.vrefresh());
        let screen = Screen {
            card,
            crtc,
            connector: screen.handle(),
            mode,
            before,
            framebuffer,
            buffer: Some(buffer),
            shared: Arc::default(),
            name,
            millimetres: millimetres(&screen),
        };
        // Refused when another program holds the screen: a desktop, or
        // kmscon on the console in front. Dropping the screen cleans up.
        screen
            .show()
            .map_err(|error| said("another program holds the screen", error))?;
        Ok(screen)
    }

    /// Puts the picture on the screen in the screen's own mode.
    fn show(&self) -> io::Result<()> {
        self.card.set_crtc(
            self.crtc,
            Some(self.framebuffer),
            (0, 0),
            &[self.connector],
            Some(self.mode),
        )
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (usize, usize) {
        let (width, height) = self.mode.size();
        (usize::from(width), usize::from(height))
    }

    /// Lets other consoles have the screen when the user switches to them,
    /// and takes it back on return. `console` is the console this runs on.
    pub fn follow_console_switches(&self, console: &Console) -> io::Result<()> {
        let card = Card(self.card.0.try_clone()?);
        let shared = Arc::clone(&self.shared);
        let mut signals = Signals::new([SIGUSR1, SIGUSR2])?;
        console.ask_before_switching()?;
        std::thread::spawn(move || {
            for signal in signals.forever() {
                if signal == SIGUSR1 {
                    // Leaving: stop drawing, let go of the screen, then agree.
                    shared.away.store(true, Ordering::SeqCst);
                    let _ = card.release_master_lock();
                    Console::answer(VT_RELEASED);
                } else {
                    // Back: confirm, take the screen, and have the loop
                    // paint everything again. A resize is what wakes it.
                    Console::answer(VT_ACKACQ);
                    let _ = card.acquire_master_lock();
                    shared.returned.store(true, Ordering::SeqCst);
                    shared.away.store(false, Ordering::SeqCst);
                    let _ = signal_hook::low_level::raise(SIGWINCH);
                }
            }
        });
        Ok(())
    }
}

impl Target for Screen {
    fn lost_picture(&mut self) -> bool {
        if self.shared.away.load(Ordering::SeqCst) {
            return false;
        }
        let returned = self.shared.returned.swap(false, Ordering::SeqCst);
        if returned {
            // The other console set its own mode and picture.
            let _ = self.show();
        }
        returned
    }

    fn update(&mut self, draw: &mut dyn FnMut(&mut [u8], usize) -> Vec<Area>) -> io::Result<()> {
        // While another console has the screen, what changes is kept for
        // the return.
        if self.shared.away.load(Ordering::SeqCst) {
            return Ok(());
        }
        let Some(buffer) = self.buffer.as_mut() else {
            return Ok(());
        };
        let pitch = buffer.pitch() as usize;
        let changed = {
            let mut pixels = self.card.map_dumb_buffer(buffer)?;
            draw(&mut pixels, pitch)
        };
        if !changed.is_empty() {
            let edge = |value: usize| value.min(usize::from(u16::MAX)) as u16;
            let clips: Vec<ClipRect> = changed
                .iter()
                .map(|area| {
                    ClipRect::new(
                        edge(area.x),
                        edge(area.y),
                        edge(area.right()),
                        edge(area.bottom()),
                    )
                })
                .collect();
            // Cards that keep a copy of the picture are told what changed.
            // The others show the buffer itself and refuse the call.
            let _ = self.card.dirty_framebuffer(self.framebuffer, &clips);
        }
        Ok(())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // The console gets back what it showed. All of this is best effort:
        // the kernel also tidies up when the card is closed.
        let _ = self.card.set_crtc(
            self.before.handle(),
            self.before.framebuffer(),
            self.before.position(),
            &[self.connector],
            self.before.mode(),
        );
        let _ = self.card.destroy_framebuffer(self.framebuffer);
        if let Some(buffer) = self.buffer.take() {
            let _ = self.card.destroy_dumb_buffer(buffer);
        }
    }
}

// The console's own controls, from <linux/kd.h> and <linux/vt.h>. They have
// been the same numbers since the first Linux consoles.
const KDSETMODE: libc::c_ulong = 0x4B3A;
const KDGETMODE: libc::c_ulong = 0x4B3B;
const KD_TEXT: libc::c_int = 0;
const KD_GRAPHICS: libc::c_int = 1;
const VT_SETMODE: libc::c_ulong = 0x5602;
const VT_RELDISP: libc::c_ulong = 0x5605;
const VT_AUTO: libc::c_char = 0;
const VT_PROCESS: libc::c_char = 1;
const VT_RELEASED: libc::c_int = 1;
const VT_ACKACQ: libc::c_int = 2;

/// `struct vt_mode`: who decides about a switch to another console.
#[repr(C)]
struct SwitchMode {
    mode: libc::c_char,
    waitv: libc::c_char,
    release_signal: libc::c_short,
    acquire_signal: libc::c_short,
    unused: libc::c_short,
}

/// The console this program was started on, in graphics mode. Dropping it
/// gives the console back to its text.
pub struct Console(());

impl Console {
    fn descriptor() -> libc::c_int {
        io::stdin().as_raw_fd()
    }

    /// Switches the console from text to graphics, so that it stops painting
    /// its own text over the picture. Fails, with the reason for the user,
    /// where there is no console to switch: in a terminal window, over a
    /// remote login, inside kmscon or tmux.
    pub fn take() -> Result<Console, String> {
        const NOT_A_CONSOLE: &str = "this is not a console of the machine itself";
        if !io::stdin().is_terminal() {
            return Err(NOT_A_CONSOLE.into());
        }
        let mut mode: libc::c_int = -1;
        // SAFETY: KDGETMODE writes one int through the pointer, which points
        // to an int that lives until the call returns.
        let answered = unsafe { libc::ioctl(Self::descriptor(), KDGETMODE, &mut mode) } == 0;
        if !answered {
            return Err(NOT_A_CONSOLE.into());
        }
        if mode != KD_TEXT {
            return Err("the console is already showing graphics".into());
        }
        // SAFETY: KDSETMODE takes its argument by value.
        if unsafe { libc::ioctl(Self::descriptor(), KDSETMODE, KD_GRAPHICS) } != 0 {
            let error = io::Error::last_os_error();
            return Err(format!("the console cannot show graphics ({error})"));
        }
        // A crash must not leave a console that shows nothing.
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            Console::give_back();
            report(panic);
        }));
        Ok(Console(()))
    }

    /// Back to text, and to switching consoles without asking. Safe to call
    /// more than once.
    pub fn give_back() {
        let automatic = SwitchMode {
            mode: VT_AUTO,
            waitv: 0,
            release_signal: 0,
            acquire_signal: 0,
            unused: 0,
        };
        // SAFETY: VT_SETMODE reads one `struct vt_mode` through the pointer,
        // and KDSETMODE takes its argument by value.
        unsafe {
            libc::ioctl(Self::descriptor(), VT_SETMODE, &automatic);
            libc::ioctl(Self::descriptor(), KDSETMODE, KD_TEXT);
        }
    }

    /// Has the kernel ask, with a signal, before it switches away from this
    /// console and after it switched back.
    fn ask_before_switching(&self) -> io::Result<()> {
        let asked = SwitchMode {
            mode: VT_PROCESS,
            waitv: 0,
            release_signal: SIGUSR1 as libc::c_short,
            acquire_signal: SIGUSR2 as libc::c_short,
            unused: 0,
        };
        // SAFETY: VT_SETMODE reads one `struct vt_mode` through the pointer.
        match unsafe { libc::ioctl(Self::descriptor(), VT_SETMODE, &asked) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Answers the kernel's question about a switch.
    fn answer(answer: libc::c_int) {
        // SAFETY: VT_RELDISP takes its argument by value.
        unsafe {
            libc::ioctl(Self::descriptor(), VT_RELDISP, answer);
        }
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        Console::give_back();
    }
}

/// The console as it was before the program touched it, to put it back after
/// a crash that left it showing nothing and taking no ordinary keys.
pub struct Before {
    /// It was a console of the machine, showing text.
    text_console: bool,
    /// How it handled keys, where the program runs on a terminal at all.
    keys: Option<libc::termios>,
}

impl Before {
    /// Looks at the console. Changes nothing.
    pub fn remember() -> Before {
        let mut mode: libc::c_int = -1;
        // SAFETY: KDGETMODE writes one int through the pointer, which points
        // to an int that lives until the call returns.
        let answered = unsafe { libc::ioctl(Console::descriptor(), KDGETMODE, &mut mode) } == 0;
        // SAFETY: termios is plain numbers, so all zeroes is a valid value,
        // and tcgetattr writes one of them through the pointer.
        let keys = unsafe {
            let mut keys: libc::termios = std::mem::zeroed();
            (libc::tcgetattr(Console::descriptor(), &mut keys) == 0).then_some(keys)
        };
        Before {
            text_console: answered && mode == KD_TEXT,
            keys,
        }
    }

    /// Puts the console back: text instead of graphics, keys as they were,
    /// the screen that was there before the interface, a cursor.
    pub fn restore(&self) {
        if self.text_console {
            Console::give_back();
        }
        if let Some(keys) = &self.keys {
            // SAFETY: tcsetattr reads one termios through the pointer.
            unsafe {
                libc::tcsetattr(Console::descriptor(), libc::TCSANOW, keys);
            }
            // Leave the interface's own screen and show the cursor again.
            let mut out = io::stdout();
            let _ = out.write_all(b"\x1b[?1049l\x1b[?25h");
            let _ = out.flush();
        }
    }
}

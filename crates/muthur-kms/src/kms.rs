//! The screen itself, through the kernel's mode setting (DRM/KMS), and the
//! console that lends it.
//!
//! The picture goes into plain buffers of pixels in memory that the graphics
//! card shows ("dumb buffers"). Every card with a kernel driver has those, so
//! nothing here depends on a make of card or on 3D drivers. The processor
//! paints; the card only shows.
//!
//! Each screen has two buffers. A frame is finished in the one that is not
//! shown, and the card swaps the two between two pictures of the screen, so
//! that no half-drawn frame is ever seen. A card that cannot swap gets one
//! buffer and is told what changed in it.
//!
//! Every connected screen of every card shows the interface: the first one
//! decides its size, the others show the same picture, made to fit.
//!
//! A console in text mode keeps drawing its own text, so it is switched to
//! graphics mode for as long as the renderer runs, and back when it ends. On a
//! switch to another console (Ctrl+Alt+F2) the screen is handed over and taken
//! back, as the kernel asks.

use crate::backend::Target;
use crate::raster::{copy_fitted, fitted, letter_size, Area};
use drm::buffer::{Buffer as _, DrmFourcc};
use drm::control::dumbbuffer::DumbBuffer;
use drm::control::{connector, crtc, framebuffer, ClipRect, Event, Mode, ModeTypeFlags};
use drm::control::{Device as ControlDevice, PageFlipFlags, ResourceHandles};
use drm::Device;
use signal_hook::consts::{SIGUSR1, SIGUSR2, SIGWINCH};
use signal_hook::iterator::Signals;
use std::cell::Cell;
use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal, Write as _};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

/// One buffer of pixels the card can show.
struct Picture {
    pixels: DumbBuffer,
    framebuffer: framebuffer::Handle,
    /// What changed in the interface since this buffer was last drawn into.
    stale: Vec<Area>,
}

/// One screen, and the part of its card that feeds it.
struct Output {
    /// Which of the cards it is on.
    card: usize,
    crtc: crtc::Handle,
    connector: connector::Handle,
    mode: Mode,
    /// What the console showed, to give it back.
    before: crtc::Info,
    /// Two where the card swaps buffers, else one.
    pictures: Vec<Picture>,
    /// The buffer on the screen.
    shown: usize,
    /// What was drawn into the other buffer and has not been shown yet.
    waiting: Vec<Area>,
}

impl Output {
    fn size(&self) -> (usize, usize) {
        let (width, height) = self.mode.size();
        (usize::from(width), usize::from(height))
    }

    fn whole(&self) -> Area {
        let (width, height) = self.size();
        Area {
            x: 0,
            y: 0,
            width,
            height,
        }
    }
}

/// The screens that show the interface.
/// How the frames got onto the screens, for `MUTHUR_KMS_REPORT`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Frames that were drawn, on any screen.
    pub frames: u64,
    /// Buffers swapped between two pictures of a screen.
    pub swapped: u64,
    /// Frames that waited for the swap before them.
    pub late: u64,
    /// Frames drawn straight into the buffer on the screen.
    pub direct: u64,
}

pub struct Screen {
    cards: Vec<Card>,
    outputs: Vec<Output>,
    shared: Arc<Shared>,
    counts: Counts,
    /// For the user: which output, and its size.
    pub name: String,
    /// The height the first screen says it has, in millimetres, if it says.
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

/// The paths the kernel gives graphics cards.
fn card_paths() -> impl Iterator<Item = String> {
    (0..8)
        .map(|number| format!("/dev/dri/card{number}"))
        .filter(|path| Path::new(path).exists())
}

/// What the kernel offers to draw on, in words: every graphics card, its
/// driver, its outputs and what is connected to them. Nothing on the screen
/// changes. This is for reports from machines the renderer was never tried
/// on.
pub fn screens() -> Vec<String> {
    let mut lines = Vec::new();
    for path in card_paths() {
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

/// The connected screens of the card, each with the mode it prefers.
fn connected(card: &Card, resources: &ResourceHandles) -> Vec<(connector::Info, Mode)> {
    resources
        .connectors()
        .iter()
        .filter_map(|handle| card.get_connector(*handle, true).ok())
        .filter(|info| info.state() == connector::State::Connected)
        .filter_map(|info| {
            let mode = preferred(&info)?;
            Some((info, mode))
        })
        .collect()
}

/// The part of the card that sends a picture to this screen: the one it uses
/// now, or the first that could, and none of those in `taken`.
fn output(
    card: &Card,
    resources: &ResourceHandles,
    screen: &connector::Info,
    taken: &[crtc::Handle],
) -> Option<crtc::Handle> {
    let encoder = |handle| card.get_encoder(handle).ok();
    let free = |crtc: &crtc::Handle| !taken.contains(crtc);
    let current = screen.current_encoder().and_then(encoder);
    current
        .and_then(|encoder| encoder.crtc())
        .filter(free)
        .or_else(|| {
            screen
                .encoders()
                .iter()
                .filter_map(|handle| encoder(*handle))
                .find_map(|encoder| {
                    resources
                        .filter_crtcs(encoder.possible_crtcs())
                        .into_iter()
                        .find(free)
                })
        })
}

/// Whether this machine has a screen the renderer could draw on: a graphics
/// card with kernel mode setting, plain buffers and a screen connected.
/// Nothing on the screen changes. The reason is for the user.
pub fn can_draw() -> Result<String, String> {
    let mut reasons = Vec::new();
    for path in card_paths() {
        let found = open(&path)
            .map_err(|error| format!("cannot be opened ({error})"))
            .and_then(|card| {
                let resources = card
                    .resource_handles()
                    .map_err(|error| format!("has no mode setting ({error})"))?;
                let plain = card
                    .get_driver_capability(drm::DriverCapability::DumbBuffer)
                    .is_ok_and(|plain| plain != 0);
                if !plain {
                    return Err("has no plain buffers of pixels".to_string());
                }
                // No new look at the cable: on some screens that flickers.
                let screens = resources
                    .connectors()
                    .iter()
                    .filter_map(|handle| card.get_connector(*handle, false).ok())
                    .filter(|info| info.state() == connector::State::Connected)
                    .filter(|info| preferred(info).is_some())
                    .count();
                match screens {
                    0 => Err("no screen is connected to it".to_string()),
                    screens => Ok(screens),
                }
            });
        match found {
            Ok(screens) => return Ok(format!("{path}: {screens} connected")),
            Err(reason) => reasons.push(format!("{path}: {reason}")),
        }
    }
    if reasons.is_empty() {
        return Err("no graphics card with kernel mode setting (/dev/dri/card*)".into());
    }
    Err(reasons.join("; "))
}

impl Screen {
    /// Takes over every connected screen of every graphics card. The error
    /// says, for the user, why there is none to take.
    pub fn open() -> Result<Screen, String> {
        let mut screen = Screen {
            cards: Vec::new(),
            outputs: Vec::new(),
            shared: Arc::default(),
            counts: Counts::default(),
            name: String::new(),
            millimetres: None,
        };
        let mut reasons = Vec::new();
        let mut names = Vec::new();
        for path in card_paths() {
            match screen.add_card(&path) {
                Ok(found) => names.extend(found),
                Err(reason) => reasons.push(format!("{path}: {reason}")),
            }
        }
        if screen.outputs.is_empty() {
            if reasons.is_empty() {
                return Err("no graphics card with kernel mode setting (/dev/dri/card*)".into());
            }
            return Err(reasons.join("; "));
        }
        screen.name = names.join(" and ");
        Ok(screen)
    }

    /// Takes the connected screens of one card. Gives their names, or why
    /// the card has none to take.
    fn add_card(&mut self, path: &str) -> Result<Vec<String>, String> {
        let said = |what: &str, error: io::Error| format!("{what} ({error})");
        let card = open(path).map_err(|error| said("cannot be opened", error))?;
        let resources = card
            .resource_handles()
            .map_err(|error| said("has no mode setting", error))?;
        let screens = connected(&card, &resources);
        if screens.is_empty() {
            return Err("no screen is connected to it".into());
        }
        let index = self.cards.len();
        let mut taken = Vec::new();
        let mut names = Vec::new();
        let mut reason = String::new();
        for (screen, mode) in screens {
            match take_output(&card, index, &resources, &screen, mode, &taken) {
                Ok(output) => {
                    let (width, height) = mode.size();
                    names.push(format!(
                        "{screen} {width}x{height} at {} Hz",
                        mode.vrefresh()
                    ));
                    if self.outputs.is_empty() {
                        self.millimetres = millimetres(&screen);
                    }
                    taken.push(output.crtc);
                    self.outputs.push(output);
                }
                Err(problem) => reason = problem,
            }
        }
        if names.is_empty() {
            return Err(reason);
        }
        self.cards.push(card);
        Ok(names)
    }

    /// Width and height of the first screen in pixels: the size of the
    /// interface.
    pub fn size(&self) -> (usize, usize) {
        self.outputs[0].size()
    }

    /// How many screens show the interface.
    pub fn count(&self) -> usize {
        self.outputs.len()
    }

    /// Lets other consoles have the screen when the user switches to them,
    /// and takes it back on return. `console` is the console this runs on.
    pub fn follow_console_switches(&self, console: &Console) -> io::Result<()> {
        let cards = self
            .cards
            .iter()
            .map(|card| card.0.try_clone().map(Card))
            .collect::<io::Result<Vec<Card>>>()?;
        let shared = Arc::clone(&self.shared);
        let mut signals = Signals::new([SIGUSR1, SIGUSR2])?;
        console.ask_before_switching()?;
        std::thread::spawn(move || {
            for signal in signals.forever() {
                if signal == SIGUSR1 {
                    // Leaving: stop drawing, let go of the screen, then agree.
                    shared.away.store(true, Ordering::SeqCst);
                    for card in &cards {
                        let _ = card.release_master_lock();
                    }
                    Console::answer(VT_RELEASED);
                } else {
                    // Back: confirm, take the screen, and have the loop
                    // paint everything again. A resize is what wakes it.
                    Console::answer(VT_ACKACQ);
                    for card in &cards {
                        let _ = card.acquire_master_lock();
                    }
                    shared.returned.store(true, Ordering::SeqCst);
                    shared.away.store(false, Ordering::SeqCst);
                    let _ = signal_hook::low_level::raise(SIGWINCH);
                }
            }
        });
        Ok(())
    }

    /// How the frames got onto the screens so far.
    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// True while another console has the screen: keys and the mouse are
    /// then not for this program either.
    pub fn away(&self) -> impl Fn() -> bool + Send + 'static {
        let shared = Arc::clone(&self.shared);
        move || shared.away.load(Ordering::SeqCst)
    }

    /// Waits until the cards have swapped the buffers of `swapped`, which
    /// they do between two pictures of the screen. Not for long: a screen
    /// that is switched off never answers.
    fn wait_for_swaps(&self, mut swapped: Vec<(usize, crtc::Handle)>) {
        let until = Instant::now() + Duration::from_millis(100);
        while let Some((card, _)) = swapped.first().copied() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let mut wait = libc::pollfd {
                fd: self.cards[card].0.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: poll reads and writes one pollfd through the pointer,
            // which points to one that lives until the call returns.
            let ready = unsafe { libc::poll(&mut wait, 1, left.as_millis() as libc::c_int) };
            if ready <= 0 {
                // Nothing in time, or a signal: the next frame goes on.
                return;
            }
            let Ok(events) = self.cards[card].receive_events() else {
                return;
            };
            for event in events {
                if let Event::PageFlip(flip) = event {
                    swapped.retain(|(at, crtc)| (*at, *crtc) != (card, flip.crtc));
                }
            }
        }
    }
}

/// Takes one screen over: buffers for its picture, and the first of them on
/// the screen.
fn take_output(
    card: &Card,
    index: usize,
    resources: &ResourceHandles,
    screen: &connector::Info,
    mode: Mode,
    taken: &[crtc::Handle],
) -> Result<Output, String> {
    let said = |what: &str, error: io::Error| format!("{what} ({error})");
    let crtc = output(card, resources, screen, taken).ok_or("no output for its screen")?;
    let before = card
        .get_crtc(crtc)
        .map_err(|error| said("its output cannot be read", error))?;
    let (width, height) = mode.size();
    let size = (u32::from(width), u32::from(height));
    let mut output = Output {
        card: index,
        crtc,
        connector: screen.handle(),
        mode,
        before,
        pictures: Vec::new(),
        shown: 0,
        waiting: Vec::new(),
    };
    let whole = output.whole();
    for number in 0..2 {
        let made = card
            .create_dumb_buffer(size, DrmFourcc::Xrgb8888, 32)
            .map_err(|error| said("no memory for the picture", error))
            .and_then(|pixels| match card.add_framebuffer(&pixels, 24, 32) {
                Ok(framebuffer) => Ok(Picture {
                    pixels,
                    framebuffer,
                    stale: vec![whole],
                }),
                Err(error) => {
                    let _ = card.destroy_dumb_buffer(pixels);
                    Err(said("the picture cannot be shown", error))
                }
            });
        match made {
            Ok(picture) => output.pictures.push(picture),
            // One buffer is enough to draw; none is not.
            Err(_) if number == 1 => {}
            Err(reason) => return Err(reason),
        }
    }
    // Refused when another program holds the screen: a desktop, or kmscon
    // on the console in front.
    if let Err(error) = show(card, &output) {
        release(card, &mut output);
        return Err(said("another program holds the screen", error));
    }
    Ok(output)
}

/// Puts the output's picture on its screen in the screen's own mode.
fn show(card: &Card, output: &Output) -> io::Result<()> {
    card.set_crtc(
        output.crtc,
        Some(output.pictures[output.shown].framebuffer),
        (0, 0),
        &[output.connector],
        Some(output.mode),
    )
}

/// Gives the card back the memory of an output's pictures.
fn release(card: &Card, output: &mut Output) {
    for picture in output.pictures.drain(..) {
        let _ = card.destroy_framebuffer(picture.framebuffer);
        let _ = card.destroy_dumb_buffer(picture.pixels);
    }
}

/// The rectangles as the card wants them.
fn clips(areas: &[Area]) -> Vec<ClipRect> {
    let edge = |value: usize| value.min(usize::from(u16::MAX)) as u16;
    areas
        .iter()
        .map(|area| {
            ClipRect::new(
                edge(area.x),
                edge(area.y),
                edge(area.right()),
                edge(area.bottom()),
            )
        })
        .collect()
}

impl Target for Screen {
    fn lost_picture(&mut self) -> bool {
        if self.shared.away.load(Ordering::SeqCst) {
            return false;
        }
        let returned = self.shared.returned.swap(false, Ordering::SeqCst);
        if returned {
            // The other console set its own mode and picture.
            for output in &mut self.outputs {
                let _ = show(&self.cards[output.card], output);
                let whole = output.whole();
                output.waiting.clear();
                for picture in &mut output.pictures {
                    picture.stale = vec![whole];
                }
            }
        }
        returned
    }

    fn present(&mut self, frame: &[u8], width: usize, parts: &[Area]) -> io::Result<()> {
        // While another console has the screen, nothing is drawn: all of it
        // is drawn again on the return.
        if self.shared.away.load(Ordering::SeqCst) || parts.is_empty() || width == 0 {
            return Ok(());
        }
        let from = (width, frame.len() / 4 / width);
        let mut swapped = Vec::new();
        for output in &mut self.outputs {
            self.counts.frames += 1;
            let card = &self.cards[output.card];
            let size = output.size();
            // The buffer that is not on the screen, where there are two.
            let other = (output.shown + 1) % output.pictures.len();
            let picture = &mut output.pictures[other];
            let mut todo = std::mem::take(&mut picture.stale);
            // What changed in the interface, as it lies on this screen.
            let mut changed = Vec::with_capacity(parts.len());
            let pitch = picture.pixels.pitch() as usize;
            {
                let mut pixels = card.map_dumb_buffer(&mut picture.pixels)?;
                for stale in todo.drain(..) {
                    copy_fitted(frame, from, &mut pixels, pitch, size, stale);
                }
                for part in parts {
                    let place = fitted(from, size, *part);
                    copy_fitted(frame, from, &mut pixels, pitch, size, place);
                    changed.push(place);
                }
            }
            if other == output.shown {
                // Cards that keep a copy of the picture are told what
                // changed. The others show the buffer itself and refuse.
                let _ = card.dirty_framebuffer(picture.framebuffer, &clips(&changed));
                self.counts.direct += 1;
                continue;
            }
            output.waiting.extend(changed);
            let framebuffer = picture.framebuffer;
            match card.page_flip(output.crtc, framebuffer, PageFlipFlags::EVENT, None) {
                Ok(()) => {
                    // The buffer that leaves the screen lacks what was drawn
                    // since it was last drawn into.
                    let waiting = std::mem::take(&mut output.waiting);
                    output.pictures[output.shown].stale = waiting;
                    output.shown = other;
                    swapped.push((output.card, output.crtc));
                    self.counts.swapped += 1;
                }
                // The last swap has not happened yet: with the next frame.
                Err(error) if error.raw_os_error() == Some(libc::EBUSY) => self.counts.late += 1,
                Err(_) => {
                    // This card does not swap: the buffer just drawn stays
                    // on the screen and is the only one from now on.
                    let complete = output.pictures.swap_remove(other);
                    let spare = std::mem::replace(&mut output.pictures, vec![complete]);
                    for picture in spare {
                        let _ = card.destroy_framebuffer(picture.framebuffer);
                        let _ = card.destroy_dumb_buffer(picture.pixels);
                    }
                    output.shown = 0;
                    output.waiting.clear();
                    let _ = show(card, output);
                }
            }
        }
        self.wait_for_swaps(swapped);
        Ok(())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if std::env::var_os("MUTHUR_KMS_REPORT").is_some() {
            let counts = self.counts;
            eprintln!(
                "muthur-kms: {} screens, {} frames: {} with swapped buffers, {} waited for the swap before, {} drawn straight to the screen",
                self.outputs.len(),
                counts.frames,
                counts.swapped,
                counts.late,
                counts.direct
            );
        }
        // The console gets back what it showed. All of this is best effort:
        // the kernel also tidies up when the card is closed.
        for output in &mut self.outputs {
            let card = &self.cards[output.card];
            let _ = card.set_crtc(
                output.before.handle(),
                output.before.framebuffer(),
                output.before.position(),
                &[output.connector],
                output.before.mode(),
            );
            release(card, output);
        }
    }
}

// The console's own controls, from <linux/kd.h> and <linux/vt.h>. They have
// been the same numbers since the first Linux consoles.
const KDSETMODE: libc::c_ulong = 0x4B3A;
const KDGETMODE: libc::c_ulong = 0x4B3B;
const KD_TEXT: libc::c_int = 0;
const KD_GRAPHICS: libc::c_int = 1;
const KDGKBMODE: libc::c_ulong = 0x4B44;
const KDSKBMODE: libc::c_ulong = 0x4B45;
/// The console passes on no keys at all: they are read from the devices.
const K_OFF: libc::c_int = 4;
const K_UNICODE: libc::c_int = 3;
const VT_ACTIVATE: libc::c_ulong = 0x5606;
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
pub struct Console {
    /// How the console passed on keys before they were turned off.
    keys: Cell<Option<libc::c_int>>,
}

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
        Ok(Console {
            keys: Cell::new(None),
        })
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

    /// Puts the console this is started on back to text and to passing on
    /// keys, whatever it was left in: for after a renderer that was killed
    /// together with the process that watches over it. False where this is
    /// not a console of the machine.
    pub fn reset() -> bool {
        let mut mode: libc::c_int = -1;
        // SAFETY: KDGETMODE writes one int through the pointer, which points
        // to an int that lives until the call returns.
        if unsafe { libc::ioctl(Self::descriptor(), KDGETMODE, &mut mode) } != 0 {
            return false;
        }
        Console::give_back();
        Console::keys_on(K_UNICODE);
        true
    }

    /// Stops the console from passing on keys, for a program that reads
    /// the keyboard itself: what is typed would otherwise also wait in the
    /// console for the shell that comes after. Dropping the console puts
    /// it back.
    pub fn keys_off(&self) -> io::Result<()> {
        let mut mode: libc::c_int = -1;
        // SAFETY: KDGKBMODE writes one int through the pointer, which points
        // to an int that lives until the call returns; KDSKBMODE takes its
        // argument by value.
        let done = unsafe {
            libc::ioctl(Self::descriptor(), KDGKBMODE, &mut mode) == 0
                && libc::ioctl(Self::descriptor(), KDSKBMODE, K_OFF) == 0
        };
        if !done {
            return Err(io::Error::last_os_error());
        }
        self.keys.set(Some(mode));
        Ok(())
    }

    /// Has the console pass on keys in `mode` again, and forgets what was
    /// typed meanwhile.
    fn keys_on(mode: libc::c_int) {
        // SAFETY: KDSKBMODE and tcflush take their arguments by value.
        unsafe {
            libc::ioctl(Self::descriptor(), KDSKBMODE, mode);
            libc::tcflush(Self::descriptor(), libc::TCIFLUSH);
        }
    }

    /// Shows console `number`, as Ctrl+Alt+F`number` does where the
    /// console reads the keys.
    pub fn switch_to(number: u8) {
        // SAFETY: VT_ACTIVATE takes its argument by value.
        unsafe {
            libc::ioctl(Self::descriptor(), VT_ACTIVATE, libc::c_int::from(number));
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
        if let Some(mode) = self.keys.take() {
            Console::keys_on(mode);
        }
        Console::give_back();
    }
}

/// The console as it was before the program touched it, to put it back after
/// a crash that left it showing nothing and taking no ordinary keys.
pub struct Before {
    /// It was a console of the machine, showing text.
    text_console: bool,
    /// How it passed on keys.
    keyboard: Option<libc::c_int>,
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
        let mut keyboard: libc::c_int = -1;
        // SAFETY: KDGKBMODE writes one int through the pointer, which points
        // to an int that lives until the call returns.
        let known = unsafe { libc::ioctl(Console::descriptor(), KDGKBMODE, &mut keyboard) } == 0;
        Before {
            text_console: answered && mode == KD_TEXT,
            // A console found with its keys off was left so by a program
            // that crashed: ordinary keys are what a console is for.
            keyboard: known.then_some(if keyboard == K_OFF {
                K_UNICODE
            } else {
                keyboard
            }),
            keys,
        }
    }

    /// Puts the console back: text instead of graphics, keys as they were,
    /// the screen that was there before the interface, a cursor.
    pub fn restore(&self) {
        if self.text_console {
            Console::give_back();
        }
        if let Some(mode) = self.keyboard {
            Console::keys_on(mode);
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

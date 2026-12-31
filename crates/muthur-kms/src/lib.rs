//! MUTHUR's own renderer, as a prototype: the full-screen text interface
//! drawn as pixels straight to the screen through the kernel (DRM/KMS), with
//! no X, no Wayland, no browser and no desktop toolkit in between.
//!
//! It is the same interface as `muthur shell`, not a copy of it. The
//! interface draws into a grid of cells and never learns what shows them:
//!
//! - [`raster`]: cells to pixels, with a typeface and the glow
//! - [`fonts`]: the typefaces and their letters as ink
//! - [`canvas`], [`pictures`], [`globe`]: what cells cannot show, drawn over them
//! - [`shapes`]: lines, blocks and arrows that are drawn, not taken from a font
//! - [`backend`]: the grid's second "terminal", made of pixels
//! - [`kms`]: the screen itself, and the console it borrows
//! - [`watch`]: the process that waits and puts the console right after a crash
//!
//! Everything but [`kms`] works, and is tested, without a graphics card.

pub mod backend;
pub mod canvas;
pub mod fonts;
pub mod globe;
pub mod input;
pub mod kms;
pub mod pictures;
pub mod raster;
pub mod shapes;
pub mod watch;

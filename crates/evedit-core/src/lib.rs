//! EV Edit's core: plug-in files opened as documents, their resources read as forms through
//! templates, edited a field at a time with undo, and saved in the form they came in.
//!
//! - [`tmpl`]: templates (`TMPL` resources), ResEdit's and ResForge's kinds, as trees.
//! - [`form`]: a record read through its template into named fields, and one field written back.
//! - [`types`]: the type table: which template reads each type, for each game.
//! - [`doc`]: an open file, its edits and undo history, and saving it.
//! - [`sprite`]: sprites as frames and sheets, new frames from PNGs, HD frames, art copied in.
//! - [`spin`]: the sprite spinner: top-down art turned into a ship's frames, packed per game.
//! - [`ids`]: what each field names, the IDs each type can use, resources tied by numbering, free IDs.
//! - [`picture`]: pictures in place: a planet's landscape, the title, the main menu, the intro.
//! - [`create`]: new plug-ins and TCs on a base game, new records, deleting and renumbering.
//! - [`convert`]: any plug-in saved as an EVN-Native `.evn` (EV and EV Override ones ported).
//! - [`dump`]: every resource of a plug-in or a game's data at once, for ID databases.
//! - [`describe`]: the type table written out as JSON, for assistants and evedit.net.
//! - [`session`]: all of that as JSON requests, for the window, the command line and assistants.
//!
//! Reading and writing the files themselves is EVN-Native's `evfiles` library.

pub mod convert;
pub mod create;
pub mod describe;
pub mod doc;
pub mod dump;
pub mod form;
pub mod ids;
pub mod picture;
pub mod session;
pub mod spin;
pub mod sprite;
pub mod tmpl;
pub mod types;

pub use doc::{Document, Format, ResRef};
pub use session::Session;
pub use types::Layout;

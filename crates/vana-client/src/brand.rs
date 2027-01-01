//! What makes this build VanaOnline's (ffxi.online): its name, its server and where its releases are. Kept in one place so
//! merging upstream (lenonk/vana-client) stays easy.

/// Shown as the window title and wherever the client names itself.
pub const NAME: &str = "VanaOnline";

/// The settings and data folder, the desktop entry and the Wayland / X11 app id.
pub const APP_ID: &str = "ffxi-online";

/// The login form's server until the player types another.
pub const SERVER: &str = "ffxi.online";

/// SHA-256 of the server's public key (login.cert, one key for the login, lobby and profile ports), so the first login
/// is checked too. When the server gets a new key, this changes and a new release goes out first.
pub const SERVER_KEY: &str = "b503d776671c63c4ce512109d2d1b15cf3ceed8f2c265fa802ede09145360d04";

/// Where releases and the mod catalogue are published.
pub const RELEASE_REPO: &str = "FFXI-Private-Server/vana-client";

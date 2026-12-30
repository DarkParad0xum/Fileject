//! The few things that depend on where this copy of the program is published.

use crate::data::Ini;

/// Where LiveUpdate looks for new releases.
pub const UPDATE_URL: &str = "https://github.com/DarkParad0xum/Fileject/releases";

/// Public releases need no login.
pub const UPDATE_TOKEN: Option<&str> = None;

/// Public half of the Ed25519 key that signs `update.json`.
pub const UPDATE_KEY: &str = "87bc0481a661c7ee29ec81ff231db8e4d8b1849f01c9f69d08ca56a23ca46148";

/// First line of the signed message. Must never change, or installed copies reject every update.
pub const UPDATE_SIGN_ID: &str = "fileject-update";

/// Address and login are fixed and not shown in the settings.
pub const UPDATE_EDITABLE: bool = false;

/// Next to the exe of an installation that is managed centrally: updates are only shown, never installed.
pub const MANAGED_MARKER: &str = "centrally-managed.txt";

/// Next to the exe of the MSI for a single user. Only names the kind of installation, the data is kept next to the exe.
pub const USER_MARKER: &str = "user-installed.txt";

/// First line of a saved queue.
pub const QUEUE_ID: &str = "Fileject queue 2";

/// Extension of saved queues, and the file for what is left when the program closes.
pub const QUEUE_EXT: &str = "queue";
pub const QUEUE_RESTORE: &str = "Restore.queue";

/// Copy of a sites.json whose passwords are in an earlier format.
pub const OLD_SITES_COPY: Option<&str> = None;

/// Marks a sites.json that is encrypted with a password.
pub const VAULT_ID: &[u8] = b"FJENC01\n";

/// Suffixes used while key files are replaced: new content and backup of the old.
pub const SSH_NEW: &str = ".fileject-new";
pub const SSH_OLD: &str = ".fileject-old";

/// Suffixes left behind by other programs that edit the same folders.
pub const SSH_LEFTOVERS: &[&str] = &[];

/// Licence of the program itself, shown in the About window before those of the packages.
pub const LICENSE: &str = "# Fileject and Frameject\n\nMIT License\n\nCopyright (c) 2026 DarkParad0xum\n\nPermission is hereby granted, free of charge, to any person obtaining a copy\nof this software and associated documentation files (the \"Software\"), to deal\nin the Software without restriction, including without limitation the rights\nto use, copy, modify, merge, publish, distribute, sublicense, and/or sell\ncopies of the Software, and to permit persons to whom the Software is\nfurnished to do so, subject to the following conditions:\n\nThe above copyright notice and this permission notice shall be included in all\ncopies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\nIMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\nFITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\nAUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\nLIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\nOUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\nSOFTWARE.\n\n";

/// Former program names whose folders and tasks are still recognised.
pub const OLD_NAMES: &[&str] = &[];

/// Rewrites outdated defaults in saved settings.
pub fn upgrade_settings(_ini: &mut Ini) {}

/// Passwords in formats before the current one.
pub fn old_password(_stored: &str) -> Option<String> {
    None
}

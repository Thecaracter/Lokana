// Lokana: spawn helper yang tidak pernah mengedipkan jendela
// console di depan Papah.
//
// Akar kedip (riset): Lokana adalah GUI tanpa console; spawn
// powershell/cmd/explorer dari proses GUI tanpa
// CREATE_NO_WINDOW membuat Windows membuat console window baru
// yang berkedip tiap COM Excel jalan (open/reassert/watchdog),
// tiap edit COM, dan tiap buka file eksternal. Fix: SEMUA
// spawn proses anak lewat hidden_command() ini, yang memasang
// creation_flags CREATE_NO_WINDOW (0x0800_0000) di Windows.
// Di macOS/Linux flag itu tidak ada dan helper ini no-op.
//
// Aturan yang dikunci feature test: tidak ada
// `Command::new` di luar file ini. Spawn baru wajib lewat
// sini, supaya kedip tidak balik diam-diam.

use std::ffi::OsStr;
use std::process::Command;

/// CREATE_NO_WINDOW (winbase.h): proses anak console tidak
/// mendapat console window baru.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn hidden_command<S: AsRef<OsStr>>(program: S) -> Command {
    #[allow(unused_mut)] // mut hanya dipakai di Windows (creation_flags)
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_no_window_flag_value() {
        // Nilai persis dari winbase.h; salah satu bit saja
        // kedip balik atau spawn gagal.
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
    }

    #[test]
    fn hidden_command_builds() {
        let cmd = hidden_command("powershell");
        assert_eq!(cmd.get_program(), "powershell");
    }
}

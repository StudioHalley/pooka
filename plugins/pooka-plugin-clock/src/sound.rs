//! Un coup de sonnerie, par le système : pas de fichier son à livrer.
//!
//! - Windows : `MessageBeep`, le son « Astérisque » du thème.
//! - macOS : `afplay` d'un son du système.
//! - Linux : `canberra-gtk-play` (thème de sons du bureau) ; absent, pas de son.

/// Joue un coup, sans attendre la fin ; un échec est écrit dans le journal du plugin, une fois
/// par coup (au plus une minute de coups, voir `RING_SECS`).
pub fn beep() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
        // SAFETY: appel sans pointeur ; le son est joué par le système, en asynchrone.
        if unsafe { MessageBeep(MB_ICONASTERISK) } == 0 {
            eprintln!("MessageBeep a échoué");
        }
    }
    #[cfg(not(windows))]
    {
        use std::process::{Command, Stdio};
        let mut command = if cfg!(target_os = "macos") {
            let mut c = Command::new("afplay");
            c.arg("/System/Library/Sounds/Glass.aiff");
            c
        } else {
            let mut c = Command::new("canberra-gtk-play");
            c.args(["-i", "alarm-clock-elapsed"]);
            c
        };
        // Le fil attend la fin de la commande : pas de zombie.
        match command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(e) => eprintln!("sonnerie : {e}"),
        }
    }
}

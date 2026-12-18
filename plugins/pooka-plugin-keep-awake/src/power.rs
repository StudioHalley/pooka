//! Pas de mise en veille tant qu'un `Inhibitor` vit, selon l'OS :
//! - Windows : `SetThreadExecutionState` (`ES_SYSTEM_REQUIRED`, et `ES_DISPLAY_REQUIRED` pour
//!   l'écran), posé et levé par le même fil ; la demande tombe d'elle-même si le plugin s'arrête.
//! - macOS : `caffeinate -i` (`-di` pour l'écran) `-w <pid du plugin>`, qui s'arrête aussi avec le
//!   plugin.
//! - Linux : `systemd-inhibit --what=sleep` (`idle:sleep` pour l'écran) autour de `sleep infinity`.

/// La demande faite au système ; levée quand il est lâché.
pub struct Inhibitor {
    #[cfg(not(windows))]
    child: std::process::Child,
    /// Sous Windows, la demande appartient au fil qui l'a faite : l'`Inhibitor` n'en change pas.
    _same_thread: std::marker::PhantomData<*const ()>,
}

#[cfg(windows)]
impl Inhibitor {
    /// `display` : l'écran reste allumé aussi.
    pub fn start(display: bool) -> Result<Self, String> {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
        let flags = ES_CONTINUOUS | ES_SYSTEM_REQUIRED | if display { ES_DISPLAY_REQUIRED } else { 0 };
        if unsafe { SetThreadExecutionState(flags) } == 0 {
            return Err("SetThreadExecutionState a échoué".into());
        }
        Ok(Inhibitor { _same_thread: std::marker::PhantomData })
    }
}

#[cfg(windows)]
impl Drop for Inhibitor {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

#[cfg(not(windows))]
impl Inhibitor {
    /// `display` : l'écran reste allumé aussi.
    pub fn start(display: bool) -> Result<Self, String> {
        use std::process::{Command, Stdio};
        let mut cmd = if cfg!(target_os = "macos") {
            let mut cmd = Command::new("caffeinate");
            cmd.arg(if display { "-di" } else { "-i" }).arg("-w").arg(std::process::id().to_string());
            cmd
        } else {
            let mut cmd = Command::new("systemd-inhibit");
            cmd.arg(format!("--what={}", if display { "idle:sleep" } else { "sleep" }));
            cmd.args(["--who=pooka", "--why=keep-awake", "--mode=block", "sleep", "infinity"]);
            cmd
        };
        // La sortie du plugin est sa ligne avec Pooka : rien d'autre n'y écrit.
        let child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let child = child.map_err(|e| format!("{:?} : {e}", cmd.get_program()))?;
        Ok(Inhibitor { child, _same_thread: std::marker::PhantomData })
    }
}

#[cfg(not(windows))]
impl Drop for Inhibitor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

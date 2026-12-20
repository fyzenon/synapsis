//! Round 22: start helper processes without a console window flash.
//!
//! Every helper that Synapsis runs (ffmpeg for the replay buffer, clips and
//! thumbnails, ffprobe, `sc`, `reg`, and the Windows settings helpers) is a
//! console program. Without `CREATE_NO_WINDOW`, Windows briefly opens a black
//! console window for each of them. `hidden(...)` puts that flag on every spawn.

use std::process::Command;

/// Windows `CREATE_NO_WINDOW` creation flag.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Add the Windows `CREATE_NO_WINDOW` flag to `cmd` and return it, so a console
/// helper never opens a console window.
pub fn hidden(mut cmd: Command) -> Command {
    #[cfg(windows)]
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
    fn hidden_keeps_the_program() {
        let c = hidden(Command::new("ffmpeg.exe"));
        assert_eq!(c.get_program(), "ffmpeg.exe");
    }
}

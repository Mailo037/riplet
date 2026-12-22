//! The Linux version. X11 lets an app listen for keys, type and place windows. Wayland does
//! not, so there Riplet asks the desktop through its portals (`portal.rs`). Its own windows
//! use X11 in both cases, because only then the pill can stay above the other windows.
use crate::downloader::ModelSpec;
use crate::engines::{self, Graphics, Package, Pair};
use crate::whisper::EnginePackage;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{atomic::AtomicBool, mpsc, mpsc::Sender, OnceLock};

use super::Action;

mod audio;
mod desktop;
mod insert;
mod portal;
pub mod secrets;
mod typing;
mod windows;
mod x11;

pub use super::keys::{set_recording, set_shortcut};
pub use audio::DuckGuard;
pub use desktop::{pick_audio, set_autostart, set_dialog_language, system_language};
pub use insert::{copy, insert, replace_selection, selected_text};
pub use windows::{
    cursor_position, cursor_work_area, foreground_is_fullscreen, foreground_window,
    insertion_target, move_window, prepare_window, primary_button_down, process_name,
    set_click_area, set_webview_suspended, set_window_webview_suspended, window_handle,
};

/// Built by the authors of whisper.cpp. It runs on the processor.
#[cfg(target_arch = "x86_64")]
pub const WHISPER: Option<EnginePackage> = Some(EnginePackage {
    version: "1.9.2-linux",
    binary: "whisper-cli",
    archive: Some(ModelSpec {
        name: "whisper-bin-ubuntu-x64.tar.gz",
        url: "https://github.com/ggml-org/whisper.cpp/releases/download/v1.9.2/whisper-bin-ubuntu-x64.tar.gz",
        size: 9_497_583,
        sha256: "46811a3ecf584307480a220b9ef5ff81b7b22dc41577cbc274ce3afc61f753b1",
    }),
});
#[cfg(not(target_arch = "x86_64"))]
pub const WHISPER: Option<EnginePackage> = None;

const VULKAN: Option<Graphics> = Some(Graphics {
    name: "Vulkan",
    speech_device: "vulkan:",
    min_memory: 4 << 30,
});

#[cfg(target_arch = "x86_64")]
const ENGINES: &[Pair] = &[
    Pair {
        graphics: VULKAN,
        speech: Package {
            folder: "nemo/0.3.1-vulkan",
            url: "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-linux-x86_64-vulkan.tar.gz",
            sha256: "8a115b509211dddd23d1fea56cb01c1cb6a869d1f4e198ba67bc8ac3d547d0d6",
            binary: "bin/nemo-speech",
        },
        text: Package {
            folder: "llama/b13550-vulkan",
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-ubuntu-vulkan-x64.tar.gz",
            sha256: "99d528c89a34a8460e21e82cd8a7e642fc0af4149b54b50df128bffa0673cd7d",
            binary: "llama-server",
        },
    },
    Pair {
        graphics: None,
        speech: Package {
            folder: "nemo/0.3.1-cpu",
            url: "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-linux-x86_64-cpu.tar.gz",
            sha256: "3613e32436ed8a760b6faafdb70121c53fe2a39341df33182fd946685d712e68",
            binary: "bin/nemo-speech",
        },
        text: Package {
            folder: "llama/b13550-cpu",
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-ubuntu-x64.tar.gz",
            sha256: "b88a1c050a9042481531dbbe1f466814eb867b001f6521d393cc671c919fbb2d",
            binary: "llama-server",
        },
    },
];
#[cfg(target_arch = "aarch64")]
const ENGINES: &[Pair] = &[
    Pair {
        graphics: VULKAN,
        speech: Package {
            folder: "nemo/0.3.1-vulkan",
            url: "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-linux-aarch64-vulkan.tar.gz",
            sha256: "7427945a496e7879c9e1f8d459311f4a9fccdd6a4730d28e7288476dd7133550",
            binary: "bin/nemo-speech",
        },
        text: Package {
            folder: "llama/b13550-vulkan",
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-ubuntu-vulkan-arm64.tar.gz",
            sha256: "fc433fef50fde39825232f49d8b4deef56bd3db1a11560afe83d5e871e3d9529",
            binary: "llama-server",
        },
    },
    Pair {
        graphics: None,
        speech: Package {
            folder: "nemo/0.3.1-cpu",
            url: "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-linux-aarch64-cpu.tar.gz",
            sha256: "8d419001d733b0bda8611b38be3f4db13df2efe01d7f56c9be75f140877afdb5",
            binary: "bin/nemo-speech",
        },
        text: Package {
            folder: "llama/b13550-cpu",
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-ubuntu-arm64.tar.gz",
            sha256: "b3232a8e296c279565b86afdab62933d7c606b0b216e8e4cef59984501e8e6cc",
            binary: "llama-server",
        },
    },
];
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const ENGINES: &[Pair] = &[];

pub fn install_engines(cpu_only: bool, cancelled: &AtomicBool) -> Result<(), String> {
    // Without a graphics driver the larger download is pointless.
    let driver = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"]
        .iter()
        .any(|path| std::fs::read_dir(path).is_ok_and(|mut files| files.next().is_some()));
    engines::install(ENGINES, cpu_only || !driver, cancelled)
}

/// The folder for the data of all apps.
pub fn data_home() -> Option<PathBuf> {
    folder("XDG_DATA_HOME", ".local/share")
}

fn folder(variable: &str, usual: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(usual)))
}

/// Decided at the start, because `prepare_app` changes what the toolkit uses.
fn wayland() -> bool {
    static WAYLAND: OnceLock<bool> = OnceLock::new();
    *WAYLAND.get_or_init(|| {
        std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
            && std::env::var("XDG_SESSION_TYPE").map_or(true, |kind| kind != "x11")
    })
}

/// Runs before the first window opens, while there is only one thread.
pub fn prepare_app() {
    wayland();
    let unset = |name| std::env::var_os(name).is_none();
    if unset("GDK_BACKEND") && std::env::var_os("DISPLAY").is_some() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
    // Windows stay empty with this driver otherwise.
    if unset("WEBKIT_DISABLE_DMABUF_RENDERER")
        && std::path::Path::new("/proc/driver/nvidia/version").exists()
    {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

/// The shortcuts this desktop can offer. A portal needs one real key besides the modifiers.
pub fn shortcuts() -> &'static [&'static str] {
    if wayland() {
        &["Ctrl+Alt+Space", "Ctrl+Shift+Space"]
    } else {
        &["Ctrl+Win", "Ctrl+Alt+Space", "Ctrl+Shift+Space"]
    }
}

/// False if the desktop does not let apps listen for a shortcut. `riplet --toggle` still works.
pub fn shortcut_works() -> bool {
    LISTENING.load(std::sync::atomic::Ordering::Acquire)
}

static LISTENING: AtomicBool = AtomicBool::new(true);

/// The answer of a portal comes later, and can change with the shortcut in Settings.
fn set_shortcut_works(works: bool) {
    LISTENING.store(works, std::sync::atomic::Ordering::Release);
}

pub fn start_hook(sender: Sender<Action>) -> Result<(), String> {
    super::keys::listen(sender)?;
    let started = if wayland() {
        portal::listen()
    } else {
        x11::listen()
    };
    if started.is_err() {
        set_shortcut_works(false);
    }
    started
}

/// Linux can end a program together with the *thread* that started it. So all of them start
/// on one thread that lives as long as Riplet, and none is left over if Riplet crashes.
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    type Job = (Command, Sender<(Command, std::io::Result<Child>)>);
    static JOBS: OnceLock<Sender<Job>> = OnceLock::new();
    use std::os::unix::process::CommandExt;
    let jobs = JOBS.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            while let Ok((mut command, reply)) = receiver.recv() {
                let child = command.spawn();
                let _ = reply.send((command, child));
            }
        });
        sender
    });
    // An AppImage brings libraries of its own that do not fit other programs.
    if std::env::var_os("APPDIR").is_some() {
        command.env_remove("LD_LIBRARY_PATH");
    }
    // SAFETY: prctl is allowed between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let (reply, answer) = mpsc::channel();
    let stopped = || std::io::Error::other("The program starter stopped.");
    let job = std::mem::replace(command, Command::new(""));
    jobs.send((job, reply)).map_err(|_| stopped())?;
    let (job, child) = answer.recv().map_err(|_| stopped())?;
    *command = job;
    child
}

/// `spawn` already ties the program to Riplet.
pub struct ProcessTree;
impl ProcessTree {
    pub fn attach(_: &Child) -> Result<Self, String> {
        Ok(Self)
    }
}

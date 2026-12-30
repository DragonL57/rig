//! What the tools' tests share: a fresh directory per test, a descriptor open without
//! close-on-exec (`stray`), and a gate that records what it was asked.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use contracts::catalog::{Pdf, Sight};
use contracts::gate::{Effect, Gate, Needs, Subject, Verdict};

/// A directory for one test, removed when the test ends: tests run in parallel, so each gets its
/// own, and no crate is needed for it.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let name = format!(
            "rig-tools-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// Write `content` at `name` under the directory, creating its parents.
    pub(crate) fn file(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    /// A link at `name` to `to` by a way the system follows link by link, though the place it goes
    /// through is longer than a path may be (1024 bytes on macOS, 4096 on Linux).
    #[cfg(unix)]
    pub(crate) fn long_way(&self, name: &str, to: &Path) {
        use std::os::unix::fs::symlink;
        let deep = vec!["a".repeat(200); 2].join("/");
        let mut here = PathBuf::from(format!("{name}-way"));
        for _ in 0..11 {
            std::fs::create_dir_all(self.0.join(&here).join(&deep)).unwrap();
            symlink(&deep, self.0.join(&here).join("h")).unwrap();
            here.push("h");
        }
        symlink(to, self.0.join(&here).join("to")).unwrap();
        symlink(here.join("to"), self.0.join(name)).unwrap();
        assert!(self.0.join(name).exists(), "the system does not follow it");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A descriptor of this process open without close-on-exec, as one is in the moment between its
/// making and its marking (std makes a pipe on macOS, then marks it close-on-exec), at 200 or
/// above, past the descriptors a test process starts with; closed when dropped. With the shell
/// command that says whether it reached the command: `inherited`, else `closed`.
#[cfg(unix)]
pub(crate) fn stray() -> (std::os::fd::OwnedFd, String) {
    use std::os::fd::FromRawFd;
    // SAFETY: F_DUPFD makes a new descriptor for stderr, without close-on-exec.
    let fd = unsafe { libc::fcntl(2, libc::F_DUPFD, 200) };
    assert!(fd >= 200, "{}", std::io::Error::last_os_error());
    let probe = format!("[ -e /dev/fd/{fd} ] && echo inherited || echo closed");
    // SAFETY: fcntl just made it, and nothing else owns it.
    (unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) }, probe)
}

/// A gate that records each effect as `tool: summary` (` [open]` after one that must leave its
/// sandbox), and gives `answer` to each.
pub(crate) struct Recorder {
    pub asked: Mutex<Vec<String>>,
    /// Each effect's subject, what a rule is matched against.
    pub subjects: Mutex<Vec<String>>,
    pub answer: Verdict,
}

impl Default for Recorder {
    fn default() -> Self {
        Self::answering(Verdict::Allow)
    }
}

impl Recorder {
    pub(crate) fn answering(answer: Verdict) -> Self {
        Self {
            asked: Mutex::default(),
            subjects: Mutex::default(),
            answer,
        }
    }

    pub(crate) fn denying(reason: &str) -> Self {
        Self::answering(Verdict::Deny(reason.into()))
    }
}

impl Gate for Recorder {
    fn check(&self, effect: Effect) -> Verdict {
        let open = match effect.needs {
            Needs::Sandbox => "",
            Needs::Open | Needs::ReadOnlyNetwork => " [open]",
        };
        self.asked
            .lock()
            .unwrap()
            .push(format!("{}: {}{open}", effect.tool, effect.summary));
        let subject = match effect.subject {
            Subject::None => "",
            Subject::Command(text) | Subject::Path(text) | Subject::Address(text) => text,
        };
        (self.subjects.lock().unwrap()).push(subject.to_owned());
        self.answer.clone()
    }
}

/// A model that sees pictures and PDFs, as the tools are told of it.
#[expect(
    clippy::unnecessary_wraps,
    reason = "as the app says it: some models see nothing"
)]
pub(crate) fn sharp() -> Option<Sight> {
    let (side, area) = (2048, 2048 * 2048);
    let pdf = Pdf::Taken;
    Some(Sight { side, area, pdf })
}

/// The file, of `format`, of a picture `width` by `height`, each part of it another colour.
pub(crate) fn picture(format: image::ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let shade = |at: u32, of: u32| u8::try_from(at * 255 / of.max(1)).unwrap();
    let pixels = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([shade(x, width), shade(y, height), 90])
    });
    let mut file = std::io::Cursor::new(vec![]);
    pixels.write_to(&mut file, format).unwrap();
    file.into_inner()
}

/// A PDF, as far as anything here reads one.
pub(crate) const PDF: &[u8] = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

use crate::error::AppError;

const COPY_BUFFER_BYTES: usize = 2 * 1024 * 1024;
const PROGRESS_THROTTLE: Duration = Duration::from_millis(150);

/// `durable`: am Ende warten, bis das Ziel alles gespeichert hat (fürs Zurückschreiben aufs NAS).
fn copy_file_with_progress<F>(
    src: &Path,
    dst: &Path,
    durable: bool,
    mut on_progress: F,
) -> std::io::Result<u64>
where
    F: FnMut(u64, u64),
{
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut reader = std::fs::File::open(src)?;
    let total_bytes = reader.metadata()?.len();
    let mut writer = std::fs::File::create(dst)?;

    let mut buf = vec![0_u8; COPY_BUFFER_BYTES];
    let mut copied = 0_u64;
    let mut last_emit = Instant::now();
    on_progress(0, total_bytes);

    loop {
        let read_len = reader.read(&mut buf)?;
        if read_len == 0 {
            break;
        }
        writer.write_all(&buf[..read_len])?;
        copied += read_len as u64;
        if last_emit.elapsed() >= PROGRESS_THROTTLE {
            last_emit = Instant::now();
            on_progress(copied, total_bytes);
        }
    }

    if copied < total_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            format!("Datei unvollständig gelesen: {copied} von {total_bytes} Bytes"),
        ));
    }

    // Windows schreibt auf Netzlaufwerke verzögert und meldet Fehler dabei sonst nirgends.
    // `sync_all` wartet, bis der Server alles gespeichert hat. Nicht jedes Laufwerk kann das.
    if durable
        && let Err(err) = writer.sync_all()
        && !matches!(
            err.kind(),
            std::io::ErrorKind::Unsupported | std::io::ErrorKind::InvalidInput
        )
    {
        return Err(err);
    }
    on_progress(copied, total_bytes.max(copied));
    Ok(copied)
}

/// Globaler Mutex für sequenzielle NAS-Zugriffe.
///
/// Stellt sicher, dass immer höchstens ein Worker gleichzeitig eine Quelldatei vom NAS
/// liest oder eine fertige Datei aufs NAS zurückschreibt (Schutz vor Kopfspringen).
#[derive(Debug, Default)]
pub struct NasIoLock {
    io_mutex: Mutex<()>,
    total_reads: AtomicU64,
    total_writes: AtomicU64,
    busy: AtomicBool,
}

impl NasIoLock {
    pub fn new() -> Self {
        Self::default()
    }

    async fn copy_under_lock<F>(
        &self,
        src: PathBuf,
        dst: PathBuf,
        counter: &AtomicU64,
        label: &str,
        durable: bool,
        on_progress: F,
    ) -> Result<u64, AppError>
    where
        F: Fn(u64, u64) + Send + 'static,
    {
        let _guard = self.io_mutex.lock().await;
        self.busy.store(true, Ordering::SeqCst);

        let progress_cb = on_progress;
        let result = tokio::task::spawn_blocking(move || {
            copy_file_with_progress(&src, &dst, durable, |copied, total| progress_cb(copied, total))
        })
        .await
        .map_err(|e| AppError::Internal(format!("{label}-Task abgebrochen: {e}")));

        self.busy.store(false, Ordering::SeqCst);
        let bytes = result??;
        counter.fetch_add(1, Ordering::Relaxed);
        Ok(bytes)
    }

    /// Kopiert eine Datei exklusiv vom NAS auf das lokale Ziel inkl. Live-Fortschritt.
    pub async fn copy_from_nas_with_progress<F>(
        &self,
        src: PathBuf,
        dst: PathBuf,
        on_progress: F,
    ) -> Result<u64, AppError>
    where
        F: Fn(u64, u64) + Send + 'static,
    {
        self.copy_under_lock(src, dst, &self.total_reads, "NAS-Lese", false, on_progress)
            .await
    }

    /// Kopiert eine Datei exklusiv vom NAS auf das lokale Ziel (RAM-Disk / SSD).
    pub async fn copy_from_nas(&self, src: PathBuf, dst: PathBuf) -> Result<u64, AppError> {
        self.copy_from_nas_with_progress(src, dst, |_, _| {}).await
    }

    /// Kopiert eine fertige Datei exklusiv von lokal zurück aufs NAS inkl. Live-Fortschritt.
    pub async fn copy_to_nas_with_progress<F>(
        &self,
        src: PathBuf,
        dst: PathBuf,
        on_progress: F,
    ) -> Result<u64, AppError>
    where
        F: Fn(u64, u64) + Send + 'static,
    {
        self.copy_under_lock(src, dst, &self.total_writes, "NAS-Schreib", true, on_progress)
            .await
    }

    /// Kopiert eine fertige Datei exklusiv von lokal zurück aufs NAS.
    pub async fn copy_to_nas(&self, src: PathBuf, dst: PathBuf) -> Result<u64, AppError> {
        self.copy_to_nas_with_progress(src, dst, |_, _| {}).await
    }

    /// Führt eine beliebige blockierende NAS-Dateioperation exklusiv unter dem I/O-Lock aus.
    pub async fn run_exclusive<F, T>(&self, op: F) -> Result<T, AppError>
    where
        F: FnOnce() -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        let _guard = self.io_mutex.lock().await;
        self.busy.store(true, Ordering::SeqCst);

        let res = tokio::task::spawn_blocking(op)
            .await
            .map_err(|e| AppError::Internal(format!("NAS-I/O-Task abgebrochen: {e}")));

        self.busy.store(false, Ordering::SeqCst);
        res?
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// Erwirbt den NAS-I/O-Mutex direkt für kurze asynchrone Leseoperationen (z. B. `ffprobe`).
    pub async fn acquire(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.io_mutex.lock().await
    }

    pub fn stats(&self) -> (u64, u64) {
        (
            self.total_reads.load(Ordering::Relaxed),
            self.total_writes.load(Ordering::Relaxed),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    #[tokio::test]
    async fn serializes_concurrent_nas_operations() {
        let lock = Arc::new(NasIoLock::new());
        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));

        let mut handles = Vec::new();
        for _ in 0..4 {
            let lock_c = Arc::clone(&lock);
            let active_c = Arc::clone(&active);
            let max_c = Arc::clone(&max_seen);
            handles.push(tokio::spawn(async move {
                lock_c
                    .run_exclusive(move || {
                        let cur = active_c.fetch_add(1, Ordering::SeqCst) + 1;
                        max_c.fetch_max(cur, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        active_c.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    })
                    .await
                    .expect("Exklusive Operation muss erfolgreich sein");
            }));
        }

        for h in handles {
            h.await.expect("Join ok");
        }

        assert_eq!(max_seen.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn copies_file_and_reports_monotonic_progress() {
        let dir = tempfile::tempdir().expect("Tempdir");
        let src = dir.path().join("source.bin");
        let dst = dir.path().join("nested").join("dest.bin");
        let payload = vec![42_u8; 300_000];
        std::fs::write(&src, &payload).expect("Write");

        let lock = NasIoLock::new();
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(u64, u64)>::new()));
        let events_cb = std::sync::Arc::clone(&events);

        let copied = lock
            .copy_from_nas_with_progress(src, dst.clone(), move |cur, total| {
                events_cb.lock().unwrap().push((cur, total));
            })
            .await
            .expect("Kopie mit Fortschritt");

        assert_eq!(copied, 300_000);
        assert_eq!(std::fs::read(&dst).unwrap(), payload);

        let recorded = events.lock().unwrap();
        assert!(recorded.len() >= 2);
        assert_eq!(recorded.first().copied(), Some((0, 300_000)));
        assert_eq!(recorded.last().copied(), Some((300_000, 300_000)));
    }
}

//! A copy on its way, as a Download's tests need it.

use super::*;
use crate::file_previews::cache::Budget;

/// `file` (`filename`, `size_bytes`) coming into a cache in `root`, `got` bytes so far; and what
/// its fetch tells.
pub(crate) fn coming(
    root: PathBuf,
    file: AttachmentId,
    (filename, size_bytes): (&str, u64),
    got: u64,
) -> (Kept, Cache, Arc<Progress>) {
    let cache = Cache::new(root, Budget::APP);
    let progress = Arc::<Progress>::default();
    progress.got.store(got, Ordering::Relaxed);
    let kept = Kept::new(
        cache.clone(),
        file,
        filename,
        size_bytes,
        Some(Arc::clone(&progress)),
    );
    (kept, cache, progress)
}

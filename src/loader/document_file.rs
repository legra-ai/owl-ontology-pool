//! A document's bytes, all of them or up to a limit.

use std::{
    io,
    path::Path,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
};

use tokio::{
    fs::File,
    io::{AsyncRead, ReadBuf},
};

use super::{HeaderLimit, LoaderError};

/// An open document.
pub(super) type DocumentFile = Limited<File>;

/// A source that fails when a limit is reached before its end.
#[derive(Debug)]
pub(super) struct Limited<R> {
    inner: R,
    size: u64,
    /// The bytes that may still be read, if the source is larger than its
    /// limit.
    left: Option<u64>,
    stopped: LimitWatch,
}

/// Says after a failure whether the limit was its cause: the codecs wrap the
/// error of their source.
#[derive(Debug, Clone, Default)]
pub(super) struct LimitWatch(Arc<AtomicBool>);

impl LimitWatch {
    /// Whether the limit stopped the reading.
    pub(super) fn has_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl DocumentFile {
    /// Open the file at `path`, to read all of it or up to `limit`.
    pub(super) async fn open(path: &Path, limit: Option<HeaderLimit>) -> Result<Self, LoaderError> {
        let failed = |error| LoaderError::io(path, error);
        let file = File::open(path).await.map_err(failed)?;
        let size = file.metadata().await.map_err(failed)?.len();
        Ok(Self::new(file, size, limit))
    }
}

impl<R> Limited<R> {
    fn new(inner: R, size: u64, limit: Option<HeaderLimit>) -> Self {
        Self {
            inner,
            size,
            left: limit.map(HeaderLimit::get).filter(|limit| *limit < size),
            stopped: LimitWatch::default(),
        }
    }

    /// The size of the document when it was opened.
    #[cfg_attr(
        not(any(feature = "owl-xml", feature = "rdf-xml", feature = "json-ld")),
        allow(dead_code, reason = "used by codecs disabled in this build")
    )]
    pub(super) fn size(&self) -> u64 {
        self.size
    }

    /// Tells later whether the limit stopped the reading.
    pub(super) fn watch(&self) -> LimitWatch {
        self.stopped.clone()
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for Limited<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let Some(left) = self.left else {
            return Pin::new(&mut self.inner).poll_read(context, buffer);
        };
        if left == 0 {
            self.stopped.0.store(true, Ordering::Relaxed);
            return Poll::Ready(Err(io::Error::other("the reading limit is reached")));
        }
        let most = usize::try_from(left).unwrap_or(usize::MAX);
        let wanted = buffer.remaining().min(most);
        let mut part = ReadBuf::new(buffer.initialize_unfilled_to(wanted));
        ready!(Pin::new(&mut self.inner).poll_read(context, &mut part))?;
        let read = part.filled().len();
        buffer.advance(read);
        self.left = Some(left - read as u64);
        Poll::Ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io,
        pin::Pin,
        task::{Context, Poll, ready},
    };

    use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

    use super::{HeaderLimit, Limited};

    /// Counts the bytes that are read from it.
    struct Counting<'a> {
        bytes: &'a [u8],
        read: usize,
    }

    impl AsyncRead for Counting<'_> {
        fn poll_read(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
            buffer: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            let before = buffer.filled().len();
            ready!(Pin::new(&mut self.bytes).poll_read(context, buffer))?;
            self.read += buffer.filled().len() - before;
            Poll::Ready(Ok(()))
        }
    }

    /// What is read of `bytes` under `limit`: the bytes handed out, those
    /// taken from the source, whether that failed, and whether by the limit.
    async fn read(bytes: &[u8], limit: Option<u64>) -> (Vec<u8>, usize, bool, bool) {
        let source = Counting { bytes, read: 0 };
        let limit = limit.map(HeaderLimit::bytes);
        let mut limited = Limited::new(source, bytes.len() as u64, limit);
        let watch = limited.watch();
        let mut out = Vec::new();
        let failed = limited.read_to_end(&mut out).await.is_err();
        (out, limited.inner.read, failed, watch.has_stopped())
    }

    #[tokio::test]
    async fn no_byte_beyond_the_limit_is_read() {
        let bytes: Vec<u8> = (0..=255).cycle().take(100_000).collect();
        for limit in [0, 1, 8_192, 99_999] {
            let taken = usize::try_from(limit).unwrap();
            let expected = (bytes[..taken].to_vec(), taken, true, true);
            assert!(read(&bytes, Some(limit)).await == expected, "{limit}");
        }
    }

    #[tokio::test]
    async fn a_source_within_its_limit_is_read_to_its_end() {
        let bytes = vec![7; 100_000];
        for limit in [None, Some(100_000), Some(u64::MAX)] {
            let expected = (bytes.clone(), 100_000, false, false);
            assert!(read(&bytes, limit).await == expected, "{limit:?}");
        }
    }
}

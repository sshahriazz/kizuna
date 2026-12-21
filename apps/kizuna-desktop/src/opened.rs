//! Links handed to the app from outside (G78, D10): an invite link opened in a browser or a
//! mail, `kizuna://<server>/invite/<code>` (`kizuna-dev://` for Kizuna Dev) or the server's own
//! `https://<server>/invite/<code>`.
//!
//! macOS hands them to the running app (`application:openURLs:`, GPUI's
//! [`gpui::Application::on_open_urls`]), at launch too; only the macOS app registers the
//! scheme for now. Linux and Windows don't (a second copy of the app would start: that waits
//! for a single-instance handoff), but a link given on the command line still opens
//! ([`from_args`]). The callback can't reach the app, so the links wait in
//! [`Opened`] until the main window takes them ([`Opened::next`]), then go to
//! [`crate::app_view::AppView::open_urls`], which brings the window forward and opens the join
//! screen at the link's code.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};

/// What a link handed to the app starts with, besides the app's own scheme: anything else on
/// the command line is not one.
const WEB_SCHEMES: [&str; 2] = ["https:", "http:"];

/// The scheme this build registers and accepts: `kizuna`, or `kizuna-dev` for Kizuna Dev.
#[must_use]
pub fn scheme() -> &'static str {
    kizuna_client_core::backend::links::app_scheme(kizuna_build_info::CHANNEL)
}

/// The links handed to the app, waiting for the main window. Clones share them.
#[derive(Clone, Default)]
pub struct Opened(Rc<RefCell<Waiting>>);

#[derive(Default)]
struct Waiting {
    links: VecDeque<String>,
    /// The main window's task waiting for the next ones.
    waker: Option<Waker>,
}

impl Opened {
    /// Links handed to the app: they wait for the main window, which is woken for them.
    pub fn push(&self, links: impl IntoIterator<Item = String>) {
        let waker = {
            let mut waiting = self.0.borrow_mut();
            let before = waiting.links.len();
            waiting.links.extend(links);
            if waiting.links.len() == before {
                return;
            }
            waiting.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// The links waiting, all of them, once there are some.
    pub async fn next(&self) -> Vec<String> {
        poll_fn(|task| {
            let mut waiting = self.0.borrow_mut();
            if waiting.links.is_empty() {
                waiting.waker = Some(task.waker().clone());
                Poll::Pending
            } else {
                Poll::Ready(waiting.links.drain(..).collect())
            }
        })
        .await
    }
}

/// The links among the app's command-line arguments, the app's own scheme being `scheme`.
#[must_use]
pub fn from_args(args: impl IntoIterator<Item = String>, scheme: &str) -> Vec<String> {
    let own = format!("{scheme}:");
    args.into_iter()
        .filter(|arg| {
            let lower = arg.to_ascii_lowercase();
            lower.starts_with(&own) || WEB_SCHEMES.iter().any(|web| lower.starts_with(web))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Wake};

    use super::*;

    struct Count(AtomicUsize);

    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn only_links_are_taken_from_the_command_line() {
        let args = [
            "--verbose",
            "kizuna://chat.example.org/invite/ABCD",
            "kizuna-dev://chat.example.org/invite/ABCD",
            "HTTPS://x/invite/A",
        ];
        let links = from_args(args.map(str::to_owned), "kizuna");
        assert_eq!(
            links,
            [
                "kizuna://chat.example.org/invite/ABCD",
                "HTTPS://x/invite/A"
            ]
        );
    }

    #[test]
    fn links_wait_for_the_window_and_wake_it() {
        let opened = Opened::default();
        let count = Arc::new(Count(AtomicUsize::new(0)));
        let waker = Waker::from(Arc::clone(&count));
        let mut task = Context::from_waker(&waker);
        let mut next = pin!(opened.next());
        assert!(next.as_mut().poll(&mut task).is_pending());
        opened.push(Vec::new());
        assert_eq!(
            count.0.load(Ordering::SeqCst),
            0,
            "nothing handed, nobody woken"
        );
        opened.push(["kizuna://a/invite/B".to_owned()]);
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
        let Poll::Ready(links) = next.as_mut().poll(&mut task) else {
            panic!("the links are ready");
        };
        assert_eq!(links, ["kizuna://a/invite/B"]);
    }

    #[test]
    fn links_handed_before_the_window_are_kept() {
        let opened = Opened::default();
        opened.push([
            "kizuna://a/invite/B".to_owned(),
            "kizuna://a/invite/C".to_owned(),
        ]);
        let waker = Waker::noop();
        let mut task = Context::from_waker(waker);
        let mut next = pin!(opened.next());
        let Poll::Ready(links) = next.as_mut().poll(&mut task) else {
            panic!("the links are ready");
        };
        assert_eq!(links.len(), 2);
    }
}

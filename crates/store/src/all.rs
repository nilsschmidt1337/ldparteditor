use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

struct One<F: Future> {
    future: Pin<Box<F>>,
    result: Option<F::Output>,
}

/// Waits for many things at the same time and gives their results in the order of the things.
/// `join_all` of `futures-util` does the same, but makes the packed page 13 KB larger.
pub async fn all<F: Future>(waiting: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut waiting: Vec<One<F>> =
        waiting.into_iter().map(|future| One { future: Box::pin(future), result: None }).collect();
    poll_fn(|context| {
        let mut is_done = true;
        for one in waiting.iter_mut().filter(|one| one.result.is_none()) {
            match one.future.as_mut().poll(context) {
                Poll::Ready(result) => one.result = Some(result),
                Poll::Pending => is_done = false,
            }
        }
        if is_done { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    waiting.into_iter().filter_map(|one| one.result).collect()
}

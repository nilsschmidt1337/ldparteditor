use std::cell::Cell;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Job, JobResult, Work};
use wasm_bindgen::prelude::*;
use web_sys::{Event, EventTarget, MessageEvent, Worker, WorkerOptions, WorkerType};

use crate::app::App;
use crate::device;

/// Does packed work and packs the result. Both are JSON. `progress` is told about every hundredth.
pub fn do_packed(job: &str, progress: &js_sys::Function) -> serde_json::Result<String> {
    let job: Job = serde_json::from_str(job)?;
    let told = Cell::new(0.0);
    let tell = |now: f32| {
        if now - told.get() >= 0.01 {
            told.set(now);
            // The work goes on even if nobody listens.
            let _ = progress.call1(&JsValue::NULL, &now.into());
        }
    };
    serde_json::to_string(&job.run(&tell))
}

/// Hands work to a worker whenever a tool needs it, so that the page never waits. If something newer comes or nobody
/// wants the result any more, the old work is dropped, however long it would have taken.
pub fn use_worker(mut app: App) {
    let bench = use_hook(|| CopyValue::new(Bench::default()));
    let ears = use_hook(|| Rc::new(Ears::new(app, bench)));
    use_effect(move || {
        let editor = app.editor.read();
        let wanted = editor.wanted();
        if bench.read().busy.as_ref().map(|(work, _)| *work) == wanted {
            return;
        }
        app.progress.set(0.0);
        let begun = bench.clone().write().turn_to(wanted.zip(editor.job()), &ears);
        drop(editor);
        if let Some(work) = wanted.filter(|_| !begun) {
            answer(app, work.failed("This browser doesn't allow work in the background"));
        }
    });
}

/// Gives the editor what came out of its work.
fn answer(app: App, result: JobResult) {
    app.change(|editor| editor.answer(result));
}

/// The workers of the page: never more than one that works and one that is ready, so that nobody waits for one to start.
#[derive(Default)]
struct Bench {
    busy: Option<(Work, Helper)>,
    ready: Vec<Helper>,
}

impl Bench {
    /// Drops the work that is being done, and begins the wanted one. Tells whether it could.
    fn turn_to(&mut self, wanted: Option<(Work, Job)>, ears: &Ears) -> bool {
        self.busy = None;
        self.busy = wanted.and_then(|(work, job)| {
            let packed = serde_json::to_string(&job).ok()?;
            let helper = self.ready.pop().or_else(|| Helper::hire(ears))?;
            helper.0.post_message(&packed.into()).ok()?;
            Some((work, helper))
        });
        if self.ready.is_empty() {
            self.ready.extend(Helper::hire(ears));
        }
        self.busy.is_some()
    }

    /// Lets go of a worker that failed, and tells which work it leaves behind.
    fn dismiss(&mut self, failed: &EventTarget) -> Option<Work> {
        self.ready.retain(|helper| *helper.0 != *failed);
        self.busy.take_if(|(_, helper)| *helper.0 == *failed).map(|(work, _)| work)
    }
}

/// A worker, which ends when nobody holds it any more.
struct Helper(Worker);

impl Helper {
    fn hire(ears: &Ears) -> Option<Self> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options(&device::beside("worker.js"), &options).ok()?;
        worker.set_onmessage(Some(ears.message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(ears.error.as_ref().unchecked_ref()));
        Some(Self(worker))
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.0.terminate();
    }
}

/// What listens to all workers.
struct Ears {
    message: Closure<dyn FnMut(MessageEvent)>,
    error: Closure<dyn FnMut(Event)>,
}

impl Ears {
    fn new(mut app: App, mut bench: CopyValue<Bench>) -> Self {
        let mut give_up = move |worker: Option<EventTarget>| {
            let left = worker.and_then(|worker| bench.write().dismiss(&worker));
            if let Some(work) = left {
                answer(app, work.failed("The tool failed; change a setting or start it again"));
            }
        };
        let message = move |event: MessageEvent| {
            if let Some(progress) = event.data().as_f64() {
                return app.progress.set(progress);
            }
            match event.data().as_string().and_then(|text| serde_json::from_str(&text).ok()) {
                Some(result) => {
                    let mut bench = bench.write();
                    let done = bench.busy.take().map(|(_, helper)| helper);
                    bench.ready.extend(done);
                    drop(bench);
                    answer(app, result);
                }
                None => give_up(event.current_target()),
            }
        };
        Self {
            message: Closure::new(message),
            error: Closure::new(move |event: Event| give_up(event.current_target())),
        }
    }
}

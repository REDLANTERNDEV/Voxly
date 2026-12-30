//! What happens between the start of the program and its window.

use std::cell::Cell;

use gpui::TestAppContext;
use tokio::runtime::Runtime;
use voxly_client::updates::pretend::{Answer, Service, Signer};

use super::*;
use crate::entry::tests::{Around, Windows, support::Folder};

const SETUP: &[u8] = b"MZ the next version";

struct Starting {
    runtime: Runtime,
    service: Service,
    signer: Signer,
    updater: Updater,
    around: Rc<Around>,
    tell: Tell,
    arrivals: Cell<Option<mpsc::UnboundedReceiver<Arrival>>>,
    _folder: Folder,
}

impl Starting {
    fn new() -> Self {
        let (runtime, signer, folder) = (Runtime::new().unwrap(), Signer::new(), Folder::new());
        let service = runtime.block_on(Service::start());
        let current = "0.1.0".parse().unwrap();
        let updates = folder.file("updates");
        let (tell, arrivals) = mpsc::unbounded_channel();
        Self {
            tell,
            arrivals: Cell::new(Some(arrivals)),
            updater: Updater::new(service.channel(&signer), current, updates),
            runtime,
            service,
            signer,
            around: Rc::default(),
            _folder: folder,
        }
    }

    /// What the program does, and what follows. `meanwhile` happens while the card is there.
    fn start(
        &self,
        cx: &mut TestAppContext,
        meanwhile: impl Fn(&mut TestAppContext, &Tell),
    ) -> Outcome {
        cx.executor().allow_parking();
        cx.update(|cx| {
            settings::start(None, Some("en"), cx);
            cx.set_reduce_motion(true);
        });
        self.runtime
            .spawn(self.updater.clone().keep_looking(|pause| pause));
        let (tell, outer) = (self.tell.clone(), self.tell.clone());
        let mut arrivals = self.arrivals.take().unwrap();
        let (updater, desk) = (self.updater.clone(), self.around.clone());
        let runtime = self.runtime.handle().clone();
        let next = Rc::new(std::cell::RefCell::new(None));
        let result = next.clone();
        cx.spawn(async move |cx| {
            let next = at_the_start(
                updater,
                runtime,
                desk,
                &mut arrivals,
                &tell,
                &mut cx.clone(),
            )
            .await;
            let arrived = arrivals.try_recv().ok();
            result.replace(Some((matches!(next, Next::Window(Some(_))), arrived)));
        })
        .detach();
        let start = std::time::Instant::now();
        loop {
            cx.run_until_parked();
            if let Some((window, arrived)) = next.take() {
                return Outcome { window, arrived };
            }
            assert!(start.elapsed() < Duration::from_secs(15), "it never ended");
            meanwhile(cx, &outer);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

struct Outcome {
    window: bool,
    arrived: Option<Arrival>,
}

type Tell = mpsc::UnboundedSender<Arrival>;

fn nothing(_: &mut TestAppContext, _: &Tell) {}

#[gpui::test]
fn a_newer_version_comes_before_the_window(cx: &mut TestAppContext) {
    let starting = Starting::new();
    starting.service.publish(&starting.signer, "0.2.0", SETUP);
    let outcome = starting.start(cx, nothing);
    assert!(!outcome.window);
    let around = &starting.around;
    assert_eq!(around.installs.borrow().len(), 1);
    assert_eq!((around.quit.get(), around.again.get()), (1, Some(true)));
}

#[gpui::test]
fn a_link_during_the_installation_goes_to_the_new_version(cx: &mut TestAppContext) {
    let starting = Starting::new();
    starting.service.publish(&starting.signer, "0.2.0", SETUP);
    let tell = starting.tell.clone();
    let running = Running::new(move || {
        let link = tell.send(Arrival::Link("voxly://open".into()));
        link.and_then(|()| tell.send(Arrival::Show)).is_ok()
    });
    let around = &starting.around;
    around.running.replace(Some(running));
    starting.start(cx, nothing);
    assert_eq!(around.again.get(), Some(true));
    assert_eq!(around.link.borrow().as_deref(), Some("voxly://open"));
}

#[gpui::test]
fn without_consent_the_window_opens_and_the_update_waits(cx: &mut TestAppContext) {
    let starting = Starting::new();
    starting.service.publish(&starting.signer, "0.2.0", SETUP);
    starting.around.windows.set(Windows::IsRefused);
    assert!(starting.start(cx, nothing).window);
    assert_eq!(starting.around.again.get(), None);
    let state = starting.updater.state();
    assert_eq!((state.phase, state.trouble), (Phase::Ready, None));
}

#[gpui::test]
fn with_nothing_newer_the_window_opens(cx: &mut TestAppContext) {
    let starting = Starting::new();
    starting.service.publish(&starting.signer, "0.1.0", SETUP);
    assert!(starting.start(cx, nothing).window);
    assert_eq!(starting.updater.state().phase, Phase::Current);
}

#[gpui::test]
fn a_service_that_does_not_answer_is_not_waited_for(cx: &mut TestAppContext) {
    let starting = Starting::new();
    let never = Answer::Stall(b"{".to_vec());
    starting.service.put("latest.json", never);
    let start = Cell::new(0);
    let outcome = starting.start(cx, |cx, _| {
        start.update(|seconds| seconds + 1);
        cx.executor().advance_clock(Duration::from_secs(1));
    });
    assert!(outcome.window);
    assert!(start.get() <= 4, "it waited {} seconds", start.get());
}

#[gpui::test]
fn an_update_that_is_not_genuine_does_not_keep_the_window(cx: &mut TestAppContext) {
    let starting = Starting::new();
    starting.service.publish(&Signer::new(), "0.2.0", SETUP);
    assert!(starting.start(cx, nothing).window);
    assert!(starting.around.installs.borrow().is_empty());
}

#[gpui::test]
fn a_link_ends_the_wait_and_reaches_the_window(cx: &mut TestAppContext) {
    let starting = Starting::new();
    starting.service.publish(&starting.signer, "0.2.0", SETUP);
    let half = Answer::Stall(vec![b'M'; 100]);
    let name = voxly_client::updates::file_name("0.2.0".parse().unwrap());
    starting.service.put(&name, half);
    let outcome = starting.start(cx, |_, tell| {
        let phase = starting.updater.state().phase;
        if phase == (Phase::Downloading { percent: Some(50) }) {
            let _ = tell.send(Arrival::Link("voxly://open".into()));
        }
    });
    assert!(outcome.window);
    let link = outcome.arrived;
    assert!(matches!(link, Some(Arrival::Link(link)) if link == "voxly://open"));
}

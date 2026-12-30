use super::{pretend::Computer, *};

const LINK: &str = "voxly://open?origin=https%3A%2F%2Fchat.example";

fn block_on<T>(work: impl Future<Output = T>) -> T {
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = runtime.enable_time().start_paused(true).build().unwrap();
    runtime.block_on(work)
}

#[test]
fn the_installed_voxly_lends_its_links_for_a_sign_in_only() {
    block_on(async {
        let computer = Computer::with_voxly();
        let links = Links::with(computer.clone());
        links.settle();
        assert_eq!(computer.opens(), "today's Voxly");
        assert!(!links.deliver(LINK));

        let mut listening = links.borrow().unwrap();
        assert_eq!(computer.opens(), "Preview");
        // Windows itself forgets it, if nobody else does.
        assert_eq!(computer.state().own, Some((Owner::Preview, false)));
        assert!(links.deliver(LINK));
        assert_eq!(listening.link().await.unwrap(), LINK);
        drop(listening);
        assert_eq!(computer.opens(), "today's Voxly");
        assert!(!links.deliver(LINK));
    });
}

#[test]
fn a_link_that_came_too_late_for_the_sign_in_is_not_lost() {
    block_on(async {
        let computer = Computer::with_voxly();
        let links = Links::with(computer.clone());
        let mut listening = links.borrow().unwrap();
        assert!(links.deliver("the right one") && links.deliver(LINK));
        assert_eq!(listening.link().await.unwrap(), "the right one");
        assert_eq!(listening.end(), [LINK]);
        assert_eq!(computer.opens(), "today's Voxly");
    });
}

#[test]
fn a_sign_in_nobody_finishes_gives_the_links_back_in_time() {
    block_on(async {
        let computer = Computer::with_voxly();
        let links = Links::with(computer.clone());
        let mut listening = links.borrow().unwrap();
        let start = Instant::now();
        assert!(matches!(listening.link().await, Err(Failure::Late)));
        assert_eq!(start.elapsed(), PATIENCE);
        drop(listening);
        assert_eq!(computer.opens(), "today's Voxly");
    });
}

#[test]
fn the_end_of_the_program_gives_the_links_back_in_the_middle_of_a_sign_in() {
    block_on(async {
        let computer = Computer::with_voxly();
        let links = Links::with(computer.clone());
        let mut listening = links.borrow().unwrap();
        links.settle();
        assert_eq!(computer.opens(), "today's Voxly");
        assert!(listening.link().await.is_err());
        drop(listening);
        assert_eq!(computer.opens(), "today's Voxly");
    });
}

#[test]
fn killed_in_the_middle_of_a_sign_in_the_next_start_gives_the_links_back() {
    block_on(async {
        let computer = Computer::with_voxly();
        // Killed, a program drops nothing.
        std::mem::forget(Links::with(computer.clone()).borrow().unwrap());
        assert_eq!(computer.opens(), "Preview");

        // The next link starts it again.
        let links = Links::with(computer.clone());
        links.settle();
        assert_eq!(computer.opens(), "today's Voxly");
        assert!(!links.deliver(LINK));
        assert!(links.pass_on(LINK));
        let started = &computer.state().started;
        assert_eq!(*started, [("today's Voxly".into(), LINK.to_owned())]);
    });
}

#[test]
fn an_earlier_sign_in_does_not_end_the_next() {
    block_on(async {
        let computer = Computer::with_voxly();
        let links = Links::with(computer.clone());
        let earlier = links.borrow().unwrap();
        let mut next = links.borrow().unwrap();
        drop(earlier);
        assert_eq!(computer.opens(), "Preview");
        assert!(links.deliver(LINK));
        assert_eq!(next.link().await.unwrap(), LINK);
    });
}

#[test]
fn without_the_installed_voxly_the_links_stay_here() {
    block_on(async {
        let computer = Computer::default();
        let links = Links::with(computer.clone());
        links.settle();
        let lasting = Some((Owner::Preview, true));
        assert_eq!(computer.state().own, lasting);
        assert!(!links.pass_on(LINK));
        drop(links.borrow().unwrap());
        links.settle();
        assert_eq!(computer.state().own, lasting);

        // Installed later, today's Voxly has its links from the next start on, and already
        // gets the ones that still come here.
        computer.state().installed = Some("today's Voxly".into());
        assert!(links.pass_on(LINK));
        links.settle();
        assert_eq!(computer.opens(), "today's Voxly");
    });
}

#[test]
fn the_entry_of_another_program_is_neither_replaced_nor_removed() {
    for computer in [Computer::default(), Computer::with_voxly()] {
        let another = Some((Owner::Another, true));
        computer.state().own = another;
        let links = Links::with(computer.clone());
        links.settle();
        assert!(matches!(links.borrow(), Err(Failure::Taken)));
        links.settle();
        assert_eq!(computer.state().own, another);
    }
}

#[test]
fn borrowing_that_fails_half_way_leaves_nothing() {
    let computer = Computer::with_voxly();
    computer.state().broken = true;
    let links = Links::with(computer.clone());
    assert!(matches!(links.borrow(), Err(Failure::System(_))));
    assert_eq!(computer.opens(), "today's Voxly");
    assert!(!links.deliver(LINK));
}

#[test]
fn a_computer_that_hands_no_links_over_says_so() {
    let links = Links::nowhere();
    assert!(!links.can_arrive());
    links.settle();
    assert!(matches!(links.borrow(), Err(Failure::Unsupported)));
    assert!(!links.deliver(LINK) && !links.pass_on(LINK));
}

#[test]
fn only_a_command_that_takes_the_link_alone_is_started() {
    let program = r"C:\Program Files\Voxly\voxly.exe";
    let command = format!("\"{program}\" \"%1\"");
    assert_eq!(program_in(&command), Some(program.into()));
    for command in [
        "",
        r"C:\voxly.exe %1",
        r#""C:\voxly.exe""#,
        r#""C:\voxly.exe" --open "%1""#,
        r#""" "%1""#,
    ] {
        assert_eq!(program_in(command), None, "{command}");
    }
}

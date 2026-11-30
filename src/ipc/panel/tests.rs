use super::*;

fn name(raw: &str) -> PanelName {
    PanelName::parse(raw).expect("a valid panel name")
}

fn create_request() -> Request {
    Request::parse(br#"{"cmd":"create","panel":"kiwi","pid":1,"app":"kiwi"}"#)
        .expect("a create request parses")
}

fn size_request() -> Request {
    Request::parse(br#"{"cmd":"set-size","panel":"kiwi","size":"30%","ms":200}"#)
        .expect("a set-size request parses")
}

/// One row per outcome: a panel request with its name and command, a
/// `status` of one panel, and each daemon-owned request handed back.
type Case = (Request, Result<(PanelName, Command), Box<Request>>);

fn cases() -> Vec<Case> {
    vec![
        (
            Request::Toggle {
                panel: name("kiwi"),
            },
            Ok((name("kiwi"), Command::Toggle)),
        ),
        (
            size_request(),
            Ok((
                name("kiwi"),
                Command::SetSize {
                    size: "30%".parse().expect("a size"),
                    reserve: None,
                    ms: Some(200),
                },
            )),
        ),
        (
            Request::Status {
                panel: Some(name("kiwi")),
            },
            Ok((name("kiwi"), Command::Status)),
        ),
        (
            Request::Status { panel: None },
            Err(Box::new(Request::Status { panel: None })),
        ),
        (create_request(), Err(Box::new(create_request()))),
        (Request::Subscribe, Err(Box::new(Request::Subscribe))),
        (Request::Quit, Err(Box::new(Request::Quit))),
        (Request::Reload, Err(Box::new(Request::Reload))),
    ]
}

#[test]
fn splits_panel_requests_from_daemon_verbs() {
    for (request, expected) in cases() {
        let label = format!("{request:?}");
        assert_eq!(request.into_panel_command(), expected, "{label}");
    }
}

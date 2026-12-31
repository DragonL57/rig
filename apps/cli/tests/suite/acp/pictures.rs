//! What a model sees of what goes on to it (B13): a picture a command prints, those a server gives a
//! program, one that is broken; what its host is sent, and what an editor shows the person.

use serde_json::{Value, json};

use super::{Client, prompt, root};
use crate::common::home::{Home, text};
use crate::common::model::{Model, Reply, running, said};
use crate::suite::aps::kit::program;

/// A red PNG, 48 by 32, and a white one, 1,200 by 1,200, with room for more after its end.
pub(super) const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAADAAAAAgCAIAAADbtmxLAAAAM0lEQVR42u3OAQ0AMAgAIH0aQ9h/xnoN5yABOV2xyYtlhISEhISEhISEhISEhISEhG6HPpNBAWwLGmYPAAAAAElFTkSuQmCC";
const WHITE: &str = "iVBORw0KGgoAAAANSUhEUgAABLAAAASwAQAAAADDWo5iAAAC2klEQVR42u3OAQ0AAAgDoGv/zlpDN0hATS7qaGlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWm9bi2Z5wpfSgkKrgAAAABJRU5ErkJgggAA";

/// A page's long screenshot, as white: 400 by 4,000.
const PAGE: &str = "iVBORw0KGgoAAAANSUhEUgAAAZAAAA+gAQAAAAD8gXeRAAACbUlEQVR42u3LoQEAAAgDoOn/P+sNJgt0anLVURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFURRFUZTnshNuID96CnwKAAAAAElFTkSuQmCC";

/// A server that gives the picture in its argument, by itself or sixteen in one answer, no two alike:
/// a number is after the end of each.
const SERVER: &str = r#"
WHITE=$1
blob() { printf '%sA%03d' "$WHITE" "$1"; }
shot() { printf '{"type":"image","data":"%s","mimeType":"image/png"}' "$(blob "$1")"; }
while IFS= read -r line; do
    id=$(printf '%s' "$line" | sed 's/.*"id":\([0-9]*\).*/\1/')
    case "$line" in
        *'"method":"initialize"'*)
            result='{"protocolVersion":"2025-11-25","capabilities":{"tools":{}},"serverInfo":{"name":"test","version":"1"}}' ;;
        *'"method":"tools/list"'*)
            result='{"tools":[{"name":"shot","inputSchema":{"type":"object"}},{"name":"album","inputSchema":{"type":"object"}},{"name":"receipt","inputSchema":{"type":"object"}}]}' ;;
        *'"name":"receipt"'*)
            result='{"content":[{"type":"resource_link","uri":"shop://receipts/7","name":"receipt"}]}' ;;
        *'"method":"resources/read"'*'"uri":"shop://receipts/7"'*)
            result='{"contents":[{"uri":"shop://receipts/7","mimeType":"image/png","blob":"'$(blob 7)'"}]}' ;;
        *'"name":"shot"'*)
            result='{"content":['$(shot "$id")']}' ;;
        *'"name":"album"'*)
            shots=; n=0
            while [ $n -lt 16 ]; do n=$((n + 1)); shots="$shots,$(shot $n)"; done
            result='{"content":['${shots#,}']}' ;;
        *) continue ;;
    esac
    printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
"#;

/// The pictures of the model's request `at`, as addresses of their data.
fn shown(model: &Model, at: usize) -> Vec<String> {
    let messages = model.requests()[at]["messages"].clone();
    let parts = (messages.as_array().unwrap().iter())
        .filter_map(|message| message["content"].as_array())
        .flatten();
    parts
        .filter_map(|part| part["image_url"]["url"].as_str())
        .map(str::to_string)
        .collect()
}

/// A session of an editor with the server `peer`, whose model runs `source`: what its model's next
/// request said and showed, and the pictures the editor was given of the call.
fn in_an_editor(version: u16, source: &str) -> (String, Vec<String>, Vec<Value>) {
    let home = Home::new();
    std::fs::write(home.path().join("server.sh"), SERVER).unwrap();
    let model = Model::start(vec![program(source), Reply::done("Seen.")]);
    let mut agent = Client::with_args(&home, &model, &[]);
    agent.initialize(version);
    let mut location = root(&home);
    let mut server = json!({"name": "peer", "command": "/bin/sh", "args": ["server.sh", WHITE],
        "env": []});
    if version == 2 {
        server["type"] = json!("stdio");
    }
    location["mcpServers"] = json!([server]);
    agent.call(2, "session/new", location);
    let session = agent.response(2)["result"]["sessionId"].clone();
    let session = session.as_str().unwrap();
    agent.call(3, "session/prompt", prompt(session, "Look.", "a"));
    let ended = agent.wait(|message| {
        let status = &message["params"]["update"]["status"];
        status == "completed" || status == "failed"
    });
    let content = ended["params"]["update"]["content"].as_array().cloned();
    let pictures = (content.unwrap_or_default().into_iter())
        .map(|part| part["content"].clone())
        .filter(|part| part["type"] == "image")
        .collect();
    agent.wait(|message| message.to_string().contains("Seen."));
    agent.close(session);
    agent.finish();
    (said(&model, 1), shown(&model, 1), pictures)
}

#[test]
fn a_picture_a_command_prints_is_seen_by_a_model_that_can_and_named_to_one_that_cannot() {
    let command = format!("echo before; printf %s '{RED}' | base64 -d; echo after");
    for (name, sees) in [
        ("anthropic/claude-haiku-5.5", true),
        ("amazon/ergo-1.0", false),
    ] {
        let (home, model) = (Home::new(), running(&command));
        let out = home.exec(&model, &["exec", "-m", name, "look"], "");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let told = said(&model, 1);
        assert!(told.contains("before") && told.contains("after"), "{told}");
        assert_eq!(told.contains("[picture 1, 48x32: below]"), sees, "{told}");
        assert_eq!(told.contains("you see no pictures"), !sees, "{told}");
        let whole = format!("data:image/png;base64,{RED}");
        assert_eq!(shown(&model, 1), if sees { vec![whole] } else { vec![] });
    }
}

#[test]
fn a_broken_picture_is_said_to_be_and_no_host_is_sent_it() {
    let command = format!("printf %s '{RED}' | base64 -d | head -c 80");
    let (home, model) = (Home::new(), running(&command));
    let out = home.exec(&model, &["exec", "look"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let told = said(&model, 1);
    assert!(
        told.contains("a PNG picture, 1 KB: broken, or cut off"),
        "{told}"
    );
    assert!(shown(&model, 1).is_empty());
}

#[test]
fn what_a_server_gives_a_program_is_seen_when_it_is_printed_and_the_editor_shows_it() {
    for version in [1, 2] {
        let source = "const shot = await peer.shot(); print('it is', shot, 'whole')";
        let (told, seen, pictures) = in_an_editor(version, source);
        assert!(told.contains("[picture 1, 1200x1200: below]"), "{told}");
        assert_eq!(seen.len(), 1);
        assert!(seen[0].starts_with(&format!("data:image/png;base64,{WHITE}A")));
        let [picture] = &pictures[..] else {
            panic!("one picture: {pictures:?}");
        };
        assert_eq!(picture["mimeType"], "image/png");
        assert!(picture["data"].as_str().unwrap().starts_with(WHITE));
        // What is not printed is not seen.
        let (told, seen, _) = in_an_editor(version, "const shot = await peer.shot(); print('got')");
        assert!(told.contains("got") && !told.contains("[picture"), "{told}");
        assert!(seen.is_empty());
    }
}

#[test]
fn many_pictures_go_on_sheets_each_with_its_number_and_which_of_the_answers_it_is() {
    let (told, seen, pictures) = in_an_editor(1, "print((await peer.album()).content)");
    let twelfth = "[picture 12, 1200x1200, number 12 of the 16 peer.album gave: below]";
    assert!(told.contains(twelfth), "{told}");
    // No smaller than a model still reads: a few sheets, and each as the editor is shown it.
    let sheets = told.matches("on one sheet").count();
    assert!(sheets > 1 && sheets < 5, "{told}");
    assert_eq!((seen.len(), pictures.len()), (sheets, sheets));
    assert!((seen.iter()).all(|sheet| sheet.starts_with("data:image/jpeg;base64,")));
    // One of them, shown alone, comes whole, and is still said to be the one it is.
    let (told, seen, _) = in_an_editor(1, "print((await peer.album()).content[11])");
    let alone = "[picture 12, 1200x1200, number 12 of the 16 peer.album gave: below]";
    assert!(told.contains(alone), "{told}");
    assert_eq!(seen, [format!("data:image/png;base64,{WHITE}A012")]);
}

#[test]
fn a_program_that_fails_shows_what_it_printed_before() {
    let source = "print(await peer.shot()); throw new Error('no such button')";
    let (told, seen, pictures) = in_an_editor(1, source);
    assert!(told.contains("no such button"), "{told}");
    assert_eq!((seen.len(), pictures.len()), (1, 1), "{told}");
}

#[test]
fn what_a_link_a_server_gave_leads_to_is_read_from_it() {
    let source = "const {content: [link]} = await peer.receipt(); print(link, await link.read())";
    let (told, seen, _) = in_an_editor(1, source);
    assert!(told.contains("shop://receipts/7"), "{told}");
    assert!(told.contains("[picture 1, 1200x1200: below]"), "{told}");
    assert_eq!(seen, [format!("data:image/png;base64,{WHITE}A007")]);
}

#[test]
fn a_long_page_the_person_attaches_is_given_in_parts_under_its_name() {
    let home = Home::new();
    let model = Model::start(vec![Reply::done("Read.")]);
    let mut agent = Client::start(&home, &model);
    agent.initialize(1);
    let session = agent.open(&home);
    let mut asked = prompt(&session, "What is on it?", "a");
    let page = json!({"type": "image", "mimeType": "image/png", "data": PAGE});
    asked["prompt"].as_array_mut().unwrap().push(page);
    agent.call(2, "session/prompt", asked);
    assert_eq!(agent.response(2)["result"]["stopReason"], "end_turn");
    agent.close(&session);
    agent.finish();
    let told = said(&model, 0);
    for part in [
        "image-1, part 1 of 2 (400x2048)",
        "image-1, part 2 of 2 (400x2000)",
    ] {
        assert!(
            told.contains(&format!("The person attached {part}")),
            "{told}"
        );
    }
    assert_eq!(shown(&model, 0).len(), 2);
}

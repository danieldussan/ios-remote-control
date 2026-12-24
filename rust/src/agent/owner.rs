//! What the desktop app says over stdin: the only voice that may approve.

use std::io::{BufRead, Read};

use serde::Deserialize;

use super::approvals::Approvals;
use crate::vault::Vault;

const LINE_LIMIT: usize = 1024;

#[derive(Deserialize)]
#[serde(tag = "secret", rename_all = "lowercase")]
enum Message {
    Decide { id: String, allow: bool },
    Bypass { on: bool },
}

/// Calls `heard` with each line until the input ends. A longer line is dropped whole.
pub fn read(mut input: impl BufRead, mut heard: impl FnMut(&[u8])) {
    let mut line = Vec::new();
    let mut too_long = false;
    loop {
        line.clear();
        let limit = LINE_LIMIT as u64 + 1;
        match input.by_ref().take(limit).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let ended = line.last() == Some(&b'\n');
        if ended {
            line.pop();
        }
        if !too_long && line.len() <= LINE_LIMIT {
            heard(&line);
        }
        too_long = !ended && (too_long || line.len() > LINE_LIMIT);
    }
}

/// Never log a line. What does not parse is ignored.
pub fn heard(line: &[u8], approvals: &Approvals, vault: &Vault) {
    match serde_json::from_slice(line) {
        Ok(Message::Decide { id, allow }) => approvals.decide(&id, allow),
        Ok(Message::Bypass { on }) => {
            approvals.set_bypass(on);
            // ponytail: a key store prompt delays the next line; a writer thread if that bites.
            let saved = vault.keep_bypass(on).is_ok();
            approvals.kept(on, saved);
            if !saved {
                approvals.log("claves: no se pudo guardar el modo sin preguntar");
            }
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Cursor, sync::Arc, time::Duration};

    use tokio::time::sleep;

    use super::*;
    use crate::agent::state::Shared;

    fn lines(input: &[u8]) -> Vec<Vec<u8>> {
        let mut all = Vec::new();
        read(Cursor::new(input), |line| all.push(line.to_vec()));
        all
    }

    #[test]
    fn a_long_line_is_skipped_and_the_next_one_is_heard() {
        let mut input = vec![b'x'; 5000];
        input.extend_from_slice(b"\nnext\n\xff\xfe\nlast");
        assert_eq!(lines(&input), [&b"next"[..], b"\xff\xfe", b"last"]);
        let exact = [vec![b'y'; LINE_LIMIT], b"\n".to_vec()].concat();
        assert_eq!(lines(&exact)[0].len(), LINE_LIMIT);
    }

    #[tokio::test]
    async fn the_two_messages_and_nothing_else() {
        let shared = Arc::new(Shared::new());
        let approvals = Arc::new(Approvals::new(shared.clone(), true));
        let kept = crate::vault::tests::memory(std::env::temp_dir().join("unused-names.json"));
        let secrets = || shared.snapshot().secrets.unwrap();

        for garbage in [
            &b"garbage"[..],
            b"\xff",
            br#"{"secret":"bypass"}"#,
            br#"{"secret":"bypass","on":"true"}"#,
            br#"{"secret":"approve","id":"x","allow":true}"#,
        ] {
            heard(garbage, &approvals, &kept);
            assert!(!secrets().bypass);
        }
        heard(br#"{"secret":"bypass","on":true}"#, &approvals, &kept);
        assert!(secrets().bypass && kept.bypass().unwrap());
        heard(br#"{"secret":"bypass","on":false}"#, &approvals, &kept);
        assert!(!secrets().bypass && !kept.bypass().unwrap());

        let waiting = approvals.clone();
        let asked = tokio::spawn(async move { waiting.ask("A", "d1", None).await });
        sleep(Duration::from_millis(10)).await;
        let id = secrets().pending.unwrap().id;
        let line = format!(r#"{{"secret":"decide","id":"{id}","allow":true}}"#);
        heard(line.as_bytes(), &approvals, &kept);
        assert_eq!(asked.await.unwrap(), Ok(()));
    }

    #[tokio::test]
    async fn a_bypass_that_could_not_be_turned_off_is_shown() {
        let shared = Arc::new(Shared::new());
        let approvals = Approvals::new(shared.clone(), true);
        let file = std::env::temp_dir().join("unused-names.json");
        let locked = crate::vault::tests::locked(file.clone());
        let usable = crate::vault::tests::memory(file);
        let unsaved = || {
            let secrets = serde_json::to_value(shared.snapshot().secrets).unwrap();
            assert_eq!(secrets["bypass"], false);
            secrets["unsaved"].as_u64()
        };
        let off = br#"{"secret":"bypass","on":false}"#;
        heard(off, &approvals, &locked);
        assert_eq!(unsaved(), Some(1));
        // A change each time, so the panel sees that its retry was heard.
        heard(off, &approvals, &locked);
        assert_eq!(unsaved(), Some(2));
        heard(off, &approvals, &usable);
        assert_eq!(unsaved(), None);
    }
}

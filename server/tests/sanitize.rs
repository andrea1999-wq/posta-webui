//! The sanitizing process writes only the result on the channel of the job, even when the HTML reader has something to
//! report. This test speaks to it the way the server does.
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::{
    io::{IoSlice, Read, Write},
    mem::MaybeUninit,
    net::Shutdown,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixStream,
    },
    process::{Command, Stdio},
    time::Duration,
};

/// Hands one job to the waiting process and collects everything it writes.
fn answer_to(control: &UnixStream, job: &serde_json::Value) -> Vec<u8> {
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    ours.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let descriptors = [theirs.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut attached = SendAncillaryBuffer::new(&mut space);
    assert!(attached.push(SendAncillaryMessage::ScmRights(&descriptors)));
    sendmsg(control, &[IoSlice::new(b"j")], &mut attached, SendFlags::NOSIGNAL).unwrap();
    drop(theirs);
    ours.write_all(&serde_json::to_vec(job).unwrap()).unwrap();
    ours.shutdown(Shutdown::Write).unwrap();
    let mut answer = vec![];
    ours.read_to_end(&mut answer).unwrap();
    answer
}

#[test]
fn a_badly_written_table_does_not_dirty_the_result() {
    let (control, theirs) = UnixStream::pair().unwrap();
    let mut process = Command::new(env!("CARGO_BIN_EXE_posta"))
        .arg("pulisci")
        .env_clear()
        .stdin(Stdio::from(OwnedFd::from(theirs)))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Text directly inside <table>: html5ever warns "foster parenting not implemented".
    let job = serde_json::json!({ "Outgoing": { "html": "<table><div>ciao</div></table>" } });
    // Two jobs, because the process stays ready for the next one.
    for _ in 0..2 {
        let answer = answer_to(&control, &job);
        let (html, text): (String, String) =
            serde_json::from_slice(&answer).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&answer)));
        assert!(html.contains("ciao"), "{html}");
        assert!(text.contains("ciao"), "{text}");
    }
    // Without the server the process ends by itself.
    drop(control);
    assert!(process.wait().unwrap().success());
}
